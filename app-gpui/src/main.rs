use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{ActiveTheme, Theme, ThemeMode};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, TitlebarOptions,
    Window, WindowBounds, WindowOptions, div, px, size,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use vmix_utility_core::logging::{snapshot, LogLine};
use vmix_utility_core::mark_value::{clamp_frame, frame_to_millis, millis_to_frame, NOMINAL_FRAME_RATE};
use vmix_utility_core::updater::UpdateInfo;
use vmix_utility_core::service::MarkResult;
use vmix_utility_core::network_scanner::{get_network_interfaces, scan_network_for_vmix, NetworkInterface, VmixScanResult};
use vmix_utility_core::types::{
    AppSettings, AutoRefreshConfig, HttpServerStatus, ThemeMode as AppThemeMode, UIDensity,
    VideoTransportInfo, VmixConnection, VmixInput, VmixRuntimeState, VmixVideoListInput,
};
use vmix_utility_core::Core;
#[cfg(target_os = "windows")]
mod tray_win;
mod design;
use design::{palette, Palette};

const NAV_JA: [&str; 10] = [
    "接続",
    "Shortcut Generator",
    "Blank作成",
    "Input管理",
    "List管理",
    "Video Seeker",
    "Multiview",
    "ログ",
    "設定",
    "アプリについて",
];

const NAV_EN: [&str; 10] = [
    "Connections",
    "Shortcut Generator",
    "Blank Generator",
    "Input Manager",
    "List Manager",
    "Video Seeker",
    "Multiview",
    "Logs",
    "Settings",
    "About",
];

const NAV_SHORT_JA: [&str; 10] = [
    "接続", "SG", "Blank", "Input", "List", "Seek", "MV", "ログ", "設定", "情報",
];

const NAV_SHORT_EN: [&str; 10] = [
    "Conn", "SG", "Blank", "Input", "List", "Seek", "MV", "Logs", "Set", "Info",
];

#[derive(Clone, Deserialize)]
struct ShortcutDef {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Description")]
    description: String,
    #[serde(rename = "Parameters")]
    parameters: Option<Vec<String>>,
}

struct ShortcutParam {
    key: String,
    value: Entity<InputState>,
    operator: i8,
}

fn load_shortcut_defs() -> Vec<ShortcutDef> {
    serde_json::from_str(include_str!("../assets/shortcuts.json")).unwrap_or_default()
}

const PAGE_CONNECTIONS: usize = 0;
const PAGE_INPUTS: usize = 3;
const PAGE_LISTS: usize = 4;
const PAGE_SEEKER: usize = 5;
const PAGE_SHORTCUT: usize = 1;
const PAGE_MULTIVIEW: usize = 6;
const PAGE_SETTINGS: usize = 8;
const PAGE_ABOUT: usize = 9;
const PAGE_BLANK: usize = 2;
const MAX_TOTAL_INPUTS: usize = 999;
const PAGE_LOGS: usize = 7;


const REFRESH_OPTIONS: [(u64, &str); 5] = [
    (0, "Off"),
    (200, "200ms"),
    (400, "400ms"),
    (1000, "1s"),
    (3000, "3s"),
];

pub(crate) enum AppEvent {
    Statuses(Vec<VmixConnection>),
    Connected(Result<VmixConnection, String>),
    Disconnected(Result<(), String>),
    Inputs {
        host: String,
        result: Result<Vec<VmixInput>, String>,
    },
    Interfaces(Vec<NetworkInterface>),
    ScanResults(Result<Vec<VmixScanResult>, String>),
    VideoLists {
        host: String,
        result: Result<Vec<VmixVideoListInput>, String>,
    },
    Runtime(Result<VmixRuntimeState, String>),
    ServerStatus(Result<HttpServerStatus, String>),
    Marked(Result<MarkResult, String>),
    ShowWindow,
    QuitApp,
    UpdateChecked(Result<UpdateInfo, String>),
    Toast(String),
    Error(String),
}

struct ListWindow {
    core: Arc<Core>,
    runtime: Arc<tokio::runtime::Runtime>,
    host: String,
    port: u16,
    list: VmixVideoListInput,
    selected: Option<usize>,
    message: Option<String>,
}

impl ListWindow {
    fn select_item(&mut self, index: usize) {
        let Some(item) = self.list.items.get(index).cloned() else {
            return;
        };
        if !item.enabled {
            self.message = Some(format!("{} is disabled", item.title));
            return;
        }
        self.selected = Some(index);
        self.message = Some(format!("Selected {}", item.title));
        let core = Arc::clone(&self.core);
        let host = self.host.clone();
        let port = self.port;
        let list_number = self.list.number;
        self.runtime.spawn(async move {
            let _ = core
                .connections
                .select_video_list_item(&host, Some(port), list_number, index as i32)
                .await;
        });
    }
}

impl Render for ListWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let selected_index = self.selected.or_else(|| {
            self.list
                .selected_index
                .map(|value| value.max(0) as usize)
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.background)
            .text_color(p.text)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .border_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .child(self.list.title.clone()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(format!(
                                "{}:{}  /  {} items",
                                self.host,
                                self.port,
                                self.list.items.len()
                            )),
                    ),
            )
            .child(
                div()
                    .id("list-window-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(self.list.items.iter().enumerate().map(|(index, item)| {
                        let selected = selected_index == Some(index);
                        let enabled = item.enabled;
                        div()
                            .id(format!("list-window-item-{index}"))
                            .flex()
                            .items_center()
                            .gap_3()
                            .px_4()
                            .py_2()
                            .border_1()
                            .border_color(p.border)
                            .bg(if selected {
                                p.success.alpha(0.12)
                            } else if enabled {
                                p.surface
                            } else {
                                p.muted_bg
                            })
                            .child(
                                div()
                                    .w(px(36.))
                                    .text_sm()
                                    .text_color(p.muted_fg)
                                    .child(format!("{}", index + 1)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_sm()
                                    .text_color(if enabled { p.text } else { p.muted_fg })
                                    .child(item.title.clone()),
                            )
                            .when(selected, |this| {
                                this.child(
                                    div()
                                        .px_2()
                                        .py_1()
                                        .rounded_full()
                                        .bg(p.success.alpha(0.15))
                                        .text_xs()
                                        .text_color(p.success)
                                        .child("Selected"),
                                )
                            })
                            .when(!enabled, |this| {
                                this.child(
                                    div()
                                        .px_2()
                                        .py_1()
                                        .rounded_full()
                                        .bg(p.danger.alpha(0.12))
                                        .text_xs()
                                        .text_color(p.danger)
                                        .child("Disabled"),
                                )
                            })
                            .child(
                                div()
                                    .id(format!("list-window-select-{index}"))
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(if enabled { p.accent } else { p.muted_bg })
                                    .text_color(if enabled { p.accent_fg } else { p.muted_fg })
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.select_item(index);
                                        cx.notify();
                                    }))
                                    .child("Select"),
                            )
                    })),
            )
            .child(
                div()
                    .px_4()
                    .py_2()
                    .border_1()
                    .border_color(p.border)
                    .text_sm()
                    .text_color(p.muted_fg)
                    .child(
                        self.message
                            .clone()
                            .unwrap_or_else(|| "Select an item to update vMix.".to_string()),
                    ),
            )
    }
}

struct ListsWindow {
    core: Arc<Core>,
    runtime: Arc<tokio::runtime::Runtime>,
    host: String,
    port: u16,
    lists: Vec<VmixVideoListInput>,
    message: Option<String>,
}

impl ListsWindow {
    fn select_item(&mut self, list_number: i32, index: usize) {
        let Some((enabled, title)) = self
            .lists
            .iter()
            .find(|list| list.number == list_number)
            .and_then(|list| list.items.get(index))
            .map(|item| (item.enabled, item.title.clone()))
        else {
            return;
        };
        if !enabled {
            self.message = Some(format!("{title} is disabled"));
            return;
        }
        if let Some(list) = self
            .lists
            .iter_mut()
            .find(|list| list.number == list_number)
        {
            list.selected_index = Some(index as i32);
            for (other_index, item) in list.items.iter_mut().enumerate() {
                item.selected = other_index == index;
            }
        }
        self.message = Some(format!("Selected {title}"));
        let core = Arc::clone(&self.core);
        let host = self.host.clone();
        let port = self.port;
        self.runtime.spawn(async move {
            let _ = core
                .connections
                .select_video_list_item(&host, Some(port), list_number, index as i32)
                .await;
        });
    }
}

impl Render for ListsWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.background)
            .text_color(p.text)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .border_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .child("List Manager"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(format!(
                                "{}:{}  /  {} VideoLists",
                                self.host,
                                self.port,
                                self.lists.len()
                            )),
                    ),
            )
            .child(
                div()
                    .id("lists-window-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .when(self.lists.is_empty(), |this| {
                        this.child(
                            div()
                                .text_sm()
                                .text_color(p.muted_fg)
                                .child("VideoList が見つかりません。"),
                        )
                    })
                    .children(self.lists.iter().enumerate().map(|(list_index, list)| {
                        let list_number = list.number;
                        let selected_index = list.selected_index;
                        let items = list.items.clone();
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_3()
                            .rounded_lg()
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .child(list.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.muted_fg)
                                            .child(format!(
                                                "#{} / {} items / selected {}",
                                                list.number,
                                                list.items.len(),
                                                selected_index.map(|value| value + 1).unwrap_or(0)
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_2()
                                    .children(items.iter().enumerate().map(|(item_index, item)| {
                                        let selected = item.selected
                                            || selected_index == Some(item_index as i32);
                                        let enabled = item.enabled;
                                        div()
                                            .id(format!("lists-window-item-{list_index}-{item_index}"))
                                            .px_2()
                                            .py_1()
                                            .rounded_md()
                                            .bg(if selected {
                                                p.success.alpha(0.15)
                                            } else if enabled {
                                                p.muted_bg
                                            } else {
                                                p.danger.alpha(0.1)
                                            })
                                            .text_sm()
                                            .text_color(if !enabled {
                                                p.muted_fg
                                            } else if selected {
                                                p.success
                                            } else {
                                                p.text
                                            })
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.select_item(list_number, item_index);
                                                cx.notify();
                                            }))
                                            .child(format!("{}. {}", item_index + 1, item.title))
                                    })),
                            )
                    })),
            )
            .child(
                div()
                    .px_4()
                    .py_2()
                    .border_1()
                    .border_color(p.border)
                    .text_sm()
                    .text_color(p.muted_fg)
                    .child(
                        self.message
                            .clone()
                            .unwrap_or_else(|| "項目を選択すると vMix に反映されます。".to_string()),
                    ),
            )
    }
}

struct Shell {
    core: Arc<Core>,
    runtime: Arc<tokio::runtime::Runtime>,
    tx: UnboundedSender<AppEvent>,
    nav: usize,
    statuses: Vec<VmixConnection>,
    selected_host: Option<String>,
    inputs: Vec<VmixInput>,
    connecting: Option<String>,
    error: Option<String>,
    add_host: Entity<InputState>,
    add_port: Entity<InputState>,
    add_label: Entity<InputState>,
    label_edit: Entity<InputState>,
    editing_label_host: Option<String>,
    input_edit: Entity<InputState>,
    input_search: Entity<InputState>,
    editing_input_key: Option<String>,
    deleting_input_key: Option<String>,
    auto_refresh: HashMap<String, AutoRefreshConfig>,
    video_lists: Vec<VmixVideoListInput>,
    video_lists_loading: bool,
    interfaces: Vec<NetworkInterface>,
    selected_interface: Option<String>,
    scanning: bool,
    scan_performed: bool,
    scan_results: Vec<VmixScanResult>,
    vmix_runtime: Option<VmixRuntimeState>,
    selected_video_key: Option<String>,
    seek_frame: Entity<InputState>,
    mark_frame: Entity<InputState>,
    seek_slider: Entity<SliderState>,
    _seek_subscription: gpui_kit::Subscription,
    seek_dragging: bool,
    seek_preview_permille: Option<f32>,
    shortcut_defs: Vec<ShortcutDef>,
    shortcut_search: Entity<InputState>,
    selected_shortcut: Option<String>,
    shortcut_params: Vec<ShortcutParam>,
    shortcut_batch: bool,
    update_checking: bool,
    update_status: Option<String>,
    update_url: Option<String>,
    marking: bool,
    toast: Option<String>,
    settings_ip: Entity<InputState>,
    settings_port: Entity<InputState>,
    settings_http_port: Entity<InputState>,
    settings_http_bind: Entity<InputState>,
    settings_theme: AppThemeMode,
    settings_density: UIDensity,
    settings_locale: String,
    settings_http_enabled: bool,
    settings_multiview_enabled: bool,
    settings_log_enabled: bool,
    settings_log_file: bool,
    settings_log_level: String,
    blank_transparent: bool,
    blank_count: Entity<InputState>,
    blank_confirm: bool,
    blank_generating: bool,
    http_status: Option<HttpServerStatus>,
    multiview_input: Option<String>,
}

