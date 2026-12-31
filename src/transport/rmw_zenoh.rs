use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{
    QosDurability, QosHistory, QosProfile, QosReliability, RmwZenohDistro, TopicSpec, ZenohMode,
    normalize_ros_name,
};
use crate::transport::TransportError;

/// Constant type hash string used by ROS 2 Humble `rmw_zenoh_cpp`.
pub const TYPE_HASH_NOT_SUPPORTED: &str = "TypeHashNotSupported";

/// Liveliness admin prefix defined by `rmw_zenoh_cpp`.
pub const RMW_ZENOH_LIVELINESS_PREFIX: &str = "@ros2_lv";

/// Default `rmw_zenoh_cpp` depth used to omit default values in QoS key expressions.
const RMW_ZENOH_DEFAULT_DEPTH: u32 = 42;

/// Connection options for [`RmwZenohTransport`].
#[derive(Clone, Debug)]
pub struct RmwZenohOptions {
    pub endpoints: Vec<String>,
    pub mode: ZenohMode,
    pub domain_id: u8,
    pub namespace: String,
    pub node_name: String,
    pub distro: RmwZenohDistro,
}

/// Entity kind identifiers in `rmw_zenoh_cpp` liveliness tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LivelinessEntityKind {
    Node,
    Publisher,
    Subscription,
    ServiceServer,
    ServiceClient,
}

impl LivelinessEntityKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Node => "NN",
            Self::Publisher => "MP",
            Self::Subscription => "MS",
            Self::ServiceServer => "SS",
            Self::ServiceClient => "SC",
        }
    }
}

/// Mangle a ROS 2 name for `rmw_zenoh_cpp` liveliness tokens by replacing `/` with `%`.
///
/// Empty strings or `"/"` normalize to `"%"` because Zenoh key expressions cannot contain empty
/// segments.
pub fn mangle_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return "%".to_string();
    }
    trimmed.replace('/', "%")
}

/// Mangle a ROS 2 namespace (always ensuring a leading `/` before replacing `/` with `%`).
pub fn mangle_namespace(namespace: &str) -> String {
    mangle_name(&normalize_ros_name(namespace))
}

/// Resolve the type hash segment for a given ROS 2 distribution and [`TopicSpec`].
pub fn resolve_type_hash(
    distro: RmwZenohDistro,
    spec: &TopicSpec,
) -> Result<String, TransportError> {
    match distro {
        RmwZenohDistro::Humble => Ok(TYPE_HASH_NOT_SUPPORTED.to_string()),
        RmwZenohDistro::JazzyPlus => match &spec.type_hash {
            Some(hash) if !hash.trim().is_empty() => Ok(hash.trim().to_string()),
            _ => Err(TransportError::InvalidConfig(format!(
                "rmw_zenoh jazzy_plus mode requires a RIHS01 type_hash for topic `{}` (type `{}`)",
                spec.topic_name, spec.ros_type
            ))),
        },
    }
}

/// Build the `rmw_zenoh_cpp` data key expression:
/// `<domain_id>/<stripped_topic_name>/<dds_type>/<type_hash>`.
pub fn topic_key_expr(
    domain_id: u8,
    distro: RmwZenohDistro,
    spec: &TopicSpec,
) -> Result<String, TransportError> {
    let stripped_topic = spec.stripped_topic_name();
    if stripped_topic.is_empty() {
        return Err(TransportError::InvalidConfig(
            "topic_name must not be empty or root `/`".to_string(),
        ));
    }
    let dds_type = spec.resolved_dds_type();
    let type_hash = resolve_type_hash(distro, spec)?;
    Ok(format!(
        "{domain_id}/{stripped_topic}/{dds_type}/{type_hash}"
    ))
}

