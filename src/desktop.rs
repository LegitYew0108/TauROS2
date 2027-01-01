use std::sync::Arc;

use serde::de::DeserializeOwned;
use tauri::{AppHandle, Runtime, plugin::PluginApi};

use crate::config::{ConnectionState, SubscribeOptions, TopicSpec, TransportConfig};
use crate::models::*;
use crate::payload::RosPayload;
use crate::session::{EntityId, SessionManager};
use crate::transport::MessageSink;

pub fn init<R: Runtime, C: DeserializeOwned>(
    app: &AppHandle<R>,
    _api: PluginApi<R, C>,
) -> crate::Result<Tauros2<R>> {
    Ok(Tauros2 {
        _app: app.clone(),
        session: Arc::new(SessionManager::new()),
    })
}

/// Access to the TauROS2 plugin APIs from Rust (`app.tauros2()`).
pub struct Tauros2<R: Runtime> {
    _app: AppHandle<R>,
    session: Arc<SessionManager>,
}

impl<R: Runtime> Tauros2<R> {
    pub fn ping(&self, payload: PingRequest) -> crate::Result<PingResponse> {
        Ok(PingResponse {
            value: payload.value,
        })
    }

    /// Borrow the shared [`SessionManager`] backing this Tauri application.
    pub fn session(&self) -> &Arc<SessionManager> {
        &self.session
    }

    /// Connect (or reconnect) to the configured ROS 2 transport.
    pub async fn connect(&self, config: TransportConfig) -> crate::Result<ConnectResponse> {
        let info = self.session.connect(config).await?;
        Ok(ConnectResponse {
            wire_format: info.wire_format,
            session_id: info.session_id,
        })
    }

    /// Disconnect the active ROS 2 transport.
    pub async fn disconnect(&self) -> crate::Result<()> {
        self.session.disconnect().await
    }

    /// Return the current transport [`ConnectionState`].
    pub fn status(&self) -> ConnectionState {
        self.session.status()
    }

    /// Register a raw topic publisher.
    pub async fn create_publisher(&self, spec: TopicSpec) -> crate::Result<EntityId> {
        self.session.create_publisher(spec).await
    }

    /// Publish a raw [`RosPayload`] on a registered publisher.
    pub async fn publish(&self, publisher_id: EntityId, payload: RosPayload) -> crate::Result<()> {
        self.session.publish(publisher_id, payload).await
    }

    /// Destroy a registered publisher.
    pub async fn destroy_publisher(&self, publisher_id: EntityId) -> crate::Result<()> {
        self.session.destroy_publisher(publisher_id).await
    }

    /// Register a raw topic subscriber with an arbitrary Rust callback sink.
    pub async fn create_subscriber(
        &self,
        spec: TopicSpec,
        options: SubscribeOptions,
        delivery: MessageSink,
    ) -> crate::Result<EntityId> {
        self.session
            .create_subscriber(spec, options, delivery)
            .await
    }

    /// Destroy a registered subscriber.
    pub async fn destroy_subscriber(&self, subscription_id: EntityId) -> crate::Result<()> {
        self.session.destroy_subscriber(subscription_id).await
    }
}
