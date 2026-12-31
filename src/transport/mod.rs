pub mod rmw_zenoh;
pub mod ros2dds_bridge;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use crate::config::{ServiceSpec, TopicSpec, TransportConfig};
use crate::payload::{RosPayload, WireFormat};

/// Callback sink used by [`RosTransport`] subscribers to forward incoming payloads.
pub type MessageSink = Arc<dyn Fn(RosPayload) + Send + Sync>;

/// Errors produced by transport implementations.
#[derive(Debug, thiserror::Error)]
pub enum TransportError {
    #[error("invalid configuration: {0}")]
    InvalidConfig(String),
    #[error("connection failed: {0}")]
    ConnectionFailed(String),
    #[error("publish failed: {0}")]
    PublishFailed(String),
    #[error("subscribe failed: {0}")]
    SubscribeFailed(String),
    #[error("wire format mismatch: expected {expected:?}, got {actual:?}")]
    WireFormatMismatch {
        expected: WireFormat,
        actual: WireFormat,
    },
    #[error("unsupported transport or operation: {0}")]
    Unsupported(String),
    #[error("transport closed")]
    Closed,
}

/// Type-erased raw publisher handle bound to a specific [`RosTransport`] session.
#[async_trait]
pub trait RawPublisher: Send + Sync {
    async fn publish(&self, payload: RosPayload) -> Result<(), TransportError>;
}

/// Type-erased raw subscriber handle bound to a specific [`RosTransport`] session.
///
/// Dropping or calling [`RawSubscriber::close`] detaches the underlying subscription.
#[async_trait]
pub trait RawSubscriber: Send + Sync {
    async fn close(&self) -> Result<(), TransportError>;
}

/// Type-erased raw service client handle (Phase 3).
#[async_trait]
pub trait RawServiceClient: Send + Sync {
    async fn call(
        &self,
        request: RosPayload,
        timeout: Duration,
    ) -> Result<RosPayload, TransportError>;
}

/// Type-erased raw service server handle (Phase 3).
#[async_trait]
pub trait RawServiceServer: Send + Sync {
    async fn close(&self) -> Result<(), TransportError>;
}

/// Abstract ROS 2 communication backend implemented by Zenoh / Bridge / WebSocket transports.
#[async_trait]
pub trait RosTransport: Send + Sync {
    /// Returns the wire format (`Cdr` or `Json`) expected by this transport.
    fn wire_format(&self) -> WireFormat;

    /// Returns an identifier for the active underlying transport session.
    fn session_id(&self) -> String;

    /// Declares a raw topic publisher on the active transport.
    async fn create_publisher(
        &self,
        spec: &TopicSpec,
    ) -> Result<Arc<dyn RawPublisher>, TransportError>;

    /// Declares a raw topic subscriber on the active transport, pushing incoming samples to `sink`.
    async fn create_subscriber(
        &self,
        spec: &TopicSpec,
        sink: MessageSink,
    ) -> Result<Box<dyn RawSubscriber>, TransportError>;

    /// Declares a raw service client (Phase 3).
    async fn create_service_client(
        &self,
        _spec: &ServiceSpec,
    ) -> Result<Arc<dyn RawServiceClient>, TransportError> {
        Err(TransportError::Unsupported(
            "service clients are not yet implemented for this transport".to_string(),
        ))
    }

    /// Declares a raw service server (Phase 3).
    async fn create_service_server(
        &self,
        _spec: &ServiceSpec,
    ) -> Result<Box<dyn RawServiceServer>, TransportError> {
        Err(TransportError::Unsupported(
            "service servers are not yet implemented for this transport".to_string(),
        ))
    }

    /// Gracefully closes the transport session and releases underlying resources.
    async fn close(&self) -> Result<(), TransportError>;
}

/// Factory creating [`RosTransport`] instances from [`TransportConfig`].
///
/// Injectable so unit tests can substitute mock transports inside [`crate::session::SessionManager`].
#[async_trait]
pub trait TransportFactory: Send + Sync {
    async fn connect(
        &self,
        config: &TransportConfig,
    ) -> Result<Arc<dyn RosTransport>, TransportError>;
}

/// Default production [`TransportFactory`] dispatching to enabled transport backends.
#[derive(Debug, Default)]
pub struct DefaultTransportFactory;

#[async_trait]
impl TransportFactory for DefaultTransportFactory {
    async fn connect(
        &self,
        config: &TransportConfig,
    ) -> Result<Arc<dyn RosTransport>, TransportError> {
        match config {
            TransportConfig::RmwZenoh {
                endpoints,
                mode,
                domain_id,
                namespace,
                node_name,
                distro,
            } => {
                #[cfg(feature = "zenoh")]
                {
                    let transport =
                        rmw_zenoh::RmwZenohTransport::connect(rmw_zenoh::RmwZenohOptions {
                            endpoints: endpoints.clone(),
                            mode: *mode,
                            domain_id: *domain_id,
                            namespace: namespace.clone(),
                            node_name: node_name.clone(),
                            distro: *distro,
                        })
                        .await?;
                    Ok(Arc::new(transport))
                }
                #[cfg(not(feature = "zenoh"))]
                {
                    let _ = (endpoints, mode, domain_id, namespace, node_name, distro);
                    Err(TransportError::Unsupported(
                        "rmw_zenoh transport requires Cargo feature `zenoh`".to_string(),
                    ))
                }
            }
            TransportConfig::ZenohBridgeRos2Dds {
                endpoints,
                mode,
                scope,
            } => {
                #[cfg(feature = "zenoh")]
                {
                    let transport = ros2dds_bridge::ZenohBridgeRos2DdsTransport::connect(
                        ros2dds_bridge::Ros2DdsOptions {
                            endpoints: endpoints.clone(),
                            mode: *mode,
                            scope: scope.clone(),
                        },
                    )
                    .await?;
                    Ok(Arc::new(transport))
                }
                #[cfg(not(feature = "zenoh"))]
                {
                    let _ = (endpoints, mode, scope);
                    Err(TransportError::Unsupported(
                        "zenoh_bridge_ros2dds transport requires Cargo feature `zenoh`".to_string(),
                    ))
                }
            }
            TransportConfig::RosbridgeWs { .. } => Err(TransportError::Unsupported(
                "rosbridge_ws transport is planned for Phase 5".to_string(),
            )),
        }
    }
}

#[cfg(feature = "zenoh")]
pub(crate) fn build_zenoh_config(
    mode: crate::config::ZenohMode,
    endpoints: &[String],
) -> Result<zenoh::Config, TransportError> {
    let mut zconfig = zenoh::Config::default();

    let mode_str = match mode {
        crate::config::ZenohMode::Client => "\"client\"",
        crate::config::ZenohMode::Peer => "\"peer\"",
    };
    zconfig
        .insert_json5("mode", mode_str)
        .map_err(|e| TransportError::InvalidConfig(format!("failed to set zenoh mode: {e}")))?;

    if !endpoints.is_empty() {
        let endpoints_json = serde_json::to_string(endpoints).map_err(|e| {
            TransportError::InvalidConfig(format!("failed to serialize zenoh endpoints: {e}"))
        })?;
        zconfig
            .insert_json5("connect/endpoints", &endpoints_json)
            .map_err(|e| {
                TransportError::InvalidConfig(format!("failed to set zenoh endpoints: {e}"))
            })?;
    } else if mode == crate::config::ZenohMode::Client {
        return Err(TransportError::InvalidConfig(
            "zenoh client mode requires at least one endpoint (e.g. \"tcp/127.0.0.1:7447\")"
                .to_string(),
        ));
    }

    Ok(zconfig)
}
