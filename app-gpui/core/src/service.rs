//! High-level core service owned by the GPUI application.
//!
//! It wires the persistent config to the connection manager and keeps the
//! saved connection list in sync after connect/disconnect, matching v2.

use crate::config::ConfigStore;
use crate::types::{AppSettings, VmixConnection};
use crate::vmix::ConnectionManager;
use std::sync::Arc;

pub struct Core {
    pub config: Arc<ConfigStore>,
    pub connections: ConnectionManager,
}

impl Core {
    pub fn load() -> Arc<Self> {
        let config = Arc::new(ConfigStore::load());
        let connections = ConnectionManager::from_config(&config.config());
        Arc::new(Self { config, connections })
    }

    pub fn save(&self) -> Result<(), String> {
        self.config.replace_connections(self.connections.to_configs());
        self.config.save().map(|_| ())
    }

    pub async fn connect(&self, host: &str, port: Option<u16>) -> Result<VmixConnection, String> {
        let connection = self.connections.connect(host, port).await?;
        self.save()?;
        Ok(connection)
    }

    pub async fn disconnect(&self, host: &str) -> Result<(), String> {
        self.connections.disconnect(host);
        self.save()
    }

    pub fn settings(&self) -> AppSettings {
        self.config.settings()
    }

    pub fn save_settings(&self, settings: AppSettings) -> Result<(), String> {
        self.config.set_settings(settings);
        self.config.save().map(|_| ())
    }
}
