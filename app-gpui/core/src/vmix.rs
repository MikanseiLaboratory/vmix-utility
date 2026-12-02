//! vMix connection manager and the shared runtime-state builders.
//!
//! This is the Tauri-independent half of `commands.rs`: the GPUI app and the
//! legacy app can both use it. Every method is a plain async function; the
//! caller decides how to surface errors.

use crate::http_client::VmixClientWrapper;
use crate::types::{
    AppConfig, AutoRefreshConfig, ConnectionConfig, ConnectionType, StatusFlags,
    VideoTransportInfo, VmixConnection, VmixInput, VmixRuntimeState, VmixVideoListInput,
    VmixVideoListItem,
};
use crate::vmix_cache::{CACHE_TTL, VmixStateCache};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const STATUS_TIMEOUT: Duration = Duration::from_millis(1000);

/// All configured vMix hosts, their labels, refresh settings and the shared
/// XML cache.
#[derive(Clone)]
pub struct ConnectionManager {
    clients: Arc<Mutex<Vec<VmixClientWrapper>>>,
    labels: Arc<Mutex<HashMap<String, String>>>,
    auto_refresh: Arc<Mutex<HashMap<String, AutoRefreshConfig>>>,
    cache: Arc<VmixStateCache>,
}

impl ConnectionManager {
    pub fn new() -> Self {
        Self {
            clients: Arc::new(Mutex::new(Vec::new())),
            labels: Arc::new(Mutex::new(HashMap::new())),
            auto_refresh: Arc::new(Mutex::new(HashMap::new())),
            cache: Arc::new(VmixStateCache::new()),
        }
    }

    pub fn from_config(config: &AppConfig) -> Self {
        let manager = Self::new();
        {
            let mut clients = manager.clients.lock().unwrap_or_else(|e| e.into_inner());
            let mut labels = manager.labels.lock().unwrap_or_else(|e| e.into_inner());
            let mut refresh = manager
                .auto_refresh
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            for connection in &config.connections {
                clients.push(VmixClientWrapper::new(&connection.host, connection.port));
                labels.insert(connection.host.clone(), connection.label.clone());
                refresh.insert(connection.host.clone(), connection.auto_refresh.clone());
            }
        }
        manager
    }

    pub fn cache(&self) -> Arc<VmixStateCache> {
        Arc::clone(&self.cache)
    }

    pub fn clients_handle(&self) -> Arc<Mutex<Vec<VmixClientWrapper>>> {
        Arc::clone(&self.clients)
    }

    pub fn auto_refresh_handle(&self) -> Arc<Mutex<HashMap<String, AutoRefreshConfig>>> {
        Arc::clone(&self.auto_refresh)
    }