/// Encode a [`QosProfile`] into the compact `rmw_zenoh_cpp` liveliness QoS string
/// (`<reliability>:<durability>:<history>,<depth>:<deadline>:<lifespan>:<liveliness>`).
pub fn qos_to_keyexpr(qos: &QosProfile) -> String {
    // rmw_zenoh_cpp default_qos:
    //   reliability = RELIABLE (1)
    //   durability  = VOLATILE (2)
    //   history     = KEEP_LAST (1), depth = 42
    //   deadline / lifespan / liveliness = default
    let reliability = match qos.reliability {
        QosReliability::SystemDefault | QosReliability::Reliable => "",
        QosReliability::BestEffort => "2",
    };
    let durability = match qos.durability {
        QosDurability::SystemDefault | QosDurability::Volatile => "",
        QosDurability::TransientLocal => "1",
    };
    let history = match qos.history {
        QosHistory::SystemDefault | QosHistory::KeepLast => "",
        QosHistory::KeepAll => "2",
    };
    let depth = if qos.depth == RMW_ZENOH_DEFAULT_DEPTH {
        String::new()
    } else {
        qos.depth.to_string()
    };

    format!("{reliability}:{durability}:{history},{depth}:,:,:,,")
}

/// Build the `rmw_zenoh_cpp` node (`NN`) liveliness token key expression:
/// `@ros2_lv/<domain_id>/<zid>/<node_id>/<node_id>/NN/%/<mangled_ns>/<mangled_node_name>`.
pub fn node_liveliness_keyexpr(
    domain_id: u8,
    zid: &str,
    node_id: u64,
    namespace: &str,
    node_name: &str,
) -> String {
    let mangled_ns = mangle_namespace(namespace);
    let mangled_node = mangle_name(node_name.trim_matches('/'));
    format!(
        "{RMW_ZENOH_LIVELINESS_PREFIX}/{domain_id}/{zid}/{node_id}/{node_id}/NN/%/{mangled_ns}/{mangled_node}"
    )
}

/// Build the `rmw_zenoh_cpp` entity (`MP`/`MS`/`SS`/`SC`) liveliness token key expression.
#[allow(clippy::too_many_arguments)]
pub fn entity_liveliness_keyexpr(
    domain_id: u8,
    zid: &str,
    node_id: u64,
    entity_id: u64,
    kind: LivelinessEntityKind,
    namespace: &str,
    node_name: &str,
    distro: RmwZenohDistro,
    spec: &TopicSpec,
) -> Result<String, TransportError> {
    let normalized_topic = spec.normalized_topic_name();
    if normalized_topic == "/" {
        return Err(TransportError::InvalidConfig(
            "topic_name must not be empty or root `/`".to_string(),
        ));
    }
    let mangled_ns = mangle_namespace(namespace);
    let mangled_node = mangle_name(node_name.trim_matches('/'));
    let mangled_topic = mangle_name(&normalized_topic);
    let dds_type = spec.resolved_dds_type();
    let type_hash = resolve_type_hash(distro, spec)?;
    let qos = qos_to_keyexpr(&spec.qos);

    Ok(format!(
        "{RMW_ZENOH_LIVELINESS_PREFIX}/{domain_id}/{zid}/{node_id}/{entity_id}/{}/%/{mangled_ns}/{mangled_node}/{mangled_topic}/{dds_type}/{type_hash}/{qos}",
        kind.as_str()
    ))
}

/// Encode the 33-byte `rmw_zenoh_cpp` publication attachment:
/// - `[0..8]`: sequence number (`i64` LE)
/// - `[8..16]`: source timestamp in nanoseconds since UNIX epoch (`i64` LE)
/// - `[16]`: GID length (`16u8`)
/// - `[17..33]`: publisher GID (`[u8; 16]`)
pub fn encode_attachment(sequence_number: i64, timestamp_ns: i64, gid: &[u8; 16]) -> [u8; 33] {
    let mut buf = [0u8; 33];
    buf[0..8].copy_from_slice(&sequence_number.to_le_bytes());
    buf[8..16].copy_from_slice(&timestamp_ns.to_le_bytes());
    buf[16] = 16;
    buf[17..33].copy_from_slice(gid);
    buf
}

