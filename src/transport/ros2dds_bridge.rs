use crate::config::{TopicSpec, ZenohMode};
use crate::transport::TransportError;

/// Connection options for [`ZenohBridgeRos2DdsTransport`].
#[derive(Clone, Debug)]
pub struct Ros2DdsOptions {
    pub endpoints: Vec<String>,
    pub mode: ZenohMode,
    /// Optional bridge namespace/scope prefix (matching `zenoh-bridge-ros2dds` `namespace` config).
    pub scope: Option<String>,
}

/// Build the `zenoh-bridge-ros2dds` Zenoh key expression for a topic:
/// - Without scope (`None`, `""`, or `"/"`): `<stripped_topic>` (e.g. `chatter`, `r1/joy`)
/// - With scope (e.g. `"/bot1"` or `"bot1"`): `<stripped_scope>/<stripped_topic>` (e.g. `bot1/chatter`)
pub fn bridge_topic_key_expr(
    scope: Option<&str>,
    spec: &TopicSpec,
) -> Result<String, TransportError> {
    let stripped_topic = spec.stripped_topic_name();
    if stripped_topic.is_empty() {
        return Err(TransportError::InvalidConfig(
            "topic_name must not be empty or root `/`".to_string(),
        ));
    }

    let stripped_scope = scope.map(|s| s.trim().trim_matches('/')).unwrap_or("");
    if stripped_scope.is_empty() {
        Ok(stripped_topic)
    } else {
        Ok(format!("{stripped_scope}/{stripped_topic}"))
    }
}

#[cfg(feature = "zenoh")]
mod impl_zenoh {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use zenoh::{
        Session,
        pubsub::{Publisher, Subscriber},
    };

    use super::*;
    use crate::payload::{RosPayload, WireFormat};
    use crate::transport::{
        MessageSink, RawPublisher, RawSubscriber, RosTransport, build_zenoh_config,
    };

    /// Eclipse `zenoh-bridge-ros2dds` compatible Zenoh transport.
    pub struct ZenohBridgeRos2DdsTransport {
        session: Session,
        options: Ros2DdsOptions,
        zid: String,
    }

    impl ZenohBridgeRos2DdsTransport {
        /// Open a Zenoh session configured to communicate with `zenoh-bridge-ros2dds`.
        pub async fn connect(options: Ros2DdsOptions) -> Result<Self, TransportError> {
            let zconfig = build_zenoh_config(options.mode, &options.endpoints)?;
            let session = zenoh::open(zconfig).await.map_err(|e| {
                TransportError::ConnectionFailed(format!("zenoh::open failed: {e}"))
            })?;
            let zid = session.zid().to_string();
            Ok(Self {
                session,
                options,
                zid,
            })
        }
    }

    struct BridgePublisher {
        publisher: Publisher<'static>,
    }

    #[async_trait]
    impl RawPublisher for BridgePublisher {
        async fn publish(&self, payload: RosPayload) -> Result<(), TransportError> {
            let bytes = match payload {
                RosPayload::Cdr(bytes) => bytes,
                other => {
                    return Err(TransportError::WireFormatMismatch {
                        expected: WireFormat::Cdr,
                        actual: other.wire_format(),
                    });
                }
            };

            self.publisher
                .put(bytes)
                .await
                .map_err(|e| TransportError::PublishFailed(format!("zenoh put failed: {e}")))
        }
    }

    struct BridgeSubscriber {
        inner: Mutex<Option<Subscriber<()>>>,
    }

    #[async_trait]
    impl RawSubscriber for BridgeSubscriber {
        async fn close(&self) -> Result<(), TransportError> {
            let sub = self
                .inner
                .lock()
                .map_err(|_| TransportError::Closed)?
                .take();
            if let Some(subscriber) = sub {
                let _ = subscriber.undeclare().await;
            }
            Ok(())
        }
    }

    #[async_trait]
    impl RosTransport for ZenohBridgeRos2DdsTransport {
        fn wire_format(&self) -> WireFormat {
            WireFormat::Cdr
        }

        fn session_id(&self) -> String {
            self.zid.clone()
        }