    pub fn client_for(&self, host: &str) -> Option<VmixClientWrapper> {
        self.clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|client| client.host() == host)
            .cloned()
    }

    fn client_or_new(&self, host: &str, port: Option<u16>) -> VmixClientWrapper {
        self.client_for(host)
            .unwrap_or_else(|| VmixClientWrapper::new(host, port.unwrap_or(8088)))
    }

    pub fn hosts(&self) -> Vec<String> {
        self.clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|client| client.host().to_string())
            .collect()
    }

    pub fn label_for(&self, host: &str) -> String {
        self.labels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(host)
            .cloned()
            .unwrap_or_else(|| format!("{host} (HTTP)"))
    }

    pub fn auto_refresh_for(&self, host: &str) -> AutoRefreshConfig {
        self.auto_refresh
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(host)
            .cloned()
            .unwrap_or_default()
    }

    pub fn set_auto_refresh(&self, host: &str, config: AutoRefreshConfig) {
        self.auto_refresh
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(host.to_string(), config);
    }

    /// Add a connection without contacting it yet, so an unreachable host can
    /// still be saved and retried later.
    pub fn ensure_connection(&self, host: &str, port: u16, label: Option<String>) {
        let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        if !clients.iter().any(|client| client.host() == host) {
            clients.push(VmixClientWrapper::new(host, port));
        }
        drop(clients);
        match label {
            Some(label) => {
                self.labels
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(host.to_string(), label);
            }
            None => {
                self.labels
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .entry(host.to_string())
                    .or_insert_with(|| format!("{host} (HTTP)"));
            }
        }
        self.auto_refresh
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(host.to_string())
            .or_default();
    }

    pub fn set_label(&self, host: &str, label: &str) {
        self.labels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(host.to_string(), label.to_string());
    }

    pub fn to_configs(&self) -> Vec<ConnectionConfig> {
        let clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        clients
            .iter()
            .map(|client| {
                let host = client.host().to_string();
                ConnectionConfig {
                    host: host.clone(),
                    port: client.port(),
                    label: self.label_for(&host),
                    auto_refresh: self.auto_refresh_for(&host),
                    connection_type: ConnectionType::Http,
                }
            })
            .collect()
    }

    /// Connect to a host, replacing an existing client for the same host.
    pub async fn connect(&self, host: &str, port: Option<u16>) -> Result<VmixConnection, String> {
        let port = port.unwrap_or(8088);
        crate::app_log!(info, "Connecting to vMix at {}:{}", host, port);
        let client = VmixClientWrapper::new(host, port);
        client.get_status().await.map_err(|error| {
            crate::app_log!(
                error,
                "Failed to connect to vMix at {}:{}: {}",
                host,
                port,
                error
            );
            error.to_string()
        })?;
        crate::app_log!(info, "Connected to vMix at {}:{}", host, port);

        {
            let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(index) = clients.iter().position(|client| client.host() == host) {
                clients[index] = client.clone();
            } else {
                clients.push(client.clone());
            }
        }
        {
            self.labels
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .entry(host.to_string())
                .or_insert_with(|| format!("{host} (HTTP)"));
            self.auto_refresh
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .entry(host.to_string())
                .or_default();
        }

        let status = client.get_status().await.unwrap_or(false);
        let active_input = client.get_active_input().await.unwrap_or(0);
        let preview_input = client.get_preview_input().await.unwrap_or(0);
        let (version, edition, preset) = match client.get_vmix_data().await {
            Ok(vmix) => (vmix.version, vmix.edition, vmix.preset),
            Err(_) => ("Unknown".to_string(), "Unknown".to_string(), None),
        };

        Ok(VmixConnection {
            host: host.to_string(),
            port,
            label: self.label_for(host),
            status: if status { "Connected" } else { "Disconnected" }.to_string(),
            active_input,
            preview_input,
            connection_type: ConnectionType::Http,
            version,
            edition,
            preset,
        })
    }

    /// Remove a host completely, matching v2's disconnect behavior.
    pub fn disconnect(&self, host: &str) {
        self.clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|client| client.host() != host);
        self.labels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(host);
        self.auto_refresh
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(host);
        self.cache.invalidate(host);
    }

    /// Status of every configured connection, fetched in parallel.
    pub async fn statuses(&self) -> Vec<VmixConnection> {
        let clients = {
            let guard = self.clients.lock().unwrap_or_else(|e| e.into_inner());
            guard.clone()
        };
        let labels = {
            let guard = self.labels.lock().unwrap_or_else(|e| e.into_inner());
            guard.clone()
        };

        let futures = clients.into_iter().map(|client| {
            let labels = labels.clone();
            async move {
                let host = client.host().to_string();
                let label = labels
                    .get(&host)
                    .cloned()
                    .unwrap_or_else(|| format!("{host} (HTTP)"));
                let port = client.port();
                let result = tokio::time::timeout(STATUS_TIMEOUT, async {
                    let status = client.get_status().await.unwrap_or(false);
                    let active_input = client.get_active_input().await.unwrap_or(0);
                    let preview_input = client.get_preview_input().await.unwrap_or(0);
                    let (version, edition, preset) = match client.get_vmix_data().await {
                        Ok(vmix) => (vmix.version, vmix.edition, vmix.preset),
                        Err(_) => ("Unknown".to_string(), "Unknown".to_string(), None),
                    };
                    (
                        status,
                        active_input,
                        preview_input,
                        version,
                        edition,
                        preset,
                    )
                })
                .await;

                match result {
                    Ok((status, active_input, preview_input, version, edition, preset)) => {
                        Some(VmixConnection {
                            host,
                            port,
                            label,
                            status: if status { "Connected" } else { "Disconnected" }.to_string(),
                            active_input,
                            preview_input,
                            connection_type: ConnectionType::Http,
                            version,
                            edition,
                            preset,
                        })
                    }
                    Err(_) => Some(VmixConnection {
                        host,
                        port,
                        label,
                        status: "Disconnected".to_string(),
                        active_input: 0,
                        preview_input: 0,
                        connection_type: ConnectionType::Http,
                        version: "Unknown".to_string(),
                        edition: "Unknown".to_string(),
                        preset: None,
                    }),
                }
            }
        });

        futures::future::join_all(futures)
            .await
            .into_iter()
            .flatten()
            .collect()
    }

    pub async fn status(&self, host: &str, port: Option<u16>) -> Result<VmixConnection, String> {
        let client = self.client_or_new(host, port);
        let port = client.port();
        let status = client
            .get_status()
            .await
            .map_err(|error| error.to_string())?;
        let active_input = client.get_active_input().await.unwrap_or(0);
        let preview_input = client.get_preview_input().await.unwrap_or(0);
        let (version, edition, preset) = match client.get_vmix_data().await {
            Ok(vmix) => (vmix.version, vmix.edition, vmix.preset),
            Err(_) => ("Unknown".to_string(), "Unknown".to_string(), None),
        };

        Ok(VmixConnection {
            host: host.to_string(),
            port,
            label: self.label_for(host),
            status: if status { "Connected" } else { "Disconnected" }.to_string(),
            active_input,
            preview_input,
            connection_type: ConnectionType::Http,
            version,
            edition,
            preset,
        })
    }

    pub async fn inputs(&self, host: &str, port: Option<u16>) -> Result<Vec<VmixInput>, String> {
        let client = self.client_or_new(host, port);
        let vmix = self.cache.get(&client, CACHE_TTL).await?;
        Ok(vmix
            .inputs
            .input
            .iter()
            .map(|input| VmixInput {
                key: input.key.clone(),
                number: input.number.trim().parse().unwrap_or(0),
                title: input.title.clone(),
                short_title: Some(input.short_title.clone()),
                input_type: input.input_type.clone(),
                state: input_state_name(&input.state),
            })
            .collect())
    }

    pub async fn video_lists(
        &self,
        host: &str,
        port: Option<u16>,
    ) -> Result<Vec<VmixVideoListInput>, String> {
        let client = self.client_or_new(host, port);
        let vmix = self.cache.get(&client, CACHE_TTL).await?;
        Ok(build_video_lists_from_vmix(&vmix))
    }

    pub async fn runtime_state(
        &self,
        host: &str,
        port: Option<u16>,
    ) -> Result<VmixRuntimeState, String> {
        let client = self.client_or_new(host, port);
        let vmix = self.cache.get(&client, CACHE_TTL).await?;
        Ok(build_runtime_state(host, &vmix))
    }

    pub async fn send_function(
        &self,
        host: &str,
        port: Option<u16>,
        function_name: &str,
        params: &HashMap<String, String>,
    ) -> Result<(), String> {
        let client = self.client_or_new(host, port);
        client
            .send_function(function_name, params)
            .await
            .map_err(|error| error.to_string())
    }

    pub async fn select_video_list_item(
        &self,
        host: &str,
        port: Option<u16>,
        input_number: i32,
        item_index: i32,
    ) -> Result<(), String> {
        let mut params = HashMap::new();
        params.insert("Input".to_string(), input_number.to_string());
        // vMix's SelectIndex is 1-based.
        params.insert("Value".to_string(), (item_index + 1).to_string());
        self.send_function(host, port, "SelectIndex", &params).await
    }
}

