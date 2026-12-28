use serde::de::DeserializeOwned;
use tauri::{plugin::PluginApi, AppHandle, Runtime};

use crate::models::*;

pub fn init<R: Runtime, C: DeserializeOwned>(
  app: &AppHandle<R>,
  _api: PluginApi<R, C>,
) -> crate::Result<Tauros2<R>> {
  Ok(Tauros2(app.clone()))
}

/// Access to the tauros2 APIs.
pub struct Tauros2<R: Runtime>(AppHandle<R>);

impl<R: Runtime> Tauros2<R> {
  pub fn ping(&self, payload: PingRequest) -> crate::Result<PingResponse> {
    Ok(PingResponse {
      value: payload.value,
    })
  }
}