/// Derive a deterministic 16-byte entity GID from the liveliness token string using FNV-1a 128-bit.
pub fn derive_entity_gid(liveliness_keyexpr: &str) -> [u8; 16] {
    const FNV_OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const FNV_PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    let mut hash = FNV_OFFSET_BASIS;
    for byte in liveliness_keyexpr.as_bytes() {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash.to_le_bytes()
}

/// Current UNIX epoch timestamp in nanoseconds (saturated to `i64`).
pub fn now_unix_nanos() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[cfg(feature = "zenoh")]
mod impl_zenoh {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicI64, AtomicU64, Ordering},
    };

    use async_trait::async_trait;
    use zenoh::{Session, liveliness::LivelinessToken, pubsub::Publisher, pubsub::Subscriber};

    use super::*;
    use crate::payload::{RosPayload, WireFormat};
    use crate::transport::{
        MessageSink, RawPublisher, RawSubscriber, RosTransport, build_zenoh_config,
    };

    /// `rmw_zenoh_cpp` compatible Zenoh transport.
    pub struct RmwZenohTransport {
        session: Session,
        options: RmwZenohOptions,
        zid: String,
        node_id: u64,
        next_entity_id: AtomicU64,
        node_token: Mutex<Option<LivelinessToken>>,
    }

    impl RmwZenohTransport {
        /// Open a Zenoh session and declare the ROS 2 node (`NN`) liveliness token.
        pub async fn connect(options: RmwZenohOptions) -> Result<Self, TransportError> {
            let node_name = options.node_name.trim();
            if node_name.is_empty() {
                return Err(TransportError::InvalidConfig(
                    "node_name must not be empty".to_string(),
                ));
            }

            let zconfig = build_zenoh_config(options.mode, &options.endpoints)?;
            let session = zenoh::open(zconfig).await.map_err(|e| {
                TransportError::ConnectionFailed(format!("zenoh::open failed: {e}"))
            })?;

            let zid = session.zid().to_string();
            let node_id = 0u64;
            let node_ke = node_liveliness_keyexpr(
                options.domain_id,
                &zid,
                node_id,
                &options.namespace,
                node_name,
            );

            let token = session
                .liveliness()
                .declare_token(node_ke)
                .await
                .map_err(|e| {
                    TransportError::ConnectionFailed(format!(
                        "failed to declare node liveliness token: {e}"
                    ))
                })?;

            Ok(Self {
                session,
                options,
                zid,
                node_id,
                next_entity_id: AtomicU64::new(1),
                node_token: Mutex::new(Some(token)),
            })
        }
    }

    struct RmwZenohPublisher {
        publisher: Publisher<'static>,
        _liveliness_token: LivelinessToken,
        gid: [u8; 16],
        seq_num: AtomicI64,
    }

    #[async_trait]
    impl RawPublisher for RmwZenohPublisher {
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

            let seq = self.seq_num.fetch_add(1, Ordering::Relaxed);
            let attachment = encode_attachment(seq, now_unix_nanos(), &self.gid);

            self.publisher
                .put(bytes)
                .attachment(&attachment[..])
                .await
                .map_err(|e| TransportError::PublishFailed(format!("zenoh put failed: {e}")))
        }
    }

    struct RmwZenohSubscriber {
        inner: Mutex<Option<(Subscriber<()>, LivelinessToken)>>,
    }

    #[async_trait]
    impl RawSubscriber for RmwZenohSubscriber {
        async fn close(&self) -> Result<(), TransportError> {
            let handle = self
                .inner
                .lock()
                .map_err(|_| TransportError::Closed)?
                .take();
            if let Some((subscriber, token)) = handle {
                let _ = token.undeclare().await;
                let _ = subscriber.undeclare().await;
            }
            Ok(())
        }
    }

    #[async_trait]
    impl RosTransport for RmwZenohTransport {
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
            let data_ke = topic_key_expr(self.options.domain_id, self.options.distro, spec)?;
            let entity_id = self.next_entity_id.fetch_add(1, Ordering::Relaxed);
            let lv_ke = entity_liveliness_keyexpr(
                self.options.domain_id,
                &self.zid,
                self.node_id,
                entity_id,
                LivelinessEntityKind::Publisher,
                &self.options.namespace,
                &self.options.node_name,
                self.options.distro,
                spec,
            )?;
            let gid = derive_entity_gid(&lv_ke);

            let publisher = self.session.declare_publisher(data_ke).await.map_err(|e| {
                TransportError::PublishFailed(format!("declare_publisher failed: {e}"))
            })?;

            let token = self
                .session
                .liveliness()
                .declare_token(lv_ke)
                .await
                .map_err(|e| {
                    TransportError::PublishFailed(format!(
                        "declare publisher liveliness token failed: {e}"
                    ))
                })?;

            Ok(Arc::new(RmwZenohPublisher {
                publisher,
                _liveliness_token: token,
                gid,
                seq_num: AtomicI64::new(1),
            }))
        }

        async fn create_subscriber(
            &self,
            spec: &TopicSpec,
            sink: MessageSink,
        ) -> Result<Box<dyn RawSubscriber>, TransportError> {
            let data_ke = topic_key_expr(self.options.domain_id, self.options.distro, spec)?;
            let entity_id = self.next_entity_id.fetch_add(1, Ordering::Relaxed);
            let lv_ke = entity_liveliness_keyexpr(
                self.options.domain_id,
                &self.zid,
                self.node_id,
                entity_id,
                LivelinessEntityKind::Subscription,
                &self.options.namespace,
                &self.options.node_name,
                self.options.distro,
                spec,
            )?;

            let subscriber = self
                .session
                .declare_subscriber(data_ke)
                .callback(move |sample| {
                    let bytes = sample.payload().to_bytes().into_owned();
                    sink(RosPayload::Cdr(bytes));
                })
                .await
                .map_err(|e| {
                    TransportError::SubscribeFailed(format!("declare_subscriber failed: {e}"))
                })?;

            let token = self
                .session
                .liveliness()
                .declare_token(lv_ke)
                .await
                .map_err(|e| {
                    TransportError::SubscribeFailed(format!(
                        "declare subscription liveliness token failed: {e}"
                    ))
                })?;

            Ok(Box::new(RmwZenohSubscriber {
                inner: Mutex::new(Some((subscriber, token))),
            }))
        }

        async fn close(&self) -> Result<(), TransportError> {
            let token = self
                .node_token
                .lock()
                .ok()
                .and_then(|mut guard| guard.take());
            if let Some(token) = token {
                let _ = token.undeclare().await;
            }
            self.session
                .close()
                .await
                .map_err(|e| TransportError::ConnectionFailed(format!("zenoh close failed: {e}")))
        }
    }
}