impl Default for ConnectionManager {
    fn default() -> Self {
        Self::new()
    }
}

pub fn parse_time_ms(raw: &str) -> i64 {
    raw.trim()
        .parse::<f64>()
        .map(|value| value.round() as i64)
        .unwrap_or(0)
}

pub fn input_state_name(state: &vmix_rs::models::State) -> String {
    match state {
        vmix_rs::models::State::Running => "Running".to_string(),
        vmix_rs::models::State::Paused => "Paused".to_string(),
        vmix_rs::models::State::Completed => "Completed".to_string(),
    }
}

/// Build the transport-oriented view used by the Video Seeker page.
pub fn build_runtime_state(host: &str, vmix: &vmix_rs::models::Vmix) -> VmixRuntimeState {
    let videos = vmix
        .inputs
        .input
        .iter()
        .filter_map(|input| {
            let duration_ms = parse_time_ms(&input.duration);
            // Inputs without a duration are not seekable (cameras, titles, ...).
            if duration_ms <= 0 {
                return None;
            }
            Some(VideoTransportInfo {
                key: input.key.clone(),
                number: input.number.trim().parse().unwrap_or(0),
                title: input.title.clone(),
                short_title: input.short_title.clone(),
                input_type: input.input_type.clone(),
                state: input_state_name(&input.state),
                position_ms: parse_time_ms(&input.position),
                duration_ms,
                looping: input.input_loop,
                muted: input.muted.unwrap_or(false),
            })
        })
        .collect();

    VmixRuntimeState {
        host: host.to_string(),
        active: vmix.active.trim().parse().unwrap_or(0),
        preview: vmix.preview.trim().parse().unwrap_or(0),
        status: StatusFlags {
            recording: vmix.recording,
            external: vmix.external,
            streaming: vmix.streaming,
            play_list: vmix.play_list,
            multi_corder: vmix.multi_corder,
            fullscreen: vmix.fullscreen,
            fade_to_black: vmix.fade_to_black,
        },
        videos,
    }
}

