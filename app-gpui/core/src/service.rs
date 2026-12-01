//! High-level core service owned by the GPUI application.
//!
//! It wires the persistent config to the connection manager and keeps the
//! saved connection list in sync after connect/disconnect, matching v2.

use crate::config::ConfigStore;
use crate::mark_value::{NOMINAL_FRAME_RATE, clamp_frame, frame_to_millis, millis_to_frame};
use crate::types::{AppSettings, AutoRefreshConfig, VmixConnection};
use crate::vmix::ConnectionManager;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::time::{Duration, sleep};

pub struct Core {
    pub config: Arc<ConfigStore>,
    pub connections: ConnectionManager,
    pub server: crate::web_server::WebServerSlot,
}

impl Core {
    pub fn load() -> Arc<Self> {
        let config = Arc::new(ConfigStore::load());
        let connections = ConnectionManager::from_config(&config.config());
        let server = Arc::new(Mutex::new(crate::web_server::WebServerRuntime::default()));
        Arc::new(Self {
            config,
            connections,
            server,
        })
    }

    pub fn http_server_status(&self) -> crate::types::HttpServerStatus {
        self.server
            .lock()
            .map(|runtime| runtime.status())
            .unwrap_or_default()
    }

    pub async fn apply_server_settings(
        &self,
        enabled: bool,
        port: u16,
        bind: &str,
        multiviewer_enabled: bool,
    ) -> Result<crate::types::HttpServerStatus, String> {
        crate::web_server::apply_settings(
            &self.server,
            self.connections.clients_handle(),
            self.connections.auto_refresh_handle(),
            self.connections.cache(),
            enabled,
            port,
            bind,
            multiviewer_enabled,
        )
        .await?;
        Ok(self.http_server_status())
    }