        async fn create_publisher(
            &self,
            spec: &TopicSpec,
        ) -> Result<Arc<dyn RawPublisher>, TransportError> {
            let key_expr = bridge_topic_key_expr(self.options.scope.as_deref(), spec)?;
            let publisher = self
                .session
                .declare_publisher(key_expr)
                .await
                .map_err(|e| {
                    TransportError::PublishFailed(format!("declare_publisher failed: {e}"))
                })?;
            Ok(Arc::new(BridgePublisher { publisher }))
        }

        async fn create_subscriber(
            &self,
            spec: &TopicSpec,
            sink: MessageSink,
        ) -> Result<Box<dyn RawSubscriber>, TransportError> {
            let key_expr = bridge_topic_key_expr(self.options.scope.as_deref(), spec)?;
            let subscriber = self
                .session
                .declare_subscriber(key_expr)
                .callback(move |sample| {
                    let bytes = sample.payload().to_bytes().into_owned();
                    sink(RosPayload::Cdr(bytes));
                })
                .await
                .map_err(|e| {
                    TransportError::SubscribeFailed(format!("declare_subscriber failed: {e}"))
                })?;
            Ok(Box::new(BridgeSubscriber {
                inner: Mutex::new(Some(subscriber)),
            }))
        }

        async fn close(&self) -> Result<(), TransportError> {
            self.session
                .close()
                .await
                .map_err(|e| TransportError::ConnectionFailed(format!("zenoh close failed: {e}")))
        }
    }
}

#[cfg(feature = "zenoh")]
pub use impl_zenoh::ZenohBridgeRos2DdsTransport;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::QosProfile;

    fn topic(name: &str) -> TopicSpec {
        TopicSpec {
            topic_name: name.to_string(),
            ros_type: "std_msgs/msg/String".to_string(),
            dds_type: None,
            type_hash: None,
            qos: QosProfile::default(),
        }
    }

    #[test]
    fn builds_bridge_topic_keyexpr_with_and_without_scope() {
        assert_eq!(
            bridge_topic_key_expr(None, &topic("/chatter")).unwrap(),
            "chatter"
        );
        assert_eq!(
            bridge_topic_key_expr(Some("/"), &topic("/r1/joy")).unwrap(),
            "r1/joy"
        );
        assert_eq!(
            bridge_topic_key_expr(Some("/bot1"), &topic("/cmd_vel")).unwrap(),
            "bot1/cmd_vel"
        );
        assert_eq!(
            bridge_topic_key_expr(Some("bot2/"), &topic("r1/joy/")).unwrap(),
            "bot2/r1/joy"
        );
        assert!(bridge_topic_key_expr(None, &topic("/")).is_err());
    }

    #[cfg(feature = "zenoh")]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn bridge_peer_pubsub_loopback() {
        use std::sync::Arc;
        use tokio::sync::mpsc;

        use crate::payload::RosPayload;
        use crate::transport::RosTransport;

        let transport = ZenohBridgeRos2DdsTransport::connect(Ros2DdsOptions {
            endpoints: vec![],
            mode: ZenohMode::Peer,
            scope: Some("/tauros2_bridge_test".to_string()),
        })
        .await
        .expect("connect peer bridge transport");

        let spec = topic("/chatter");
        let (tx, mut rx) = mpsc::unbounded_channel();
        let sub = transport
            .create_subscriber(
                &spec,
                Arc::new(move |payload| {
                    let _ = tx.send(payload);
                }),
            )
            .await
            .expect("create bridge subscriber");

        let pub_handle = transport
            .create_publisher(&spec)
            .await
            .expect("create bridge publisher");

        let cdr_bytes = vec![
            0x00, 0x01, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, b'b', b'r', b'g', 0x00,
        ];
        pub_handle
            .publish(RosPayload::Cdr(cdr_bytes.clone()))
            .await
            .expect("publish bridge cdr");

        let received = tokio::time::timeout(std::time::Duration::from_secs(3), rx.recv())
            .await
            .expect("timed out waiting for bridge sample")
            .expect("channel closed");
        assert_eq!(received, RosPayload::Cdr(cdr_bytes));

        sub.close().await.expect("close subscriber");
        transport.close().await.expect("close transport");
    }
}
