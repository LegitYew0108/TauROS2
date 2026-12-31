use std::sync::Arc;

use serde::de::DeserializeOwned;
use tauri::{
    AppHandle, Runtime,
    plugin::{PluginApi, PluginHandle},
};

use crate::config::{ConnectionState, SubscribeOptions, TopicSpec, TransportConfig};
use crate::models::*;
use crate::payload::RosPayload;
use crate::session::{EntityId, SessionManager};
use crate::transport::MessageSink;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_tauros2);

// initializes the Kotlin or Swift plugin classes
pub fn init<R: Runtime, C: DeserializeOwned>(
    _app: &AppHandle<R>,
    api: PluginApi<R, C>,
) -> crate::Result<Tauros2<R>> {
    #[cfg(target_os = "android")]
    let handle = api.register_android_plugin("", "ExamplePlugin")?;
    #[cfg(target_os = "ios")]
    let handle = api.register_ios_plugin(init_plugin_tauros2)?;
    Ok(Tauros2 {
        handle,
        session: Arc::new(SessionManager::new()),
    })
}

/// Access to the TauROS2 plugin APIs.
pub struct Tauros2<R: Runtime> {
    handle: PluginHandle<R>,
    session: Arc<SessionManager>,
}

impl<R: Runtime> Tauros2<R> {
    pub fn ping(&self, payload: PingRequest) -> crate::Result<PingResponse> {
        self.handle
            .run_mobile_plugin("ping", payload)
            .map_err(Into::into)
    }

    pub fn session(&self) -> &Arc<SessionManager> {
        &self.session
    }

    pub async fn connect(&self, config: TransportConfig) -> crate::Result<ConnectResponse> {
        let info = self.session.connect(config).await?;
        Ok(ConnectResponse {
            wire_format: info.wire_format,
            session_id: info.session_id,
        })
    }

    pub async fn disconnect(&self) -> crate::Result<()> {
        self.session.disconnect().await
    }

    pub fn status(&self) -> ConnectionState {
        self.session.status()
    }

    pub async fn create_publisher(&self, spec: TopicSpec) -> crate::Result<EntityId> {
        self.session.create_publisher(spec).await
    }

    pub async fn publish(&self, publisher_id: EntityId, payload: RosPayload) -> crate::Result<()> {
        self.session.publish(publisher_id, payload).await
    }

    pub async fn destroy_publisher(&self, publisher_id: EntityId) -> crate::Result<()> {
        self.session.destroy_publisher(publisher_id).await
    }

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

    pub async fn destroy_subscriber(&self, subscription_id: EntityId) -> crate::Result<()> {
        self.session.destroy_subscriber(subscription_id).await
    }
}
