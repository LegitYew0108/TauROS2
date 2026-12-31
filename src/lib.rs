use tauri::{
    Manager, Runtime,
    plugin::{Builder, TauriPlugin},
};

pub mod config;
pub mod payload;
pub mod session;
pub mod transport;

pub use config::*;
pub use error::{Error, Result};
pub use models::*;
pub use payload::{RosPayload, WireFormat};
pub use session::{ConnectionInfo, EntityId, EntityRegistry, SessionManager};

#[cfg(desktop)]
mod desktop;
#[cfg(mobile)]
mod mobile;

mod commands;
mod error;
mod models;

#[cfg(desktop)]
pub use desktop::Tauros2;
#[cfg(mobile)]
pub use mobile::Tauros2;

/// Extensions to [`tauri::App`], [`tauri::AppHandle`] and [`tauri::Window`] to access the tauros2 APIs.
pub trait Tauros2Ext<R: Runtime> {
    fn tauros2(&self) -> &Tauros2<R>;
}

impl<R: Runtime, T: Manager<R>> crate::Tauros2Ext<R> for T {
    fn tauros2(&self) -> &Tauros2<R> {
        self.state::<Tauros2<R>>().inner()
    }
}

/// Initializes the plugin.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("tauros2")
        .invoke_handler(tauri::generate_handler![
            commands::ping,
            commands::connect,
            commands::disconnect,
            commands::status,
            commands::create_publisher,
            commands::publish_bytes,
            commands::destroy_publisher,
            commands::create_subscriber,
            commands::destroy_subscriber,
        ])
        .setup(|app, api| {
            #[cfg(mobile)]
            let tauros2 = mobile::init(app, api)?;
            #[cfg(desktop)]
            let tauros2 = desktop::init(app, api)?;
            app.manage(tauros2);
            Ok(())
        })
        .build()
}