    pub fn save(&self) -> Result<(), String> {
        self.config
            .replace_connections(self.connections.to_configs());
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

    pub fn set_auto_refresh(&self, host: &str, config: AutoRefreshConfig) -> Result<(), String> {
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

    async fn send_input_function(
        &self,
        host: &str,
        port: Option<u16>,
        key: &str,
        function: &str,
    ) -> Result<(), String> {
        let mut params = HashMap::new();
        params.insert("Input".to_string(), key.to_string());
        self.connections
            .send_function(host, port, function, &params)
            .await
    }

    pub async fn transport(
        &self,
        host: &str,
        port: Option<u16>,
        key: &str,
        function: &str,
    ) -> Result<(), String> {
        self.send_input_function(host, port, key, function).await
    }

    pub async fn seek(
        &self,
        host: &str,
        port: Option<u16>,
        key: &str,
        position_ms: i64,
    ) -> Result<(), String> {
        let target = position_ms.max(0);
        let mut params = HashMap::new();
        params.insert("Input".to_string(), key.to_string());
        params.insert("Value".to_string(), (target + 1).to_string());
        self.connections
            .send_function(host, port, "SetPosition", &params)
            .await?;

        // vMix snaps SetPosition to the nearest keyframe. Correct the
        // remaining offset in the requested direction a few times.
        for _ in 0..3 {
            tokio::time::sleep(std::time::Duration::from_millis(90)).await;
            let Ok(actual) = self.read_video(host, port, key).await else {
                break;
            };
            let difference = target - actual.position_ms;
            if difference.abs() <= 40 {
                break;
            }
            let relative = format!(
                "{}{}",
                if difference > 0 { "+=" } else { "-=" },
                difference.abs()
            );
            let mut params = HashMap::new();
            params.insert("Input".to_string(), key.to_string());
            params.insert("Value".to_string(), relative);
            if self
                .connections
                .send_function(host, port, "SetPosition", &params)
                .await
                .is_err()
            {
                break;
            }
        }
        Ok(())
    }

    pub async fn micro_step(
        &self,
        host: &str,
        port: Option<u16>,
        key: &str,
        frames: i64,
    ) -> Result<(), String> {
        let video = self.read_video(host, port, key).await?;
        let frame_ms = 1000.0 / 30.0;
        let target = (video.position_ms as f64 + frames as f64 * frame_ms)
            .clamp(0.0, video.duration_ms.max(0) as f64) as i64;
        self.seek(host, port, key, target).await?;

        // Play a fraction of a frame at 0.25x so vMix advances inside the
        // current keyframe instead of snapping back to it.
        if frames != 0 {
            let mut rate = HashMap::new();
            rate.insert("Input".to_string(), key.to_string());
            rate.insert("Value".to_string(), "0.25".to_string());
            let _ = self
                .connections
                .send_function(host, port, "SetRate", &rate)
                .await;
            let mut play = HashMap::new();
            play.insert("Input".to_string(), key.to_string());
            let _ = self
                .connections
                .send_function(host, port, "Play", &play)
                .await;
            tokio::time::sleep(std::time::Duration::from_millis(
                (frame_ms / 0.25).round() as u64
            ))
            .await;
            let _ = self
                .connections
                .send_function(host, port, "Pause", &play)
                .await;
            let mut normal = HashMap::new();
            normal.insert("Input".to_string(), key.to_string());
            normal.insert("Value".to_string(), "1".to_string());
            let _ = self
                .connections
                .send_function(host, port, "SetRate", &normal)
                .await;
        }
        Ok(())
    }

    async fn read_video(
        &self,
        host: &str,
        port: Option<u16>,
        key: &str,
    ) -> Result<crate::types::VideoTransportInfo, String> {
        let state = self.connections.runtime_state(host, port).await?;
        state
            .videos
            .into_iter()
            .find(|video| video.key == key)
            .ok_or_else(|| format!("Input {key} is not seekable."))
    }

    pub async fn mark_at_playhead(
        &self,
        host: &str,
        port: Option<u16>,
        key: &str,
        kind: &str,
    ) -> Result<MarkResult, String> {
        let before = self.read_video(host, port, key).await?;
        let function = if kind == "in" { "MarkIn" } else { "MarkOut" };
        self.send_input_function(host, port, key, function).await?;
        Ok(MarkResult {
            key: key.to_string(),
            kind: kind.to_string(),
            target_ms: before.position_ms,
            actual_ms: before.position_ms,
            actual_frame: millis_to_frame(before.position_ms, NOMINAL_FRAME_RATE),
        })
    }

    pub async fn mark_at_frame(
        &self,
        host: &str,
        port: Option<u16>,
        key: &str,
        frame: i64,
        kind: &str,
        frame_rate: f64,
    ) -> Result<MarkResult, String> {
        let rate = if frame_rate > 0.0 {
            frame_rate
        } else {
            NOMINAL_FRAME_RATE
        };
        let video = self.read_video(host, port, key).await?;
        let target_frame = clamp_frame(frame, video.duration_ms, rate);
        let target_ms = frame_to_millis(target_frame, rate);

        // Reset the mark being replaced so it does not clamp the seek, then
        // pause and seek. vMix snaps to the previous keyframe; read back the
        // position it actually reached before applying the mark.
        let reset_function = if kind == "in" {
            "MarkResetIn"
        } else {
            "MarkResetOut"
        };
        self.transport(host, port, key, "Pause").await?;
        self.send_input_function(host, port, key, reset_function)
            .await?;
        self.seek(host, port, key, target_ms).await?;
        sleep(Duration::from_millis(180)).await;

        let actual_ms = self
            .read_video(host, port, key)
            .await
            .map(|video| video.position_ms)
            .unwrap_or(target_ms);
        let mark_function = if kind == "in" { "MarkIn" } else { "MarkOut" };
        self.send_input_function(host, port, key, mark_function)
            .await?;

        Ok(MarkResult {
            key: key.to_string(),
            kind: kind.to_string(),
            target_ms,
            actual_ms,
            actual_frame: millis_to_frame(actual_ms, rate),
        })
    }

    pub async fn reset_marks(
        &self,
        host: &str,
        port: Option<u16>,
        key: &str,
    ) -> Result<(), String> {
        self.send_input_function(host, port, key, "MarkReset").await
    }

    pub fn settings(&self) -> AppSettings {
        self.config.settings()
    }

    pub fn save_settings(&self, settings: AppSettings) -> Result<(), String> {
        self.config.set_settings(settings);
        self.config.save().map(|_| ())
    }
}

#[derive(Debug, Clone)]
pub struct MarkResult {
    pub key: String,
    pub kind: String,
    pub target_ms: i64,
    pub actual_ms: i64,
    pub actual_frame: i64,
}
