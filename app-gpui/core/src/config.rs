//! Persistent configuration for the v3 app.
//!
//! The path and JSON schema are the same as v2, so an existing installation
//! keeps its connections, settings and donation state.

use crate::types::{
    AppConfig, AppSettings, AutoRefreshConfig, ConnectionConfig, ConnectionType,
    DonationPromptConfig, LoggingConfig,
};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const APP_IDENTIFIER: &str = "com.flowingspdg.vmix-utility";

/// A loaded `config.json` plus its path.
pub struct ConfigStore {
    path: Option<PathBuf>,
    config: Mutex<AppConfig>,
}

impl ConfigStore {
    /// Load the v2 config, or create the default config when it is missing.
    pub fn load() -> Self {
        let path = default_config_path();
        let loaded = path
            .as_deref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|json| serde_json::from_str::<AppConfig>(&json).ok());
        let config = loaded.clone().unwrap_or_else(default_config);

        match (&path, loaded.is_some()) {
            (Some(path), true) => crate::app_log!(info, "Loaded config from {}", path.display()),
            (Some(path), false) => {
                crate::app_log!(info, "Created default config at {}", path.display())
            }
            (None, _) => crate::app_log!(
                warn,
                "Config directory is not available; using in-memory defaults"
            ),
        }

        let store = Self {
            path,
            config: Mutex::new(config),
        };
        // Create the file only when there was no valid configuration. An
        // existing v2 config is left untouched until the user changes something.
        if loaded.is_none() {
            let _ = store.save();
        }
        store
    }

    /// Construct a store with an explicit path (tests, portable builds).
    pub fn with_path(path: PathBuf, config: AppConfig) -> Self {
        Self {
            path: Some(path),
            config: Mutex::new(config),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn config(&self) -> AppConfig {
        self.config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn settings(&self) -> AppSettings {
        let config = self
            .config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        config.app_settings.clone().unwrap_or_default()
    }

    pub fn logging_config(&self) -> LoggingConfig {
        let config = self
            .config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        config.logging_config.clone().unwrap_or_default()
    }

    pub fn donation_prompt(&self) -> DonationPromptConfig {
        let config = self
            .config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        config.donation_prompt.clone().unwrap_or_default()
    }

    /// Show the donation prompt on first launch and at most once every 30 days.
    pub fn should_show_donation_prompt(&self) -> bool {
        let prompt = self.donation_prompt();
        if prompt.permanently_dismissed {
            return false;
        }
        let Some(last_shown) = prompt.last_shown.as_deref() else {
            return true;
        };
        match chrono::DateTime::parse_from_rfc3339(last_shown) {
            Ok(last_shown) => {
                let elapsed = chrono::Utc::now()
                    .signed_duration_since(last_shown.with_timezone(&chrono::Utc));
                elapsed >= chrono::Duration::days(30)
            }
            Err(_) => true,
        }
    }

    /// Record a donation-prompt dismissal, optionally permanently.
    pub fn dismiss_donation_prompt(&self, permanently: bool) -> Result<(), String> {
        let mut prompt = self.donation_prompt();
        prompt.last_shown = Some(chrono::Utc::now().to_rfc3339());
        if permanently {
            prompt.permanently_dismissed = true;
        }
        self.set_donation_prompt(prompt);
        self.save().map(|_| ())
    }

    pub fn connections(&self) -> Vec<ConnectionConfig> {
        let config = self
            .config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        config.connections.clone()
    }

    pub fn replace_connections(&self, connections: Vec<ConnectionConfig>) {
        let mut config = self
            .config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        config.connections = connections;
        if config.app_settings.is_none() {
            config.app_settings = Some(AppSettings::default());
        }
        if config.logging_config.is_none() {
            config.logging_config = Some(LoggingConfig::default());
        }
        if config.donation_prompt.is_none() {
            config.donation_prompt = Some(DonationPromptConfig::default());
        }
    }

    pub fn set_settings(&self, settings: AppSettings) {
        let mut config = self
            .config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        config.app_settings = Some(settings);
    }

    pub fn set_logging_config(&self, logging: LoggingConfig) {
        let mut config = self
            .config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        config.logging_config = Some(logging);
    }

    pub fn set_donation_prompt(&self, prompt: DonationPromptConfig) {
        let mut config = self
            .config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        config.donation_prompt = Some(prompt);
    }

    /// Write the current configuration. The parent directory is created on
    /// demand; v2 used the same location.
    pub fn save(&self) -> Result<PathBuf, String> {
        let Some(path) = &self.path else {
            return Err("config path is not available".to_string());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let config = self
            .config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let json = serde_json::to_string_pretty(&*config).map_err(|error| error.to_string())?;
        std::fs::write(path, json).map_err(|error| error.to_string())?;
        Ok(path.clone())
    }
}

/// Tauri v2's `app_data_dir` maps to the platform data directory, e.g.
/// `%APPDATA%\com.flowingspdg.vmix-utility\config.json` on Windows.
pub fn default_config_path() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join(APP_IDENTIFIER).join("config.json"))
}

pub fn default_config() -> AppConfig {
    AppConfig {
        connections: vec![ConnectionConfig {
            host: "127.0.0.1".to_string(),
            port: 8088,
            label: "Local vMix (HTTP)".to_string(),
            auto_refresh: AutoRefreshConfig::default(),
            connection_type: ConnectionType::Http,
        }],
        app_settings: Some(AppSettings::default()),
        logging_config: Some(LoggingConfig::default()),
        donation_prompt: Some(DonationPromptConfig::default()),
    }
}