#[cfg(feature = "zenoh")]
pub use impl_zenoh::RmwZenohTransport;

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_topic(name: &str, ros_type: &str, type_hash: Option<&str>) -> TopicSpec {
        TopicSpec {
            topic_name: name.to_string(),
            ros_type: ros_type.to_string(),
            dds_type: None,
            type_hash: type_hash.map(str::to_string),
            qos: QosProfile::default(),
        }
    }

    #[test]
    fn mangles_names_and_root_namespace() {
        assert_eq!(mangle_namespace(""), "%");
        assert_eq!(mangle_namespace("/"), "%");
        assert_eq!(mangle_namespace("/robot1"), "%robot1");
        assert_eq!(mangle_namespace("robot1/arm"), "%robot1%arm");
        assert_eq!(mangle_name("/r1/joy"), "%r1%joy");
    }

    #[test]
    fn formats_humble_and_jazzy_topic_keyexprs() {
        let joy = sample_topic("r1/joy", "sensor_msgs/msg/Joy", None);
        assert_eq!(
            topic_key_expr(0, RmwZenohDistro::Humble, &joy).unwrap(),
            "0/r1/joy/sensor_msgs::msg::dds_::Joy_/TypeHashNotSupported"
        );

        // Jazzy+ requires an explicit RIHS01 hash
        assert!(topic_key_expr(0, RmwZenohDistro::JazzyPlus, &joy).is_err());

        let chatter = sample_topic(
            "/chatter",
            "std_msgs/msg/String",
            Some("RIHS01_df668c740482bbd48fb39d76a70dfd4bd59db1288021743503259e948f6b1a18"),
        );
        assert_eq!(
            topic_key_expr(2, RmwZenohDistro::JazzyPlus, &chatter).unwrap(),
            "2/chatter/std_msgs::msg::dds_::String_/RIHS01_df668c740482bbd48fb39d76a70dfd4bd59db1288021743503259e948f6b1a18"
        );
    }

    #[test]
    fn formats_node_and_entity_liveliness_tokens() {
        assert_eq!(
            node_liveliness_keyexpr(0, "aac3178e146ba6f1fc6e6a4085e77f21", 0, "", "tauros2"),
            "@ros2_lv/0/aac3178e146ba6f1fc6e6a4085e77f21/0/0/NN/%/%/tauros2"
        );

        let chatter = sample_topic("/chatter", "std_msgs/msg/String", None);
        let pub_token = entity_liveliness_keyexpr(
            0,
            "8b20917502ee955ac4476e0266340d5c",
            0,
            10,
            LivelinessEntityKind::Publisher,
            "/",
            "talker",
            RmwZenohDistro::Humble,
            &chatter,
        )
        .unwrap();
        assert_eq!(
            pub_token,
            "@ros2_lv/0/8b20917502ee955ac4476e0266340d5c/0/10/MP/%/%/talker/%chatter/std_msgs::msg::dds_::String_/TypeHashNotSupported/::,10:,:,:,,"
        );

        let sub_token = entity_liveliness_keyexpr(
            1,
            "deadbeef",
            0,
            3,
            LivelinessEntityKind::Subscription,
            "/r1",
            "ui_node",
            RmwZenohDistro::Humble,
            &sample_topic("/r1/joy", "sensor_msgs/msg/Joy", None),
        )
        .unwrap();
        assert_eq!(
            sub_token,
            "@ros2_lv/1/deadbeef/0/3/MS/%/%r1/ui_node/%r1%joy/sensor_msgs::msg::dds_::Joy_/TypeHashNotSupported/::,10:,:,:,,"
        );
    }

    #[test]
    fn encodes_qos_variations() {
        assert_eq!(qos_to_keyexpr(&QosProfile::default()), "::,10:,:,:,,");
        let transient = QosProfile {
            reliability: QosReliability::BestEffort,
            durability: QosDurability::TransientLocal,
            history: QosHistory::KeepAll,
            depth: 42,
        };
        assert_eq!(qos_to_keyexpr(&transient), "2:1:2,:,:,:,,");
    }

    #[test]
    fn encodes_33_byte_rmw_zenoh_attachment() {
        let gid = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let att = encode_attachment(42, 1_700_000_000_123_456_789, &gid);
        assert_eq!(att.len(), 33);
        assert_eq!(i64::from_le_bytes(att[0..8].try_into().unwrap()), 42);
        assert_eq!(
            i64::from_le_bytes(att[8..16].try_into().unwrap()),
            1_700_000_000_123_456_789
        );
        assert_eq!(att[16], 16);
        assert_eq!(&att[17..33], &gid);
    }

    #[cfg(feature = "zenoh")]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn rmw_zenoh_peer_pubsub_loopback() {
        use std::sync::Arc;
        use tokio::sync::mpsc;

        use crate::payload::RosPayload;
        use crate::transport::RosTransport;

        let transport = RmwZenohTransport::connect(RmwZenohOptions {
            endpoints: vec![],
            mode: ZenohMode::Peer,
            domain_id: 99,
            namespace: "/".to_string(),
            node_name: "tauros2_rmw_test".to_string(),
            distro: RmwZenohDistro::Humble,
        })
        .await
        .expect("connect peer rmw_zenoh");

        let spec = sample_topic("/tauros2_test/chatter", "std_msgs/msg/String", None);
        let (tx, mut rx) = mpsc::unbounded_channel();
        let sub = transport
            .create_subscriber(
                &spec,
                Arc::new(move |payload| {
                    let _ = tx.send(payload);
                }),
            )
            .await
            .expect("create subscriber");

        let pub_handle = transport
            .create_publisher(&spec)
            .await
            .expect("create publisher");

        let cdr_bytes = vec![
            0x00, 0x01, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, b'h', b'i', 0x00,
        ];
        pub_handle
            .publish(RosPayload::Cdr(cdr_bytes.clone()))
            .await
            .expect("publish cdr");

        let received = tokio::time::timeout(std::time::Duration::from_secs(3), rx.recv())
            .await
            .expect("timed out waiting for rmw_zenoh sample")
            .expect("channel closed");
        assert_eq!(received, RosPayload::Cdr(cdr_bytes));

        sub.close().await.expect("close subscriber");
        transport.close().await.expect("close transport");
    }
}