impl Shell {
    fn new(
        core: Arc<Core>,
        runtime: Arc<tokio::runtime::Runtime>,
        tx: UnboundedSender<AppEvent>,
        rx: UnboundedReceiver<AppEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let selected_host = core
            .config
            .connections()
            .first()
            .map(|connection| connection.host.clone());
        let auto_refresh = core
            .config
            .connections()
            .into_iter()
            .map(|connection| (connection.host, connection.auto_refresh))
            .collect();

        let add_host = cx.new(|cx| InputState::new(window, cx).placeholder("127.0.0.1"));
        let add_port = cx.new(|cx| InputState::new(window, cx).placeholder("8088"));
        let add_label = cx.new(|cx| InputState::new(window, cx).placeholder("Label (optional)"));
        let label_edit = cx.new(|cx| InputState::new(window, cx).placeholder("New label"));
        let settings = core.config.settings();
        let logging = core.config.logging_config();
        let input_edit = cx.new(|cx| InputState::new(window, cx).placeholder("New input name"));
        let input_search = cx.new(|cx| InputState::new(window, cx).placeholder("Search inputs"));
        let seek_frame = cx.new(|cx| InputState::new(window, cx).placeholder("Frame"));
        let mark_frame = cx.new(|cx| InputState::new(window, cx).placeholder("Frame"));
        let shortcut_search = cx.new(|cx| InputState::new(window, cx).placeholder("Search functions"));
        let seek_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(1000.0)
                .step(1.0)
                .default_value(0.0)
        });
        let seek_subscription = cx.subscribe(&seek_slider, |this, _emitter, event: &SliderEvent, cx| {
            match event {
                SliderEvent::Change(value) => {
                    this.seek_dragging = true;
                    this.seek_preview_permille = Some(value.end());
                    cx.notify();
                }
                SliderEvent::Release(value) => {
                    this.seek_dragging = false;
                    let permille = value.end().clamp(0.0, 1000.0);
                    if let Some(video) = this.selected_video() {
                        let target =
                            (video.duration_ms as f32 * permille / 1000.0).round() as i64;
                        this.seek_to_ms(target);
                    }
                    this.seek_preview_permille = None;
                    cx.notify();
                }
            }
        });
        let settings_ip = cx.new(|cx| {
            InputState::new(window, cx).default_value(settings.default_vmix_ip.clone())
        });
        let settings_port = cx.new(|cx| {
            InputState::new(window, cx).default_value(settings.default_vmix_port.to_string())
        });
        let settings_http_port = cx.new(|cx| {
            InputState::new(window, cx).default_value(settings.http_server_port.to_string())
        });
        let settings_http_bind = cx.new(|cx| {
            InputState::new(window, cx).default_value(settings.http_server_bind.clone())
        });
        let blank_count = cx.new(|cx| InputState::new(window, cx).default_value("1"));

        let mut rx = rx;
        cx.spawn(async move |this, cx| {
            while let Some(event) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    match event {
                        AppEvent::ShowWindow => focus_existing_window(),
                        AppEvent::QuitApp => cx.quit(),
                        event => {
                            this.handle_event(event);
                            cx.notify();
                        }
                    }
                });
            }
        })
        .detach();

        let poll_core = Arc::clone(&core);
        let poll_tx = tx.clone();
        runtime.spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(750));
            loop {
                ticker.tick().await;
                let statuses = poll_core.connections.statuses().await;
                if poll_tx.send(AppEvent::Statuses(statuses)).is_err() {
                    break;
                }
            }
        });

        if let Some(host) = selected_host.clone() {
            let initial_port = core
                .config
                .connections()
                .first()
                .map(|connection| connection.port)
                .unwrap_or(8088);
            let inputs_core = Arc::clone(&core);
            let inputs_tx = tx.clone();
            runtime.spawn(async move {
                let result = inputs_core
                    .connections
                    .inputs(&host, Some(initial_port))
                    .await;
                let _ = inputs_tx.send(AppEvent::Inputs { host, result });
            });
        }

        let server_core = Arc::clone(&core);
        let server_tx = tx.clone();
        runtime.spawn(async move {
            let settings = server_core.config.settings();
            let result = server_core
                .apply_server_settings(
                    settings.http_server_enabled,
                    settings.http_server_port,
                    &settings.http_server_bind,
                )
                .await;
            let _ = server_tx.send(AppEvent::ServerStatus(result));
        });

        let iface_tx = tx.clone();
        runtime.spawn(async move {
            let interfaces = tokio::task::spawn_blocking(get_network_interfaces)
                .await
                .ok()
                .and_then(|result| result.ok())
                .unwrap_or_default();
            let _ = iface_tx.send(AppEvent::Interfaces(interfaces));
        });

        let update_runtime = Arc::clone(&runtime);
        let update_tx = tx.clone();
        update_runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let result =
                vmix_utility_core::updater::check(env!("CARGO_PKG_VERSION")).await;
            let _ = update_tx.send(AppEvent::UpdateChecked(result));
        });

        #[cfg(target_os = "windows")]
        let has_tray = tray_win::available();
        #[cfg(not(target_os = "windows"))]
        let has_tray = false;
        window.on_window_should_close(cx, move |_window, _cx| {
            if has_tray {
                hide_main_window();
                false
            } else {
                true
            }
        });

        Self {
            core,
            runtime,
            tx,
            nav: PAGE_CONNECTIONS,
            statuses: Vec::new(),
            selected_host,
            inputs: Vec::new(),
            connecting: None,
            error: None,
            add_host,
            add_port,
            add_label,
            label_edit,
            editing_label_host: None,
            input_edit,
            input_search,
            editing_input_key: None,
            deleting_input_key: None,
            auto_refresh,
            video_lists: Vec::new(),
            video_lists_loading: false,
            interfaces: Vec::new(),
            selected_interface: None,
            scanning: false,
            scan_performed: false,
            scan_results: Vec::new(),
            vmix_runtime: None,
            selected_video_key: None,
            seek_frame,
            mark_frame,
            seek_slider,
            _seek_subscription: seek_subscription,
            seek_dragging: false,
            seek_preview_permille: None,
            shortcut_defs: load_shortcut_defs(),
            shortcut_search,
            selected_shortcut: None,
            shortcut_params: Vec::new(),
            shortcut_batch: false,
            update_checking: false,
            update_status: None,
            update_url: None,
            marking: false,
            toast: None,
            settings_ip,
            settings_port,
            settings_http_port,
            settings_http_bind,
            settings_theme: settings.theme.clone(),
            settings_density: settings.ui_density.clone(),
            settings_locale: settings.locale.clone(),
            settings_http_enabled: settings.http_server_enabled,
            settings_multiview_enabled: settings.multiviewer_enabled,
            settings_log_enabled: logging.enabled,
            settings_log_file: logging.save_to_file,
            settings_log_level: logging.level.clone(),
            blank_transparent: false,
            blank_count,
            blank_confirm: false,
            blank_generating: false,
            http_status: None,
            multiview_input: None,
        }
    }

    fn handle_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::Statuses(statuses) => {
                self.statuses = statuses;
                let selection_exists = self
                    .selected_host
                    .as_ref()
                    .map(|host| self.statuses.iter().any(|status| &status.host == host))
                    .unwrap_or(false);
                if !selection_exists {
                    self.selected_host = self.statuses.first().map(|status| status.host.clone());
                    self.inputs.clear();
                    self.vmix_runtime = None;
                    self.selected_video_key = None;
                }
                if self.nav == PAGE_SEEKER {
                    self.load_runtime();
                }
            }
            AppEvent::Connected(result) => {
                self.connecting = None;
                match result {
                    Ok(connection) => {
                        self.selected_host = Some(connection.host.clone());
                        self.inputs.clear();
                        if let Some(existing) = self
                            .statuses
                            .iter_mut()
                            .find(|status| status.host == connection.host)
                        {
                            *existing = connection;
                        } else {
                            self.statuses.push(connection);
                        }
                        self.load_inputs();
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            AppEvent::Disconnected(result) => {
                self.connecting = None;
                match result {
                    Ok(()) => {
                        if let Some(host) = self.selected_host.clone() {
                            self.statuses.retain(|status| status.host != host);
                            self.inputs.clear();
                            self.vmix_runtime = None;
                            self.selected_video_key = None;
                        }
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            AppEvent::Inputs { host, result } => {
                if self.selected_host.as_ref() == Some(&host) {
                    match result {
                        Ok(inputs) => {
                            self.inputs = inputs;
                            self.error = None;
                        }
                        Err(error) => self.error = Some(error),
                    }
                }
            }
            AppEvent::Interfaces(interfaces) => {
                if self.selected_interface.is_none() {
                    self.selected_interface = interfaces.first().map(|interface| interface.name.clone());
                }
                self.interfaces = interfaces;
            }
            AppEvent::ScanResults(result) => {
                self.scanning = false;
                match result {
                    Ok(results) => {
                        self.scan_results = results;
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            AppEvent::VideoLists { host, result } => {
                self.video_lists_loading = false;
                if self.selected_host.as_ref() == Some(&host) {
                    match result {
                        Ok(lists) => {
                            self.video_lists = lists;
                            self.error = None;
                        }
                        Err(error) => self.error = Some(error),
                    }
                }
            }
            AppEvent::Runtime(result) => match result {
                Ok(runtime) => {
                    let valid = self
                        .selected_video_key
                        .as_ref()
                        .map(|key| runtime.videos.iter().any(|video| &video.key == key))
                        .unwrap_or(false);
                    if !valid {
                        self.selected_video_key = runtime.videos.first().map(|video| video.key.clone());
                    }
                    self.vmix_runtime = Some(runtime);
                }
                Err(error) => self.error = Some(error),
            },
            AppEvent::ServerStatus(result) => match result {
                Ok(status) => {
                    self.http_status = Some(status);
                }
                Err(error) => {
                    self.error = Some(error);
                }
            },
            AppEvent::Marked(result) => {
                self.marking = false;
                match result {
                    Ok(mark) => {
                        let label = if mark.kind == "in" { "In" } else { "Out" };
                        self.toast = Some(format!(
                            "Mark {label}: frame {} ({} ms)",
                            mark.actual_frame, mark.actual_ms
                        ));
                        self.load_runtime();
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            AppEvent::ShowWindow => focus_existing_window(),
            AppEvent::QuitApp => {}
            AppEvent::UpdateChecked(result) => {
                self.update_checking = false;
                match result {
                    Ok(info) => {
                        if info.available {
                            self.update_status = Some(format!("v{} が利用可能です。", info.latest));
                            self.update_url = Some(info.url);
                        } else {
                            self.update_status = Some(format!("最新版です（v{}）。", info.current));
                            self.update_url = None;
                        }
                    }
                    Err(error) => {
                        self.update_status = Some(format!("確認に失敗しました: {error}"));
                        self.update_url = None;
                    }
                }
            }
            AppEvent::Toast(message) => {
                self.blank_generating = false;
                self.toast = Some(message);
            }
            AppEvent::Error(error) => {
                self.connecting = None;
                self.scanning = false;
                self.video_lists_loading = false;
                self.marking = false;
                self.blank_generating = false;
                self.error = Some(error);
            }
        }
    }

    fn open_list_window(&mut self, list: VmixVideoListInput, cx: &mut Context<Self>) {
        let (host, port) = self.shortcut_endpoint();
        let core = Arc::clone(&self.core);
        let runtime = Arc::clone(&self.runtime);
        let title = list.title.clone();
        let result = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(820.), px(620.)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some(format!("VideoList - {title}").into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            cx,
            move |_window, cx| {
                cx.new(|_| ListWindow {
                    core,
                    runtime,
                    host,
                    port,
                    list,
                    selected: None,
                    message: None,
                })
            },
        );
        if let Err(error) = result {
            self.error = Some(format!("Could not open VideoList window: {error}"));
        }
    }

    fn open_lists_window(&mut self, cx: &mut Context<Self>) {
        let (host, port) = self.shortcut_endpoint();
        let core = Arc::clone(&self.core);
        let runtime = Arc::clone(&self.runtime);
        let lists = self.video_lists.clone();
        let result = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(900.), px(700.)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("List Manager".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            cx,
            move |_window, cx| {
                cx.new(|_| ListsWindow {
                    core,
                    runtime,
                    host,
                    port,
                    lists,
                    message: None,
                })
            },
        );
        if let Err(error) = result {
            self.error = Some(format!("Could not open List Manager window: {error}"));
        }
    }

    fn selected_port(&self) -> u16 {
        self.selected_host
            .as_ref()
            .and_then(|host| self.statuses.iter().find(|status| &status.host == host))
            .map(|status| status.port)
            .unwrap_or(8088)
    }

    fn load_inputs(&self) {
        let Some(host) = self.selected_host.clone() else {
            return;
        };
        let port = self.selected_port();
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = core.connections.inputs(&host, Some(port)).await;
            let _ = tx.send(AppEvent::Inputs { host, result });
        });
    }

    fn connect(&mut self, host: String, port: u16) {
        self.connecting = Some(host.clone());
        self.error = None;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = core.connect(&host, Some(port)).await;
            let _ = tx.send(AppEvent::Connected(result));
        });
    }

    fn add_connection(&mut self, cx: &mut Context<Self>) {
        let mut host = self.add_host.read(cx).value().trim().to_string();
        if host.is_empty() {
            host = "127.0.0.1".to_string();
        }
        let port = self
            .add_port
            .read(cx)
            .value()
            .trim()
            .parse::<u16>()
            .unwrap_or(8088);
        let label = self.add_label.read(cx).value().trim().to_string();
        let label = if label.is_empty() { None } else { Some(label) };
        self.add_host(host, port, label);
    }

    fn add_host(&mut self, host: String, port: u16, label: Option<String>) {
        self.connecting = Some(host.clone());
        self.error = None;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            if let Err(error) = core.add_connection(&host, port, label) {
                let _ = tx.send(AppEvent::Error(error));
                return;
            }
            let result = core.connect(&host, Some(port)).await;
            let _ = tx.send(AppEvent::Connected(result));
        });
    }

    fn disconnect(&mut self, host: String) {
        self.connecting = Some(host.clone());
        self.error = None;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = core.disconnect(&host).await;
            let _ = tx.send(AppEvent::Disconnected(result));
        });
    }

    fn save_label(&mut self, host: String, cx: &mut Context<Self>) {
        let label = self.label_edit.read(cx).value().trim().to_string();
        if label.is_empty() {
            self.editing_label_host = None;
            return;
        }
        match self.core.set_label(&host, &label) {
            Ok(()) => {
                if let Some(status) = self.statuses.iter_mut().find(|status| status.host == host) {
                    status.label = label;
                }
                self.editing_label_host = None;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn set_auto_refresh(&mut self, host: String, duration: u64) {
        let config = AutoRefreshConfig {
            enabled: duration > 0,
            duration,
        };
        match self.core.set_auto_refresh(&host, config.clone()) {
            Ok(()) => {
                self.auto_refresh.insert(host, config);
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn rename_input(&mut self, host: String, port: u16, key: String, cx: &mut Context<Self>) {
        let name = self.input_edit.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.editing_input_key = None;
            return;
        }
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match core.rename_input(&host, Some(port), &key, &name).await {
                Ok(()) => match core.connections.inputs(&host, Some(port)).await {
                    Ok(inputs) => {
                        let _ = tx.send(AppEvent::Inputs { host, result: Ok(inputs) });
                    }
                    Err(error) => {
                        let _ = tx.send(AppEvent::Error(error));
                    }
                },
                Err(error) => {
                    let _ = tx.send(AppEvent::Error(error));
                }
            }
        });
        self.editing_input_key = None;
    }

    fn remove_input(&mut self, host: String, port: u16, key: String) {
        self.deleting_input_key = None;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match core.remove_input(&host, Some(port), &key).await {
                Ok(()) => {
                    match core.connections.inputs(&host, Some(port)).await {
                        Ok(inputs) => {
                            let _ = tx.send(AppEvent::Inputs { host, result: Ok(inputs) });
                        }
                        Err(error) => {
                            let _ = tx.send(AppEvent::Error(error));
                        }
                    }
                }
                Err(error) => {
                    let _ = tx.send(AppEvent::Error(error));
                }
            }
        });
    }

    fn load_video_lists(&mut self) {
        let Some(host) = self.selected_host.clone() else {
            return;
        };
        let port = self.selected_port();
        self.video_lists_loading = true;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = core.connections.video_lists(&host, Some(port)).await;
            let _ = tx.send(AppEvent::VideoLists { host, result });
        });
    }

    fn select_video_item(
        &mut self,
        host: String,
        port: u16,
        input_number: i32,
        item_index: i32,
    ) {
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match core
                .connections
                .select_video_list_item(&host, Some(port), input_number, item_index)
                .await
            {
                Ok(()) => match core.connections.video_lists(&host, Some(port)).await {
                    Ok(lists) => {
                        let _ = tx.send(AppEvent::VideoLists {
                            host,
                            result: Ok(lists),
                        });
                    }
                    Err(error) => {
                        let _ = tx.send(AppEvent::Error(error));
                    }
                },
                Err(error) => {
                    let _ = tx.send(AppEvent::Error(error));
                }
            }
        });
    }

    fn scan_network(&mut self) {
        let Some(interface) = self.selected_interface.clone() else {
            self.error = Some("No network interface is selected.".to_string());
            return;
        };
        self.scanning = true;
        self.scan_performed = true;
        self.scan_results.clear();
        self.error = None;
        let hosts = self.core.connections.hosts();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = scan_network_for_vmix(interface, &hosts)
                .await
                .map_err(|error| error.to_string());
            let _ = tx.send(AppEvent::ScanResults(result));
        });
    }

    fn load_runtime(&self) {
        let Some(host) = self.selected_host.clone() else {
            return;
        };
        let port = self.selected_port();
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = core.connections.runtime_state(&host, Some(port)).await;
            let _ = tx.send(AppEvent::Runtime(result));
        });
    }

    fn selected_video(&self) -> Option<&VideoTransportInfo> {
        let key = self.selected_video_key.as_ref()?;
        self.vmix_runtime
            .as_ref()?
            .videos
            .iter()
            .find(|video| &video.key == key)
    }

    fn seek_to_ms(&mut self, position_ms: i64) {
        let Some(host) = self.selected_host.clone() else {
            return;
        };
        let Some(key) = self.selected_video_key.clone() else {
            return;
        };
        let port = self.selected_port();
        let target = position_ms.max(0);
        if let Some(runtime) = &mut self.vmix_runtime {
            if let Some(video) = runtime.videos.iter_mut().find(|video| video.key == key) {
                video.position_ms = target;
            }
        }
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match core.seek(&host, Some(port), &key, target).await {
                Ok(()) => {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    let runtime = core.connections.runtime_state(&host, Some(port)).await;
                    let _ = tx.send(AppEvent::Runtime(runtime));
                }
                Err(error) => {
                    let _ = tx.send(AppEvent::Error(error));
                }
            }
        });
    }

    fn seek_relative(&mut self, delta_ms: i64) {
        let Some(video) = self.selected_video() else {
            return;
        };
        let target = (video.position_ms + delta_ms).clamp(0, video.duration_ms.max(0));
        self.seek_to_ms(target);
    }

    fn seek_to_frame(&mut self, cx: &mut Context<Self>) {
        let text = self.seek_frame.read(cx).value().trim().to_string();
        let Ok(frame) = text.parse::<i64>() else {
            return;
        };
        let Some(video) = self.selected_video() else {
            return;
        };
        let target_frame = clamp_frame(frame, video.duration_ms, NOMINAL_FRAME_RATE);
        self.seek_to_ms(frame_to_millis(target_frame, NOMINAL_FRAME_RATE));
    }

    fn transport(&mut self, function: &str) {
        if self.marking {
            return;
        }
        let Some(host) = self.selected_host.clone() else {
            return;
        };
        let Some(key) = self.selected_video_key.clone() else {
            return;
        };
        let port = self.selected_port();
        let function = function.to_string();
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match core.transport(&host, Some(port), &key, &function).await {
                Ok(()) => {
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    let runtime = core.connections.runtime_state(&host, Some(port)).await;
                    let _ = tx.send(AppEvent::Runtime(runtime));
                }
                Err(error) => {
                    let _ = tx.send(AppEvent::Error(error));
                }
            }
        });
    }

    fn mark_at_playhead(&mut self, kind: &str) {
        if self.marking {
            return;
        }
        let Some(host) = self.selected_host.clone() else {
            return;
        };
        let Some(key) = self.selected_video_key.clone() else {
            return;
        };
        let port = self.selected_port();
        let kind = kind.to_string();
        self.marking = true;
        self.toast = None;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = core.mark_at_playhead(&host, Some(port), &key, &kind).await;
            let _ = tx.send(AppEvent::Marked(result));
        });
    }

    fn mark_at_frame(&mut self, kind: &str, cx: &mut Context<Self>) {
        if self.marking {
            return;
        }
        let text = self.mark_frame.read(cx).value().trim().to_string();
        let Ok(frame) = text.parse::<i64>() else {
            return;
        };
        let Some(host) = self.selected_host.clone() else {
            return;
        };
        let Some(key) = self.selected_video_key.clone() else {
            return;
        };
        let port = self.selected_port();
        let kind = kind.to_string();
        self.marking = true;
        self.toast = None;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = core
                .mark_at_frame(&host, Some(port), &key, frame, &kind, NOMINAL_FRAME_RATE)
                .await;
            let _ = tx.send(AppEvent::Marked(result));
        });
    }

    fn reset_marks(&mut self) {
        if self.marking {
            return;
        }
        let Some(host) = self.selected_host.clone() else {
            return;
        };
        let Some(key) = self.selected_video_key.clone() else {
            return;
        };
        let port = self.selected_port();
        self.marking = true;
        self.toast = None;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match core.reset_marks(&host, Some(port), &key).await {
                Ok(()) => {
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    let runtime = core.connections.runtime_state(&host, Some(port)).await;
                    let _ = tx.send(AppEvent::Runtime(runtime));
                    let _ = tx.send(AppEvent::Toast("Marks reset".to_string()));
                }
                Err(error) => {
                    let _ = tx.send(AppEvent::Error(error));
                }
            }
        });
    }

    fn save_settings(&mut self, cx: &mut Context<Self>) {
        let current = self.core.config.settings();
        let ip = self.settings_ip.read(cx).value().trim().to_string();
        let ip = if ip.is_empty() { current.default_vmix_ip.clone() } else { ip };
        let port = self
            .settings_port
            .read(cx)
            .value()
            .trim()
            .parse::<u16>()
            .unwrap_or(current.default_vmix_port);
        let http_port = self
            .settings_http_port
            .read(cx)
            .value()
            .trim()
            .parse::<u16>()
            .unwrap_or(current.http_server_port);
        let bind = self.settings_http_bind.read(cx).value().trim().to_string();
        let bind = if bind.is_empty() { current.http_server_bind.clone() } else { bind };

        let settings = AppSettings {
            default_vmix_ip: ip,
            default_vmix_port: port,
            theme: self.settings_theme.clone(),
            ui_density: self.settings_density.clone(),
            locale: self.settings_locale.clone(),
            http_server_enabled: self.settings_http_enabled,
            http_server_port: http_port,
            http_server_bind: bind,
            multiviewer_enabled: self.settings_multiview_enabled,
        };

        if let Err(error) = self.core.save_settings(settings.clone()) {
            self.error = Some(error);
            return;
        }

        let mut logging = self.core.config.logging_config();
        logging.enabled = self.settings_log_enabled;
        logging.level = self.settings_log_level.clone();
        logging.save_to_file = self.settings_log_file;
        self.core.config.set_logging_config(logging);
        if let Err(error) = self.core.config.save() {
            self.error = Some(error);
            return;
        }

        let gpui_mode = match settings.theme {
            AppThemeMode::Light => ThemeMode::Light,
            AppThemeMode::Dark => ThemeMode::Dark,
            AppThemeMode::Auto => ThemeMode::Dark,
        };
        Theme::change(gpui_mode, None, cx);

        let server_enabled = settings.http_server_enabled;
        let server_port = settings.http_server_port;
        let server_bind = settings.http_server_bind.clone();
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = core
                .apply_server_settings(server_enabled, server_port, &server_bind)
                .await;
            let _ = tx.send(AppEvent::ServerStatus(result));
        });

        self.toast = Some("Settings saved".to_string());
        self.error = None;
    }

    fn open_url(&mut self, url: &str) {
        if let Err(error) = open::that(url) {
            self.error = Some(error.to_string());
        }
    }

    fn open_logs_directory(&mut self) {
        let Some(path) = self.core.config.path().and_then(|path| path.parent()) else {
            self.error = Some("Log directory is not available.".to_string());
            return;
        };
        if let Err(error) = open::that(path) {
            self.error = Some(error.to_string());
        }
    }

    fn generate_blanks(&mut self, cx: &mut Context<Self>) {
        let count = self
            .blank_count
            .read(cx)
            .value()
            .trim()
            .parse::<usize>()
            .unwrap_or(0);
        let max = MAX_TOTAL_INPUTS.saturating_sub(self.inputs.len());
        if count < 1 || count > max {
            self.error = Some(format!("Blank の作成数は 1〜{max} の範囲で指定してください。"));
            return;
        }
        self.blank_confirm = true;
        self.toast = None;
        self.error = None;
    }

    fn confirm_blanks(&mut self, cx: &mut Context<Self>) {
        let Some(host) = self.selected_host.clone() else {
            self.error = Some("接続を選択してください。".to_string());
            return;
        };
        let count = self
            .blank_count
            .read(cx)
            .value()
            .trim()
            .parse::<usize>()
            .unwrap_or(0);
        let port = self.selected_port();
        let transparent = self.blank_transparent;
        self.blank_confirm = false;
        self.blank_generating = true;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let value = if transparent { "Colour|Transparent" } else { "Colour|Black" };
            let mut params = HashMap::new();
            params.insert("Value".to_string(), value.to_string());
            for _ in 0..count {
                if let Err(error) = core
                    .connections
                    .send_function(&host, Some(port), "AddInput", &params)
                    .await
                {
                    let _ = tx.send(AppEvent::Error(error));
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
            match core.connections.inputs(&host, Some(port)).await {
                Ok(inputs) => {
                    let _ = tx.send(AppEvent::Inputs {
                        host,
                        result: Ok(inputs),
                    });
                }
                Err(error) => {
                    let _ = tx.send(AppEvent::Error(error));
                }
            }
            let _ = tx.send(AppEvent::Toast(format!(
                "{count} 個の Blank を作成しました"
            )));
        });
    }

    fn nav_label(&self, index: usize) -> &'static str {
        if self.settings_locale == "en" {
            NAV_EN[index]
        } else {
            NAV_JA[index]
        }
    }

    fn select_shortcut(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(def) = self
            .shortcut_defs
            .iter()
            .find(|definition| definition.name == name)
            .cloned()
        else {
            return;
        };
        self.shortcut_params = def
            .parameters
            .clone()
            .unwrap_or_default()
            .iter()
            .map(|key| {
                let value = cx.new(|cx| InputState::new(window, cx).placeholder(key.clone()));
                ShortcutParam {
                    key: key.clone(),
                    value,
                    operator: 0,
                }
            })
            .collect();
        self.selected_shortcut = Some(def.name);
        self.toast = None;
        self.error = None;
    }

    fn current_shortcut(&self) -> Option<&ShortcutDef> {
        let name = self.selected_shortcut.as_ref()?;
        self.shortcut_defs
            .iter()
            .find(|definition| &definition.name == name)
    }

    fn shortcut_endpoint(&self) -> (String, u16) {
        let settings = self.core.config.settings();
        let host = self
            .selected_host
            .clone()
            .unwrap_or(settings.default_vmix_ip);
        let port = self
            .statuses
            .iter()
            .find(|status| Some(&status.host) == self.selected_host.as_ref())
            .map(|status| status.port)
            .unwrap_or(settings.default_vmix_port);
        (host, port)
    }

    fn shortcut_url(&self, cx: &Context<Self>) -> String {
        let Some(def) = self.current_shortcut() else {
            return String::new();
        };
        let (host, port) = self.shortcut_endpoint();
        let mut url = format!(
            "http://{}:{}/api?Function={}",
            host,
            port,
            urlencoding::encode(&def.name)
        );
        for param in &self.shortcut_params {
            let value = param.value.read(cx).value().trim().to_string();
            if value.is_empty() {
                continue;
            }
            let composed = match param.operator {
                1 => format!("+={value}"),
                -1 => format!("-={value}"),
                _ => value,
            };
            url.push_str(&format!(
                "&{}={}",
                param.key,
                urlencoding::encode(&composed)
            ));
        }
        url
    }

    fn shortcut_url_for_input(&self, cx: &Context<Self>, input_key: &str) -> String {
        let Some(def) = self.current_shortcut() else {
            return String::new();
        };
        let (host, port) = self.shortcut_endpoint();
        let mut url = format!(
            "http://{}:{}/api?Function={}",
            host,
            port,
            urlencoding::encode(&def.name)
        );
        let mut has_input = false;
        for param in &self.shortcut_params {
            let mut value = param.value.read(cx).value().trim().to_string();
            if param.key == "Input" {
                value = input_key.to_string();
                has_input = true;
            }
            if value.is_empty() {
                continue;
            }
            let composed = match param.operator {
                1 => format!("+={value}"),
                -1 => format!("-={value}"),
                _ => value,
            };
            url.push_str(&format!(
                "&{}={}",
                param.key,
                urlencoding::encode(&composed)
            ));
        }
        if !has_input {
            url.push_str(&format!("&Input={}", urlencoding::encode(input_key)));
        }
        url
    }

    fn shortcut_script(&self, cx: &Context<Self>) -> String {
        let Some(def) = self.current_shortcut() else {
            return String::new();
        };
        let mut script = format!("Function={}", def.name);
        for param in &self.shortcut_params {
            let value = param.value.read(cx).value().trim().to_string();
            if value.is_empty() {
                continue;
            }
            let composed = match param.operator {
                1 => format!("+={value}"),
                -1 => format!("-={value}"),
                _ => value,
            };
            script.push_str(&format!("&{}={}", param.key, composed));
        }
        script
    }

    fn copy_text(&mut self, text: String, cx: &mut Context<Self>) {
        if text.is_empty() {
            self.error = Some("Select a function first.".to_string());
            return;
        }
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
        self.toast = Some("Copied to clipboard".to_string());
        self.error = None;
    }

    fn copy_shortcut(&mut self, kind: &str, cx: &mut Context<Self>) {
        let text = if kind == "url" {
            self.shortcut_url(cx)
        } else {
            self.shortcut_script(cx)
        };
        self.copy_text(text, cx);
    }

    fn open_tally(&mut self, cx: &mut Context<Self>) {
        let key = self
            .shortcut_params
            .iter()
            .find(|param| param.key == "Input")
            .map(|param| param.value.read(cx).value().trim().to_string())
            .unwrap_or_default();
        if key.is_empty() {
            self.error = Some("Enter an Input key before opening Tally.".to_string());
            return;
        }
        let (host, port) = self.shortcut_endpoint();
        let url = format!(
            "http://{}:{}/tally/?key={}",
            host,
            port,
            urlencoding::encode(&key)
        );
        self.open_url(&url);
    }

    fn shortcut_op_button(
        &self,
        index: usize,
        operator: i8,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let p = palette(cx.theme());
        let selected = self
            .shortcut_params
            .get(index)
            .map(|param| param.operator == operator)
            .unwrap_or(false);
        div()
            .id(format!("shortcut-op-{index}-{operator}"))
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(if selected { p.accent } else { p.border })
            .bg(if selected { p.selection } else { p.muted_bg })
            .text_color(if selected { p.text } else { p.muted_fg })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(param) = this.shortcut_params.get_mut(index) {
                    param.operator = operator;
                }
                cx.notify();
            }))
            .child(label)
    }

    fn render_shortcuts(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let query = self.shortcut_search.read(cx).value().to_lowercase();
        let filtered: Vec<&ShortcutDef> = self
            .shortcut_defs
            .iter()
            .filter(|definition| {
                query.is_empty()
                    || definition.name.to_lowercase().contains(&query)
                    || definition.description.to_lowercase().contains(&query)
                    || definition
                        .parameters
                        .as_deref()
                        .unwrap_or(&[])
                        .iter()
                        .any(|parameter| parameter.to_lowercase().contains(&query))
            })
            .collect();
        let selected_def = self.current_shortcut().cloned();
        let url = self.shortcut_url(cx);
        let script = self.shortcut_script(cx);
        let (host, port) = self.shortcut_endpoint();

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .child(self.nav_label(PAGE_SHORTCUT)),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_full()
                            .bg(p.muted_bg)
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(format!("{} functions", self.shortcut_defs.len())),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(format!("{host}:{port}")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .items_start()
                    .child(
                        div()
                            .w(px(300.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(Input::new(&self.shortcut_search))
                            .child(
                                div()
                                    .id("shortcut-list")
                                    .h(px(500.))
                                    .overflow_y_scroll()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .children(filtered.iter().enumerate().map(|(index, definition)| {
                                        let name = definition.name.clone();
                                        let selected = self.selected_shortcut.as_deref()
                                            == Some(definition.name.as_str());
                                        div()
                                            .id(format!("shortcut-{index}"))
                                            .px_3()
                                            .py_2()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(if selected { p.accent } else { p.border })
                                            .bg(if selected { p.selection } else { p.muted_bg })
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.select_shortcut(name.clone(), window, cx);
                                                cx.notify();
                                            }))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                    .child(definition.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(p.muted_fg)
                                                    .child(definition.description.clone()),
                                            )
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .when_some(selected_def, |this, definition| {
                                this.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_3()
                                        .p_4()
                                        .rounded_lg()
                                        .bg(p.surface)
                                        .border_1()
                                        .border_color(p.border)
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui_kit::FontWeight::BOLD)
                                                .child(definition.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_sm()
                                                .text_color(p.muted_fg)
                                                .child(definition.description.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(p.muted_fg)
                                                .child(format!(
                                                    "Parameters: {}",
                                                    definition.parameters.as_deref().unwrap_or(&[]).join(", ")
                                                )),
                                        )
                                        .children(self.shortcut_params.iter().enumerate().map(
                                            |(index, param)| {
                                                let key = param.key.clone();
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .w(px(110.))
                                                            .text_sm()
                                                            .child(key),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .child(Input::new(&param.value)),
                                                    )
                                                    .child(self.shortcut_op_button(index, 0, "=", cx))
                                                    .child(self.shortcut_op_button(index, 1, "+=", cx))
                                                    .child(self.shortcut_op_button(index, -1, "-=", cx))
                                            },
                                        ))
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap_1()
                                                .p_3()
                                                .rounded_md()
                                                .bg(p.background)
                                                .border_1()
                                                .border_color(p.border)
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap_2()
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(p.muted_fg)
                                                                .child("URL"),
                                                        )
                                                        .child(div().flex_1())
                                                        .child(
                                                            div()
                                                                .id("copy-shortcut-url")
                                                                .px_2()
                                                                .py_1()
                                                                .rounded_md()
                                                                .bg(p.accent)
                                                                .text_color(p.accent_fg)
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(|this, _, _, cx| {
                                                                    this.copy_shortcut("url", cx);
                                                                    cx.notify();
                                                                }))
                                                                .child("Copy"),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_family("Consolas")
                                                        .text_color(p.text)
                                                        .child(url.clone()),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap_1()
                                                .p_3()
                                                .rounded_md()
                                                .bg(p.background)
                                                .border_1()
                                                .border_color(p.border)
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap_2()
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(p.muted_fg)
                                                                .child("Script"),
                                                        )
                                                        .child(div().flex_1())
                                                        .child(
                                                            div()
                                                                .id("copy-shortcut-script")
                                                                .px_2()
                                                                .py_1()
                                                                .rounded_md()
                                                                .bg(p.muted_bg)
                                                                .text_color(p.text)
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(|this, _, _, cx| {
                                                                    this.copy_shortcut("script", cx);
                                                                    cx.notify();
                                                                }))
                                                                .child("Copy"),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_family("Consolas")
                                                        .text_color(p.text)
                                                        .child(script.clone()),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .id("open-shortcut-tally")
                                                        .px_3()
                                                        .py_1()
                                                        .rounded_md()
                                                        .bg(p.muted_bg)
                                                        .text_color(p.text)
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.open_tally(cx);
                                                            cx.notify();
                                                        }))
                                                        .child("Open Tally"),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(p.muted_fg)
                                                        .child("+= / -= は相対値（数値パラメータ）です。"),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .id("toggle-shortcut-batch")
                                                        .px_3()
                                                        .py_1()
                                                        .rounded_md()
                                                        .border_1()
                                                        .border_color(if self.shortcut_batch { p.accent } else { p.border })
                                                        .bg(if self.shortcut_batch { p.selection } else { p.muted_bg })
                                                        .text_color(if self.shortcut_batch { p.text } else { p.muted_fg })
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.shortcut_batch = !this.shortcut_batch;
                                                            cx.notify();
                                                        }))
                                                        .child(if self.shortcut_batch {
                                                            "Close batch"
                                                        } else {
                                                            "Batch to inputs"
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(p.muted_fg)
                                                        .child("各入力の Input を差し替えて生成"),
                                                )
                                                .when(self.shortcut_batch, |this| {
                                                    this.child(
                                                        div()
                                                            .id("copy-shortcut-batch-all")
                                                            .px_3()
                                                            .py_1()
                                                            .rounded_md()
                                                            .bg(p.accent)
                                                            .text_color(p.accent_fg)
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                let urls = this
                                                                    .inputs
                                                                    .iter()
                                                                    .map(|input| {
                                                                        this.shortcut_url_for_input(
                                                                            cx,
                                                                            &input.key,
                                                                        )
                                                                    })
                                                                    .collect::<Vec<_>>()
                                                                    .join("\n");
                                                                this.copy_text(urls, cx);
                                                                cx.notify();
                                                            }))
                                                            .child("Copy all"),
                                                    )
                                                }),
                                        )
                                        .when(self.shortcut_batch, |this| {
                                            this.child(
                                                div()
                                                    .id("shortcut-batch-list")
                                                    .h(px(260.))
                                                    .overflow_y_scroll()
                                                    .flex()
                                                    .flex_col()
                                                    .gap_1()
                                                    .children(self.inputs.iter().enumerate().map(|(index, input)| {
                                                        let url = self.shortcut_url_for_input(cx, &input.key);
                                                        let copy_url = url.clone();
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap_2()
                                                            .px_2()
                                                            .py_1()
                                                            .rounded_md()
                                                            .bg(p.background)
                                                            .child(
                                                                div()
                                                                    .w(px(44.))
                                                                    .text_xs()
                                                                    .text_color(p.muted_fg)
                                                                    .child(input.number.to_string()),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .text_xs()
                                                                    .child(
                                                                        input
                                                                            .short_title
                                                                            .clone()
                                                                            .unwrap_or_else(|| input.title.clone()),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id(format!("copy-batch-{index}"))
                                                                    .px_2()
                                                                    .py_1()
                                                                    .rounded_md()
                                                                    .bg(p.muted_bg)
                                                                    .text_color(p.text)
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                                        this.copy_text(copy_url.clone(), cx);
                                                                        cx.notify();
                                                                    }))
                                                                    .child("Copy"),
                                                            )
                                                    })),
                                            )
                                        }),
                                )
                            })
                            .when(self.selected_shortcut.is_none(), |this| {
                                this.child(
                                    div()
                                        .p_4()
                                        .rounded_lg()
                                        .bg(p.surface)
                                        .border_1()
                                        .border_color(p.border)
                                        .text_color(p.muted_fg)
                                        .child("関数を検索して選択してください。"),
                                )
                            }),
                    ),
            )
    }

    fn check_updates(&mut self) {
        self.update_checking = true;
        self.update_status = Some("確認中…".to_string());
        self.update_url = None;
        let runtime = Arc::clone(&self.runtime);
        let tx = self.tx.clone();
        runtime.spawn(async move {
            let result = vmix_utility_core::updater::check(env!("CARGO_PKG_VERSION")).await;
            let _ = tx.send(AppEvent::UpdateChecked(result));
        });
    }

    fn select_nav(&mut self, index: usize) {
        self.nav = index;
        if index == PAGE_INPUTS {
            self.load_inputs();
        }
        if index == PAGE_LISTS {
            self.load_video_lists();
        }
        if index == PAGE_SEEKER {
            self.load_runtime();
        }
        if index == PAGE_BLANK {
            self.load_inputs();
        }
        if index == PAGE_MULTIVIEW {
            self.load_inputs();
        }
    }

    fn render_connections(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .child(self.nav_label(PAGE_CONNECTIONS)),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_full()
                            .bg(p.muted_bg)
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(if self.settings_locale == "en" {
                                format!("{} configured", self.statuses.len())
                            } else {
                                format!("{} 件", self.statuses.len())
                            }),
                    ),
            )
            .child(
                div()
                    .text_color(p.muted_fg)
                    .child("vMix の接続を管理します。接続状態は 750ms ごとに更新されます。"),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(p.danger.alpha(0.15))
                        .text_color(p.danger)
                        .child(error),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .child(div().text_sm().text_color(p.muted_fg).child("Add connection"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().w(px(180.)).child(Input::new(&self.add_host)))
                            .child(div().w(px(90.)).child(Input::new(&self.add_port)))
                            .child(div().flex_1().child(Input::new(&self.add_label)))
                            .child(
                                div()
                                    .id("add-connection")
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(p.accent)
                                    .text_color(p.accent_fg)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.add_connection(cx);
                                        cx.notify();
                                    }))
                                    .child("Add & Connect"),
                            ),
                    ),
            )
            .children(self.statuses.iter().enumerate().map(|(index, status)| {
                let host = status.host.clone();
                let edit_host = status.host.clone();
                let label_host = status.host.clone();
                let remove_host = status.host.clone();
                let port = status.port;
                let connected = status.status == "Connected";
                let busy = self.connecting.as_deref() == Some(status.host.as_str());
                let editing_label = self.editing_label_host.as_deref() == Some(status.host.as_str());
                let refresh = self
                    .auto_refresh
                    .get(&status.host)
                    .cloned()
                    .unwrap_or_default();
                let refresh_host = status.host.clone();

                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .child(status.label.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(p.muted_fg)
                                            .child(format!("{}:{}", status.host, status.port)),
                                    ),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .rounded_full()
                                    .bg(if connected { p.success.alpha(0.15) } else { p.danger.alpha(0.15) })
                                    .text_sm()
                                    .text_color(if connected { p.success } else { p.danger })
                                    .child(if connected { "Connected" } else { "Disconnected" }),
                            )
                            .child(
                                div()
                                    .id(("edit-label", index))
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(p.muted_bg)
                                    .text_color(p.text)
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.editing_label_host = Some(edit_host.clone());
                                        cx.notify();
                                    }))
                                    .child("Label"),
                            )
                            .child(
                                div()
                                    .id(("connection-action", index))
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(if busy { p.muted_bg } else { p.accent })
                                    .text_color(p.accent_fg)
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if busy {
                                            return;
                                        }
                                        if connected {
                                            this.disconnect(host.clone());
                                        } else {
                                            this.connect(host.clone(), port);
                                        }
                                        cx.notify();
                                    }))
                                    .child(if busy {
                                        "…"
                                    } else if connected {
                                        "Disconnect"
                                    } else {
                                        "Connect"
                                    }),
                            )
                            .when(!connected, |this| {
                                this.child(
                                    div()
                                        .id(("remove-connection", index))
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.danger.alpha(0.15))
                                        .text_color(p.danger)
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.disconnect(remove_host.clone());
                                            cx.notify();
                                        }))
                                        .child("Remove"),
                                )
                            }),
                    )
                    .when(editing_label, |this| {
                        this.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().w(px(240.)).child(Input::new(&self.label_edit)))
                                .child(
                                    div()
                                        .id(("save-label", index))
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.accent)
                                        .text_color(p.accent_fg)
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.save_label(label_host.clone(), cx);
                                            cx.notify();
                                        }))
                                        .child("Save"),
                                )
                                .child(
                                    div()
                                        .id(("cancel-label", index))
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_color(p.text)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.editing_label_host = None;
                                            cx.notify();
                                        }))
                                        .child("Cancel"),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child("Auto refresh")
                            .children(REFRESH_OPTIONS.iter().enumerate().map(|(option_index, (duration, label))| {
                                let selected = refresh.enabled && refresh.duration == *duration
                                    || (!refresh.enabled && *duration == 0);
                                let host = refresh_host.clone();
                                let duration = *duration;
                                div()
                                    .id(("refresh", index * 10 + option_index))
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(if selected { p.selection } else { p.muted_bg })
            .border_1()
            .border_color(if selected { p.accent } else { p.border })
            .text_color(if selected { p.text } else { p.muted_fg })
                                    .text_color(if selected { p.text } else { p.muted_fg })
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_auto_refresh(host.clone(), duration);
                                        cx.notify();
                                    }))
                                    .child(*label)
                            }))
                            .when(refresh.enabled, |this| {
                                this.child(
                                    div()
                                        .text_xs()
                                        .text_color(p.muted_fg)
                                        .child(format!("current: {}ms", refresh.duration)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_4()
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(format!(
                                "vMix {} / {}",
                                if status.version.is_empty() { "?" } else { &status.version },
                                if status.edition.is_empty() { "?" } else { &status.edition },
                            ))
                            .child(format!("Preset: {}", status.preset.as_deref().unwrap_or("-")))
                            .child(format!("PGM {} / PVW {}", status.active_input, status.preview_input)),
                    )
            }))
            .child(self.render_scan_card(cx))
    }

    fn render_scan_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let selected = self.selected_interface.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_lg()
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().text_sm().text_color(p.muted_fg).child("Network scan"))
                    .child(
                        div()
                            .id("scan-network")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(if self.scanning { p.muted_bg } else { p.accent })
                            .text_color(p.accent_fg)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.scanning {
                                    this.scan_network();
                                    cx.notify();
                                }
                            }))
                            .child(if self.scanning { "Scanning…" } else { "Scan" }),
                    ),
            )
            .when(self.interfaces.is_empty(), |this| {
                this.child(div().text_sm().text_color(p.muted_fg).child("ネットワークインターフェースを取得中…"))
            })
            .when(
                self.scan_performed
                    && !self.scanning
                    && self.scan_results.iter().filter(|result| result.is_vmix).count() == 0,
                |this| {
                    this.child(div().text_sm().text_color(p.muted_fg).child("vMix は見つかりませんでした。"))
                },
            )
            .children(self.interfaces.iter().enumerate().map(|(index, interface)| {
                let name = interface.name.clone();
                let is_selected = selected.as_deref() == Some(interface.name.as_str());
                div()
                    .id(("interface", index))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(if is_selected { p.selection } else { p.muted_bg })
                    .text_sm()
                    .text_color(if is_selected { p.text } else { p.muted_fg })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_interface = Some(name.clone());
                        cx.notify();
                    }))
                    .child(format!("{} ({})", interface.name, interface.ip_address))
            }))
            .children(
                self.scan_results
                    .iter()
                    .filter(|result| result.is_vmix)
                    .enumerate()
                    .map(|(index, result)| {
                        let ip = result.ip_address.clone();
                        let port = result.port;
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(p.background)
                            .child(
                                div()
                                    .flex_1()
                                    .text_sm()
                                    .child(format!("{}:{}", result.ip_address, result.port)),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(p.muted_fg)
                                    .child(format!("{} ms", result.response_time)),
                            )
                            .child(
                                div()
                                    .id(("add-scan-result", index))
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(p.accent)
                                    .text_sm()
                                    .text_color(p.accent_fg)
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.add_host(
                                            ip.clone(),
                                            port,
                                            Some(format!("vMix ({ip})")),
                                        );
                                        cx.notify();
                                    }))
                                    .child("Add"),
                            )
                    }),
            )
    }

    fn render_inputs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let query = self.input_search.read(cx).value().trim().to_lowercase();
        let filtered: Vec<&VmixInput> = self
            .inputs
            .iter()
            .filter(|input| {
                query.is_empty()
                    || input.title.to_lowercase().contains(&query)
                    || input.input_type.to_lowercase().contains(&query)
                    || input.number.to_string().contains(&query)
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .child(self.nav_label(PAGE_INPUTS)),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_full()
                            .bg(p.muted_bg)
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(if query.is_empty() {
                                format!("{} inputs", self.inputs.len())
                            } else {
                                format!("{} / {} inputs", filtered.len(), self.inputs.len())
                            }),
                    )
                    .child(div().w(px(260.)).child(Input::new(&self.input_search)))
                    .child(
                        div()
                            .id("refresh-inputs")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(p.muted_bg)
                            .text_color(p.text)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.load_inputs();
                                cx.notify();
                            }))
                            .child("Refresh"),
                    ),
            )
            .child(
                div()
                    .text_color(p.muted_fg)
                    .child("選択中の接続の入力を表示します。入力名の変更と削除ができます。"),
            )
            .child(
                div()
                    .rounded_lg()
                    .border_1()
                    .border_color(p.border)
                    .bg(p.surface)
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .w_full()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .text_sm()
                            .text_color(p.muted_fg)
                            .border_b_1()
                            .border_color(p.border)
                            .child(div().w(px(48.)).child("#"))
                            .child(div().w(px(360.)).child("Title"))
                            .child(div().w(px(100.)).child("Type"))
                            .child(div().w(px(80.)).child("State"))
                            .child(div().w(px(170.)).child("Actions")),
                    )
                    .children(filtered.iter().map(|input| {
                        let rename_host = self.selected_host.clone().unwrap_or_default();
                        let remove_host = rename_host.clone();
                        let key = input.key.clone();
                        let rename_key = key.clone();
                        let remove_key = key.clone();
                        let port = self.selected_port();
                        let editing = self.editing_input_key.as_deref() == Some(input.key.as_str());
                        let deleting = self.deleting_input_key.as_deref() == Some(input.key.as_str());

                        div()
                            .flex()
                            .flex_col()
                            .border_b_1()
                            .border_color(p.border)
                            .child(
                                div()
                                    .flex()
                                    .w_full()
                                    .items_center()
                                    .gap_2()
                                    .px_3()
                                    .py_2()
                                    .child(
                                        div()
                                            .w(px(48.))
                                            .text_color(p.muted_fg)
                                            .child(input.number.to_string()),
                                    )
                                    .child(div().w(px(360.)).overflow_hidden().whitespace_nowrap().truncate().child(input.title.clone()))
                                    .child(
                                        div()
                                            .w(px(100.))
                                            .text_color(p.muted_fg)
                                            .child(input.input_type.clone()),
                                    )
                                    .child(div().w(px(80.)).child(input.state.clone()))
                                    .child(
                                        div()
                                            .w(px(170.))
                                            .flex()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .id(("rename-input", input.number as usize))
                                                    .px_2()
                                                    .py_1()
                                                    .rounded_md()
                                                    .bg(p.muted_bg)
                                                    .text_sm()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.editing_input_key = Some(rename_key.clone());
                                                        this.deleting_input_key = None;
                                                        cx.notify();
                                                    }))
                                                    .child("Rename"),
                                            )
                                            .child(
                                                div()
                                                    .id(("delete-input", input.number as usize))
                                                    .px_2()
                                                    .py_1()
                                                    .rounded_md()
                                                    .bg(if deleting { p.danger.alpha(0.35) } else { p.danger.alpha(0.15) })
                                                    .text_sm()
                                                    .text_color(p.danger)
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        if deleting {
                                                            this.remove_input(
                                                                remove_host.clone(),
                                                                port,
                                                                remove_key.clone(),
                                                            );
                                                        } else {
                                                            this.deleting_input_key = Some(remove_key.clone());
                                                            this.editing_input_key = None;
                                                        }
                                                        cx.notify();
                                                    }))
                                                    .child(if deleting { "Confirm" } else { "Delete" }),
                                            ),
                                    ),
                            )
                            .when(editing, |this| {
                                this.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .px_3()
                                        .pb_2()
                                        .child(div().w(px(280.)).child(Input::new(&self.input_edit)))
                                        .child(
                                            div()
                                                .id(("save-input", input.number as usize))
                                                .px_3()
                                                .py_1()
                                                .rounded_md()
                                                .bg(p.accent)
                                                .text_color(p.accent_fg)
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.rename_input(
                                                        rename_host.clone(),
                                                        port,
                                                        key.clone(),
                                                        cx,
                                                    );
                                                    cx.notify();
                                                }))
                                                .child("Save"),
                                        )
                                        .child(
                                            div()
                                                .id(("cancel-input", input.number as usize))
                                                .px_3()
                                                .py_1()
                                                .rounded_md()
                                                .bg(p.muted_bg)
                                                .text_color(p.text)
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.editing_input_key = None;
                                                    cx.notify();
                                                }))
                                                .child("Cancel"),
                                        ),
                                )
                            })
                    })),
            )
    }

    fn render_lists(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let host = self.selected_host.clone().unwrap_or_default();
        let port = self.selected_port();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .child(self.nav_label(PAGE_LISTS)),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_full()
                            .bg(p.muted_bg)
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(format!("{} VideoLists", self.video_lists.len())),
                    )
                    .child(
                        div()
                            .id("refresh-lists")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(p.muted_bg)
                            .text_color(p.text)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.load_video_lists();
                                cx.notify();
                            }))
                            .child("Refresh"),
                    )
                    .child(
                        div()
                            .id("open-list-manager-window")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(p.muted_bg)
                            .text_color(p.text)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_lists_window(cx);
                                cx.notify();
                            }))
                            .child("Open window"),
                    ),
            )
            .child(
                div()
                    .text_color(p.muted_fg)
                    .child("VideoList の項目を選択します。選択は vMix の SelectIndex で反映されます。"),
            )
            .when(self.selected_host.is_none(), |this| {
                this.child(div().text_color(p.muted_fg).child("接続を選択してください。"))
            })
            .when(self.video_lists_loading, |this| {
                this.child(div().text_color(p.muted_fg).child("読み込み中…"))
            })
            .when(
                self.selected_host.is_some() && !self.video_lists_loading && self.video_lists.is_empty(),
                |this| {
                    this.child(div().text_color(p.muted_fg).child("VideoList が見つかりません。"))
                },
            )
            .children(self.video_lists.iter().enumerate().map(|(list_index, list)| {
                let row_host = host.clone();
                let popout_list = list.clone();
                let row_port = port;
                let list_number = list.number;
                let selected_index = list.selected_index;
                let items = list.items.clone();

                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .child(list.title.clone()),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(p.muted_fg)
                                    .child(format!(
                                        "#{} / {} items / selected {}",
                                        list.number,
                                        list.items.len(),
                                        selected_index.map(|index| index + 1).unwrap_or(0)
                                    )),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .id(format!("popout-list-{list_index}"))
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(p.muted_bg)
                                    .text_color(p.text)
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_list_window(popout_list.clone(), cx);
                                        cx.notify();
                                    }))
                                    .child("Pop out"),
                            ),
                    )
                    .when(items.is_empty(), |this| {
                        this.child(div().text_sm().text_color(p.muted_fg).child("項目がありません。"))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .children(items.iter().enumerate().map(|(index, item)| {
                                let click_host = row_host.clone();
                                let item_index = index as i32;
                                let selected = item.selected || selected_index == Some(item_index);
                                let enabled = item.enabled;
                                div()
                                    .id(("list-item", (list_number as usize) * 1000 + index))
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(if selected {
                                        p.success.alpha(0.15)
                                    } else if enabled {
                                        p.muted_bg
                                    } else {
                                        p.danger.alpha(0.1)
                                    })
                                    .text_sm()
                                    .text_color(if !enabled {
                                        p.muted_fg
                                    } else if selected {
                                        p.success
                                    } else {
                                        p.text
                                    })
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.select_video_item(
                                            click_host.clone(),
                                            row_port,
                                            list_number,
                                            item_index,
                                        );
                                        cx.notify();
                                    }))
                                    .child(format!("{}. {}", index + 1, item.title))
                            })),
                    )
            }))
    }

    fn render_seeker(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        if let Some(video) = self.selected_video() {
            if !self.seek_dragging {
                let ratio = (video.position_ms as f32 / video.duration_ms.max(1) as f32)
                    .clamp(0.0, 1.0)
                    * 1000.0;
                let current = self.seek_slider.read(cx).value().end();
                if (current - ratio).abs() > 0.5 {
                    self.seek_slider.update(cx, |state, cx| state.set_value(ratio, window, cx));
                }
            }
        }
        let video = self.selected_video().cloned();
        let videos = self
            .vmix_runtime
            .as_ref()
            .map(|runtime| runtime.videos.clone())
            .unwrap_or_default();

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .child(self.nav_label(PAGE_SEEKER)),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_full()
                            .bg(p.muted_bg)
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(format!("{} videos", videos.len())),
                    )
                    .child(
                        div()
                            .id("refresh-runtime")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(p.muted_bg)
                            .text_color(p.text)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.load_runtime();
                                cx.notify();
                            }))
                            .child("Refresh"),
                    ),
            )
            .child(
                div()
                    .text_color(p.muted_fg)
                    .child("再生可能な入力のシーク、トランスポート、Mark In/Out を操作します。"),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(p.danger.alpha(0.15))
                        .text_color(p.danger)
                        .child(error),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(videos.iter().enumerate().map(|(index, item)| {
                        let key = item.key.clone();
                        let selected = self.selected_video_key.as_deref() == Some(item.key.as_str());
                        div()
                            .id(("video", index))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(if selected { p.selection } else { p.muted_bg })
            .border_1()
            .border_color(if selected { p.accent } else { p.border })
            .text_color(if selected { p.text } else { p.muted_fg })
                            .text_sm()
                            .text_color(if selected { p.text } else { p.muted_fg })
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected_video_key = Some(key.clone());
                                this.toast = None;
                                cx.notify();
                            }))
                            .child(format!(
                                "{}  {}",
                                item.number,
                                item.short_title
                            ))
                    })),
            )
            .when(videos.is_empty(), |this| {
                this.child(div().text_color(p.muted_fg).child("再生可能な入力がありません（duration > 0 の入力のみ表示）。"))
            })
            .when_some(video, |this, video| {
                let position = video.position_ms;
                let duration = video.duration_ms.max(1);
                let frame = millis_to_frame(position, NOMINAL_FRAME_RATE);
                let running = video.state == "Running";
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .p_4()
                        .rounded_lg()
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                .child(video.title.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_sm()
                                                .text_color(p.muted_fg)
                                                .child(format!(
                                                    "{} / {}   frame {}   {}",
                                                    format_ms(position),
                                                    format_ms(duration),
                                                    frame,
                                                    video.state
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_1()
                                        .rounded_full()
                                        .bg(if running { p.success.alpha(0.15) } else { p.muted_bg })
                                        .text_sm()
                                        .text_color(if running { p.success } else { p.muted_fg })
                                        .child(if running { "Playing" } else { "Paused" }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .flex()
                                        .justify_between()
                                        .text_sm()
                                        .text_color(p.muted_fg)
                                        .child(format!(
                                            "{} / {}",
                                            format_ms(if self.seek_dragging {
                                                self.seek_preview_permille
                                                    .map(|value| {
                                                        (duration as f32 * value / 1000.0) as i64
                                                    })
                                                    .unwrap_or(position)
                                            } else {
                                                position
                                            }),
                                            format_ms(duration)
                                        ))
                                        .child(format!("frame {frame}")),
                                )
                                .child(Slider::new(&self.seek_slider).w_full()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    div()
                                        .id("seek-back-5")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_color(p.text)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.seek_relative(-5000);
                                            cx.notify();
                                        }))
                                        .child("-5s"),
                                )
                                .child(
                                    div()
                                        .id("seek-back-1")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_color(p.text)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.seek_relative(-1000);
                                            cx.notify();
                                        }))
                                        .child("-1s"),
                                )
                                .child(
                                    div()
                                        .id("toggle-play")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.accent)
                                        .text_color(p.accent_fg)
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if running {
                                                this.transport("Pause");
                                            } else {
                                                this.transport("Play");
                                            }
                                            cx.notify();
                                        }))
                                        .child(if running { "Pause" } else { "Play" }),
                                )
                                .child(
                                    div()
                                        .id("restart")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_color(p.text)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.transport("Restart");
                                            cx.notify();
                                        }))
                                        .child("Restart"),
                                )
                                .child(
                                    div()
                                        .id("seek-forward-1")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_color(p.text)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.seek_relative(1000);
                                            cx.notify();
                                        }))
                                        .child("+1s"),
                                )
                                .child(
                                    div()
                                        .id("seek-forward-5")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_color(p.text)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.seek_relative(5000);
                                            cx.notify();
                                        }))
                                        .child("+5s"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().w(px(110.)).child(Input::new(&self.seek_frame)))
                                .child(
                                    div()
                                        .id("seek-frame")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_color(p.text)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.seek_to_frame(cx);
                                            cx.notify();
                                        }))
                                        .child("Seek to frame"),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(p.muted_fg)
                                        .child(format!("playhead frame {frame}")),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .id("mark-in")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_color(p.success)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.mark_at_playhead("in");
                                            cx.notify();
                                        }))
                                        .child("Mark In"),
                                )
                                .child(
                                    div()
                                        .id("mark-out")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_color(p.danger)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.mark_at_playhead("out");
                                            cx.notify();
                                        }))
                                        .child("Mark Out"),
                                )
                                .child(
                                    div()
                                        .id("mark-reset")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.danger.alpha(0.15))
                                        .text_color(p.danger)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.reset_marks();
                                            cx.notify();
                                        }))
                                        .child("Reset Marks"),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(p.muted_fg)
                                        .child(if self.marking { "marking…" } else { "" }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().w(px(110.)).child(Input::new(&self.mark_frame)))
                                .child(
                                    div()
                                        .id("mark-in-frame")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_color(p.success)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.mark_at_frame("in", cx);
                                            cx.notify();
                                        }))
                                        .child("Mark In at frame"),
                                )
                                .child(
                                    div()
                                        .id("mark-out-frame")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_color(p.danger)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.mark_at_frame("out", cx);
                                            cx.notify();
                                        }))
                                        .child("Mark Out at frame"),
                                ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(p.muted_fg)
                                .child("vMix はシーク時にキーフレームへスナップします。Mark は実際に到達したフレームに適用されます。"),
                        )
                        .when_some(self.toast.clone(), |this, toast| {
                            this.child(
                                div()
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .bg(p.success.alpha(0.15))
                                    .text_color(p.success)
                                    .child(toast),
                            )
                        }),
                )
            })
    }

    fn render_blank(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let host = self.selected_host.clone().unwrap_or_default();
        let port = self.selected_port();
        let max = MAX_TOTAL_INPUTS.saturating_sub(self.inputs.len());
        let bg = if self.blank_transparent { "Transparent" } else { "Black" };

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .child(self.nav_label(PAGE_BLANK)),
            )
            .child(
                div()
                    .text_color(p.muted_fg)
                    .child("Black / Transparent の Blank 入力を一括作成します。"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .rounded_lg()
                    .bg(p.warning.alpha(0.15))
                    .text_sm()
                    .text_color(p.warning)
                    .child("vMix が応答しない場合があります。")
                    .child("一度に大量の入力を作成すると vMix がクラッシュする可能性があります。")
                    .child("作成数と実際の入力数が一致しない場合があります。"),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(p.danger.alpha(0.15))
                        .text_color(p.danger)
                        .child(error),
                )
            })
            .when(self.selected_host.is_none(), |this| {
                this.child(div().text_color(p.muted_fg).child("接続を選択してください。"))
            })
            .when(self.selected_host.is_some(), |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .p_4()
                        .rounded_lg()
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .flex_1()
                                        .child(format!("{}:{}", host, port)),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(p.muted_fg)
                                        .child(format!(
                                            "current {} inputs / max {}",
                                            self.inputs.len(),
                                            MAX_TOTAL_INPUTS
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().text_sm().text_color(p.muted_fg).child("Background"))
                                .child(
                                    div()
                                        .id("blank-black")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(if !self.blank_transparent { p.selection } else { p.muted_bg })
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.blank_transparent = false;
                                            cx.notify();
                                        }))
                                        .child("Black"),
                                )
                                .child(
                                    div()
                                        .id("blank-transparent")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(if self.blank_transparent { p.selection } else { p.muted_bg })
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.blank_transparent = true;
                                            cx.notify();
                                        }))
                                        .child("Transparent"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().w(px(120.)).child(Input::new(&self.blank_count)))
                                .child(
                                    div()
                                        .id("blank-generate")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.accent)
                                        .text_color(p.accent_fg)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.generate_blanks(cx);
                                            cx.notify();
                                        }))
                                        .child("Generate"),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(p.muted_fg)
                                        .child(format!("1〜{max} 個 / {bg}")),
                                ),
                        )
                        .when(self.blank_confirm, |this| {
                            this.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .p_3()
                                    .rounded_md()
                                    .bg(p.background)
                                    .border_1()
                                    .border_color(p.border)
                                    .child(format!(
                                        "{} 個の {} Blank を {}:{} に作成します。",
                                        self.blank_count.read(cx).value(),
                                        bg,
                                        host,
                                        port
                                    ))
                                    .child(
                                        div()
                                            .flex()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .id("blank-confirm")
                                                    .px_3()
                                                    .py_1()
                                                    .rounded_md()
                                                    .bg(p.accent)
                                                    .text_color(p.accent_fg)
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.confirm_blanks(cx);
                                                        cx.notify();
                                                    }))
                                                    .child("Create"),
                                            )
                                            .child(
                                                div()
                                                    .id("blank-cancel")
                                                    .px_3()
                                                    .py_1()
                                                    .rounded_md()
                                                    .bg(p.muted_bg)
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.blank_confirm = false;
                                                        cx.notify();
                                                    }))
                                                    .child("Cancel"),
                                            ),
                                    ),
                            )
                        })
                        .when(self.blank_generating, |this| {
                            this.child(div().text_sm().text_color(p.muted_fg).child("作成中…"))
                        })
                        .when_some(self.toast.clone(), |this, toast| {
                            this.child(
                                div()
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .bg(p.success.alpha(0.15))
                                    .text_color(p.success)
                                    .child(toast),
                            )
                        }),
                )
            })
    }

    fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .child(self.nav_label(PAGE_SETTINGS)),
                    )
                    .child(
                        div()
                            .id("save-settings")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(p.accent)
                            .text_color(p.accent_fg)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_settings(cx);
                                cx.notify();
                            }))
                            .child("Save"),
                    ),
            )
            .when_some(self.toast.clone(), |this, toast| {
                this.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(p.success.alpha(0.15))
                        .text_color(p.success)
                        .child(toast),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .child(div().text_lg().child("Appearance"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .child(div().w(px(140.)).text_color(p.muted_fg).child("Theme"))
                            .child(self.theme_chip("Auto", AppThemeMode::Auto, cx))
                            .child(self.theme_chip("Light", AppThemeMode::Light, cx))
                            .child(self.theme_chip("Dark", AppThemeMode::Dark, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .child(div().w(px(140.)).text_color(p.muted_fg).child("Density"))
                            .child(self.density_chip("Compact", UIDensity::Compact, cx))
                            .child(self.density_chip("Comfortable", UIDensity::Comfortable, cx))
                            .child(self.density_chip("Spacious", UIDensity::Spacious, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .child(div().w(px(140.)).text_color(p.muted_fg).child("Language"))
                            .child(self.locale_chip("System", "", cx))
                            .child(self.locale_chip("日本語", "ja", cx))
                            .child(self.locale_chip("English", "en", cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .child(div().text_lg().child("Connection defaults"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().w(px(140.)).text_sm().text_color(p.muted_fg).child("Default vMix IP"))
                            .child(div().w(px(220.)).child(Input::new(&self.settings_ip)))
                            .child(div().w(px(90.)).child(Input::new(&self.settings_port))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .child(div().text_lg().child("HTTP server / Multiviewer"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .child(div().w(px(140.)).text_color(p.muted_fg).child("HTTP server"))
                            .child(self.bool_chip("http", "Enabled", self.settings_http_enabled, |this, cx| {
                                this.settings_http_enabled = true;
                                cx.notify();
                            }, cx))
                            .child(self.bool_chip("http", "Disabled", !self.settings_http_enabled, |this, cx| {
                                this.settings_http_enabled = false;
                                cx.notify();
                            }, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().w(px(140.)).text_sm().text_color(p.muted_fg).child("Port / Bind"))
                            .child(div().w(px(90.)).child(Input::new(&self.settings_http_port)))
                            .child(div().w(px(220.)).child(Input::new(&self.settings_http_bind))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .child(div().w(px(140.)).text_color(p.muted_fg).child("Multiviewer"))
                            .child(self.bool_chip("multiview", "Enabled", self.settings_multiview_enabled, |this, cx| {
                                this.settings_multiview_enabled = true;
                                cx.notify();
                            }, cx))
                            .child(self.bool_chip("multiview", "Disabled", !self.settings_multiview_enabled, |this, cx| {
                                this.settings_multiview_enabled = false;
                                cx.notify();
                            }, cx)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child("HTTP サーバの起動・停止は Web サーバ移植後に有効化します。"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .child(div().text_lg().child("Logging"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .child(div().w(px(140.)).text_color(p.muted_fg).child("Logging"))
                            .child(self.bool_chip("logging", "Enabled", self.settings_log_enabled, |this, cx| {
                                this.settings_log_enabled = true;
                                cx.notify();
                            }, cx))
                            .child(self.bool_chip("logging", "Disabled", !self.settings_log_enabled, |this, cx| {
                                this.settings_log_enabled = false;
                                cx.notify();
                            }, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .child(div().w(px(140.)).text_color(p.muted_fg).child("Level"))
                            .children(["error", "warn", "info", "debug", "trace"].iter().map(|level| {
                                let selected = self.settings_log_level == *level;
                                let level = level.to_string();
                                let level_for_click = level.clone();
                                div()
                                    .id(format!("log-level-{level}"))
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(if selected { p.selection } else { p.muted_bg })
            .border_1()
            .border_color(if selected { p.accent } else { p.border })
            .text_color(if selected { p.text } else { p.muted_fg })
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.settings_log_level = level_for_click.clone();
                                        cx.notify();
                                    }))
                                    .child(level)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .child(div().w(px(140.)).text_color(p.muted_fg).child("Save to file"))
                            .child(self.bool_chip("logfile", "On", self.settings_log_file, |this, cx| {
                                this.settings_log_file = true;
                                cx.notify();
                            }, cx))
                            .child(self.bool_chip("logfile", "Off", !self.settings_log_file, |this, cx| {
                                this.settings_log_file = false;
                                cx.notify();
                            }, cx))
                            .child(
                                div()
                                    .id("open-logs")
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(p.muted_bg)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_logs_directory();
                                        cx.notify();
                                    }))
                                    .child("Open logs directory"),
                            ),
                    ),
            )
            .child(
                div()
                    .p_4()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_lg().child("Updates"))
                    .child(
                        div()
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(format!("現在のバージョン v{}", env!("CARGO_PKG_VERSION"))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("check-updates")
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(if self.update_checking { p.muted_bg } else { p.accent })
                                    .text_color(if self.update_checking { p.muted_fg } else { p.accent_fg })
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if !this.update_checking {
                                            this.check_updates();
                                        }
                                        cx.notify();
                                    }))
                                    .child(if self.update_checking { "Checking…" } else { "Check for updates" }),
                            )
                            .when_some(self.update_url.clone(), |this, url| {
                                this.child(
                                    div()
                                        .id("open-update-release")
                                        .px_3()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_color(p.text)
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, _cx| {
                                            this.open_url(&url);
                                        }))
                                        .child("Open release"),
                                )
                            }),
                    )
                    .when_some(self.update_status.clone(), |this, status| {
                        this.child(div().text_sm().text_color(p.muted_fg).child(status))
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.muted_fg)
                            .child("署名付き自動インストールはパッケージング/フィード公開後に有効化します。"),
                    ),
            )
    }

    fn theme_chip(
        &self,
        label: &'static str,
        value: AppThemeMode,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = palette(cx.theme());
        let selected = self.settings_theme == value;
        div()
            .id(format!("theme-{label}"))
            .px_2()
            .py_1()
            .rounded_md()
            .bg(if selected { p.selection } else { p.muted_bg })
            .border_1()
            .border_color(if selected { p.accent } else { p.border })
            .text_color(if selected { p.text } else { p.muted_fg })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings_theme = value.clone();
                cx.notify();
            }))
            .child(label)
    }

    fn density_chip(
        &self,
        label: &'static str,
        value: UIDensity,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = palette(cx.theme());
        let selected = self.settings_density == value;
        div()
            .id(format!("density-{label}"))
            .px_2()
            .py_1()
            .rounded_md()
            .bg(if selected { p.selection } else { p.muted_bg })
            .border_1()
            .border_color(if selected { p.accent } else { p.border })
            .text_color(if selected { p.text } else { p.muted_fg })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings_density = value.clone();
                cx.notify();
            }))
            .child(label)
    }

    fn locale_chip(
        &self,
        label: &'static str,
        value: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = palette(cx.theme());
        let selected = self.settings_locale == value;
        div()
            .id(format!("locale-{label}"))
            .px_2()
            .py_1()
            .rounded_md()
            .bg(if selected { p.selection } else { p.muted_bg })
            .border_1()
            .border_color(if selected { p.accent } else { p.border })
            .text_color(if selected { p.text } else { p.muted_fg })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings_locale = value.to_string();
                cx.notify();
            }))
            .child(label)
    }

    fn bool_chip(
        &self,
        key: &'static str,
        label: &'static str,
        selected: bool,
        handler: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = palette(cx.theme());
        div()
            .id(format!("bool-{key}-{label}"))
            .px_2()
            .py_1()
            .rounded_md()
            .bg(if selected { p.selection } else { p.muted_bg })
            .border_1()
            .border_color(if selected { p.accent } else { p.border })
            .text_color(if selected { p.text } else { p.muted_fg })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| handler(this, cx)))
            .child(label)
    }

    fn render_about(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let links = [
            ("GitHub repository", "https://github.com/MikanseiLaboratory/vmix-utility"),
            ("Mikansei Laboratory", "https://mikanseilaboratory.github.io/"),
            ("Twitch support", "https://subs.twitch.tv/flowingspdg"),
            ("Discord", "https://discord.gg/YUbmg9Hq37"),
            ("License (PolyForm Shield)", "https://github.com/MikanseiLaboratory/vmix-utility/blob/master/LICENSE"),
        ];
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .child(self.nav_label(PAGE_ABOUT)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .child(div().text_2xl().font_weight(gpui_kit::FontWeight::BOLD).child("vmix-utility"))
                    .child(div().text_color(p.muted_fg).child(format!("v{} (GPUI / v3)", env!("CARGO_PKG_VERSION"))))
                    .child("vMix オペレーター向けのデスクトップユーティリティ。")
                    .child("GPUI Kit / Rust / vmix-rs"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .child(div().text_lg().child("Links"))
                    .children(links.iter().enumerate().map(|(index, (label, url))| {
                        let url = url.to_string();
                        div()
                            .id(("about-link", index))
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(p.muted_bg)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_url(&url);
                                cx.notify();
                            }))
                            .child(*label)
                    })),
            )
            .child(
                div()
                    .p_4()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_lg().child("License"))
                    .child("PolyForm Shield License 1.0.0")
                    .child(div().text_sm().text_color(p.muted_fg).child("詳細はリポジトリの LICENSE を参照してください。")),
            )
    }

    fn render_multiview(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let status = self.http_status.clone().unwrap_or_default();
        let connected: Vec<VmixConnection> = self
            .statuses
            .iter()
            .filter(|connection| connection.status == "Connected")
            .cloned()
            .collect();
        let host = self.selected_host.clone().unwrap_or_default();
        let bind = self.core.config.settings().http_server_bind;
        let base = if status.running && !status.urls.is_empty() {
            if bind != "0.0.0.0" {
                status
                    .urls
                    .iter()
                    .find(|url| url.contains(&bind))
                    .cloned()
                    .unwrap_or_else(|| status.urls[0].clone())
            } else {
                status
                    .urls
                    .iter()
                    .find(|url| !url.contains("127.0.0.1"))
                    .cloned()
                    .unwrap_or_else(|| status.urls[0].clone())
            }
        } else {
            let url_host = if bind == "0.0.0.0" { "127.0.0.1" } else { &bind };
            format!("http://{url_host}:{}", status.port)
        };
        let query = if host.is_empty() {
            String::new()
        } else if let Some(input) = &self.multiview_input {
            format!("?host={host}&input={input}")
        } else {
            format!("?host={host}")
        };
        let url = format!("{}/multiview{}", base.trim_end_matches('/'), query);

        let mut ordered = Vec::new();
        for input in &self.inputs {
            let kind = input.input_type.to_lowercase();
            if kind.contains("mix") || kind.contains("multiview") {
                ordered.push(input);
            }
        }
        for input in &self.inputs {
            let kind = input.input_type.to_lowercase();
            if !kind.contains("mix") && !kind.contains("multiview") {
                ordered.push(input);
            }
        }

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .child(self.nav_label(PAGE_MULTIVIEW)),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_full()
                            .bg(if status.running { p.success.alpha(0.15) } else { p.danger.alpha(0.15) })
                            .text_sm()
                            .text_color(if status.running { p.success } else { p.danger })
                            .child(if status.running { "Server running" } else { "Server stopped" }),
                    )
                    .child(
                        div()
                            .id("refresh-server")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(p.muted_bg)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.http_status = Some(this.core.http_server_status());
                                cx.notify();
                            }))
                            .child("Refresh"),
                    ),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(p.danger.alpha(0.15))
                        .text_color(p.danger)
                        .child(error),
                )
            })
            .when(!status.running, |this| {
                this.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(p.warning.alpha(0.15))
                        .text_color(p.warning)
                        .child("HTTP サーバが停止しています。Settings で有効化して Save してください。"),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .child(div().text_sm().text_color(p.muted_fg).child(format!(
                        "HTTP :{} / bind {}",
                        status.port, status.bind
                    )))
                    .children(status.urls.iter().map(|url| {
                        div().text_sm().text_color(p.muted_fg).child(url.clone())
                    }))
                    .when_some(status.last_error.clone(), |this, error| {
                        this.child(div().text_sm().text_color(p.danger).child(error))
                    }),
            )
            .when(connected.is_empty(), |this| {
                this.child(div().text_color(p.muted_fg).child("接続中の vMix がありません。"))
            })
            .when(!connected.is_empty(), |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded_lg()
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border)
                        .child(div().text_sm().text_color(p.muted_fg).child("vMix host"))
                        .children(connected.iter().map(|connection| {
                            let selected = self.selected_host.as_deref() == Some(connection.host.as_str());
                            let host = connection.host.clone();
                            div()
                                .id(format!("multiview-host-{}", connection.host))
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(if selected { p.selection } else { p.muted_bg })
            .border_1()
            .border_color(if selected { p.accent } else { p.border })
            .text_color(if selected { p.text } else { p.muted_fg })
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.selected_host = Some(host.clone());
                                    this.multiview_input = None;
                                    this.load_inputs();
                                    cx.notify();
                                }))
                                .child(format!("{} ({})", connection.label, connection.host))
                        })),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .child(div().text_sm().text_color(p.muted_fg).child("Input"))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                div()
                                    .id("multiview-auto")
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(if self.multiview_input.is_none() { p.selection } else { p.muted_bg })
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.multiview_input = None;
                                        cx.notify();
                                    }))
                                    .child("Auto"),
                            )
                            .children(ordered.iter().map(|input| {
                                let key = input.key.clone();
                                let selected = self.multiview_input.as_deref() == Some(input.key.as_str());
                                div()
                                    .id(format!("multiview-input-{}", input.key))
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(if selected { p.selection } else { p.muted_bg })
            .border_1()
            .border_color(if selected { p.accent } else { p.border })
            .text_color(if selected { p.text } else { p.muted_fg })
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.multiview_input = Some(key.clone());
                                        cx.notify();
                                    }))
                                    .child(format!(  "{}: {}", input.number, input.short_title.as_deref().unwrap_or(&input.title)  ))
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .child(div().flex_1().text_sm().child(url.clone()))
                    .child(
                        div()
                            .id("open-multiview")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(if status.running { p.accent } else { p.muted_bg })
                            .text_color(p.accent_fg)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if status.running {
                                    this.open_url(&url);
                                }
                                cx.notify();
                            }))
                            .child("Open in browser"),
                    ),
            )
    }

    fn render_logs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let lines = snapshot(None, Some(400));
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .child(self.nav_label(PAGE_LOGS)),
            )
            .child(
                div()
                    .rounded_lg()
                    .border_1()
                    .border_color(p.border)
                    .bg(p.surface)
                    .w_full()
                    .flex()
                    .flex_col()
                    .children(lines.iter().map(|line| render_log_line(line, p.muted_fg))),
            )
    }

    fn render_placeholder(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let title = self.nav_label(self.nav);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .child(title),
            )
            .child(
                div()
                    .mt_4()
                    .p_4()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .text_color(p.muted_fg)
                    .child("v3 実装中: この画面は次のラウンドで移植します。"),
            )
    }
}