/// Convert VideoList inputs from the vMix XML model.
pub fn build_video_lists_from_vmix(vmix: &vmix_rs::models::Vmix) -> Vec<VmixVideoListInput> {
    vmix.inputs
        .input
        .iter()
        .filter(|input| input.input_type.to_lowercase() == "videolist")
        .map(|input| {
            let input_selected_index = input
                .selected_index
                .as_ref()
                .and_then(|value| value.parse::<i32>().ok())
                .map(|index| if index > 0 { index - 1 } else { 0 });

            let items: Vec<VmixVideoListItem> = if let Some(list) = &input.list {
                list.item
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        let enabled = match item.enabled.as_ref() {
                            Some(value) => {
                                let trimmed = value.trim().to_lowercase();
                                if trimmed.is_empty() {
                                    true
                                } else {
                                    trimmed != "false"
                                }
                            }
                            None => true,
                        };
                        let selected = match item.selected.as_ref() {
                            Some(value) => value.trim().to_lowercase() == "true",
                            None => input_selected_index
                                .map(|selected| index == selected as usize)
                                .unwrap_or(false),
                        };
                        VmixVideoListItem {
                            key: format!("{}_{}", input.key, index),
                            number: 0,
                            title: item.text.clone().unwrap_or_default(),
                            input_type: "VideoListItem".to_string(),
                            state: "Available".to_string(),
                            selected,
                            enabled,
                        }
                    })
                    .collect()
            } else {
                Vec::new()
            };

            let selected_index = items
                .iter()
                .position(|item| item.selected)
                .map(|position| position as i32);

            VmixVideoListInput {
                key: input.key.clone(),
                number: input.number.parse().unwrap_or(0),
                title: input.title.clone(),
                input_type: input.input_type.clone(),
                state: "Running".to_string(),
                items,
                selected_index,
            }
        })
        .collect()
}
