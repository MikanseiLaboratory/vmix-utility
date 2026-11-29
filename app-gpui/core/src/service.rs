//! High-level core service owned by the GPUI application.
//!
//! It wires the persistent config to the connection manager and keeps the
//! saved connection list in sync after connect/disconnect, matching v2.

use crate::config::ConfigStore;
use crate::types::{AppSettings, AutoRefreshConfig, VmixConnection};
use crate::vmix::ConnectionManager;
use std::collections::HashMap;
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

    pub fn add_connection(
        &self,
        host: &str,
        port: u16,
        label: Option<String>,
    ) -> Result<(), String> {
        self.connections.ensure_connection(host, port, label);
        self.save()
    }

    pub fn set_label(&self, host: &str, label: &str) -> Result<(), String> {
        self.connections.set_label(host, label);
        self.save()
    }

    pub fn set_auto_refresh(
        &self,
        host: &str,
        config: AutoRefreshConfig,
    ) -> Result<(), String> {
        self.connections.set_auto_refresh(host, config);
        self.save()
    }

    pub async fn rename_input(
        &self,
        host: &str,
        port: Option<u16>,
        key: &str,
        name: &str,
    ) -> Result<(), String> {
        let mut params = HashMap::new();
        params.insert("Input".to_string(), key.to_string());
        params.insert("Value".to_string(), name.to_string());
        self.connections
            .send_function(host, port, "SetInputName", &params)
            .await
    }

    pub async fn remove_input(
        &self,
        host: &str,
        port: Option<u16>,
        key: &str,
    ) -> Result<(), String> {
        let mut params = HashMap::new();
        params.insert("Input".to_string(), key.to_string());
        self.connections
            .send_function(host, port, "RemoveInput", &params)
            .await
    }

    pub fn settings(&self) -> AppSettings {
        self.config.settings()
    }

    pub fn save_settings(&self, settings: AppSettings) -> Result<(), String> {
        self.config.set_settings(settings);
        self.config.save().map(|_| ())
    }
}