fn format_ms(millis: i64) -> String {
    let millis = millis.max(0);
    let seconds = millis / 1000;
    format!("{:02}:{:02}.{:03}", seconds / 60, seconds % 60, millis % 1000)
}

fn render_log_line(line: &LogLine, color: gpui_kit::Hsla) -> impl IntoElement {
    div()
        .px_3()
        .py_1()
        .text_xs()
        .font_family("Consolas")
        .text_color(color)
        .child(format!(
            "{} [{}] {} {}",
            line.timestamp, line.level, line.source, line.message
        ))
}

fn section_label(title: &'static str, p: Palette) -> impl IntoElement {
    div()
        .px_2()
        .pt_3()
        .pb_1()
        .text_xs()
        .text_color(p.muted_fg)
        .child(title)
}

impl Shell {
    fn nav_short_label(&self, index: usize) -> &'static str {
        if self.settings_locale == "en" {
            NAV_SHORT_EN[index]
        } else {
            NAV_SHORT_JA[index]
        }
    }

    fn nav_item(
        &self,
        index: usize,
        narrow: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let selected = self.nav == index;
        let label = if narrow {
            self.nav_short_label(index)
        } else {
            self.nav_label(index)
        };
        div()
            .id(index)
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .bg(if selected { p.selection } else { p.sidebar })
            .hover(move |this| this.bg(p.muted_bg))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_nav(index);
                cx.notify();
            }))
            .child(
                div()
                    .w(px(3.))
                    .h(px(16.))
                    .rounded_full()
                    .bg(if selected { p.accent } else { p.sidebar }),
            )
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .text_color(if selected { p.text } else { p.muted_fg })
                    .child(label),
            )
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let narrow = window.bounds().size.width < px(1000.);
        let sidebar_width = if narrow { px(84.) } else { px(238.) };
        let is_en = self.settings_locale == "en";
        let (production, tools, system) = if is_en {
            ("PRODUCTION", "TOOLS", "SYSTEM")
        } else {
            ("制作", "ツール", "システム")
        };
        let selected_status = self
            .statuses
            .iter()
            .find(|status| Some(&status.host) == self.selected_host.as_ref())
            .cloned();
        let connected = selected_status
            .as_ref()
            .map(|status| status.status == "Connected")
            .unwrap_or(false);
        let connection_label = selected_status
            .as_ref()
            .map(|status| {
                if narrow {
                    status.host.clone()
                } else {
                    format!("{}   {}", status.label, status.host)
                }
            })
            .unwrap_or_else(|| {
                if is_en {
                    "No connection".to_string()
                } else {
                    "未接続".to_string()
                }
            });
        let connection_count = self.statuses.len();
        let connections_label = if is_en {
            format!("{} connection{}", connection_count, if connection_count == 1 { "" } else { "s" })
        } else {
            format!("接続 {}", connection_count)
        };
        let server = self.http_status.clone().unwrap_or_default();
        let server_label = if server.running {
            format!("HTTP :{}", server.port)
        } else if is_en {
            "HTTP off".to_string()
        } else {
            "HTTP 停止".to_string()
        };
        let production_items = [0usize, 3, 4, 5, 6];
        let tool_items = [1usize, 2];
        let system_items = [7usize, 8, 9];

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(p.background)
            .text_color(p.text)
            .font_family("Yu Gothic UI")
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        div()
                            .w(sidebar_width)
                            .h_full()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .bg(p.sidebar)
                            .border_r_1()
                            .border_color(p.border)
                            .p_3()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_2()
                                    .pb_3()
                                    .child(div().size_2().rounded_full().bg(p.accent))
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .child(if narrow { "v3" } else { "vmix-utility" }),
                                    )
                                    .when(!narrow, |this| {
                                        this.child(
                                            div()
                                                .px_2()
                                                .py_1()
                                                .rounded_full()
                                                .bg(p.muted_bg)
                                                .text_xs()
                                                .text_color(p.muted_fg)
                                                .child(env!("CARGO_PKG_VERSION")),
                                        )
                                    }),
                            )
                            .when(!narrow, |this| {
                                this.child(section_label(production, p))
                            })
                            .children(
                                production_items
                                    .iter()
                                    .map(|index| self.nav_item(*index, narrow, p, cx)),
                            )
                            .when(!narrow, |this| this.child(section_label(tools, p)))
                            .children(
                                tool_items
                                    .iter()
                                    .map(|index| self.nav_item(*index, narrow, p, cx)),
                            )
                            .when(!narrow, |this| this.child(section_label(system, p)))
                            .children(
                                system_items
                                    .iter()
                                    .map(|index| self.nav_item(*index, narrow, p, cx)),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .p_2()
                                    .rounded_md()
                                    .bg(p.background)
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div().size_2().rounded_full().bg(if connected {
                                                    p.success
                                                } else {
                                                    p.danger
                                                }),
                                            )
                                            .when(!narrow, |this| {
                                                this.child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(p.muted_fg)
                                                        .child(connections_label.clone()),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div().size_2().rounded_full().bg(if server.running {
                                                    p.success
                                                } else {
                                                    p.danger
                                                }),
                                            )
                                            .when(!narrow, |this| {
                                                this.child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(p.muted_fg)
                                                        .child(server_label.clone()),
                                                )
                                            }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .h(px(46.))
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .bg(p.background)
                                    .border_b_1()
                                    .border_color(p.border)
                                    .child(
                                        div()
                                            .id("top-connection")
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .px_3()
                                            .py_1()
                                            .rounded_full()
                                            .bg(p.muted_bg)
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.nav = PAGE_CONNECTIONS;
                                                cx.notify();
                                            }))
                                            .child(div().size_2().rounded_full().bg(if connected {
                                                p.success
                                            } else {
                                                p.danger
                                            }))
                                            .child(div().text_sm().child(connection_label)),
                                    )
                                    .child(div().flex_1())
                                    .child(
                                        div()
                                            .id("top-server")
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .px_3()
                                            .py_1()
                                            .rounded_full()
                                            .bg(p.muted_bg)
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.nav = PAGE_MULTIVIEW;
                                                cx.notify();
                                            }))
                                            .child(div().size_2().rounded_full().bg(if server.running {
                                                p.success
                                            } else {
                                                p.danger
                                            }))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .text_color(p.muted_fg)
                                                    .child(server_label.clone()),
                                            ),
                                    ),
                            )
                            .when_some(self.error.clone(), |this, error| {
                                this.child(
                                    div()
                                        .px_4()
                                        .py_2()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .bg(p.danger.alpha(0.12))
                                        .border_b_1()
                                        .border_color(p.danger)
                                        .child(
                                            div()
                                                .flex_1()
                                                .text_sm()
                                                .text_color(p.danger)
                                                .child(error),
                                        )
                                        .child(
                                            div()
                                                .id("dismiss-error")
                                                .px_2()
                                                .cursor_pointer()
                                                .text_color(p.danger)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.error = None;
                                                    cx.notify();
                                                }))
                                                .child("×"),
                                        ),
                                )
                            })
                            .child(
                                div()
                                    .id("page-scroll")
                                    .flex_1()
                                    .min_h(px(0.))
                                    .overflow_y_scroll()
                                    .p(if narrow { px(16.) } else { px(24.) })
                                    .flex()
                                    .flex_col()
                                    .gap_3()
                                    .when(self.nav == PAGE_SHORTCUT, |this| {
                                        this.child(self.render_shortcuts(cx))
                                    })
                                    .when(self.nav == PAGE_CONNECTIONS, |this| {
                                        this.child(self.render_connections(cx))
                                    })
                                    .when(self.nav == PAGE_INPUTS, |this| {
                                        this.child(self.render_inputs(cx))
                                    })
                                    .when(self.nav == PAGE_LISTS, |this| {
                                        this.child(self.render_lists(cx))
                                    })
                                    .when(self.nav == PAGE_SEEKER, |this| {
                                        this.child(self.render_seeker(window, cx))
                                    })
                                    .when(self.nav == PAGE_MULTIVIEW, |this| {
                                        this.child(self.render_multiview(cx))
                                    })
                                    .when(self.nav == PAGE_BLANK, |this| {
                                        this.child(self.render_blank(cx))
                                    })
                                    .when(self.nav == PAGE_LOGS, |this| {
                                        this.child(self.render_logs(cx))
                                    })
                                    .when(self.nav == PAGE_SETTINGS, |this| {
                                        this.child(self.render_settings(cx))
                                    })
                                    .when(self.nav == PAGE_ABOUT, |this| {
                                        this.child(self.render_about(cx))
                                    })
                                    .when(
                                        self.nav != PAGE_SHORTCUT
                                            && self.nav != PAGE_CONNECTIONS
                                            && self.nav != PAGE_INPUTS
                                            && self.nav != PAGE_LISTS
                                            && self.nav != PAGE_SEEKER
                                            && self.nav != PAGE_MULTIVIEW
                                            && self.nav != PAGE_BLANK
                                            && self.nav != PAGE_LOGS
                                            && self.nav != PAGE_SETTINGS
                                            && self.nav != PAGE_ABOUT,
                                        |this| this.child(self.render_placeholder(cx)),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .h(px(28.))
                    .px_4()
                    .flex()
                    .items_center()
                    .gap_4()
                    .bg(p.sidebar)
                    .border_t_1()
                    .border_color(p.border)
                    .text_xs()
                    .text_color(p.muted_fg)
                    .child(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .child(connections_label.clone())
                    .when(!self.inputs.is_empty(), |this| {
                        this.child(format!("{} inputs", self.inputs.len()))
                    })
                    .child(server_label)
                    .when(!narrow, |this| this.child(self.nav_label(self.nav))),
            )
            .when_some(self.toast.clone(), |this, toast| {
                this.child(
                    div()
                        .absolute()
                        .bottom(px(40.))
                        .right(px(20.))
                        .max_w(px(420.))
                        .px_4()
                        .py_3()
                        .rounded_lg()
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.success)
                        .shadow_lg()
                        .id("toast")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toast = None;
                            cx.notify();
                        }))
                        .child(div().text_sm().text_color(p.text).child(toast)),
                )
            })
    }
}
#[cfg(target_os = "windows")]
fn focus_existing_window() {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    unsafe {
        if let Ok(window) = FindWindowW(None, w!("vmix-utility v3")) {
            let _ = ShowWindow(window, SW_RESTORE);
            let _ = SetForegroundWindow(window);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn focus_existing_window() {}

#[cfg(target_os = "windows")]
fn hide_main_window() {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, ShowWindow, SW_HIDE};

    unsafe {
        if let Ok(window) = FindWindowW(None, w!("vmix-utility v3")) {
            let _ = ShowWindow(window, SW_HIDE);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn hide_main_window() {}

fn main() {
    let instance = single_instance::SingleInstance::new("com.flowingspdg.vmix-utility.v3").ok();
    if let Some(instance) = &instance {
        if !instance.is_single() {
            focus_existing_window();
            return;
        }
    } else {
        eprintln!("single-instance lock is unavailable; continuing without it");
    }

    env_logger::init();
    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to create Tokio runtime"),
    );
    let core = Core::load();
    let (tx, rx) = unbounded_channel();
    #[cfg(target_os = "windows")]
    {
        let ok = tray_win::start(tx.clone());
        vmix_utility_core::logging::record("app", "info", &format!("Native tray available: {ok}"));
    }

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let initial_theme = match core.config.settings().theme {
                AppThemeMode::Light => ThemeMode::Light,
                _ => ThemeMode::Dark,
            };
            Theme::change(initial_theme, None, cx);
            let bounds = Bounds::centered(None, size(px(1120.), px(720.)), cx);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("vmix-utility v3".into()),
                        appears_transparent: false,
                        traffic_light_position: None,
                    }),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    cx.new(|cx| {
                        Shell::new(
                            Arc::clone(&core),
                            Arc::clone(&runtime),
                            tx.clone(),
                            rx,
                            window,
                            cx,
                        )
                    })
                },
            )
            .expect("failed to open window");
            cx.activate(true);
        });
}
