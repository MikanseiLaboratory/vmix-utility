use gpui_kit::assets::IconName;
use gpui_kit::base::{Disableable, Selectable};
use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme, Theme, ThemeMode};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, TitlebarOptions, Window, WindowAppearance,
    WindowBounds, WindowOptions, div, linear_color_stop, linear_gradient, px, rgb, size,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use vmix_utility_core::Core;
use vmix_utility_core::logging::{LogLine, snapshot};
use vmix_utility_core::mark_value::{
    NOMINAL_FRAME_RATE, clamp_frame, frame_to_millis, millis_to_frame,
};
use vmix_utility_core::network_scanner::{
    NetworkInterface, VmixScanResult, get_network_interfaces, scan_network_for_vmix,
};
use vmix_utility_core::service::MarkResult;
use vmix_utility_core::types::{
    AppSettings, AutoRefreshConfig, HttpServerStatus, ThemeMode as AppThemeMode, UIDensity,
    VideoTransportInfo, VmixConnection, VmixInput, VmixRuntimeState, VmixVideoListInput,
};
use vmix_utility_core::updater::UpdateInfo;
mod design;
mod i18n;
#[cfg(target_os = "windows")]
mod tray_win;
use design::{Palette, palette};
use i18n::I18n;

const NAV_KEYS: [&str; 10] = [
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
fn logo_path() -> std::path::PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let adjacent = parent.join("icon-128.png");
            if adjacent.exists() {
                return adjacent;
            }
            // macOS bundles keep non-code resources in Contents/Resources, so the
            // icon cannot sit next to the executable without breaking codesign.
            if let Some(contents) = parent.parent() {
                let bundled = contents.join("Resources").join("icon-128.png");
                if bundled.exists() {
                    return bundled;
                }
            }
        }
    }
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/icon-128.png")
}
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
    CheckUpdates,
    QuitApp,
    Tick,
    UpdateChecked(Result<UpdateInfo, String>),
    UpdateDownloaded(Result<std::path::PathBuf, String>),
    ShortcutSent(Result<(), String>),
    ExportLogs {
        path: Option<std::path::PathBuf>,
        text: String,
    },
    Toast(String),
    Error(String),
}

struct ListWindow {
    i18n: I18n,
    core: Arc<Core>,
    runtime: Arc<tokio::runtime::Runtime>,
    host: String,
    port: u16,
    list: VmixVideoListInput,
    selected: Option<usize>,
    message: Option<String>,
}

impl ListWindow {
    fn select_item(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(item) = self.list.items.get(index).cloned() else {
            return;
        };
        if !item.enabled {
            self.message = Some(
                self.i18n
                    .tr_args("{title} is disabled", &[("title", item.title.clone())]),
            );
            return;
        }
        let core = Arc::clone(&self.core);
        let host = self.host.clone();
        let port = self.port;
        let list_number = self.list.number;
        let title = item.title.clone();
        cx.spawn(async move |this, cx| {
            let result = core
                .connections
                .select_video_list_item(&host, Some(port), list_number, index as i32)
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.selected = Some(index);
                        this.message = Some(
                            this.i18n
                                .tr_args("Selected {title}", &[("title", title.clone())]),
                        );
                    }
                    Err(error) => this.message = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl ListWindow {
    fn start_live_refresh(&mut self, cx: &mut Context<Self>) {
        let core = Arc::clone(&self.core);
        let runtime = Arc::clone(&self.runtime);
        let host = self.host.clone();
        let port = self.port;
        let list_number = self.list.number;
        let (update_tx, mut update_rx) =
            tokio::sync::mpsc::unbounded_channel::<Result<Vec<VmixVideoListInput>, String>>();
        runtime.spawn(async move {
            loop {
                let refresh = core
                    .config
                    .connections()
                    .into_iter()
                    .find(|connection| connection.host == host)
                    .map(|connection| connection.auto_refresh)
                    .unwrap_or_default();
                if refresh.enabled {
                    tokio::time::sleep(Duration::from_millis(refresh.duration.max(100))).await;
                } else {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                }
                let result = core.connections.video_lists(&host, Some(port)).await;
                if update_tx.send(result).is_err() {
                    break;
                }
            }
        });
        cx.spawn(async move |this, cx| {
            while let Some(result) = update_rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    match result {
                        Ok(lists) => {
                            if let Some(list) =
                                lists.into_iter().find(|list| list.number == list_number)
                            {
                                this.list = list;
                                this.selected =
                                    this.list.selected_index.map(|value| value.max(0) as usize);
                            }
                        }
                        Err(error) => this.message = Some(error),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

impl Render for ListWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let selected_index = self
            .selected
            .or_else(|| self.list.selected_index.map(|value| value.max(0) as usize));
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
                            .child(self.i18n.tr_args(
                                "{host}:{port} · {count} items",
                                &[
                                    ("host", self.host.clone()),
                                    ("port", self.port.to_string()),
                                    ("count", self.list.items.len().to_string()),
                                ],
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
                                    .child(display_list_item(&item.title, false)),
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
                                        .child(self.i18n.tr("Selected")),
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
                                        .child(self.i18n.tr("Disabled")),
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
                                        this.select_item(index, cx);
                                        cx.notify();
                                    }))
                                    .child(self.i18n.tr("Select")),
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
                            .as_deref()
                            .map(|message| friendly_error_text(&self.i18n, message))
                            .unwrap_or_else(|| self.i18n.tr("Select an item to update vMix.")),
                    ),
            )
    }
}

struct ListsWindow {
    i18n: I18n,
    core: Arc<Core>,
    runtime: Arc<tokio::runtime::Runtime>,
    host: String,
    port: u16,
    lists: Vec<VmixVideoListInput>,
    message: Option<String>,
}

impl ListsWindow {
    fn select_item(&mut self, list_number: i32, index: usize, cx: &mut Context<Self>) {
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
            self.message = Some(
                self.i18n
                    .tr_args("{title} is disabled", &[("title", title.clone())]),
            );
            return;
        }
        let core = Arc::clone(&self.core);
        let host = self.host.clone();
        let port = self.port;
        cx.spawn(async move |this, cx| {
            let result = core
                .connections
                .select_video_list_item(&host, Some(port), list_number, index as i32)
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        if let Some(list) = this
                            .lists
                            .iter_mut()
                            .find(|list| list.number == list_number)
                        {
                            list.selected_index = Some(index as i32);
                            for (other_index, item) in list.items.iter_mut().enumerate() {
                                item.selected = other_index == index;
                            }
                        }
                        this.message = Some(
                            this.i18n
                                .tr_args("Selected {title}", &[("title", title.clone())]),
                        );
                    }
                    Err(error) => this.message = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl ListsWindow {
    fn start_live_refresh(&mut self, cx: &mut Context<Self>) {
        let core = Arc::clone(&self.core);
        let runtime = Arc::clone(&self.runtime);
        let host = self.host.clone();
        let port = self.port;
        let (update_tx, mut update_rx) =
            tokio::sync::mpsc::unbounded_channel::<Result<Vec<VmixVideoListInput>, String>>();
        runtime.spawn(async move {
            loop {
                let refresh = core
                    .config
                    .connections()
                    .into_iter()
                    .find(|connection| connection.host == host)
                    .map(|connection| connection.auto_refresh)
                    .unwrap_or_default();
                if refresh.enabled {
                    tokio::time::sleep(Duration::from_millis(refresh.duration.max(100))).await;
                } else {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                }
                let result = core.connections.video_lists(&host, Some(port)).await;
                if update_tx.send(result).is_err() {
                    break;
                }
            }
        });
        cx.spawn(async move |this, cx| {
            while let Some(result) = update_rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    match result {
                        Ok(lists) => {
                            this.lists = lists;
                        }
                        Err(error) => this.message = Some(error),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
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
                            .child(self.i18n.tr("List Manager")),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(self.i18n.tr_args(
                                "{host}:{port} · {count} VideoLists",
                                &[
                                    ("host", self.host.clone()),
                                    ("port", self.port.to_string()),
                                    ("count", self.lists.len().to_string()),
                                ],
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
                                .child(self.i18n.tr("No VideoLists found.")),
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
                            .bg(p.glass)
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
                                        div().text_xs().text_color(p.muted_fg).child(
                                            self.i18n.tr_args(
                                                "#{number} · {count} items · selected {index}",
                                                &[
                                                    ("number", list.number.to_string()),
                                                    ("count", list.items.len().to_string()),
                                                    (
                                                        "index",
                                                        selected_index
                                                            .map(|value| (value + 1).to_string())
                                                            .unwrap_or_else(|| "-".to_string()),
                                                    ),
                                                ],
                                            ),
                                        ),
                                    ),
                            )
                            .child(div().flex().flex_col().gap_1().children(
                                items.iter().enumerate().map(|(item_index, item)| {
                                    let selected =
                                        item.selected || selected_index == Some(item_index as i32);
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
                                            this.select_item(list_number, item_index, cx);
                                            cx.notify();
                                        }))
                                        .child(format!("{}. {}", item_index + 1, item.title))
                                }),
                            ))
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
                            .as_deref()
                            .map(|message| friendly_error_text(&self.i18n, message))
                            .unwrap_or_else(|| self.i18n.tr("Select an item to update vMix.")),
                    ),
            )
    }
}

struct Shell {
    core: Arc<Core>,
    appearance_sub: Option<gpui_kit::Subscription>,
    runtime: Arc<tokio::runtime::Runtime>,
    tx: UnboundedSender<AppEvent>,
    nav: usize,
    statuses: Vec<VmixConnection>,
    selected_host: Option<String>,
    inputs: Vec<VmixInput>,
    connecting: Option<String>,
    confirm_remove_host: Option<String>,
    error: Option<String>,
    show_error_detail: bool,
    add_host: Entity<InputState>,
    add_port: Entity<InputState>,
    add_label: Entity<InputState>,
    label_edit: Entity<InputState>,
    editing_label_host: Option<String>,
    input_edit: Entity<InputState>,
    input_search: Entity<InputState>,
    input_sort_key: String,
    input_sort_asc: bool,
    editing_input_key: Option<String>,
    editing_inputs: HashMap<String, Entity<InputState>>,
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
    runtime_poll_pending: bool,
    seeker_focus: FocusHandle,
    shell_focus: FocusHandle,
    data_poll_pending: bool,
    selected_video_key: Option<String>,
    seek_frame: Entity<InputState>,
    mark_frame: Entity<InputState>,
    seek_slider: Entity<SliderState>,
    seek_slider_max: i64,
    _seek_subscription: gpui_kit::Subscription,
    seek_dragging: bool,
    last_scrub_seek: std::time::Instant,
    seek_hold: Option<(String, i64, std::time::Instant)>,
    seek_ms: Entity<InputState>,
    seek_preview_permille: Option<f32>,
    last_mark_in: Option<i64>,
    last_mark_out: Option<i64>,
    shortcut_defs: Vec<ShortcutDef>,
    custom_shortcut: Option<ShortcutDef>,
    shortcut_search: Entity<InputState>,
    shortcut_visible_limit: usize,
    shortcut_category: String,
    selected_shortcut: Option<String>,
    shortcut_params: Vec<ShortcutParam>,
    shortcut_input_search: Entity<InputState>,
    shortcut_manual_input: Entity<InputState>,
    shortcut_new_key: Entity<InputState>,
    shortcut_target_key: Option<String>,
    recent_shortcut_inputs: Vec<String>,
    shortcut_batch: bool,
    update_checking: bool,
    update_downloading: bool,
    update_status: Option<String>,
    update_url: Option<String>,
    update_download_url: Option<String>,
    update_download_checksum: Option<String>,
    update_signature_url: Option<String>,
    update_silent_install: bool,
    log_search: Entity<InputState>,
    log_level_filter: String,
    log_source_filter: String,
    log_follow: bool,
    log_visible_limit: usize,
    log_paused: bool,
    log_frozen: Vec<LogLine>,
    show_list_paths: bool,
    show_preset_paths: bool,
    logs_scroll: gpui_kit::UniformListScrollHandle,
    marking: bool,
    toast: Option<String>,
    toast_since: Option<std::time::Instant>,
    toast_seen: String,
    settings_ip: Entity<InputState>,
    settings_port: Entity<InputState>,
    settings_http_port: Entity<InputState>,
    settings_http_bind: Entity<InputState>,
    settings_theme: AppThemeMode,
    settings_density: UIDensity,
    settings_locale: String,
    settings_apply_pending: bool,
    i18n: I18n,
    show_add_connection: bool,
    show_shortcut_input_picker: bool,
    show_scan: bool,
    settings_tab: usize,
    show_donation: bool,
    list_windows: HashMap<i32, AnyWindowHandle>,
    lists_window: Option<AnyWindowHandle>,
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

        let settings = core.config.settings();
        let i18n = I18n::load(&settings.locale);
        let show_donation = core.config.should_show_donation_prompt();
        let add_host = cx.new(|cx| InputState::new(window, cx).placeholder("127.0.0.1"));
        let add_port = cx.new(|cx| InputState::new(window, cx).placeholder("8088"));
        let add_label =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.tr("Label (optional)")));
        let label_edit = cx.new(|cx| InputState::new(window, cx).placeholder(i18n.tr("New label")));
        let logging = core.config.logging_config();
        if logging.enabled && logging.save_to_file {
            let path = core.config.path().and_then(|path| {
                path.parent()
                    .map(|parent| parent.join("logs").join("vmix-utility.log"))
            });
            vmix_utility_core::logging::set_log_file(path);
        } else {
            vmix_utility_core::logging::set_log_file(None);
        }
        let input_edit =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.tr("New input name")));
        let input_search =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.tr("Search inputs")));
        let seek_frame = cx.new(|cx| InputState::new(window, cx).placeholder(i18n.tr("Frame")));
        let mark_frame = cx.new(|cx| InputState::new(window, cx).placeholder(i18n.tr("Frame")));
        let shortcut_search =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.tr("Search functions")));
        let shortcut_input_search =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.tr("Search inputs")));
        let shortcut_manual_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.tr("Input key / number")));
        let shortcut_new_key =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.tr("Parameter key")));
        let log_search =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.tr("Search logs")));
        let seek_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(1000.0)
                .step(1.0)
                .default_value(0.0)
        });
        let seek_subscription = Self::subscribe_seek_slider(&seek_slider, cx);
        let settings_ip = cx
            .new(|cx| InputState::new(window, cx).default_value(settings.default_vmix_ip.clone()));
        let settings_port = cx.new(|cx| {
            InputState::new(window, cx).default_value(settings.default_vmix_port.to_string())
        });
        let settings_http_port = cx.new(|cx| {
            InputState::new(window, cx).default_value(settings.http_server_port.to_string())
        });
        let settings_http_bind = cx
            .new(|cx| InputState::new(window, cx).default_value(settings.http_server_bind.clone()));
        let blank_count = cx.new(|cx| InputState::new(window, cx).default_value("1"));

        let mut rx = rx;
        cx.spawn(async move |this, cx| {
            while let Some(event) = rx.recv().await {
                let _ = this.update(cx, |this, cx| match event {
                    AppEvent::CheckUpdates => {
                        this.handle_event(AppEvent::CheckUpdates);
                        cx.notify();
                    }
                    AppEvent::ShowWindow => focus_existing_window(),
                    AppEvent::QuitApp => cx.quit(),
                    AppEvent::Tick => {
                        let had_toast = this.toast.is_some();
                        let logs_visible = this.nav == PAGE_LOGS;
                        this.handle_event(AppEvent::Tick);
                        if had_toast || this.toast.is_some() || logs_visible {
                            cx.notify();
                        }
                    }
                    AppEvent::Statuses(_) => {
                        let before_statuses = this.statuses.clone();
                        let before_host = this.selected_host.clone();
                        this.handle_event(event);
                        if this.statuses != before_statuses || this.selected_host != before_host {
                            cx.notify();
                        }
                    }
                    AppEvent::Inputs { .. } => {
                        let before_inputs = this.inputs.clone();
                        let before_error = this.error.clone();
                        let before_target = this.shortcut_target_key.clone();
                        this.handle_event(event);
                        if this.inputs != before_inputs
                            || this.error != before_error
                            || this.shortcut_target_key != before_target
                        {
                            cx.notify();
                        }
                    }
                    AppEvent::VideoLists { .. } => {
                        let before_lists = this.video_lists.clone();
                        let before_error = this.error.clone();
                        let before_loading = this.video_lists_loading;
                        this.handle_event(event);
                        if this.video_lists != before_lists
                            || this.error != before_error
                            || this.video_lists_loading != before_loading
                        {
                            cx.notify();
                        }
                    }
                    event => {
                        this.handle_event(event);
                        cx.notify();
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
                    settings.multiviewer_enabled,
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
            let result = vmix_utility_core::updater::check(env!("CARGO_PKG_VERSION")).await;
            let _ = update_tx.send(AppEvent::UpdateChecked(result));
        });

        let tick_tx = tx.clone();
        let tick_runtime = Arc::clone(&runtime);
        tick_runtime.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(500)).await;
                if tick_tx.send(AppEvent::Tick).is_err() {
                    break;
                }
            }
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

        let mut shell = Self {
            core,
            appearance_sub: None,
            runtime,
            tx,
            nav: PAGE_CONNECTIONS,
            statuses: Vec::new(),
            selected_host,
            inputs: Vec::new(),
            connecting: None,
            confirm_remove_host: None,
            error: None,
            show_error_detail: false,
            add_host,
            add_port,
            add_label,
            label_edit,
            editing_label_host: None,
            input_edit,
            input_search,
            input_sort_key: "number".to_string(),
            input_sort_asc: true,
            editing_input_key: None,
            editing_inputs: HashMap::new(),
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
            runtime_poll_pending: false,
            seeker_focus: cx.focus_handle().tab_stop(true),
            shell_focus: cx.focus_handle().tab_stop(true),
            data_poll_pending: false,
            selected_video_key: None,
            seek_frame,
            mark_frame,
            seek_slider,
            seek_slider_max: 0,
            _seek_subscription: seek_subscription,
            seek_dragging: false,
            last_scrub_seek: std::time::Instant::now(),
            seek_hold: None,
            seek_ms: cx.new(|cx| InputState::new(window, cx).placeholder("ms")),
            seek_preview_permille: None,
            last_mark_in: None,
            last_mark_out: None,
            shortcut_defs: load_shortcut_defs(),
            custom_shortcut: None,
            shortcut_search,
            shortcut_visible_limit: 60,
            shortcut_category: "all".to_string(),
            selected_shortcut: Some("PreviewInput".to_string()),
            shortcut_params: Vec::new(),
            shortcut_input_search,
            shortcut_manual_input,
            shortcut_new_key,
            shortcut_target_key: None,
            recent_shortcut_inputs: Vec::new(),
            shortcut_batch: false,
            update_checking: false,
            update_downloading: false,
            update_status: None,
            update_url: None,
            update_download_url: None,
            update_download_checksum: None,
            update_signature_url: None,
            update_silent_install: false,
            log_search,
            log_level_filter: "all".to_string(),
            log_source_filter: "all".to_string(),
            log_follow: true,
            log_visible_limit: 200,
            log_paused: false,
            log_frozen: Vec::new(),
            show_list_paths: false,
            show_preset_paths: false,
            logs_scroll: gpui_kit::UniformListScrollHandle::new(),
            marking: false,
            toast: None,
            toast_since: None,
            toast_seen: String::new(),
            settings_ip,
            settings_port,
            settings_http_port,
            settings_http_bind,
            settings_theme: settings.theme.clone(),
            settings_density: settings.ui_density.clone(),
            settings_locale: if settings.locale.is_empty() {
                "system".to_string()
            } else {
                settings.locale.clone()
            },
            settings_apply_pending: false,
            i18n,
            show_add_connection: false,
            show_shortcut_input_picker: false,
            show_scan: false,
            settings_tab: 0,
            show_donation,
            list_windows: HashMap::new(),
            lists_window: None,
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
        };
        shell.appearance_sub = Some(cx.observe_window_appearance(window, |this, _window, cx| {
            if this.core.config.settings().theme == AppThemeMode::Auto {
                let mode = if matches!(cx.window_appearance(), WindowAppearance::Dark) {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                };
                Theme::change(mode, None, cx);
                cx.notify();
            }
        }));
        shell
    }

    fn handle_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::Statuses(statuses) => {
                self.statuses = statuses;
                let selected_status = self
                    .selected_host
                    .as_ref()
                    .and_then(|host| self.statuses.iter().find(|status| &status.host == host));
                let selected_connected = selected_status
                    .map(|status| status.status == "Connected")
                    .unwrap_or(false);
                let has_connected = self
                    .statuses
                    .iter()
                    .any(|status| status.status == "Connected");
                if selected_status.is_none() || (!selected_connected && has_connected) {
                    let next = self
                        .statuses
                        .iter()
                        .find(|status| status.status == "Connected")
                        .or_else(|| self.statuses.first())
                        .map(|status| status.host.clone());
                    if next != self.selected_host {
                        self.selected_host = next;
                        self.inputs.clear();
                        self.video_lists.clear();
                        self.vmix_runtime = None;
                        self.selected_video_key = None;
                        self.shortcut_target_key = None;
                        self.load_inputs();
                        if self.nav == PAGE_LISTS {
                            self.load_video_lists();
                        }
                    }
                }
                if self.nav == PAGE_SEEKER {
                    self.load_runtime();
                }
                self.schedule_data_poll();
            }
            AppEvent::Connected(result) => {
                self.connecting = None;
                self.confirm_remove_host = None;
                match result {
                    Ok(connection) => {
                        self.show_add_connection = false;
                        self.selected_host = Some(connection.host.clone());
                        self.inputs.clear();
                        self.video_lists.clear();
                        self.runtime_poll_pending = false;
                        self.data_poll_pending = false;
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
                        if self.nav == PAGE_LISTS {
                            self.load_video_lists();
                        }
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            AppEvent::Disconnected(result) => {
                self.connecting = None;
                self.confirm_remove_host = None;
                match result {
                    Ok(()) => {
                        if let Some(host) = self.selected_host.clone() {
                            self.statuses.retain(|status| status.host != host);
                            self.inputs.clear();
                            self.video_lists.clear();
                            self.vmix_runtime = None;
                            self.selected_video_key = None;
                        }
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            AppEvent::Inputs { host, result } => {
                self.data_poll_pending = false;
                if self.selected_host.as_ref() == Some(&host) {
                    match result {
                        Ok(inputs) => {
                            self.inputs = inputs;
                            self.editing_inputs
                                .retain(|key, _| self.inputs.iter().any(|input| &input.key == key));
                            if let Some(key) = self.shortcut_target_key.clone() {
                                let is_special = matches!(
                                    key.as_str(),
                                    "0" | "-1" | "Dynamic1" | "Dynamic2" | "Dynamic3" | "Dynamic4"
                                );
                                if !is_special && !self.inputs.iter().any(|input| input.key == key)
                                {
                                    self.shortcut_target_key =
                                        self.inputs.first().map(|input| input.key.clone());
                                }
                            }
                        }
                        Err(error) => self.error = Some(error),
                    }
                }
                self.schedule_data_poll();
            }
            AppEvent::Interfaces(interfaces) => {
                if self.selected_interface.is_none() {
                    self.selected_interface =
                        interfaces.first().map(|interface| interface.name.clone());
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
                self.data_poll_pending = false;
                self.video_lists_loading = false;
                if self.selected_host.as_ref() == Some(&host) {
                    match result {
                        Ok(lists) => {
                            self.video_lists = lists;
                        }
                        Err(error) => self.error = Some(error),
                    }
                }
                self.schedule_data_poll();
            }
            AppEvent::Runtime(result) => {
                self.runtime_poll_pending = false;
                match result {
                    Ok(runtime) => {
                        let valid = self
                            .selected_video_key
                            .as_ref()
                            .map(|key| runtime.videos.iter().any(|video| &video.key == key))
                            .unwrap_or(false);
                        if !valid {
                            self.selected_video_key =
                                runtime.videos.first().map(|video| video.key.clone());
                        }
                        let mut runtime = runtime;
                        if let Some((key, position, until)) = self.seek_hold.clone() {
                            if std::time::Instant::now() < until {
                                if let Some(video) =
                                    runtime.videos.iter_mut().find(|video| video.key == key)
                                {
                                    video.position_ms = position;
                                }
                            } else {
                                self.seek_hold = None;
                            }
                        }
                        self.vmix_runtime = Some(runtime);
                    }
                    Err(error) => self.error = Some(error),
                }
                self.schedule_runtime_poll();
            }
            AppEvent::ServerStatus(result) => match result {
                Ok(status) => {
                    self.http_status = Some(status);
                    if self.settings_apply_pending {
                        self.settings_apply_pending = false;
                        self.toast = Some(self.tr("Settings saved"));
                    }
                }
                Err(error) => {
                    self.settings_apply_pending = false;
                    self.error = Some(error);
                }
            },
            AppEvent::Marked(result) => {
                self.marking = false;
                match result {
                    Ok(mark) => {
                        let label = if mark.kind == "in" { "In" } else { "Out" };
                        if mark.kind == "in" {
                            self.last_mark_in = Some(mark.actual_ms);
                        } else {
                            self.last_mark_out = Some(mark.actual_ms);
                        }
                        self.toast = Some(self.tr_args(
                            "Mark {label}: frame {frame} ({ms} ms)",
                            &[
                                ("label", label.to_string()),
                                ("frame", mark.actual_frame.to_string()),
                                ("ms", mark.actual_ms.to_string()),
                            ],
                        ));
                        self.load_runtime();
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            AppEvent::CheckUpdates => self.check_updates(),
            AppEvent::ShowWindow => focus_existing_window(),
            AppEvent::Tick => {
                if let Some(toast) = self.toast.clone() {
                    let now = std::time::Instant::now();
                    if self.toast_seen != toast || self.toast_since.is_none() {
                        self.toast_seen = toast;
                        self.toast_since = Some(now);
                    } else if self
                        .toast_since
                        .map(|since| now.duration_since(since) >= Duration::from_secs(3))
                        .unwrap_or(false)
                    {
                        self.toast = None;
                        self.toast_since = None;
                        self.toast_seen.clear();
                    }
                } else {
                    self.toast_since = None;
                    self.toast_seen.clear();
                }
            }
            AppEvent::QuitApp => {}
            AppEvent::ExportLogs { path, text } => {
                if let Some(path) = path {
                    match std::fs::write(&path, text) {
                        Ok(()) => {
                            self.toast = Some(self.tr("Logs exported"));
                            self.error = None;
                        }
                        Err(error) => {
                            self.error = Some(self.tr_args(
                                "Log export failed: {error}",
                                &[("error", error.to_string())],
                            ));
                        }
                    }
                }
            }
            AppEvent::ShortcutSent(result) => match result {
                Ok(()) => {
                    self.toast = Some(self.tr("Command sent"));
                    self.error = None;
                }
                Err(error) => {
                    self.error = Some(self.tr_args("Send failed: {error}", &[("error", error)]));
                }
            },
            AppEvent::UpdateDownloaded(result) => {
                self.update_downloading = false;
                match result {
                    Ok(path) => {
                        if self.update_silent_install {
                            let mut command =
                                if path.extension().and_then(|extension| extension.to_str())
                                    == Some("msi")
                                {
                                    let mut command = std::process::Command::new("msiexec");
                                    command.arg("/i").arg(&path).arg("/qn");
                                    command
                                } else {
                                    let mut command = std::process::Command::new(&path);
                                    command.arg("/S");
                                    command
                                };
                            match command.spawn() {
                                Ok(_) => {
                                    let _ = self.tx.send(AppEvent::QuitApp);
                                }
                                Err(error) => {
                                    self.error = Some(self.tr_args(
                                        "Update download failed: {error}",
                                        &[("error", error.to_string())],
                                    ));
                                }
                            }
                        } else {
                            match open::that(&path) {
                                Ok(()) => {
                                    self.toast = Some(self.tr("Installer launched"));
                                    self.error = None;
                                }
                                Err(error) => {
                                    self.error = Some(self.tr_args(
                                        "Update download failed: {error}",
                                        &[("error", error.to_string())],
                                    ));
                                }
                            }
                        }
                    }
                    Err(error) => {
                        self.error = Some(
                            self.tr_args("Update download failed: {error}", &[("error", error)]),
                        );
                    }
                }
            }
            AppEvent::UpdateChecked(result) => {
                self.update_checking = false;
                match result {
                    Ok(info) => {
                        if info.available {
                            self.update_status = Some(self.tr_args(
                                "v{version} is available.",
                                &[("version", info.latest.clone())],
                            ));
                            self.toast = Some(self.tr_args(
                                "Update available: {version}",
                                &[("version", info.latest.clone())],
                            ));
                            self.update_url = Some(info.url);
                            self.update_download_url = info.download_url;
                            self.update_download_checksum = info.download_checksum;
                            self.update_signature_url = info.download_signature_url;
                        } else {
                            self.update_status = Some(self.tr_args(
                                "Latest version (v{version}).",
                                &[("version", info.current.clone())],
                            ));
                            self.update_url = None;
                            self.update_download_url = None;
                            self.update_download_checksum = None;
                            self.update_signature_url = None;
                        }
                    }
                    Err(error) => {
                        self.update_status =
                            Some(self.tr_args("Check failed: {error}", &[("error", error)]));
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
        if let Some(handle) = self.list_windows.get(&list.number).copied() {
            if cx
                .update_window(handle, |_, window, _| window.activate_window())
                .is_ok()
            {
                return;
            }
            self.list_windows.remove(&list.number);
        }
        let (host, port) = self.shortcut_endpoint();
        let list_number = list.number;
        let core = Arc::clone(&self.core);
        let runtime = Arc::clone(&self.runtime);
        let title = list.title.clone();
        let i18n = self.i18n.clone();
        let result = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(820.), px(620.)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some(format!("{} - {}", self.tr("VideoList"), title).into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            cx,
            move |_window, cx| {
                cx.new(|cx| {
                    let mut window = ListWindow {
                        i18n: i18n.clone(),
                        core,
                        runtime,
                        host,
                        port,
                        list,
                        selected: None,
                        message: None,
                    };
                    window.start_live_refresh(cx);
                    window
                })
            },
        );
        match result {
            Ok((handle, _view)) => {
                self.list_windows.insert(list_number, handle);
            }
            Err(error) => {
                self.error = Some(self.tr_args(
                    "Could not open VideoList window: {error}",
                    &[("error", error.to_string())],
                ));
            }
        }
    }

    fn open_lists_window(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.lists_window {
            if cx
                .update_window(handle, |_, window, _| window.activate_window())
                .is_ok()
            {
                return;
            }
            self.lists_window = None;
        }
        let (host, port) = self.shortcut_endpoint();
        let core = Arc::clone(&self.core);
        let runtime = Arc::clone(&self.runtime);
        let lists = self.video_lists.clone();
        let i18n = self.i18n.clone();
        let result = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(900.), px(700.)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some(self.tr("List Manager").into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            cx,
            move |_window, cx| {
                cx.new(|cx| {
                    let mut window = ListsWindow {
                        i18n: i18n.clone(),
                        core,
                        runtime,
                        host,
                        port,
                        lists,
                        message: None,
                    };
                    window.start_live_refresh(cx);
                    window
                })
            },
        );
        if let Err(error) = result {
            self.error = Some(self.tr_args(
                "Could not open List Manager window: {error}",
                &[("error", error.to_string())],
            ));
        }
    }

    fn selected_port(&self) -> u16 {
        self.selected_host
            .as_ref()
            .and_then(|host| self.statuses.iter().find(|status| &status.host == host))
            .map(|status| status.port)
            .unwrap_or(8088)
    }

    fn switch_host(&mut self, host: String, cx: &mut Context<Self>) {
        if self.selected_host.as_deref() == Some(host.as_str()) {
            return;
        }
        self.selected_host = Some(host);
        self.inputs.clear();
        self.video_lists.clear();
        self.vmix_runtime = None;
        self.selected_video_key = None;
        self.shortcut_target_key = None;
        self.editing_inputs.clear();
        self.load_inputs();
        if self.nav == PAGE_LISTS {
            self.load_video_lists();
        }
        if self.nav == PAGE_SEEKER {
            self.load_runtime();
        }
        cx.notify();
    }

    fn connection_selector(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        div()
            .flex()
            .items_center()
            .gap_1()
            .children(self.statuses.iter().map(|status| {
                let host = status.host.clone();
                let selected = self.selected_host.as_deref() == Some(status.host.as_str());
                let online = status.status == "Connected";
                let label = if status.label.is_empty() {
                    status.host.clone()
                } else {
                    status.label.clone()
                };
                div()
                    .id(format!("host-select-{host}-{}", status.port))
                    .max_w(px(170.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(if selected { p.accent } else { p.border })
                    .bg(if selected { p.selection } else { p.muted_bg })
                    .text_xs()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .truncate()
                    .cursor_pointer()
                    .when(!selected, |this| this.hover(move |style| style.bg(p.hover)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.switch_host(host.clone(), cx);
                    }))
                    .child(div().size_2().rounded_full().bg(if online {
                        p.success
                    } else {
                        p.danger
                    }))
                    .child(label)
            }))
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
        let host = self.add_host.read(cx).value().trim().to_string();
        if host.is_empty() {
            self.error = Some(self.tr("Host is required."));
            return;
        }
        let port_text = self.add_port.read(cx).value().trim().to_string();
        let Ok(port) = port_text.parse::<u16>() else {
            self.error = Some(self.tr_args("Invalid port: {value}", &[("value", port_text)]));
            return;
        };
        if port == 0 {
            self.error =
                Some(self.tr_args("Invalid port: {value}", &[("value", port.to_string())]));
            return;
        }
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

    fn rename_input_to(&mut self, host: String, port: u16, key: String, name: String) {
        if name.is_empty() {
            return;
        }
        let toast = self.tr("Input renamed");
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match core.rename_input(&host, Some(port), &key, &name).await {
                Ok(()) => match core.connections.inputs(&host, Some(port)).await {
                    Ok(inputs) => {
                        let _ = tx.send(AppEvent::Inputs {
                            host,
                            result: Ok(inputs),
                        });
                        let _ = tx.send(AppEvent::Toast(toast.clone()));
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
                        let _ = tx.send(AppEvent::Inputs {
                            host,
                            result: Ok(inputs),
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
        self.editing_input_key = None;
    }

    fn remove_input(&mut self, host: String, port: u16, key: String) {
        self.deleting_input_key = None;
        let toast = self.tr("Input deleted");
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match core.remove_input(&host, Some(port), &key).await {
                Ok(()) => match core.connections.inputs(&host, Some(port)).await {
                    Ok(inputs) => {
                        let _ = tx.send(AppEvent::Inputs {
                            host,
                            result: Ok(inputs),
                        });
                        let _ = tx.send(AppEvent::Toast(toast.clone()));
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

    fn select_video_item(&mut self, host: String, port: u16, input_number: i32, item_index: i32) {
        let item = self
            .video_lists
            .iter()
            .find(|list| list.number == input_number)
            .and_then(|list| list.items.get(item_index.max(0) as usize));
        if let Some(item) = item {
            if !item.enabled {
                self.error =
                    Some(self.tr_args("{title} is disabled", &[("title", item.title.clone())]));
                return;
            }
        }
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
            self.error = Some(self.tr("No network interface is selected."));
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

    fn schedule_data_poll(&mut self) {
        if self.data_poll_pending {
            return;
        }
        let Some(host) = self.selected_host.clone() else {
            return;
        };
        let interval = self
            .auto_refresh
            .get(&host)
            .map(|config| {
                if config.enabled {
                    config.duration.max(50)
                } else {
                    0
                }
            })
            .unwrap_or(0);
        if interval == 0 {
            return;
        }
        let fetch_lists = self.nav == PAGE_LISTS;
        if !fetch_lists
            && self.nav != PAGE_INPUTS
            && self.nav != PAGE_SHORTCUT
            && self.nav != PAGE_BLANK
            && self.nav != PAGE_MULTIVIEW
        {
            return;
        }
        let port = self.selected_port();
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.data_poll_pending = true;
        self.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(interval)).await;
            if fetch_lists {
                let result = core.connections.video_lists(&host, Some(port)).await;
                let _ = tx.send(AppEvent::VideoLists { host, result });
            } else {
                let result = core.connections.inputs(&host, Some(port)).await;
                let _ = tx.send(AppEvent::Inputs { host, result });
            }
        });
    }

    fn schedule_runtime_poll(&mut self) {
        if self.nav != PAGE_SEEKER || self.runtime_poll_pending {
            return;
        }
        let Some(host) = self.selected_host.clone() else {
            return;
        };
        let port = self.selected_port();
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime_poll_pending = true;
        self.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(400)).await;
            let result = core.connections.runtime_state(&host, Some(port)).await;
            let _ = tx.send(AppEvent::Runtime(result));
        });
    }

    fn load_runtime(&self) {
        if self.runtime_poll_pending {
            return;
        }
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

    fn subscribe_seek_slider(
        slider: &Entity<SliderState>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Subscription {
        cx.subscribe(
            slider,
            |this, _emitter, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    this.seek_dragging = true;
                    this.seek_preview_permille = Some(value.end());
                    if this.last_scrub_seek.elapsed() >= Duration::from_millis(120) {
                        if let Some(video) = this.selected_video() {
                            let target = (video.duration_ms as f32 * value.end().clamp(0.0, 1000.0)
                                / 1000.0)
                                .round() as i64;
                            this.last_scrub_seek = std::time::Instant::now();
                            this.seek_to_ms(target);
                        }
                    }
                    cx.notify();
                }
                SliderEvent::Release(value) => {
                    this.seek_dragging = false;
                    let permille = value.end().clamp(0.0, 1000.0);
                    if let Some(video) = this.selected_video() {
                        let target = (video.duration_ms as f32 * permille / 1000.0).round() as i64;
                        this.seek_to_ms(target);
                    }
                    this.seek_preview_permille = None;
                    cx.notify();
                }
            },
        )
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
        self.seek_hold = Some((
            key.clone(),
            target,
            std::time::Instant::now() + Duration::from_millis(1600),
        ));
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

    fn step_frames(&mut self, delta: i64) {
        let Some(host) = self.selected_host.clone() else {
            return;
        };
        let Some(key) = self.selected_video_key.clone() else {
            return;
        };
        let port = self.selected_port();
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match core.micro_step(&host, Some(port), &key, delta).await {
                Ok(()) => {
                    tokio::time::sleep(Duration::from_millis(140)).await;
                    let runtime = core.connections.runtime_state(&host, Some(port)).await;
                    let _ = tx.send(AppEvent::Runtime(runtime));
                }
                Err(error) => {
                    let _ = tx.send(AppEvent::Error(error));
                }
            }
        });
    }

    fn seek_to_frame(&mut self, cx: &mut Context<Self>) {
        let text = self.seek_frame.read(cx).value().trim().to_string();
        let frame = if text.is_empty() {
            self.selected_video()
                .map(|video| millis_to_frame(video.position_ms, NOMINAL_FRAME_RATE))
                .unwrap_or(0)
        } else {
            let Ok(frame) = text.parse::<i64>() else {
                self.error = Some(self.tr("Enter a valid frame number."));
                return;
            };
            frame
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
        let frame = if text.is_empty() {
            self.selected_video()
                .map(|video| millis_to_frame(video.position_ms, NOMINAL_FRAME_RATE))
                .unwrap_or(0)
        } else {
            let Ok(frame) = text.parse::<i64>() else {
                self.error = Some(self.tr("Enter a valid frame number."));
                return;
            };
            frame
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
        let reset_message = self.tr("Marks reset");
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match core.reset_marks(&host, Some(port), &key).await {
                Ok(()) => {
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    let runtime = core.connections.runtime_state(&host, Some(port)).await;
                    let _ = tx.send(AppEvent::Runtime(runtime));
                    let _ = tx.send(AppEvent::Toast(reset_message.clone()));
                }
                Err(error) => {
                    let _ = tx.send(AppEvent::Error(error));
                }
            }
        });
    }

    fn save_settings(&mut self, cx: &mut Context<Self>) {
        let ip = self.settings_ip.read(cx).value().trim().to_string();
        if ip.is_empty() {
            self.error = Some(self.tr("IP address is required."));
            return;
        }
        if ip.parse::<std::net::IpAddr>().is_err() {
            self.error =
                Some(self.tr_args("Invalid IP address: {value}", &[("value", ip.clone())]));
            return;
        }
        let port_text = self.settings_port.read(cx).value().trim().to_string();
        let Ok(port) = port_text.parse::<u16>() else {
            self.error = Some(self.tr_args("Invalid port: {value}", &[("value", port_text)]));
            return;
        };
        if port == 0 {
            self.error =
                Some(self.tr_args("Invalid port: {value}", &[("value", port.to_string())]));
            return;
        }
        let http_port_text = self.settings_http_port.read(cx).value().trim().to_string();
        let Ok(http_port) = http_port_text.parse::<u16>() else {
            self.error = Some(self.tr_args("Invalid port: {value}", &[("value", http_port_text)]));
            return;
        };
        if !(1024..=65535).contains(&http_port) {
            self.error = Some(self.tr("HTTP port must be between 1024 and 65535."));
            return;
        }
        let bind = self.settings_http_bind.read(cx).value().trim().to_string();
        let bind = if bind.is_empty() {
            "0.0.0.0".to_string()
        } else {
            bind
        };
        if bind.parse::<std::net::IpAddr>().is_err() {
            self.error =
                Some(self.tr_args("Invalid bind address: {value}", &[("value", bind.clone())]));
            return;
        }

        let settings = AppSettings {
            default_vmix_ip: ip,
            default_vmix_port: port,
            theme: self.settings_theme.clone(),
            ui_density: self.settings_density.clone(),
            locale: if self.settings_locale == "system" {
                String::new()
            } else {
                self.settings_locale.clone()
            },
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
        self.core.config.set_logging_config(logging.clone());
        if logging.enabled && logging.save_to_file {
            let path = self.core.config.path().and_then(|path| {
                path.parent()
                    .map(|parent| parent.join("logs").join("vmix-utility.log"))
            });
            vmix_utility_core::logging::set_log_file(path);
        } else {
            vmix_utility_core::logging::set_log_file(None);
        }
        if let Err(error) = self.core.config.save() {
            self.error = Some(error);
            return;
        }

        let gpui_mode = match settings.theme {
            AppThemeMode::Light => ThemeMode::Light,
            AppThemeMode::Dark => ThemeMode::Dark,
            AppThemeMode::Auto => {
                if matches!(cx.window_appearance(), WindowAppearance::Dark) {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                }
            }
        };
        Theme::change(gpui_mode, None, cx);

        let server_enabled = settings.http_server_enabled;
        let server_port = settings.http_server_port;
        let server_bind = settings.http_server_bind.clone();
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.settings_apply_pending = true;
        self.runtime.spawn(async move {
            let result = core
                .apply_server_settings(
                    server_enabled,
                    server_port,
                    &server_bind,
                    settings.multiviewer_enabled,
                )
                .await;
            let _ = tx.send(AppEvent::ServerStatus(result));
        });

        self.error = None;
    }

    fn open_url(&mut self, url: &str) {
        if let Err(error) = open::that(url) {
            self.error = Some(error.to_string());
        }
    }

    fn open_logs_directory(&mut self) {
        let Some(path) = self
            .core
            .config
            .path()
            .and_then(|path| path.parent().map(|parent| parent.join("logs")))
        else {
            self.error = Some(self.tr("Log directory is not available."));
            return;
        };
        let _ = std::fs::create_dir_all(&path);
        if let Err(error) = open::that(path) {
            self.error = Some(error.to_string());
        }
    }

    fn generate_blanks(&mut self, cx: &mut Context<Self>) {
        if self.blank_generating {
            return;
        }
        let count = self
            .blank_count
            .read(cx)
            .value()
            .trim()
            .parse::<usize>()
            .unwrap_or(0);
        let max = MAX_TOTAL_INPUTS.saturating_sub(self.inputs.len());
        if count < 1 || count > max {
            self.error = Some(self.tr_args(
                "Blank count must be between 1 and {max}.",
                &[("max", max.to_string())],
            ));
            return;
        }
        self.blank_confirm = true;
        self.toast = None;
        self.error = None;
    }

    fn confirm_blanks(&mut self, cx: &mut Context<Self>) {
        if self.blank_generating {
            return;
        }
        let Some(host) = self.selected_host.clone() else {
            self.error = Some(self.tr("Select a connection."));
            return;
        };
        let count = self
            .blank_count
            .read(cx)
            .value()
            .trim()
            .parse::<usize>()
            .unwrap_or(0);
        let max = MAX_TOTAL_INPUTS.saturating_sub(self.inputs.len());
        if count < 1 || count > max {
            self.blank_confirm = false;
            self.error = Some(self.tr_args(
                "Blank count must be between 1 and {max}.",
                &[("max", max.to_string())],
            ));
            return;
        }
        let port = self.selected_port();
        let transparent = self.blank_transparent;
        let success_message = self.tr_args(
            "{count} Blank inputs created",
            &[("count", count.to_string())],
        );
        self.blank_confirm = false;
        self.blank_generating = true;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let value = if transparent {
                "Colour|Transparent"
            } else {
                "Colour|Black"
            };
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
                    let _ = tx.send(AppEvent::Toast(success_message.clone()));
                }
                Err(error) => {
                    let _ = tx.send(AppEvent::Error(error));
                }
            }
        });
    }

    fn nav_label(&self, index: usize) -> String {
        self.i18n.tr(NAV_KEYS[index])
    }

    fn tr(&self, key: &str) -> String {
        self.i18n.tr(key)
    }

    fn tr_args(&self, key: &str, args: &[(&str, String)]) -> String {
        self.i18n.tr_args(key, args)
    }

    fn friendly_error(&self, raw: &str) -> String {
        friendly_error_text(&self.i18n, raw)
    }

    fn page_header(
        &self,
        title: String,
        description: String,
        actions: impl IntoElement,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_start()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_sm()
                            .opacity(0.7)
                            .overflow_hidden()
                            .child(description),
                    ),
            )
            .child(div().flex().flex_wrap().justify_end().child(actions))
    }

    fn set_locale(&mut self, code: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_locale = code.to_string();
        self.i18n.set_locale(code);
        let t = self.i18n.clone();
        let placeholders = [
            (&self.input_search, t.tr("Search inputs")),
            (&self.shortcut_search, t.tr("Search functions")),
            (&self.shortcut_input_search, t.tr("Search inputs")),
            (&self.shortcut_manual_input, t.tr("Input key / number")),
            (&self.shortcut_new_key, t.tr("Parameter key")),
            (&self.log_search, t.tr("Search logs")),
            (&self.add_label, t.tr("Label (optional)")),
            (&self.label_edit, t.tr("New label")),
            (&self.input_edit, t.tr("New input name")),
            (&self.seek_frame, t.tr("Frame")),
            (&self.mark_frame, t.tr("Frame")),
        ];
        for (state, placeholder) in placeholders {
            state.update(cx, |state, cx| {
                state.set_placeholder(placeholder, window, cx);
            });
        }
        let value_placeholder = t.tr("Value");
        for param in &self.shortcut_params {
            param.value.update(cx, |state, cx| {
                state.set_placeholder(value_placeholder.clone(), window, cx);
            });
        }
        cx.notify();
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
        let existing: HashMap<String, (Entity<InputState>, i8)> = self
            .shortcut_params
            .iter()
            .map(|param| (param.key.clone(), (param.value.clone(), param.operator)))
            .collect();
        let value_placeholder = self.tr("Value");
        self.shortcut_params = def
            .parameters
            .clone()
            .unwrap_or_default()
            .iter()
            .filter(|key| key.as_str() != "Input")
            .map(|key| {
                if let Some((value, operator)) = existing.get(key) {
                    ShortcutParam {
                        key: key.clone(),
                        value: value.clone(),
                        operator: *operator,
                    }
                } else {
                    let value = cx.new(|cx| {
                        InputState::new(window, cx).placeholder(value_placeholder.clone())
                    });
                    ShortcutParam {
                        key: key.clone(),
                        value,
                        operator: 0,
                    }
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
            .or_else(|| {
                self.custom_shortcut
                    .as_ref()
                    .filter(|definition| &definition.name == name)
            })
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

    fn open_shortcut_input_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_shortcut_input_picker = true;
        let handle = self.shortcut_input_search.read(cx).focus_handle(cx);
        handle.focus(window, cx);
        cx.notify();
    }

    fn choose_shortcut_input(&mut self, key: String, cx: &mut Context<Self>) {
        self.shortcut_target_key = Some(key.clone());
        self.recent_shortcut_inputs.retain(|recent| recent != &key);
        self.recent_shortcut_inputs.insert(0, key);
        self.recent_shortcut_inputs.truncate(4);
        self.show_shortcut_input_picker = false;
        cx.notify();
    }

    fn shortcut_needs_input(&self) -> bool {
        self.current_shortcut()
            .and_then(|definition| definition.parameters.as_deref())
            .map(|parameters| parameters.iter().any(|parameter| parameter == "Input"))
            .unwrap_or(false)
    }

    fn shortcut_target(&self) -> Option<&VmixInput> {
        let key = self.shortcut_target_key.as_deref()?;
        self.inputs.iter().find(|input| input.key == key)
    }

    fn shortcut_target_display(&self) -> Option<(String, String)> {
        let key = self.shortcut_target_key.as_deref()?;
        if let Some(input) = self.inputs.iter().find(|input| input.key == key) {
            return Some((
                format!("#{} {}", input.number, input.title),
                key.to_string(),
            ));
        }
        let title = match key {
            "0" => format!("{} (0)", self.tr("Preview")),
            "-1" => format!("{} (-1)", self.tr("Program")),
            "Dynamic1" | "Dynamic2" | "Dynamic3" | "Dynamic4" => key.to_string(),
            _ => key.to_string(),
        };
        Some((title, key.to_string()))
    }

    fn shortcut_url(&self, cx: &Context<Self>) -> String {
        if self.shortcut_needs_input() {
            if let Some(key) = self.shortcut_target_key.as_deref() {
                return self.shortcut_url_for_input(cx, key);
            }
        }
        self.shortcut_url_without_input(cx)
    }

    fn shortcut_url_without_input(&self, cx: &Context<Self>) -> String {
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
        if !has_input && self.shortcut_needs_input() {
            url.push_str(&format!("&Input={}", urlencoding::encode(input_key)));
        }
        url
    }

    fn shortcut_script(&self, cx: &Context<Self>) -> String {
        let Some(def) = self.current_shortcut() else {
            return String::new();
        };
        let mut script = format!("Function={}", def.name);
        if self.shortcut_needs_input() {
            if let Some(key) = self.shortcut_target_key.as_deref() {
                script.push_str(&format!("&Input={key}"));
            }
        }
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
            self.error = Some(self.tr("Nothing to copy."));
            return;
        }
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
        self.toast = Some(self.tr("Copied to clipboard"));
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
            .shortcut_target_key
            .clone()
            .or_else(|| {
                self.shortcut_params
                    .iter()
                    .find(|param| param.key == "Input")
                    .map(|param| param.value.read(cx).value().trim().to_string())
            })
            .unwrap_or_default();
        if key.is_empty() {
            self.error = Some(self.tr("Enter an Input key before opening Tally."));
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

    fn shortcut_suggestions(&self, key: &str) -> Vec<(String, String)> {
        match key {
            "Mix" => (1..=15)
                .map(|value| (value.to_string(), format!("Mix {}", value + 1)))
                .collect(),
            "Duration" => [500, 1000, 1500, 2000, 3000, 5000, 10000]
                .iter()
                .map(|value| (value.to_string(), format!("{value} ms")))
                .collect(),
            _ => Vec::new(),
        }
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
            .px_1()
            .py_1()
            .text_xs()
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
            .child(self.tr(label))
    }

    fn render_shortcuts(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let query = self.shortcut_search.read(cx).value().to_lowercase();
        let filtered: Vec<&ShortcutDef> = self
            .shortcut_defs
            .iter()
            .filter(|definition| {
                let category_ok = self.shortcut_category == "all"
                    || shortcut_category(&definition.name) == self.shortcut_category;
                category_ok
                    && (query.is_empty()
                        || definition.name.to_lowercase().contains(&query)
                        || definition.description.to_lowercase().contains(&query)
                        || definition
                            .parameters
                            .as_deref()
                            .unwrap_or(&[])
                            .iter()
                            .any(|parameter| parameter.to_lowercase().contains(&query)))
            })
            .collect();
        let input_query = self.shortcut_input_search.read(cx).value().to_lowercase();
        let filtered_inputs: Vec<&VmixInput> = self
            .inputs
            .iter()
            .filter(|input| {
                input_query.is_empty()
                    || input.title.to_lowercase().contains(&input_query)
                    || input.key.to_lowercase().contains(&input_query)
                    || input.number.to_string().contains(&input_query)
                    || input.input_type.to_lowercase().contains(&input_query)
            })
            .collect();
        let selected_def = self.current_shortcut().cloned();
        let url = self.shortcut_url(cx);
        let script = self.shortcut_script(cx);
        let (host, port) = self.shortcut_endpoint();

        let actions = div()
            .flex()
            .items_center()
            .gap_2()
            .child(self.connection_selector(cx))
            .child(
                div()
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .bg(p.muted_bg)
                    .text_sm()
                    .text_color(p.muted_fg)
                    .child(self.tr_args(
                        "{count} functions",
                        &[("count", self.shortcut_defs.len().to_string())],
                    )),
            )
            .when(filtered.len() > self.shortcut_visible_limit, |this| {
                this.child(
                    Button::new("shortcut-show-more-top")
                        .outline()
                        .label(self.tr("Show more"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.shortcut_visible_limit += 150;
                            cx.notify();
                        })),
                )
            })
            .child(
                div()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(p.muted_bg)
                    .text_sm()
                    .text_color(p.muted_fg)
                    .child(format!("{host}:{port}")),
            );
        div()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .gap_4()
            .child(self.page_header(
                self.nav_label(PAGE_SHORTCUT),
                self.tr("Generate vMix HTTP API URLs and scripts for any function."),
                actions,
            ))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .gap_3()
                    .items_stretch()
                    .child(
                        div()
                            .w(px(300.))
                            .h_full()
                            .min_h(px(360.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_3()
                            .rounded_xl()
                            .bg(p.glass)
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
                                            .child(self.tr("Shortcuts")),
                                    )
                                    .child(div().flex_1())
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.muted_fg)
                                            .child(self.tr_args(
                                                "{shown} / {total} shortcuts",
                                                &[
                                                    ("shown", filtered.len().min(self.shortcut_visible_limit).to_string()),
                                                    ("total", filtered.len().to_string()),
                                                ],
                                            )),
                                    )

                            )
                            .child(
                                div()
                                    .id("shortcut-quick-picks")
                                    .h(px(56.))
                                    .w_full()
                                    .flex()
                                    .flex_wrap()
                                    .gap_1()
                                    .children(
                                        [
                                            ("PreviewInput", "Preview"),
                                            ("Cut", "Cut"),
                                            ("Fade", "Fade"),
                                            ("Merge", "Merge"),
                                            ("Stinger1", "Stinger1"),
                                            ("Stinger2", "Stinger2"),
                                            ("OverlayInput1", "Overlay1"),
                                            ("OverlayInput2", "Overlay2"),
                                        ]
                                        .into_iter()
                                        .map(|(name, label)| {
                                            let selected = self.selected_shortcut.as_deref() == Some(name);
                                            let name = name.to_string();
                                            div()
                                                .id(format!("shortcut-quick-{name}"))
                                                .flex_shrink_0()
                                                .px_1()
                                                .py_1()
                                                .rounded_md()
                                                .border_1()
                                                .border_color(if selected { p.accent } else { p.border })
                                                .bg(if selected { p.selection } else { p.muted_bg })
                                                .text_xs()
                                                .cursor_pointer()
                                                .when(!selected, |this| this.hover(move |style| style.bg(p.hover)))
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.select_shortcut(name.clone(), window, cx);
                                                    cx.notify();
                                                }))
                                                .child(label)
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .h(px(56.))
                                    .w_full()
                                    .flex()
                                    .flex_wrap()
                                    .gap_1()
                                    .children(
                                        [
                                            ("all", self.tr("All")),
                                            ("transition", self.tr("Transition")),
                                            ("playback", self.tr("Playback")),
                                            ("overlay", self.tr("Overlay")),
                                            ("input", self.tr("Input")),
                                            ("output", self.tr("Output")),
                                            ("audio", self.tr("Audio")),
                                            ("other", self.tr("Other")),
                                        ]
                                        .into_iter()
                                        .map(|(value, label)| {
                                            let selected = self.shortcut_category == value;
                                            let value = value.to_string();
                                            div()
                                                .id(format!("shortcut-category-{value}"))
                                                .px_1()
                                                .py_1()
                                                .rounded_md()
                                                .border_1()
                                                .border_color(if selected { p.accent } else { p.border })
                                                .bg(if selected { p.selection } else { p.muted_bg })
                                                .text_xs()
                                                .cursor_pointer()
                                                .when(!selected, |this| this.hover(move |style| style.bg(p.hover)))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.shortcut_category = value.clone();
                                                    this.shortcut_visible_limit = 60;
                                                    cx.notify();
                                                }))
                                                .child(label)
                                        }),
                                    ),
                            )
                            .child(Input::new(&self.shortcut_search))
                            .child(
                                div()
                                    .id("shortcut-list")
                                    .flex_1()
                                    .min_h(px(0.))
                                    .overflow_y_scroll()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .when(filtered.is_empty() && !query.is_empty(), |this| {
                                        let name = query.clone();
                                        this.child(
                                            div()
                                                .id("use-custom-shortcut")
                                                .mb_2()
                                                .px_3()
                                                .py_2()
                                                .rounded_md()
                                                .bg(p.accent.alpha(0.12))
                                                .text_color(p.accent)
                                                .text_sm()
                                                .cursor_pointer()
                                                .child(format!("{}: {}", self.tr("Use custom function"), name))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.custom_shortcut = Some(ShortcutDef {
                                                        name: name.clone(),
                                                        description: this.tr("Custom function"),
                                                        parameters: None,
                                                    });
                                                    this.selected_shortcut = Some(name.clone());
                                                    this.shortcut_params.clear();
                                                    cx.notify();
                                                })),
                                        )
                                    })                                    .children(filtered.iter().take(self.shortcut_visible_limit).enumerate().map(|(index, definition)| {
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
                                            .when(definition.description != definition.name, |this| {
                                                this.child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(p.muted_fg)
                                                        .overflow_hidden()
                                                        .whitespace_nowrap()
                                                        .truncate()
                                                        .child(definition.description.clone()),
                                                )
                                            })
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .w(px(250.))
                            .h_full()
                            .min_h(px(360.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_3()
                            .rounded_xl()
                            .bg(p.glass)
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
                                            .child(self.tr("Inputs")),
                                    )
                                    .child(div().flex_1())
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.muted_fg)
                                            .child(self.tr_args(
                                                "{count} inputs",
                                                &[("count", filtered_inputs.len().to_string())],
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .id("shortcut-specials")
                                    .h(px(56.))
                                    .w_full()
                                    .flex()
                                    .flex_wrap()
                                    .gap_1()
                                    .children(
                                        [
                                            ("0", self.tr("Preview")),
                                            ("-1", self.tr("Program")),
                                            ("Dynamic1", "Dynamic1".to_string()),
                                            ("Dynamic2", "Dynamic2".to_string()),
                                            ("Dynamic3", "Dynamic3".to_string()),
                                            ("Dynamic4", "Dynamic4".to_string()),
                                        ]
                                        .into_iter()
                                        .map(|(value, label)| {
                                            let key = value.to_string();
                                            let selected =
                                                self.shortcut_target_key.as_deref() == Some(value);
                                            div()
                                                .id(format!("shortcut-special-{value}"))
                                                .flex_shrink_0()
                                                .px_1()
                                                .py_1()
                                                .rounded_md()
                                                .border_1()
                                                .border_color(if selected {
                                                    p.accent
                                                } else {
                                                    p.border
                                                })
                                                .bg(if selected { p.selection } else { p.muted_bg })
                                                .text_xs()
                                                .cursor_pointer()
                                                .when(!selected, |this| this.hover(move |style| style.bg(p.hover)))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.shortcut_target_key = Some(key.clone());
                                                    cx.notify();
                                                }))
                                                .child(label)
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .flex_1()
                                            .child(Input::new(&self.shortcut_manual_input)),
                                    )
                                    .child(
                                        Button::new("apply-manual-shortcut-input")
                                            .outline()
                                            .label(self.tr("Use"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let value = this
                                                    .shortcut_manual_input
                                                    .read(cx)
                                                    .value()
                                                    .trim()
                                                    .to_string();
                                                this.shortcut_target_key =
                                                    if value.is_empty() { None } else { Some(value) };
                                                cx.notify();
                                            })),
                                    ),
                            )                            .child(Input::new(&self.shortcut_input_search))
                            .child(
                                div()
                                    .id("shortcut-input-pane-list")
                                    .flex_1()
                                    .min_h(px(0.))
                                    .overflow_y_scroll()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .when(filtered_inputs.is_empty(), |this| {
                                        this.child(
                                            div()
                                                .text_xs()
                                                .text_color(p.muted_fg)
                                                .child(self.tr("No inputs loaded.")),
                                        )
                                    })
                                    .children(filtered_inputs.iter().enumerate().map(|(index, input)| {
                                        let key = input.key.clone();
                                        let selected =
                                            self.shortcut_target_key.as_deref() == Some(input.key.as_str());
                                        div()
                                            .id(("shortcut-input-pane", index))
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .px_2()
                                            .py_1()
                                            .rounded_md()
                                            .bg(if selected { p.selection } else { p.muted_bg })
                                            .cursor_pointer()
                                            .when(!selected, |this| this.hover(move |style| style.bg(p.hover)))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.shortcut_target_key = Some(key.clone());
                                                cx.notify();
                                            }))
                                            .child(
                                                div()
                                                    .w(px(28.))
                                                    .text_xs()
                                                    .text_color(p.muted_fg)
                                                    .child(input.number.to_string()),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w(px(0.))
                                                    .flex()
                                                    .flex_col()
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .overflow_hidden()
                                                            .whitespace_nowrap()
                                                            .truncate()
                                                            .child(input.title.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_family("Consolas")
                                                            .text_color(p.muted_fg)
                                                            .overflow_hidden()
                                                            .whitespace_nowrap()
                                                            .truncate()
                                                            .child(input.key.clone()),
                                                    ),
                                            )
                                            .when(selected, |this| {
                                                this.child(
                                                    Icon::new(IconName::Check)
                                                        .size(px(12.))
                                                        .text_color(p.accent),
                                                )
                                            })
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .h_full()
                            .min_h(px(360.))
                            .id("shortcut-builder")
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .when_some(selected_def, |this, definition| {
                                let query_parameters = definition
                                    .parameters
                                    .as_deref()
                                    .unwrap_or(&[])
                                    .iter()
                                    .filter(|parameter| parameter.as_str() != "Input")
                                    .cloned()
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                this.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_3()
                                        .p_4()
                                        .rounded_lg()
                                        .bg(p.glass)
                                        .border_1()
                                        .border_color(p.border)
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui_kit::FontWeight::BOLD)
                                                .child(definition.name.clone()),
                                        )
                                        .when(definition.description != definition.name, |this| {
                                            this.child(
                                                div()
                                                    .text_sm()
                                                    .text_color(p.muted_fg)
                                                    .child(definition.description.clone()),
                                            )
                                        })
                                        .when_some(self.shortcut_target_display(), |this, (title, key)| {
                                            this.child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .px_3()
                                                    .py_2()
                                                    .rounded_md()
                                                    .bg(p.muted_bg)
                                                    .child(
                                                        Icon::new(IconName::List)
                                                            .size(px(14.))
                                                            .text_color(p.muted_fg),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w(px(0.))
                                                            .flex()
                                                            .flex_col()
                                                            .child(
                                                                div()
                                                                    .text_sm()
                                                                    .overflow_hidden()
                                                                    .whitespace_nowrap()
                                                                    .truncate()
                                                                    .child(title),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_family("Consolas")
                                                                    .text_color(p.muted_fg)
                                                                    .overflow_hidden()
                                                                    .whitespace_nowrap()
                                                                    .truncate()
                                                                    .child(key),
                                                            ),
                                                    ),
                                            )
                                        })                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(p.muted_fg)
                                                .child(self.tr_args(
                                                    "Parameters: {list}",
                                                    &[("list", if query_parameters.is_empty() { self.tr("None") } else { query_parameters })],
                                                )),
                                        )
                                        .children(self.shortcut_params.iter().enumerate().map(
                                            |(index, param)| {
                                                let key = param.key.clone();
                                                let suggestions = self.shortcut_suggestions(&key);
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap_1()
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap_2()
                                                            .child(
                                                                div()
                                                                    .w(px(90.))
                                                                    .text_sm()
                                                                    .child(key),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .min_w(px(0.))
                                                                    .child(Input::new(&param.value)),
                                                            )
                                                            .child(self.shortcut_op_button(index, 0, "=", cx))
                                                            .child(self.shortcut_op_button(index, 1, "+=", cx))
                                                            .child(self.shortcut_op_button(index, -1, "-=", cx))
                                                            .child(
                                                                Button::new(format!(
                                                                    "remove-shortcut-param-{index}"
                                                                ))
                                                                .ghost()
                                                                .icon(IconName::Trash)
                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                    if index < this.shortcut_params.len() {
                                                                        this.shortcut_params.remove(index);
                                                                    }
                                                                    cx.notify();
                                                                })),
                                                            ),
                                                    )
                                                    .when(!suggestions.is_empty(), |this| {
                                                        this.child(
                                                            div()
                                                                .id(format!("shortcut-suggestions-{index}"))
                                                                .h(px(26.))
                                                                .flex()
                                                                .items_center()
                                                                .gap_1()
                                                                .overflow_x_scroll()
                                                                .child(
                                                                    div()
                                                                        .text_xs()
                                                                        .text_color(p.muted_fg)
                                                                        .whitespace_nowrap()
                                                                        .child(self.tr("Suggestions")),
                                                                )
                                                                .children(suggestions.into_iter().map(
                                                                    |(suggestion_value, suggestion_label)| {
                                                                        let value = param.value.clone();
                                                                        let suggestion_for_click = suggestion_value.clone();
                                                                        div()
                                                                            .id(format!(
                                                                                "shortcut-suggestion-{index}-{suggestion_value}"
                                                                            ))
                                                                            .px_2()
                                                                            .py_1()
                                                                            .rounded_md()
                                                                            .bg(p.muted_bg)
                                                                            .border_1()
                                                                            .border_color(p.border)
                                                                            .text_xs()
                                                                            .cursor_pointer()
                                                                            .hover(move |style| style.bg(p.hover))
                                                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                                                value.update(cx, |state, cx| {
                                                                                    state.set_value(
                                                                                        suggestion_for_click.clone(),
                                                                                        window,
                                                                                        cx,
                                                                                    );
                                                                                });
                                                                                cx.notify();
                                                                            }))
                                                                            .child(suggestion_label)
                                                                    },
                                                                )),
                                                        )
                                                    })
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
                                                                .child(self.tr("Copy")),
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
                                                                .child(self.tr("Copy")),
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
                                                        .w(px(90.))
                                                        .child(Input::new(&self.shortcut_new_key)),
                                                )
                                                .child(
                                                    Button::new("add-shortcut-param")
                                                        .outline()
                                                        .icon(IconName::Plus)
                                                        .label(self.tr("Add parameter"))
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            let key = this
                                                                .shortcut_new_key
                                                                .read(cx)
                                                                .value()
                                                                .trim()
                                                                .to_string();
                                                            if key.is_empty() {
                                                                return;
                                                            }
                                                            let placeholder = this.tr("Value");
                                                            let value = cx.new(|cx| {
                                                                InputState::new(window, cx)
                                                                    .placeholder(placeholder)
                                                            });
                                                            this.shortcut_params.push(ShortcutParam {
                                                                key,
                                                                value,
                                                                operator: 0,
                                                            });
                                                            this.shortcut_new_key.update(
                                                                cx,
                                                                |state, cx| {
                                                                    state.set_value("", window, cx);
                                                                },
                                                            );
                                                            cx.notify();
                                                        })),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    Button::new("send-shortcut")
                                                        .primary()
                                                        .icon(IconName::Send)
                                                        .label(self.tr("Send"))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.send_shortcut(cx);
                                                            cx.notify();
                                                        })),
                                                )
                                                .child(
                                                    Button::new("open-shortcut-tally")
                                                        .outline()
                                                        .icon(IconName::Monitor)
                                                        .label(self.tr("Open Tally"))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.open_tally(cx);
                                                            cx.notify();
                                                        })),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(p.muted_fg)
                                                        .child(self.tr("+= / -= are relative values for numeric parameters.")),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    Button::new("toggle-shortcut-batch")
                                                        .outline()
                                                        .toggled(self.shortcut_batch)
                                                        .selected(self.shortcut_batch)
                                                        .label(if self.shortcut_batch {
                                                            self.tr("Close batch")
                                                        } else {
                                                            self.tr("Batch to inputs")
                                                        })
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.shortcut_batch = !this.shortcut_batch;
                                                            cx.notify();
                                                        })),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(p.muted_fg)
                                                        .child(self.tr("Replace each input key")),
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
                                                            .child(self.tr("Copy all")),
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
                                                        let send_key = input.key.clone();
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
                                                                    .min_w(px(0.))
                                                                    .flex()
                                                                    .flex_col()
                                                                    .child(
                                                                        div()
                                                                            .text_xs()
                                                                            .overflow_hidden()
                                                                            .whitespace_nowrap()
                                                                            .truncate()
                                                                            .child(
                                                                                input
                                                                                    .short_title
                                                                                    .clone()
                                                                                    .unwrap_or_else(|| input.title.clone()),
                                                                            ),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .text_xs()
                                                                            .font_family("Consolas")
                                                                            .text_color(p.muted_fg)
                                                                            .overflow_hidden()
                                                                            .whitespace_nowrap()
                                                                            .truncate()
                                                                            .child(url.clone()),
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
                                                                    .child(self.tr("Copy")),
                                                            )
                                                            .child(
                                                                {
                                                                    let script = url
                                                                        .split_once('?')
                                                                        .map(|(_, query)| query.to_string())
                                                                        .unwrap_or_default();
                                                                    div()
                                                                        .id(format!("copy-script-batch-{index}"))
                                                                        .px_2()
                                                                        .py_1()
                                                                        .rounded_md()
                                                                        .bg(p.muted_bg)
                                                                        .text_color(p.text)
                                                                        .cursor_pointer()
                                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                                            this.copy_text(script.clone(), cx);
                                                                            cx.notify();
                                                                        }))
                                                                        .child(self.tr("Script"))
                                                                },
                                                            )
                                                            .child(
                                                                {
                                                                    let key = input.key.clone();
                                                                    div()
                                                                        .id(format!("copy-key-batch-{index}"))
                                                                        .px_2()
                                                                        .py_1()
                                                                        .rounded_md()
                                                                        .bg(p.muted_bg)
                                                                        .text_color(p.text)
                                                                        .cursor_pointer()
                                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                                            this.copy_text(key.clone(), cx);
                                                                            cx.notify();
                                                                        }))
                                                                        .child(self.tr("Key"))
                                                                },
                                                            )                                                            .child(
                                                                Button::new(format!("send-batch-{index}"))
                                                                    .ghost()
                                                                    .icon(IconName::Send)
                                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                                        this.send_shortcut_for(
                                                                            Some(send_key.clone()),
                                                                            cx,
                                                                        );
                                                                        cx.notify();
                                                                    })),
                                                            )
                                                    })),
                                            )
                                        }),
                                )
                            })
                            .when(self.selected_shortcut.is_none(), |this| {
                                this.child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .items_center()
                                        .justify_center()
                                        .gap_2()
                                        .p_8()
                                        .rounded_xl()
                                        .bg(p.glass)
                                        .border_1()
                                        .border_color(p.border)
                                        .child(
                                            Icon::new(IconName::Zap)
                                                .size(px(26.))
                                                .text_color(p.muted_fg),
                                        )
                                        .child(
                                            div()
                                                .text_sm()
                                                .text_color(p.muted_fg)
                                                .child(self.tr("Select a function to begin.")),
                                        ),
                                )
                            }),
                    ),
            )
    }

    fn send_shortcut(&mut self, cx: &mut Context<Self>) {
        self.send_shortcut_for(self.shortcut_target_key.clone(), cx);
    }

    fn send_shortcut_for(&mut self, input_key: Option<String>, cx: &mut Context<Self>) {
        let Some(def) = self.current_shortcut().cloned() else {
            self.error = Some(self.tr("Select a function first."));
            return;
        };
        let (host, port) = self.shortcut_endpoint();
        let mut params = HashMap::new();
        if self.shortcut_needs_input() {
            if let Some(key) = input_key.as_deref().or(self.shortcut_target_key.as_deref()) {
                params.insert("Input".to_string(), key.to_string());
            }
        }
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
            params.insert(param.key.clone(), composed);
        }
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = core
                .connections
                .send_function(&host, Some(port), &def.name, &params)
                .await;
            let _ = tx.send(AppEvent::ShortcutSent(result));
        });
    }

    fn download_update(&mut self) {
        let Some(url) = self.update_download_url.clone() else {
            self.error = Some(self.tr("No update available."));
            return;
        };
        let checksum = self.update_download_checksum.clone();
        let signature_url = self.update_signature_url.clone();
        self.update_downloading = true;
        self.update_status = Some(self.tr("Downloading installer…"));
        let runtime = Arc::clone(&self.runtime);
        let tx = self.tx.clone();
        runtime.spawn(async move {
            let result = vmix_utility_core::updater::download(
                &url,
                checksum.as_deref(),
                signature_url.as_deref(),
            )
            .await;
            let _ = tx.send(AppEvent::UpdateDownloaded(result));
        });
    }

    fn check_updates(&mut self) {
        self.update_checking = true;
        self.update_status = Some(self.tr("Checking…"));
        self.update_url = None;
        self.update_download_url = None;
        let runtime = Arc::clone(&self.runtime);
        let tx = self.tx.clone();
        runtime.spawn(async move {
            let result = vmix_utility_core::updater::check(env!("CARGO_PKG_VERSION")).await;
            let _ = tx.send(AppEvent::UpdateChecked(result));
        });
    }

    fn close_donation(&mut self, permanently: bool) {
        let _ = self.core.config.dismiss_donation_prompt(permanently);
        self.show_donation = false;
    }

    fn refresh_statuses(&mut self) {
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let statuses = core.connections.statuses().await;
            let _ = tx.send(AppEvent::Statuses(statuses));
        });
    }

    fn select_nav(&mut self, index: usize) {
        self.nav = index;
        self.confirm_remove_host = None;
        self.show_error_detail = false;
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
        let count = self.statuses.len();
        let actions = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("add-connection")
                    .primary()
                    .icon(IconName::Plus)
                    .label(self.tr("Add connection"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_add_connection = true;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("toggle-scan")
                    .outline()
                    .icon(IconName::Wifi)
                    .label(self.tr("Network scan"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_scan = !this.show_scan;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("toggle-preset-paths")
                    .outline()
                    .selected(self.show_preset_paths)
                    .label(self.tr("Show full paths"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_preset_paths = !this.show_preset_paths;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("refresh-connections")
                    .ghost()
                    .icon(IconName::RefreshCw)
                    .label(self.tr("Refresh"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_statuses();
                        cx.notify();
                    })),
            );

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.page_header(
                self.nav_label(PAGE_CONNECTIONS),
                self.tr("Manage vMix connections. Status refreshes every 750 ms."),
                actions,
            ))
            .when(count == 0, |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .p_8()
                        .rounded_xl()
                        .bg(p.glass)
                        .border_1()
                        .border_color(p.border)
                        .child(
                            Icon::new(IconName::Server)
                                .size(px(30.))
                                .text_color(p.muted_fg),
                        )
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .child(
                                    self.tr("No connections yet. Add a vMix host to get started."),
                                ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(p.muted_fg)
                                .child(self.tr("Add a vMix host")),
                        )
                        .child(
                            Button::new("empty-add-connection")
                                .primary()
                                .icon(IconName::Plus)
                                .label(self.tr("Add connection"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_add_connection = true;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .children(self.statuses.iter().enumerate().map(|(index, status)| {
                let host = status.host.clone();
                let edit_host = status.host.clone();
                let label_host = status.host.clone();
                let remove_host = status.host.clone();
                let use_host = status.host.clone();
                let port = status.port;
                let connected = status.status == "Connected";
                let active = self.selected_host.as_deref() == Some(status.host.as_str());
                let busy = self.connecting.as_deref() == Some(status.host.as_str());
                let editing_label =
                    self.editing_label_host.as_deref() == Some(status.host.as_str());
                let refresh = self
                    .auto_refresh
                    .get(&status.host)
                    .cloned()
                    .unwrap_or_default();
                let refresh_host = status.host.clone();
                let confirm_remove =
                    self.confirm_remove_host.as_deref() == Some(status.host.as_str());

                let mut actions = div().flex().items_center().gap_2();
                if !active {
                    actions = actions.child(
                        Button::new(("use-connection", index))
                            .ghost()
                            .label(self.tr("Use"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected_host = Some(use_host.clone());
                                this.confirm_remove_host = None;
                                this.inputs.clear();
                                this.load_inputs();
                                cx.notify();
                            })),
                    );
                }
                actions = actions.child(
                    Button::new(("edit-label", index))
                        .ghost()
                        .icon(IconName::Pencil)
                        .label(self.tr("Label"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.editing_label_host = Some(edit_host.clone());
                            cx.notify();
                        })),
                );
                actions = actions.child(
                    Button::new(("connection-action", index))
                        .when(connected, |button| button.outline())
                        .when(!connected, |button| button.primary())
                        .label(if busy {
                            "…".to_string()
                        } else if connected {
                            if confirm_remove {
                                self.tr("Confirm")
                            } else {
                                self.tr("Disconnect")
                            }
                        } else {
                            self.tr("Connect")
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if busy {
                                return;
                            }
                            if connected {
                                if this.confirm_remove_host.as_deref() == Some(host.as_str()) {
                                    this.confirm_remove_host = None;
                                    this.disconnect(host.clone());
                                } else {
                                    this.confirm_remove_host = Some(host.clone());
                                    this.error = Some(this.tr_args(
                                        "Click again to remove {host}.",
                                        &[("host", host.clone())],
                                    ));
                                }
                            } else {
                                this.connect(host.clone(), port);
                            }
                            cx.notify();
                        })),
                );
                if !connected {
                    actions = actions.child(
                        Button::new(("remove-connection", index))
                            .danger()
                            .icon(IconName::Trash)
                            .label(if confirm_remove {
                                self.tr("Confirm")
                            } else {
                                String::new()
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.confirm_remove_host.as_deref() == Some(remove_host.as_str())
                                {
                                    this.confirm_remove_host = None;
                                    this.disconnect(remove_host.clone());
                                } else {
                                    this.confirm_remove_host = Some(remove_host.clone());
                                    this.error = Some(this.tr_args(
                                        "Click again to remove {host}.",
                                        &[("host", remove_host.clone())],
                                    ));
                                }
                                cx.notify();
                            })),
                    );
                }

                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_xl()
                    .bg(p.glass)
                    .border_1()
                    .border_color(if active {
                        p.accent.alpha(0.45)
                    } else {
                        p.border
                    })
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap_3()
                            .child(
                                div()
                                    .size(px(9.))
                                    .mt(px(6.))
                                    .rounded_full()
                                    .bg(if connected { p.success } else { p.danger }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_lg()
                                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                    .child(status.label.clone()),
                                            )
                                            .when(active, |this| {
                                                this.child(
                                                    div()
                                                        .px_2()
                                                        .py_1()
                                                        .rounded_full()
                                                        .bg(p.accent.alpha(0.15))
                                                        .text_xs()
                                                        .text_color(p.accent)
                                                        .child(self.tr("Active connection")),
                                                )
                                            }),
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
                                    .bg(if connected {
                                        p.success.alpha(0.14)
                                    } else {
                                        p.danger.alpha(0.14)
                                    })
                                    .text_xs()
                                    .text_color(if connected { p.success } else { p.danger })
                                    .child(if connected {
                                        self.tr("Connected")
                                    } else {
                                        self.tr("Disconnected")
                                    }),
                            ),
                    )
                    .child(actions)
                    .when(editing_label, |this| {
                        this.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().w(px(260.)).child(Input::new(&self.label_edit)))
                                .child(
                                    Button::new(("save-label", index))
                                        .primary()
                                        .label(self.tr("Save"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.save_label(label_host.clone(), cx);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new(("cancel-label", index))
                                        .outline()
                                        .label(self.tr("Cancel"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.editing_label_host = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(self.tr("Auto refresh"))
                            .children(REFRESH_OPTIONS.iter().enumerate().map(
                                |(option_index, (duration, label))| {
                                    let selected = refresh.enabled && refresh.duration == *duration
                                        || (!refresh.enabled && *duration == 0);
                                    let host = refresh_host.clone();
                                    let duration = *duration;
                                    div()
                                        .id(("refresh", index * 10 + option_index))
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .border_1()
                                        .border_color(if selected { p.accent } else { p.border })
                                        .bg(if selected { p.selection } else { p.surface })
                                        .text_xs()
                                        .text_color(if selected { p.text } else { p.muted_fg })
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_auto_refresh(host.clone(), duration);
                                            cx.notify();
                                        }))
                                        .child(if duration == 0 {
                                            self.tr("Off")
                                        } else {
                                            (*label).to_string()
                                        })
                                },
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .flex_wrap()
                            .text_xs()
                            .text_color(p.muted_fg)
                            .child(div().px_2().py_1().rounded_md().bg(p.muted_bg).child(
                                if connected {
                                    format!(
                                        "vMix {} / {}",
                                        if status.version.is_empty() {
                                            "--"
                                        } else {
                                            &status.version
                                        },
                                        if status.edition.is_empty() {
                                            "--"
                                        } else {
                                            &status.edition
                                        },
                                    )
                                } else {
                                    "vMix -- / --".to_string()
                                },
                            ))
                            .child(div().px_2().py_1().rounded_md().bg(p.muted_bg).child(
                                if connected {
                                    format!(
                                        "{}: {}",
                                        self.tr("Preset"),
                                        display_list_item(
                                            status.preset.as_deref().unwrap_or("--"),
                                            self.show_preset_paths,
                                        )
                                    )
                                } else {
                                    format!("{}: {}", self.tr("Preset"), self.tr("Not set"))
                                },
                            ))
                            .child(div().px_2().py_1().rounded_md().bg(p.muted_bg).child(
                                if connected {
                                    format!(
                                        "PGM {} / PVW {}",
                                        status.active_input, status.preview_input
                                    )
                                } else {
                                    "PGM -- / PVW --".to_string()
                                },
                            )),
                    )
            }))
            .when(self.show_scan, |this| this.child(self.render_scan_card(cx)))
    }
    fn render_delete_input_modal(&self, key: String, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let title = self
            .inputs
            .iter()
            .find(|input| input.key == key)
            .map(|input| input.title.clone())
            .unwrap_or_else(|| key.clone());
        let host = self.selected_host.clone().unwrap_or_default();
        let port = self.selected_port();
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("delete-input-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(p.background.alpha(0.78))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.deleting_input_key = None;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .relative()
                    .w(px(420.))
                    .p_5()
                    .rounded_xl()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(self.tr("Delete input?")),
                    )
                    .child(div().text_sm().text_color(p.muted_fg).child(
                        self.tr_args("This removes {title} from vMix.", &[("title", title)]),
                    ))
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.danger)
                            .child(self.tr("This cannot be undone.")),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("cancel-delete-input")
                                    .outline()
                                    .label(self.tr("Cancel"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.deleting_input_key = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("confirm-delete-input")
                                    .danger()
                                    .label(self.tr("Delete"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.deleting_input_key = None;
                                        this.remove_input(host.clone(), port, key.clone());
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
    }
    fn render_add_connection_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("add-connection-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(p.background.alpha(0.78))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_add_connection = false;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .relative()
                    .w(px(460.))
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_5()
                    .rounded_xl()
                    .bg(p.glass)
                    .border_1()
                    .border_color(p.border)
                    .shadow_lg()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .child(self.tr("Add connection")),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(p.muted_fg)
                                    .child(self.tr("Connect to a vMix host to load inputs.")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.muted_fg)
                                            .child(self.tr("Host")),
                                    )
                                    .child(Input::new(&self.add_host)),
                            )
                            .child(
                                div()
                                    .w(px(110.))
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.muted_fg)
                                            .child(self.tr("Port")),
                                    )
                                    .child(Input::new(&self.add_port)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.muted_fg)
                                    .child(self.tr("Label (optional)")),
                            )
                            .child(Input::new(&self.add_label)),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("cancel-add-connection")
                                    .outline()
                                    .label(self.tr("Cancel"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_add_connection = false;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("confirm-add-connection")
                                    .primary()
                                    .label(self.tr("Add & Connect"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.add_connection(cx);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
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
            .bg(p.glass)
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
                            .text_color(p.muted_fg)
                            .child(self.tr("Network scan")),
                    )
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
                            .child(if self.scanning {
                                self.tr("Scanning…")
                            } else {
                                self.tr("Scan")
                            }),
                    ),
            )
            .when(self.interfaces.is_empty(), |this| {
                this.child(
                    div()
                        .text_sm()
                        .text_color(p.muted_fg)
                        .child(self.tr("Loading network interfaces…")),
                )
            })
            .when(
                self.scan_performed
                    && !self.scanning
                    && self
                        .scan_results
                        .iter()
                        .filter(|result| result.is_vmix)
                        .count()
                        == 0,
                |this| {
                    this.child(
                        div()
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(self.tr("No vMix found.")),
                    )
                },
            )
            .children(
                self.interfaces
                    .iter()
                    .enumerate()
                    .map(|(index, interface)| {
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
                    }),
            )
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
                                    .child(self.tr("Add")),
                            )
                    }),
            )
    }

    fn render_shortcut_input_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let query = self.shortcut_input_search.read(cx).value().to_lowercase();
        let inputs: Vec<&VmixInput> = self
            .inputs
            .iter()
            .filter(|input| {
                query.is_empty()
                    || input.title.to_lowercase().contains(&query)
                    || input.key.to_lowercase().contains(&query)
                    || input.number.to_string().contains(&query)
                    || input.input_type.to_lowercase().contains(&query)
            })
            .collect();
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("shortcut-input-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(p.background.alpha(0.82))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_shortcut_input_picker = false;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .relative()
                    .w(px(680.))
                    .h(px(560.))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_xl()
                    .bg(p.glass)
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
                                    .child(self.tr("Select target input")),
                            )
                            .child(div().flex_1())
                            .child(
                                Button::new("close-shortcut-input-picker")
                                    .ghost()
                                    .icon(IconName::X)
                                    .label(self.tr("Close"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_shortcut_input_picker = false;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(Input::new(&self.shortcut_input_search))
                    .child(div().text_xs().text_color(p.muted_fg).child(
                        self.tr_args("{count} inputs", &[("count", inputs.len().to_string())]),
                    ))
                    .child(
                        div()
                            .id("shortcut-input-picker-list")
                            .flex_1()
                            .min_h(px(0.))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .when(inputs.is_empty(), |this| {
                                this.child(
                                    div()
                                        .text_sm()
                                        .text_color(p.muted_fg)
                                        .child(self.tr("No inputs loaded.")),
                                )
                            })
                            .children(inputs.iter().enumerate().map(|(index, input)| {
                                let key = input.key.clone();
                                let selected =
                                    self.shortcut_target_key.as_deref() == Some(input.key.as_str());
                                div()
                                    .id(("shortcut-picker-input", index))
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .bg(if selected { p.selection } else { p.muted_bg })
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(p.selection))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.choose_shortcut_input(key.clone(), cx);
                                    }))
                                    .child(
                                        div()
                                            .w(px(32.))
                                            .text_xs()
                                            .text_color(p.muted_fg)
                                            .child(input.number.to_string()),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .truncate()
                                                    .child(input.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_family("Consolas")
                                                    .text_color(p.muted_fg)
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .truncate()
                                                    .child(input.key.clone()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py_1()
                                            .rounded_md()
                                            .bg(p.muted_bg)
                                            .text_xs()
                                            .text_color(p.muted_fg)
                                            .child(input.input_type.clone()),
                                    )
                                    .when(selected, |this| {
                                        this.child(
                                            Icon::new(IconName::Check)
                                                .size(px(14.))
                                                .text_color(p.accent),
                                        )
                                    })
                            })),
                    ),
            )
    }

    fn input_sort_header(
        &self,
        label: String,
        key: &'static str,
        width: Option<f32>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let p = palette(cx.theme());
        let active = self.input_sort_key == key;
        div()
            .id(format!("input-sort-{key}"))
            .when_some(width, |this, width| this.w(px(width)))
            .when(width.is_none(), |this| this.flex_1())
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .hover(move |style| style.text_color(p.text))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.input_sort_key == key {
                    this.input_sort_asc = !this.input_sort_asc;
                } else {
                    this.input_sort_key = key.to_string();
                    this.input_sort_asc = true;
                }
                cx.notify();
            }))
            .child(label)
            .when(active, |this| {
                this.child(
                    Icon::new(if self.input_sort_asc {
                        IconName::ChevronUp
                    } else {
                        IconName::ChevronDown
                    })
                    .size(px(12.))
                    .text_color(p.muted_fg),
                )
            })
    }

    fn render_inputs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let query = self.input_search.read(cx).value().trim().to_lowercase();
        let mut filtered: Vec<&VmixInput> = self
            .inputs
            .iter()
            .filter(|input| {
                query.is_empty()
                    || input.title.to_lowercase().contains(&query)
                    || input.input_type.to_lowercase().contains(&query)
                    || input.number.to_string().contains(&query)
            })
            .collect();
        filtered.sort_by(|left, right| {
            let ordering = match self.input_sort_key.as_str() {
                "title" => left.title.to_lowercase().cmp(&right.title.to_lowercase()),
                "type" => left.input_type.cmp(&right.input_type),
                _ => left.number.cmp(&right.number),
            };
            if self.input_sort_asc {
                ordering
            } else {
                ordering.reverse()
            }
        });
        let description = if query.is_empty() {
            self.tr_args(
                "{count} inputs",
                &[("count", self.inputs.len().to_string())],
            )
        } else {
            self.tr_args(
                "{filtered} / {total} inputs",
                &[
                    ("filtered", filtered.len().to_string()),
                    ("total", self.inputs.len().to_string()),
                ],
            )
        };
        let actions = div()
            .flex()
            .items_center()
            .gap_2()
            .child(self.connection_selector(cx))
            .children(
                [
                    ("number", "#".to_string()),
                    ("title", self.tr("Title")),
                    ("type", self.tr("Type")),
                ]
                .into_iter()
                .map(|(key, label)| {
                    let active = self.input_sort_key == key;
                    let label = if active {
                        format!("{} {}", label, if self.input_sort_asc { "↑" } else { "↓" })
                    } else {
                        label.to_string()
                    };
                    Button::new(format!("input-sort-action-{key}"))
                        .outline()
                        .selected(active)
                        .label(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.input_sort_key == key {
                                this.input_sort_asc = !this.input_sort_asc;
                            } else {
                                this.input_sort_key = key.to_string();
                                this.input_sort_asc = true;
                            }
                            cx.notify();
                        }))
                }),
            )
            .child(div().w(px(240.)).child(Input::new(&self.input_search)))
            .child(
                Button::new("refresh-inputs")
                    .outline()
                    .icon(IconName::RefreshCw)
                    .label(self.tr("Refresh"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.load_inputs();
                        cx.notify();
                    })),
            )
            .when(!self.editing_inputs.is_empty(), |this| {
                this.child(
                    Button::new("apply-all-input-names")
                        .primary()
                        .label(self.tr_args(
                            "Apply all ({count})",
                            &[("count", self.editing_inputs.len().to_string())],
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let Some(host) = this.selected_host.clone() else {
                                return;
                            };
                            let port = this.selected_port();
                            let entries: Vec<(String, String)> = this
                                .editing_inputs
                                .iter()
                                .map(|(key, state)| {
                                    (key.clone(), state.read(cx).value().trim().to_string())
                                })
                                .filter(|(_, name)| !name.is_empty())
                                .collect();
                            for (key, name) in entries {
                                this.rename_input_to(host.clone(), port, key, name);
                            }
                            this.editing_inputs.clear();
                            this.editing_input_key = None;
                            cx.notify();
                        })),
                )
            });

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.page_header(self.nav_label(PAGE_INPUTS), description, actions))
            .child(
                div()
                    .rounded_xl()
                    .border_1()
                    .border_color(p.border)
                    .bg(p.glass)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .px_4()
                            .py_2()
                            .bg(p.muted_bg)
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(p.muted_fg)
                            .child(self.input_sort_header("#".to_string(), "number", Some(44.), cx))
                            .child(self.input_sort_header(self.tr("Title"), "title", None, cx))
                            .child(self.input_sort_header(self.tr("Type"), "type", Some(110.), cx))
                            .child(div().w(px(100.)).child(self.tr("State")))
                            .child(div().w(px(170.)).child(self.tr("Actions"))),
                    )
                    .when(filtered.is_empty(), |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_2()
                                .py_10()
                                .child(
                                    Icon::new(IconName::List)
                                        .size(px(26.))
                                        .text_color(p.muted_fg),
                                )
                                .child(div().text_sm().text_color(p.muted_fg).child(
                                    if self.selected_host.is_none() {
                                        self.tr("Connect to a vMix host to load inputs.")
                                    } else if !query.is_empty() {
                                        self.tr("No inputs match the search.")
                                    } else {
                                        self.tr("No inputs found.")
                                    },
                                )),
                        )
                    })
                    .children(filtered.iter().map(|input| {
                        let rename_host = self.selected_host.clone().unwrap_or_default();
                        let remove_host = rename_host.clone();
                        let key = input.key.clone();
                        let rename_key = key.clone();
                        let rename_title = input.title.clone();
                        let remove_key = key.clone();
                        let save_key = key.clone();
                        let cancel_key = key.clone();
                        let port = self.selected_port();
                        let deleting =
                            self.deleting_input_key.as_deref() == Some(input.key.as_str());
                        let (state_label, state_fg) = match input.state.as_str() {
                            "Running" => (self.tr("Running"), p.success_fg),
                            "Paused" => (self.tr("Paused"), p.warning_fg),
                            "Completed" => (self.tr("Completed"), p.accent),
                            "Offline" => (self.tr("Offline"), p.danger_fg),
                            other => (other.to_string(), p.muted_fg),
                        };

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
                                    .px_4()
                                    .py_2()
                                    .hover(move |style| style.bg(p.hover))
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
                                            .min_w(px(120.))
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .truncate()
                                                    .text_sm()
                                                    .child(input.title.clone()),
                                            )
                                            .child({
                                                let copy_key = input.key.clone();
                                                div()
                                                    .id(("copy-input-key", input.number as usize))
                                                    .text_xs()
                                                    .font_family("Consolas")
                                                    .text_color(p.muted_fg)
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .truncate()
                                                    .cursor_pointer()
                                                    .hover(move |style| style.text_color(p.accent))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.copy_text(copy_key.clone(), cx);
                                                        cx.notify();
                                                    }))
                                                    .child(input.key.clone())
                                            }),
                                    )
                                    .child(
                                        div().w(px(110.)).child(
                                            div()
                                                .px_2()
                                                .py_1()
                                                .rounded_md()
                                                .bg(p.surface_alt)
                                                .border_1()
                                                .border_color(p.border_strong)
                                                .text_xs()
                                                .text_color(p.text)
                                                .child(input.input_type.clone()),
                                        ),
                                    )
                                    .child(
                                        div().w(px(100.)).child(
                                            div()
                                                .px_2()
                                                .py_1()
                                                .rounded_full()
                                                .bg(state_fg.alpha(0.12))
                                                .border_1()
                                                .border_color(state_fg.alpha(0.35))
                                                .text_xs()
                                                .text_color(state_fg)
                                                .child(state_label),
                                        ),
                                    )
                                    .child(
                                        div()
                                            .w(px(170.))
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .child(
                                                Button::new((
                                                    "rename-input",
                                                    input.number as usize,
                                                ))
                                                .ghost()
                                                .icon(IconName::Pencil)
                                                .label(self.tr("Rename"))
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        let state = cx.new(|cx| {
                                                            InputState::new(window, cx)
                                                                .default_value(rename_title.clone())
                                                        });
                                                        this.editing_inputs
                                                            .insert(rename_key.clone(), state);
                                                        this.editing_input_key =
                                                            Some(rename_key.clone());
                                                        this.deleting_input_key = None;
                                                        cx.notify();
                                                    },
                                                )),
                                            )
                                            .child(
                                                Button::new((
                                                    "delete-input",
                                                    input.number as usize,
                                                ))
                                                .danger()
                                                .label(if deleting {
                                                    self.tr("Confirm")
                                                } else {
                                                    self.tr("Delete")
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if deleting {
                                                        this.remove_input(
                                                            remove_host.clone(),
                                                            port,
                                                            remove_key.clone(),
                                                        );
                                                    } else {
                                                        this.deleting_input_key =
                                                            Some(remove_key.clone());
                                                        this.editing_input_key = None;
                                                        this.editing_inputs.remove(&remove_key);
                                                    }
                                                    cx.notify();
                                                })),
                                            ),
                                    ),
                            )
                            .when_some(
                                self.editing_inputs.get(&input.key).cloned(),
                                |this, edit_state| {
                                    this.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .px_4()
                                            .pb_3()
                                            .child(div().w(px(300.)).child(Input::new(&edit_state)))
                                            .child(
                                                Button::new(("save-input", input.number as usize))
                                                    .primary()
                                                    .label(self.tr("Save name"))
                                                    .on_click(cx.listener(
                                                        move |this, _, _, cx| {
                                                            let name = edit_state
                                                                .read(cx)
                                                                .value()
                                                                .trim()
                                                                .to_string();
                                                            if !name.is_empty() {
                                                                this.rename_input_to(
                                                                    rename_host.clone(),
                                                                    port,
                                                                    save_key.clone(),
                                                                    name,
                                                                );
                                                            }
                                                            this.editing_inputs.remove(&save_key);
                                                            this.editing_input_key = None;
                                                            cx.notify();
                                                        },
                                                    )),
                                            )
                                            .child(
                                                Button::new((
                                                    "cancel-input",
                                                    input.number as usize,
                                                ))
                                                .outline()
                                                .label(self.tr("Cancel"))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.editing_inputs.remove(&cancel_key);
                                                    this.editing_input_key = None;
                                                    cx.notify();
                                                })),
                                            ),
                                    )
                                },
                            )
                    })),
            )
    }
    fn render_lists(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let host = self.selected_host.clone().unwrap_or_default();
        let actions = div()
            .flex()
            .items_center()
            .gap_2()
            .child(self.connection_selector(cx))
            .child(
                div()
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .bg(p.muted_bg)
                    .text_sm()
                    .text_color(p.muted_fg)
                    .child(self.tr_args(
                        "{count} VideoLists",
                        &[("count", self.video_lists.len().to_string())],
                    )),
            )
            .child(
                Button::new("refresh-lists")
                    .outline()
                    .icon(IconName::RefreshCw)
                    .label(self.tr("Refresh"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.load_video_lists();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("toggle-list-paths")
                    .outline()
                    .selected(self.show_list_paths)
                    .label(self.tr("Show full paths"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_list_paths = !this.show_list_paths;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("open-list-manager-window")
                    .primary()
                    .icon(IconName::ExternalLink)
                    .label(self.tr("Open window"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_lists_window(cx);
                        cx.notify();
                    })),
            );

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.page_header(
                self.nav_label(PAGE_LISTS),
                self.tr("Select an item; it is applied through vMix SelectIndex."),
                actions,
            ))
            .when(self.selected_host.is_none(), |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .py_10()
                        .rounded_xl()
                        .bg(p.glass)
                        .border_1()
                        .border_color(p.border)
                        .child(
                            Icon::new(IconName::Server)
                                .size(px(26.))
                                .text_color(p.muted_fg),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(p.muted_fg)
                                .child(self.tr("Select a connection.")),
                        ),
                )
            })
            .when(self.video_lists_loading, |this| {
                this.child(
                    div()
                        .text_sm()
                        .text_color(p.muted_fg)
                        .child(self.tr("Loading…")),
                )
            })
            .when(
                self.selected_host.is_some()
                    && !self.video_lists_loading
                    && self.video_lists.is_empty(),
                |this| {
                    this.child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_2()
                            .py_10()
                            .rounded_xl()
                            .bg(p.glass)
                            .border_1()
                            .border_color(p.border)
                            .child(
                                Icon::new(IconName::ListVideo)
                                    .size(px(26.))
                                    .text_color(p.muted_fg),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(p.muted_fg)
                                    .child(self.tr("No VideoLists found.")),
                            ),
                    )
                },
            )
            .children(
                self.video_lists
                    .iter()
                    .enumerate()
                    .map(|(list_index, list)| {
                        let row_host = host.clone();
                        let popout_list = list.clone();
                        let row_port = self.selected_port();
                        let list_number = list.number;
                        let selected_index = list.selected_index;
                        let items = list.items.clone();
                        let selected_label = selected_index
                            .map(|index| (index + 1).to_string())
                            .unwrap_or_else(|| "-".to_string());

                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .p_4()
                            .rounded_xl()
                            .bg(p.glass)
                            .border_1()
                            .border_color(p.border)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        Icon::new(IconName::ListVideo)
                                            .size(px(18.))
                                            .text_color(p.accent),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .flex()
                                            .flex_col()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .text_lg()
                                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                    .child(list.title.clone()),
                                            )
                                            .child(div().text_xs().text_color(p.muted_fg).child(
                                                self.tr_args(
                                                    "#{number} · {count} items · selected {index}",
                                                    &[
                                                        ("number", list.number.to_string()),
                                                        ("count", list.items.len().to_string()),
                                                        ("index", selected_label),
                                                    ],
                                                ),
                                            )),
                                    )
                                    .child(
                                        Button::new(format!("popout-list-{list_index}"))
                                            .outline()
                                            .icon(IconName::ExternalLink)
                                            .label(self.tr("Pop out"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.open_list_window(popout_list.clone(), cx);
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .when(items.is_empty(), |this| {
                                this.child(
                                    div()
                                        .text_sm()
                                        .text_color(p.muted_fg)
                                        .child(self.tr("No items.")),
                                )
                            })
                            .child(div().flex().flex_col().gap_1().children(
                                items.iter().enumerate().map(|(index, item)| {
                                    let click_host = row_host.clone();
                                    let item_index = index as i32;
                                    let selected =
                                        item.selected || selected_index == Some(item_index);
                                    let enabled = item.enabled;
                                    let item_title = item.title.clone();
                                    div()
                                        .id(("list-item", (list_number as usize) * 1000 + index))
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .px_3()
                                        .py_2()
                                        .rounded_md()
                                        .border_1()
                                        .border_color(if selected { p.success } else { p.border })
                                        .bg(if selected {
                                            p.success.alpha(0.12)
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
                                        .hover(move |style| style.bg(p.selection))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if enabled {
                                                this.select_video_item(
                                                    click_host.clone(),
                                                    row_port,
                                                    list_number,
                                                    item_index,
                                                );
                                            } else {
                                                this.error = Some(this.tr_args(
                                                    "{title} is disabled",
                                                    &[("title", item_title.clone())],
                                                ));
                                            }
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .w(px(30.))
                                                .text_xs()
                                                .text_color(p.muted_fg)
                                                .child((index + 1).to_string()),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.))
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .truncate()
                                                .child(display_list_item(
                                                    &item.title,
                                                    self.show_list_paths,
                                                )),
                                        )
                                        .when(selected, |this| {
                                            this.child(
                                                Icon::new(IconName::Check)
                                                    .size(px(12.))
                                                    .text_color(p.success),
                                            )
                                        })
                                }),
                            ))
                    }),
            )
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
                    self.seek_slider
                        .update(cx, |state, cx| state.set_value(ratio, window, cx));
                }
            }
        }
        let seeker_keys = cx.entity().downgrade();
        let video = self.selected_video().cloned();
        let videos = self
            .vmix_runtime
            .as_ref()
            .map(|runtime| runtime.videos.clone())
            .unwrap_or_default();
        let actions = div()
            .flex()
            .items_center()
            .gap_2()
            .child(self.connection_selector(cx))
            .child(
                div()
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .bg(p.muted_bg)
                    .text_sm()
                    .text_color(p.muted_fg)
                    .child(self.tr_args("{count} videos", &[("count", videos.len().to_string())])),
            )
            .child(
                Button::new("refresh-runtime")
                    .outline()
                    .icon(IconName::RefreshCw)
                    .label(self.tr("Refresh"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.load_runtime();
                        cx.notify();
                    })),
            );

        div()
            .flex()
            .flex_col()
            .gap_4()
            .id("seeker-page")
            .track_focus(&self.seeker_focus)
            .focusable()
            .on_click(cx.listener(|this, _, window, cx| {
                window.focus(&this.seeker_focus, cx);
            }))
            .child(self.page_header(
                self.nav_label(PAGE_SEEKER),
                self.tr("Seek, transport and set Mark In/Out on playable inputs."),
                actions,
            ))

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
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(if selected { p.accent } else { p.border })
                            .bg(if selected { p.selection } else { p.surface })
                            .text_sm()
                            .text_color(if selected { p.text } else { p.muted_fg })
                            .cursor_pointer()
                            .hover(move |style| style.bg(p.muted_bg))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected_video_key = Some(key.clone());
                                this.last_mark_in = None;
                                this.last_mark_out = None;
                                this.toast = None;
                                cx.notify();
                            }))
                            .child(
                                Icon::new(IconName::Play)
                                    .size(px(12.))
                                    .text_color(if selected { p.accent } else { p.muted_fg }),
                            )
                            .child(format!("{}  {}", item.number, item.short_title))
                    })),
            )
            .when(videos.is_empty(), |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .py_10()
                        .rounded_xl()
                        .bg(p.glass)
                        .border_1()
                        .border_color(p.border)
                        .child(
                            Icon::new(IconName::Film)
                                .size(px(28.))
                                .text_color(p.muted_fg),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(p.muted_fg)
                                .child(self.tr("No playable inputs (duration > 0).")),
                        ),
                )
            })
            .when_some(video, |this, video| {
                let position = video.position_ms;
                let duration = video.duration_ms.max(1);
                let frame = millis_to_frame(position, NOMINAL_FRAME_RATE);
                let running = video.state == "Running";
                let display_position = if self.seek_dragging {
                    self.seek_preview_permille
                        .map(|value| value as i64)
                        .unwrap_or(position)
                } else {
                    position
                };
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .p_5()
                        .rounded_xl()
                        .bg(p.glass)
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
                                        .gap_1()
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
                                                    "{} / {}",
                                                    format_ms(display_position),
                                                    format_ms(duration)
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .px_3()
                                        .py_1()
                                        .rounded_full()
                                        .bg(if running {
                                            p.success.alpha(0.14)
                                        } else {
                                            p.muted_bg
                                        })
                                        .text_sm()
                                        .text_color(if running { p.success } else { p.muted_fg })
                                        .child(if running {
                                            self.tr("Playing")
                                        } else {
                                            self.tr("Paused")
                                        }),
                                )
                                .when(video.muted, |this| {
                                    this.child(
                                        div()
                                            .px_3()
                                            .py_1()
                                            .rounded_full()
                                            .bg(p.warning.alpha(0.14))
                                            .text_sm()
                                            .text_color(p.warning)
                                            .child(self.tr("Muted")),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_end()
                                .gap_2()
                                .child(
                                    div()
                                        .text_3xl()
                                        .font_family("Consolas")
                                        .font_weight(gpui_kit::FontWeight::BOLD)
                                        .child(format_ms(display_position)),
                                )
                                .child(
                                    div()
                                        .pb_1()
                                        .text_sm()
                                        .text_color(p.muted_fg)
                                        .child(format!("/ {}", format_ms(duration))),
                                )
                                .child(div().flex_1())
                                .child(
                                    div()
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_xs()
                                        .text_color(p.muted_fg)
                                        .child(self.tr_args(
                                            "frame {frame}",
                                            &[("frame", frame.to_string())],
                                        )),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_xs()
                                        .text_color(p.muted_fg)
                                        .child(format!(
                                            "IN {}  ·  OUT {}",
                                            self.last_mark_in
                                                .map(format_ms)
                                                .unwrap_or_else(|| "—".to_string()),
                                            self.last_mark_out
                                                .map(format_ms)
                                                .unwrap_or_else(|| "—".to_string()),
                                        )),
                                ),
                        )
                        .child(Slider::new(&self.seek_slider).w_full())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().w(px(110.)).child(Input::new(&self.seek_ms)))
                                .child(
                                    Button::new("seek-ms")
                                        .outline()
                                        .label(self.tr("Seek"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let value = this.seek_ms.read(cx).value().trim().to_string();
                                            if let Ok(ms) = value.parse::<i64>() {
                                                this.seek_to_ms(ms);
                                            }
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_wrap()
                                .child(
                                    Button::new("restart")
                                        .ghost()
                                        .icon(IconName::RotateCcw)
                                        .label(self.tr("Restart"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.transport("Restart");
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("seek-back-5")
                                        .outline()
                                        .label("-5s")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.seek_relative(-5000);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("seek-back-1")
                                        .outline()
                                        .label("-1s")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.seek_relative(-1000);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("toggle-play")
                                        .primary()
                                        .icon(if running { IconName::Pause } else { IconName::Play })
                                        .label(if running {
                                            self.tr("Pause")
                                        } else {
                                            self.tr("Play")
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if running {
                                                this.transport("Pause");
                                            } else {
                                                this.transport("Play");
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("seek-forward-1")
                                        .outline()
                                        .label("+1s")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.seek_relative(1000);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("seek-forward-5")
                                        .outline()
                                        .label("+5s")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.seek_relative(5000);
                                            cx.notify();
                                        })),
                                )
                                .child(div().flex_1())
                                .child(
                                    Button::new("mark-in")
                                        .ghost()
                                        .label(self.tr("Mark In"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.mark_at_playhead("in");
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("mark-out")
                                        .danger()
                                        .label(self.tr("Mark Out"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.mark_at_playhead("out");
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("reset-marks")
                                        .ghost()
                                        .label(self.tr("Reset Marks"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.reset_marks();
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_wrap()
                                .child(div().w(px(100.)).child(Input::new(&self.seek_frame)))
                                .child(
                                    Button::new("step-prev-frame")
                                        .outline()
                                        .label("-1f")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.step_frames(-1);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("step-next-frame")
                                        .outline()
                                        .label("+1f")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.step_frames(1);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("seek-frame")
                                        .outline()
                                        .icon(IconName::SkipForward)
                                        .label(self.tr("Seek to frame"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.seek_to_frame(cx);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    div()
                                        .w(px(100.))
                                        .child(Input::new(&self.mark_frame)),
                                )
                                .child(
                                    Button::new("mark-in-frame")
                                        .ghost()
                                        .label(self.tr("Mark In at frame"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.mark_at_frame("in", cx);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("mark-out-frame")
                                        .ghost()
                                        .label(self.tr("Mark Out at frame"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.mark_at_frame("out", cx);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.muted_fg)
                                        .child(self.tr_args(
                                            "playhead frame {frame}",
                                            &[("frame", frame.to_string())],
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .gap_2()
                                .text_xs()
                                .text_color(p.muted_fg)
                                .child(
                                    Icon::new(IconName::Info)
                                        .size(px(13.))
                                        .text_color(p.muted_fg),
                                )
                                .child(self.tr(
                                    "vMix snaps to keyframes when seeking. Marks apply to the frame actually reached.",
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .text_xs()
                                        .text_color(p.muted_fg)
                                        .child(self.tr(
                                            "←/→: 1 frame · Shift+←/→: 5s · Space: Play/Pause · I/O: Mark In/Out · R: Reset",
                                        )),
                                ),
                        )
                )
            })
    }
    fn blank_background_option(
        &self,
        transparent: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.blank_transparent == transparent;
        let label = if transparent {
            self.tr("Transparent")
        } else {
            self.tr("Black")
        };
        let description = if transparent {
            self.tr("Transparent alpha output.")
        } else {
            self.tr("Solid black output.")
        };
        div()
            .id(if transparent {
                "blank-background-transparent"
            } else {
                "blank-background-black"
            })
            .flex_1()
            .min_w(px(0.))
            .flex()
            .items_center()
            .gap_3()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(if selected { p.accent } else { p.border })
            .bg(if selected { p.selection } else { p.muted_bg })
            .cursor_pointer()
            .when(!selected, |this| {
                this.hover(move |style| style.border_color(p.accent))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.blank_transparent = transparent;
                cx.notify();
            }))
            .child(
                div()
                    .w(px(52.))
                    .h(px(34.))
                    .rounded_md()
                    .border_1()
                    .border_color(if transparent { p.muted_fg } else { p.border })
                    .bg(if transparent {
                        p.background
                    } else {
                        rgb(0x000000).into()
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(transparent, |this| {
                        this.child(
                            Icon::new(IconName::Circle)
                                .size(px(14.))
                                .text_color(p.muted_fg),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(label),
                    )
                    .child(div().text_xs().text_color(p.muted_fg).child(description)),
            )
            .when(selected, |this| {
                this.child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_full()
                        .bg(p.accent.alpha(0.18))
                        .text_xs()
                        .text_color(p.text)
                        .child(self.tr("Selected")),
                )
            })
    }

    fn render_blank(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let host = self.selected_host.clone().unwrap_or_default();
        let port = self.selected_port();
        let max = MAX_TOTAL_INPUTS.saturating_sub(self.inputs.len());
        let background = if self.blank_transparent {
            self.tr("Transparent")
        } else {
            self.tr("Black")
        };
        let actions = div().child(self.connection_selector(cx));

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.page_header(
                self.nav_label(PAGE_BLANK),
                self.tr("Create Black or Transparent Blank inputs in bulk."),
                actions,
            ))

            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .bg(p.warning.alpha(0.12))
                    .text_sm()
                    .text_color(p.warning)
                    .child(
                        Icon::new(IconName::TriangleAlert)
                            .size(px(16.))
                            .text_color(p.warning),
                    )
                    .child(
                        div().flex().flex_col().gap_1()
                            .child(self.tr("Creating many inputs at once can crash vMix."))
                            .child(self.tr("The resulting input count may differ.")),
                    ),
            )
            .when(self.selected_host.is_none(), |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .py_10()
                        .rounded_xl()
                        .bg(p.glass)
                        .border_1()
                        .border_color(p.border)
                        .child(
                            Icon::new(IconName::Server)
                                .size(px(26.))
                                .text_color(p.muted_fg),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(p.muted_fg)
                                .child(self.tr("Select a connection.")),
                        ),
                )
            })
            .when(self.selected_host.is_some(), |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .p_5()
                        .rounded_xl()
                        .bg(p.glass)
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
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                .child(format!("{}:{}", host, port)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(p.muted_fg)
                                                .child(self.tr("Target")),
                                        ),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .bg(p.muted_bg)
                                        .text_xs()
                                        .text_color(p.muted_fg)
                                        .child(self.tr_args(
                                            "{current} / {max} inputs",
                                            &[
                                                ("current", self.inputs.len().to_string()),
                                                ("max", MAX_TOTAL_INPUTS.to_string()),
                                            ],
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.muted_fg)
                                        .child(self.tr("Background")),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap_3()
                                        .child(self.blank_background_option(false, p, cx))
                                        .child(self.blank_background_option(true, p, cx)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_end()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(p.muted_fg)
                                                .child(self.tr("Count")),
                                        )
                                        .child(div().w(px(120.)).child(Input::new(&self.blank_count))),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.muted_fg)
                                        .pb_2()
                                        .child(self.tr_args(
                                            "1–{max} / {background}",
                                            &[("max", max.to_string()), ("background", background.clone())],
                                        )),
                                )
                                .child(div().flex_1())
                                .child(
                                    Button::new("blank-generate")
                                        .primary()
                                        .icon(IconName::FilePlus)
                                        .disabled(self.blank_generating || max == 0)
                                        .label(if self.blank_generating {
                                            self.tr("Generating…")
                                        } else {
                                            self.tr("Generate")
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.generate_blanks(cx);
                                            cx.notify();
                                        })),
                                ),
                        )
                        .when(self.blank_confirm, |this| {
                            this.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_3()
                                    .p_4()
                                    .rounded_lg()
                                    .bg(p.background)
                                    .border_1()
                                    .border_color(p.accent.alpha(0.4))
                                    .child(
                                        div()
                                            .text_sm()
                                            .child(self.tr_args(
                                                "This creates {count} {background} Blank inputs on {host}:{port}. Continue?",
                                                &[
                                                    ("count", self.blank_count.read(cx).value().to_string()),
                                                    ("background", background.clone()),
                                                    ("host", host.clone()),
                                                    ("port", port.to_string()),
                                                ],
                                            )),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap_2()
                                            .child(
                                                Button::new("blank-cancel")
                                                    .outline()
                                                    .label(self.tr("Cancel"))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.blank_confirm = false;
                                                        cx.notify();
                                                    })),
                                            )
                                            .child(
                                                Button::new("blank-confirm")
                                                    .primary()
                                                    .disabled(self.blank_generating)
                                                    .label(self.tr("Create blanks"))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.confirm_blanks(cx);
                                                        cx.notify();
                                                    })),
                                            ),
                                    ),
                            )
                        })
                        .when(self.blank_generating, |this| {
                            this.child(
                                div()
                                    .text_sm()
                                    .text_color(p.muted_fg)
                                    .child(self.tr("Creating…")),
                            )
                        }),
                )
            })
    }
    fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let actions = div().child(
            Button::new("save-settings")
                .primary()
                .icon(IconName::Check)
                .label(self.tr("Save"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.save_settings(cx);
                    cx.notify();
                })),
        );
        let content: gpui_kit::AnyElement = match self.settings_tab {
            0 => self.render_settings_general(cx).into_any_element(),
            1 => self.render_settings_server(cx).into_any_element(),
            2 => self.render_settings_logging(cx).into_any_element(),
            _ => self.render_settings_updates(cx).into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.page_header(
                self.nav_label(PAGE_SETTINGS),
                self.tr("Configure appearance, server and logging."),
                actions,
            ))
            .child(
                TabBar::new("settings-tabs")
                    .segmented()
                    .selected_index(self.settings_tab)
                    .on_click(cx.listener(|this, index, _, cx| {
                        this.settings_tab = *index;
                        cx.notify();
                    }))
                    .child(Tab::new().label(self.tr("General")))
                    .child(Tab::new().label(self.tr("Server")))
                    .child(Tab::new().label(self.tr("Logging")))
                    .child(Tab::new().label(self.tr("Updates"))),
            )
            .child(content)
    }

    fn render_settings_general(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_5()
                    .rounded_xl()
                    .bg(p.glass)
                    .border_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(self.tr("Appearance")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .child(
                                div()
                                    .w(px(140.))
                                    .text_color(p.muted_fg)
                                    .child(self.tr("Theme")),
                            )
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
                            .child(
                                div()
                                    .w(px(140.))
                                    .text_color(p.muted_fg)
                                    .child(self.tr("Density")),
                            )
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
                            .child(
                                div()
                                    .w(px(140.))
                                    .text_color(p.muted_fg)
                                    .child(self.tr("Language")),
                            )
                            .child(self.language_chip("system", self.tr("System"), cx))
                            .children(self.i18n.available().into_iter().map(
                                |(code, _, native_name)| self.language_chip(&code, native_name, cx),
                            )),
                    )
                    .child(
                        div().text_xs().text_color(p.muted_fg).child(
                            self.tr_args(
                                "Add a language by placing a JSON file in {path}.",
                                &[(
                                    "path",
                                    crate::i18n::locales_dir()
                                        .map(|path| path.display().to_string())
                                        .unwrap_or_else(|| "locales".to_string()),
                                )],
                            ),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_5()
                    .rounded_xl()
                    .bg(p.glass)
                    .border_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(self.tr("Connection defaults")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.muted_fg)
                                            .child(self.tr("Default vMix IP")),
                                    )
                                    .child(div().w(px(220.)).child(Input::new(&self.settings_ip))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.muted_fg)
                                            .child(self.tr("Default port")),
                                    )
                                    .child(
                                        div().w(px(100.)).child(Input::new(&self.settings_port)),
                                    ),
                            ),
                    ),
            )
    }

    fn render_settings_server(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_5()
            .rounded_xl()
            .bg(p.glass)
            .border_1()
            .border_color(p.border)
            .child(
                div()
                    .text_lg()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(self.tr("HTTP server / Multiviewer")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .w(px(160.))
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(self.tr("HTTP server")),
                    )
                    .child(
                        Switch::new("http-enabled")
                            .checked(self.settings_http_enabled)
                            .on_click(cx.listener(|this, checked, _, cx| {
                                this.settings_http_enabled = *checked;
                                cx.notify();
                            })),
                    )
                    .child(div().text_sm().text_color(p.muted_fg).child(
                        if self.settings_http_enabled {
                            self.tr("Enabled")
                        } else {
                            self.tr("Disabled")
                        },
                    )),
            )
            .child(
                div().flex().items_end().gap_2().child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.muted_fg)
                                .child(self.tr("Port / Bind")),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(100.))
                                        .child(Input::new(&self.settings_http_port)),
                                )
                                .child(
                                    div()
                                        .w(px(220.))
                                        .child(Input::new(&self.settings_http_bind)),
                                ),
                        )
                        .child(
                            div().flex().flex_wrap().gap_1().children(
                                std::iter::once(("0.0.0.0".to_string(), self.tr("All interfaces")))
                                    .chain(std::iter::once((
                                        "127.0.0.1".to_string(),
                                        self.tr("Loopback"),
                                    )))
                                    .chain(
                                        self.interfaces
                                            .iter()
                                            .filter(|interface| interface.is_up)
                                            .map(|interface| {
                                                (
                                                    interface.ip_address.clone(),
                                                    format!(
                                                        "{} ({})",
                                                        interface.ip_address, interface.name
                                                    ),
                                                )
                                            }),
                                    )
                                    .map(|(address, label)| {
                                        let selected =
                                            self.settings_http_bind.read(cx).value().trim()
                                                == address;
                                        let address_for_click = address.clone();
                                        div()
                                            .id(format!("bind-{address}"))
                                            .px_2()
                                            .py_1()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(if selected {
                                                p.accent
                                            } else {
                                                p.border
                                            })
                                            .bg(if selected { p.selection } else { p.muted_bg })
                                            .text_xs()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.settings_http_bind.update(cx, |state, cx| {
                                                    state.set_value(
                                                        address_for_click.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                });
                                                cx.notify();
                                            }))
                                            .child(label)
                                    }),
                            ),
                        ),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .w(px(160.))
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(self.tr("Multiviewer")),
                    )
                    .child(
                        Switch::new("multiview-enabled")
                            .checked(self.settings_multiview_enabled)
                            .on_click(cx.listener(|this, checked, _, cx| {
                                this.settings_multiview_enabled = *checked;
                                cx.notify();
                            })),
                    ),
            )
            .child({
                let status = self.http_status.clone().unwrap_or_default();
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_xs()
                    .text_color(p.muted_fg)
                    .child(if status.running {
                        self.tr_args(
                            "Running on port {port}",
                            &[("port", status.port.to_string())],
                        )
                    } else {
                        self.tr("Stopped")
                    })
                    .children(
                        status
                            .urls
                            .iter()
                            .map(|url| div().text_xs().text_color(p.accent).child(url.clone())),
                    )
                    .when_some(status.last_error.clone(), |this, error| {
                        this.child(div().text_xs().text_color(p.danger).child(error))
                    })
                    .child(self.tr("HTTP server start/stop is applied on Save."))
            })
    }

    fn render_settings_logging(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_5()
            .rounded_xl()
            .bg(p.glass)
            .border_1()
            .border_color(p.border)
            .child(
                div()
                    .text_lg()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(self.tr("Logging")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .w(px(160.))
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(self.tr("Logging")),
                    )
                    .child(
                        Switch::new("logging-enabled")
                            .checked(self.settings_log_enabled)
                            .on_click(cx.listener(|this, checked, _, cx| {
                                this.settings_log_enabled = *checked;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(160.))
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(self.tr("Level")),
                    )
                    .children(
                        ["error", "warn", "info", "debug", "trace"]
                            .iter()
                            .map(|level| {
                                let selected = self.settings_log_level == *level;
                                let level = level.to_string();
                                let level_for_click = level.clone();
                                Button::new(format!("settings-level-{level}"))
                                    .ghost()
                                    .toggled(selected)
                                    .selected(selected)
                                    .label(level)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.settings_log_level = level_for_click.clone();
                                        cx.notify();
                                    }))
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .w(px(160.))
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(self.tr("Save to file")),
                    )
                    .child(
                        Switch::new("logging-file")
                            .checked(self.settings_log_file)
                            .on_click(cx.listener(|this, checked, _, cx| {
                                this.settings_log_file = *checked;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("settings-open-logs")
                            .ghost()
                            .icon(IconName::FolderOpen)
                            .label(self.tr("Open logs directory"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_logs_directory();
                                cx.notify();
                            })),
                    ),
            )
    }

    fn render_settings_updates(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_5()
            .rounded_xl()
            .bg(p.glass)
            .border_1()
            .border_color(p.border)
            .child(div().text_lg().font_weight(gpui_kit::FontWeight::SEMIBOLD).child(self.tr("Updates")))
            .child(
                div()
                    .text_sm()
                    .text_color(p.muted_fg)
                    .child(self.tr_args(
                        "Current version v{version}.",
                        &[("version", env!("CARGO_PKG_VERSION").to_string())],
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("check-updates")
                            .primary()
                            .icon(IconName::RefreshCw)
                            .label(if self.update_checking {
                                self.tr("Checking…")
                            } else {
                                self.tr("Check for updates")
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.update_checking {
                                    this.check_updates();
                                }
                                cx.notify();
                            })),
                    )
                    .when(self.update_download_url.is_some(), |this| {
                        this.child(
                            Button::new("download-update")
                                .primary()
                                .icon(IconName::Download)
                                .label(if self.update_downloading {
                                    self.tr("Downloading installer…")
                                } else {
                                    self.tr("Download & install")
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if !this.update_downloading {
                                        this.download_update();
                                    }
                                    cx.notify();
                                })),
                        )
                    })
                    .when(self.update_download_url.is_some(), |this| {
                        this.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .p_3()
                                .rounded_lg()
                                .bg(p.muted_bg)
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_sm()
                                                .child(self.tr("Install silently after download")),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(p.muted_fg)
                                                .child(self.tr(
                                                    "The app exits and runs the verified installer silently.",
                                                )),
                                        ),
                                )
                                .child(
                                    Switch::new("silent-update")
                                        .checked(self.update_silent_install)
                                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                            this.update_silent_install = *checked;
                                            cx.notify();
                                        })),
                                ),
                        )
                    })
                    .when_some(self.update_url.clone(), |this, url| {
                        this.child(
                            Button::new("open-update-release")
                                .outline()
                                .icon(IconName::ExternalLink)
                                .label(self.tr("Open release"))
                                .on_click(cx.listener(move |this, _, _, _cx| {
                                    this.open_url(&url);
                                })),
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
                    .child(self.tr(
                        "Signed automatic installation is enabled after packaging/feed publication.",
                    )),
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
            .child(self.tr(label))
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
            .child(self.tr(label))
    }

    fn language_chip(
        &self,
        code: &str,
        label: String,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let p = palette(cx.theme());
        let selected = self.settings_locale == code;
        let code = code.to_string();
        div()
            .id(format!("locale-{code}"))
            .px_3()
            .py_1()
            .rounded_md()
            .bg(if selected { p.selection } else { p.muted_bg })
            .border_1()
            .border_color(if selected { p.accent } else { p.border })
            .text_color(if selected { p.text } else { p.muted_fg })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.set_locale(&code, window, cx);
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
            .child(self.tr(label))
    }

    fn render_about(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let links = [
            (
                "Report issues",
                "https://github.com/MikanseiLaboratory/vmix-utility/issues",
                IconName::TriangleAlert,
            ),
            (
                "Documentation",
                "https://github.com/MikanseiLaboratory/vmix-utility#readme",
                IconName::FileText,
            ),
            (
                "Contribute",
                "https://github.com/MikanseiLaboratory/vmix-utility/blob/master/CONTRIBUTING.md",
                IconName::GitBranch,
            ),
            (
                "GitHub repository",
                "https://github.com/MikanseiLaboratory/vmix-utility",
                IconName::Code,
            ),
            (
                "Mikansei Laboratory",
                "https://mikanseilaboratory.github.io/",
                IconName::Globe,
            ),
            (
                "Twitch support",
                "https://subs.twitch.tv/flowingspdg",
                IconName::Heart,
            ),
            (
                "Discord",
                "https://discord.gg/YUbmg9Hq37",
                IconName::MessageCircle,
            ),
            (
                "License (PolyForm Shield)",
                "https://github.com/MikanseiLaboratory/vmix-utility/blob/master/LICENSE",
                IconName::FileText,
            ),
        ];
        let actions = div().child(
            Button::new("open-donation")
                .primary()
                .icon(IconName::Heart)
                .label(self.tr("Support the project"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_donation = true;
                    cx.notify();
                })),
        );

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.page_header(
                self.nav_label(PAGE_ABOUT),
                self.tr("A desktop utility for vMix operators."),
                actions,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .p_5()
                    .rounded_xl()
                    .bg(p.glass)
                    .border_1()
                    .border_color(p.border)
                    .child(
                        gpui_kit::img(logo_path())
                            .size(px(56.))
                            .rounded_xl(),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_2xl()
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .child("vmix-utility"),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py_1()
                                            .rounded_full()
                                            .bg(p.muted_bg)
                                            .text_xs()
                                            .text_color(p.muted_fg)
                                            .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
                                    ),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(p.muted_fg)
                                    .child(self.tr("A desktop utility for vMix operators.")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .text_xs()
                                    .text_color(p.muted_fg)
                                    .child("GPUI Kit")
                                    .child("Rust")
                                    .child("vmix-rs"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .rounded_xl()
                    .bg(p.glass)
                    .border_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(self.tr("App information")),
                    )
                    .child(
                        div()
                            .grid()
                            .grid_cols(2)
                            .gap_2()
                            .text_sm()
                            .child(self.tr("Version"))
                            .child(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .child(self.tr("Build"))
                            .child(if cfg!(debug_assertions) {
                                "debug".to_string()
                            } else {
                                "release".to_string()
                            })
                            .child(self.tr("Platform"))
                            .child(format!("{} {}", std::env::consts::OS, std::env::consts::ARCH))
                            .child(self.tr("Config folder"))
                            .child(
                                self.core
                                    .config
                                    .path()
                                    .and_then(|path| path.parent().map(|p| p.display().to_string()))
                                    .unwrap_or_else(|| "-".to_string()),
                            ),
                    ),
            )            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .rounded_xl()
                    .bg(p.glass)
                    .border_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(self.tr("Project links")),
                    )
                    .children(links.iter().enumerate().map(|(index, (label, url, icon))| {
                        let url = url.to_string();
                        div()
                            .id(("about-link", index))
                            .flex()
                            .items_center()
                            .gap_3()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|style| style.bg(p.muted_bg))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_url(&url);
                                cx.notify();
                            }))
                            .child(
                                Icon::new(*icon)
                                    .size(px(16.))
                                    .text_color(p.muted_fg),
                            )
                            .child(div().flex_1().text_sm().child(self.tr(label)))
                            .child(
                                Icon::new(IconName::ExternalLink)
                                    .size(px(14.))
                                    .text_color(p.muted_fg),
                            )
                    })),
            )

            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_xl()
                    .bg(p.glass)
                    .border_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(self.tr("Special thanks")),
                    )
                    .children([
                        (
                            "Shugo \"FlowingSPDG\" Kawamura",
                            self.tr("Original author and maintainer."),
                            "https://github.com/FlowingSPDG",
                        ),
                        (
                            "Guleruun",
                            self.tr("Logo design."),
                            "https://x.com/guleruun",
                        ),
                    ]
                    .iter()
                    .enumerate()
                    .map(|(index, (name, description, url))| {
                        let url = url.to_string();
                        div()
                            .id(format!("thanks-{index}"))
                            .flex()
                            .items_center()
                            .gap_3()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|style| style.bg(p.muted_bg))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_url(&url);
                                cx.notify();
                            }))
                            .child(
                                Icon::new(IconName::Code)
                                    .size(px(16.))
                                    .text_color(p.muted_fg),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_sm().child(*name))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.muted_fg)
                                            .child(description.clone()),
                                    ),
                            )
                            .child(
                                Icon::new(IconName::ExternalLink)
                                    .size(px(14.))
                                    .text_color(p.muted_fg),
                            )
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_xl()
                    .bg(p.glass)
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
                                    .child(self.tr("License")),
                            )
                            .child(div().flex_1())
                            .child(
                                Button::new("open-license")
                                    .ghost()
                                    .icon(IconName::ExternalLink)
                                    .label(self.tr("View license on GitHub"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_url(
                                            "https://github.com/MikanseiLaboratory/vmix-utility/blob/master/LICENSE",
                                        );
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id("license-scroll")
                            .h(px(220.))
                            .overflow_y_scroll()
                            .p_3()
                            .rounded_md()
                            .bg(p.background)
                            .border_1()
                            .border_color(p.border)
                            .font_family("Consolas")
                            .text_xs()
                            .text_color(p.muted_fg)
                            .child(include_str!("../../LICENSE")),
                    ),
            )
    }

    fn render_donation_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("donation-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(p.background.alpha(0.78))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_donation(false);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .relative()
                    .w(px(420.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .p_6()
                    .rounded_xl()
                    .bg(p.glass)
                    .border_1()
                    .border_color(p.border)
                    .shadow_lg()
                    .child(
                        div()
                            .size(px(48.))
                            .rounded_full()
                            .bg(p.accent.alpha(0.15))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::new(IconName::Heart)
                                    .size(px(24.))
                                    .text_color(p.accent),
                            ),
                    )
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(self.tr("Support the project")),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(p.muted_fg)
                            .text_center()
                            .child(self.tr("Your support keeps development going.")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("donation-cancel")
                                    .outline()
                                    .label(self.tr("Close"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_donation(false);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("donation-never")
                                    .ghost()
                                    .label(self.tr("Don't show again"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_donation(true);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("donation-twitch")
                                    .primary()
                                    .icon(IconName::Heart)
                                    .label(self.tr("Donate via Twitch"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_url("https://subs.twitch.tv/flowingspdg");
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
    }

    fn render_multiview(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let status = self.http_status.clone().unwrap_or_default();
        let multiviewer_enabled = self.core.config.settings().multiviewer_enabled;
        let host = self.selected_host.clone().unwrap_or_default();
        let bind = self.core.config.settings().http_server_bind;
        let port = if status.port == 0 {
            self.core.config.settings().http_server_port
        } else {
            status.port
        };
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
            let url_host = if bind == "0.0.0.0" {
                "127.0.0.1"
            } else {
                &bind
            };
            format!("http://{url_host}:{port}")
        };
        let query = if host.is_empty() {
            String::new()
        } else if let Some(input) = &self.multiview_input {
            format!(
                "?host={}&input={}",
                urlencoding::encode(&host),
                urlencoding::encode(input)
            )
        } else {
            format!("?host={}", urlencoding::encode(&host))
        };
        let url = format!("{}/multiview{}", base.trim_end_matches('/'), query);
        let copy_url = url.clone();
        let open_url = url.clone();

        let mut ordered: Vec<&VmixInput> = Vec::new();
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

        let actions = div()
            .flex()
            .items_center()
            .gap_2()
            .child(self.connection_selector(cx))
            .child(
                Button::new("refresh-server")
                    .ghost()
                    .icon(IconName::RefreshCw)
                    .label(self.tr("Refresh"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.http_status = Some(this.core.http_server_status());
                        cx.notify();
                    })),
            )
            .child(
                Button::new("open-multiview")
                    .primary()
                    .icon(IconName::ExternalLink)
                    .disabled(!multiviewer_enabled || !status.running)
                    .label(self.tr("Open in browser"))
                    .on_click(cx.listener(move |this, _, _, _cx| {
                        this.open_url(&open_url);
                    })),
            );

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.page_header(
                self.nav_label(PAGE_MULTIVIEW),
                self.tr("Browser multiviewer for the selected vMix host."),
                actions,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_4()
                    .rounded_xl()
                    .bg(p.glass)
                    .border_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(self.tr("Multiview setup")),
                    )
                    .child(
                        div().text_sm().text_color(p.muted_fg).child(
                            self.tr("1. Enable the HTTP server and Multiviewer in Settings."),
                        ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(p.muted_fg)
                            .child(self.tr("2. Start the server, then open the generated URL.")),
                    )
                    .child(div().text_sm().text_color(p.muted_fg).child(self.tr(
                        "3. Use host to choose the vMix machine and input to highlight an input.",
                    )))
                    .child(
                        div().text_sm().text_color(p.muted_fg).child(
                            self.tr("4. Add the URL to OBS or a browser as a Browser Source."),
                        ),
                    ),
            )
            .when(!multiviewer_enabled, |this| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .p_3()
                        .rounded_lg()
                        .bg(p.warning.alpha(0.12))
                        .text_sm()
                        .text_color(p.warning)
                        .child(Icon::new(IconName::TriangleAlert).size(px(16.)))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(self.tr("Multiviewer is disabled in Settings."))
                                .child(self.tr("Enable it under Settings > Server.")),
                        ),
                )
            })
            .when(!status.running, |this| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_4()
                        .py_3()
                        .rounded_lg()
                        .bg(p.warning.alpha(0.12))
                        .text_sm()
                        .text_color(p.warning)
                        .child(
                            Icon::new(IconName::TriangleAlert)
                                .size(px(16.))
                                .text_color(p.warning),
                        )
                        .child(
                            self.tr("The HTTP server is stopped. Enable it in Settings and Save."),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_xl()
                    .bg(p.glass)
                    .border_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Icon::new(if status.running {
                                    IconName::Globe
                                } else {
                                    IconName::Globe
                                })
                                .size(px(16.))
                                .text_color(if status.running { p.success } else { p.danger }),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .child(self.tr("Multiview URL")),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .rounded_full()
                                    .bg(if status.running {
                                        p.success.alpha(0.14)
                                    } else {
                                        p.danger.alpha(0.14)
                                    })
                                    .text_xs()
                                    .text_color(if status.running { p.success } else { p.danger })
                                    .child(if status.running {
                                        self.tr("Server running")
                                    } else {
                                        self.tr("Server stopped")
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .p_3()
                            .rounded_lg()
                            .bg(p.background)
                            .border_1()
                            .border_color(p.border)
                            .child(
                                div()
                                    .flex_1()
                                    .font_family("Consolas")
                                    .text_sm()
                                    .text_color(p.text)
                                    .child(url.clone()),
                            )
                            .child(
                                Button::new("copy-multiview-url")
                                    .ghost()
                                    .icon(IconName::Copy)
                                    .label(self.tr("Copy URL"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.copy_text(copy_url.clone(), cx);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.muted_fg)
                            .child(format!("HTTP :{}  /  bind {}", status.port, status.bind)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_xl()
                    .bg(p.glass)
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
                                    .child(self.tr("Highlight input")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.muted_fg)
                                    .child(self.tr("Select an input to highlight.")),
                            )
                            .child(div().flex_1())
                            .child(
                                Button::new("clear-multiview-input")
                                    .ghost()
                                    .label(self.tr("All inputs"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.multiview_input = None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .when(ordered.is_empty(), |this| {
                        this.child(
                            div()
                                .text_sm()
                                .text_color(p.muted_fg)
                                .child(self.tr("No inputs.")),
                        )
                    })
                    .child(
                        div()
                            .id("multiview-inputs")
                            .h(px(380.))
                            .overflow_y_scroll()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .children(ordered.iter().enumerate().map(|(index, input)| {
                                let key = input.key.clone();
                                let selected =
                                    self.multiview_input.as_deref() == Some(input.key.as_str());
                                div()
                                    .id(format!("multiview-input-{index}"))
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .w(px(210.))
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(if selected { p.accent } else { p.border })
                                    .bg(if selected { p.selection } else { p.muted_bg })
                                    .text_sm()
                                    .text_color(if selected { p.text } else { p.muted_fg })
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(p.selection))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.multiview_input = Some(key.clone());
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.muted_fg)
                                            .child(input.number.to_string()),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .truncate()
                                            .child(
                                                input
                                                    .short_title
                                                    .clone()
                                                    .unwrap_or_else(|| input.title.clone()),
                                            ),
                                    )
                            })),
                    ),
            )
    }
    fn render_logs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        if self.log_follow {
            self.logs_scroll.scroll_to_bottom();
        }
        let query = self.log_search.read(cx).value().trim().to_lowercase();
        let all_lines: Vec<LogLine> = if self.log_paused {
            self.log_frozen.clone()
        } else {
            snapshot(None, Some(2000))
        };
        let mut lines: Vec<LogLine> = all_lines
            .into_iter()
            .filter(|line| {
                let rank = |value: &str| match value.to_ascii_lowercase().as_str() {
                    "error" => 0,
                    "warn" | "warning" => 1,
                    "info" => 2,
                    "debug" => 3,
                    "trace" => 4,
                    _ => 5,
                };
                let level_ok = self.log_level_filter == "all"
                    || rank(&line.level) <= rank(&self.log_level_filter);
                let source_ok = self.log_source_filter == "all"
                    || line
                        .source
                        .to_lowercase()
                        .contains(&self.log_source_filter.to_lowercase());
                let query_ok = query.is_empty()
                    || line.message.to_lowercase().contains(&query)
                    || line.source.to_lowercase().contains(&query)
                    || line.timestamp.to_lowercase().contains(&query);
                level_ok && source_ok && query_ok
            })
            .collect();
        let total_lines = lines.len();
        if lines.len() > self.log_visible_limit {
            lines = lines.split_off(lines.len() - self.log_visible_limit);
        }
        let copy_text = lines
            .iter()
            .map(|line| {
                format!(
                    "{} [{}] {} {}",
                    line.timestamp, line.level, line.source, line.message
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let export_text = copy_text.clone();
        let actions = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("export-logs")
                    .outline()
                    .icon(IconName::Download)
                    .label(self.tr("Export logs"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let text = export_text.clone();
                        let tx = this.tx.clone();
                        let title = this.tr("Save log file");
                        std::thread::spawn(move || {
                            let path = rfd::FileDialog::new()
                                .set_title(title)
                                .set_file_name("vmix-utility-logs.txt")
                                .add_filter("Text", &["txt", "log"])
                                .save_file();
                            let _ = tx.send(AppEvent::ExportLogs { path, text });
                        });
                        cx.notify();
                    })),
            )
            .child(
                Button::new("copy-logs")
                    .outline()
                    .icon(IconName::Copy)
                    .label(self.tr("Copy logs"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.copy_text(copy_text.clone(), cx);
                        cx.notify();
                    })),
            )
            .when(total_lines > self.log_visible_limit, |this| {
                this.child(
                    Button::new("show-more-logs")
                        .outline()
                        .label(self.tr("Show more"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.log_visible_limit = (this.log_visible_limit + 200).min(2000);
                            cx.notify();
                        })),
                )
            })
            .child(
                Button::new("toggle-log-pause")
                    .when(self.log_paused, |button| button.primary())
                    .when(!self.log_paused, |button| button.outline())
                    .label(if self.log_paused {
                        self.tr("Resume")
                    } else {
                        self.tr("Pause")
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.log_paused {
                            this.log_frozen = snapshot(None, Some(2000));
                        }
                        this.log_paused = !this.log_paused;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("toggle-log-follow")
                    .when(self.log_follow, |button| button.primary())
                    .when(!self.log_follow, |button| button.outline())
                    .label(self.tr("Follow"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.log_follow = !this.log_follow;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("open-log-directory")
                    .ghost()
                    .icon(IconName::FolderOpen)
                    .label(self.tr("Open logs directory"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_logs_directory();
                        cx.notify();
                    })),
            );

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.page_header(
                self.nav_label(PAGE_LOGS),
                self.tr("Application and server log stream."),
                actions,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(div().w(px(260.)).child(Input::new(&self.log_search)))
                    .children(
                        ["all", "error", "warn", "info", "debug", "trace"]
                            .iter()
                            .map(|level| {
                                let selected = self.log_level_filter == *level;
                                let level = level.to_string();
                                let level_for_click = level.clone();
                                div()
                                    .id(format!("log-filter-{level}"))
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(if selected { p.accent } else { p.border })
                                    .bg(if selected { p.selection } else { p.surface })
                                    .text_xs()
                                    .text_color(if selected { p.text } else { p.muted_fg })
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.log_level_filter = level_for_click.clone();
                                        cx.notify();
                                    }))
                                    .child(if level == "all" {
                                        self.tr("All")
                                    } else {
                                        level.clone()
                                    })
                            }),
                    )
                    .children(["all", "app", "server"].iter().map(|source| {
                        let selected = self.log_source_filter == *source;
                        let source = source.to_string();
                        let source_for_click = source.clone();
                        div()
                            .id(format!("log-source-{source}"))
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(if selected { p.accent } else { p.border })
                            .bg(if selected { p.selection } else { p.surface })
                            .text_xs()
                            .text_color(if selected { p.text } else { p.muted_fg })
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.log_source_filter = source_for_click.clone();
                                cx.notify();
                            }))
                            .child(if source == "all" {
                                self.tr("All")
                            } else {
                                source.clone()
                            })
                    })),
            )
            .child(
                div()
                    .rounded_xl()
                    .border_1()
                    .border_color(p.border)
                    .bg(p.glass)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .px_4()
                            .py_2()
                            .bg(p.muted_bg)
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(p.muted_fg)
                            .child(div().w(px(170.)).child(self.tr("Time")))
                            .child(div().w(px(64.)).child(self.tr("Level")))
                            .child(div().w(px(68.)).child(self.tr("Source")))
                            .child(div().flex_1().child(self.tr("Message"))),
                    )
                    .when(lines.is_empty(), |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_2()
                                .py_10()
                                .child(
                                    Icon::new(IconName::Terminal)
                                        .size(px(24.))
                                        .text_color(p.muted_fg),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(p.muted_fg)
                                        .child(self.tr("No log entries.")),
                                ),
                        )
                    })
                    .child({
                        let log_lines = std::sync::Arc::new(lines);
                        gpui_kit::uniform_list(
                            "log-scroll",
                            log_lines.len(),
                            move |range, _window, _cx| {
                                range
                                    .map(|index| {
                                        let line = &log_lines[index];
                                        let color = match line.level.to_lowercase().as_str() {
                                            "error" => p.danger,
                                            "warn" => p.warning,
                                            "info" => p.accent,
                                            "debug" | "trace" => p.muted_fg,
                                            _ => p.text,
                                        };
                                        div()
                                            .flex()
                                            .items_start()
                                            .gap_2()
                                            .px_4()
                                            .py_1()
                                            .border_b_1()
                                            .border_color(p.border)
                                            .font_family("Consolas")
                                            .text_xs()
                                            .hover(move |style| style.bg(p.muted_bg))
                                            .child(
                                                div()
                                                    .w(px(170.))
                                                    .text_color(p.muted_fg)
                                                    .child(line.timestamp.clone()),
                                            )
                                            .child(
                                                div().w(px(64.)).child(
                                                    div()
                                                        .px_2()
                                                        .rounded_md()
                                                        .bg(color.alpha(0.12))
                                                        .text_color(color)
                                                        .child(line.level.to_uppercase()),
                                                ),
                                            )
                                            .child(
                                                div()
                                                    .w(px(68.))
                                                    .text_color(p.muted_fg)
                                                    .child(line.source.clone()),
                                            )
                                            .child(div().flex_1().child(line.message.clone()))
                                    })
                                    .collect::<Vec<_>>()
                            },
                        )
                        .h(px(470.))
                        .track_scroll(&self.logs_scroll)
                    }),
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
                    .bg(p.glass)
                    .border_1()
                    .border_color(p.border)
                    .text_color(p.muted_fg)
                    .child(self.tr("This page is not implemented yet.")),
            )
    }
}

fn friendly_error_text(i18n: &I18n, raw: &str) -> String {
    let lower = raw.to_lowercase();
    let translated = i18n.tr(raw);
    if translated != raw || raw.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c)) {
        let technical = lower.contains("os error")
            || lower.contains("error sending request")
            || lower.contains("reqwest")
            || lower.contains("connection refused")
            || lower.contains("connection could be made")
            || lower.contains("tcp connect")
            || lower.contains("timed out")
            || lower.contains("deadline")
            || lower.contains("panicked")
            || lower.contains("invalid certificate");
        if technical {
            if let Some((prefix, _)) = raw.split_once(": ") {
                return format!(
                    "{}。{}",
                    prefix.trim_end_matches(['。', '：', ':']),
                    i18n.tr("See Details for the technical message.")
                );
            }
        }
        return translated;
    }
    if lower.contains("10061")
        || lower.contains("actively refused")
        || lower.contains("connection refused")
        || lower.contains("tcp connect")
        || lower.contains("connection could be made")
    {
        return i18n.tr(
            "vMix refused the connection. Check that vMix is running and the IP/port are correct.",
        );
    }
    if lower.contains("timed out") || lower.contains("timeout") || lower.contains("deadline") {
        return i18n.tr("vMix did not respond. Check the network and vMix.");
    }
    if lower.contains("401") || lower.contains("403") || lower.contains("unauthorized") {
        return i18n.tr("vMix returned an authorization error. Check the Web Controller settings.");
    }
    if lower.contains("404") || lower.contains("not found") {
        return i18n.tr("Requested item was not found.");
    }
    if lower.contains("500") || lower.contains("502") || lower.contains("503") {
        return i18n.tr("vMix returned a server error.");
    }
    if lower.contains("could not open") || lower.contains("failed to open") {
        return i18n.tr("Could not open the window.");
    }
    i18n.tr("The operation failed. Open Details for the technical message.")
}

fn is_special_shortcut_target(key: &str) -> bool {
    matches!(
        key,
        "0" | "-1" | "Dynamic1" | "Dynamic2" | "Dynamic3" | "Dynamic4"
    )
}

fn shortcut_category(name: &str) -> &'static str {
    let name = name.to_lowercase();
    if name.starts_with("stinger") || name.starts_with("overlay") {
        return "overlay";
    }
    if matches!(
        name.as_str(),
        "cut"
            | "fade"
            | "zoom"
            | "wipe"
            | "slide"
            | "fly"
            | "flyrotate"
            | "crosszoom"
            | "cube"
            | "merge"
    ) {
        return "transition";
    }
    if name.starts_with("play")
        || name.starts_with("pause")
        || name.starts_with("restart")
        || name.starts_with("seek")
        || name.starts_with("setposition")
        || name.starts_with("setrate")
    {
        return "playback";
    }
    if name.starts_with("audio")
        || name.contains("volume")
        || name.contains("mute")
        || name.contains("solo")
    {
        return "audio";
    }
    if name.starts_with("record")
        || name.starts_with("stream")
        || name.starts_with("output")
        || name.starts_with("external")
        || name.starts_with("multicorder")
        || name.starts_with("replay")
        || name.starts_with("fullscreen")
    {
        return "output";
    }
    if name.starts_with("previewinput")
        || name.starts_with("setinputname")
        || name.starts_with("addinput")
        || name.starts_with("removeinput")
        || name.starts_with("select")
        || name.starts_with("list")
    {
        return "input";
    }
    "other"
}

fn display_list_item(title: &str, full_path: bool) -> String {
    if full_path {
        title.to_string()
    } else {
        title
            .rsplit([char::from(92), char::from(47)])
            .next()
            .unwrap_or(title)
            .to_string()
    }
}

fn format_ms(millis: i64) -> String {
    let millis = millis.max(0);
    let seconds = millis / 1000;
    format!(
        "{:02}:{:02}.{:03}",
        seconds / 60,
        seconds % 60,
        millis % 1000
    )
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

fn section_label(title: String, p: Palette) -> impl IntoElement {
    div()
        .px_3()
        .pt_4()
        .pb_1()
        .text_xs()
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(p.muted_fg)
        .child(title)
}

fn nav_icon(index: usize) -> IconName {
    match index {
        0 => IconName::Server,
        1 => IconName::Zap,
        2 => IconName::FilePlus,
        3 => IconName::List,
        4 => IconName::ListVideo,
        5 => IconName::Play,
        6 => IconName::Monitor,
        7 => IconName::Terminal,
        8 => IconName::Settings,
        _ => IconName::Info,
    }
}

impl Shell {
    fn nav_item(
        &self,
        index: usize,
        narrow: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let selected = self.nav == index;
        let label = self.nav_label(index);
        div()
            .id(index)
            .w_full()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .rounded_lg()
            .cursor_pointer()
            .when(narrow, |this| this.justify_center())
            .bg(if selected { p.selection } else { p.sidebar })
            .hover(move |this| this.bg(p.muted_bg))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_nav(index);
                if index == PAGE_SEEKER {
                    let handle = this.seeker_focus.clone();
                    cx.defer_in(window, move |_this, window, cx| {
                        window.focus(&handle, cx);
                    });
                }
                cx.notify();
            }))
            .child(
                Icon::new(nav_icon(index))
                    .size(px(18.))
                    .text_color(if selected { p.accent } else { p.muted_fg }),
            )
            .when(!narrow, |this| {
                this.child(
                    div()
                        .flex_1()
                        .text_sm()
                        .when(selected, |this| {
                            this.font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        })
                        .text_color(if selected { p.text } else { p.muted_fg })
                        .child(label),
                )
            })
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx.theme());
        let narrow = window.bounds().size.width < px(1000.);
        let sidebar_width = if narrow { px(64.) } else { px(238.) };
        let production = self.tr("Production");
        let tools = self.tr("Tools");
        let system = self.tr("System");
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
            .unwrap_or_else(|| self.tr("No connection"));
        let connection_count = self.statuses.len();
        let online_count = self
            .statuses
            .iter()
            .filter(|status| status.status == "Connected")
            .count();
        let connections_label = self.tr_args(
            "{online} / {total} connected",
            &[
                ("online", online_count.to_string()),
                ("total", connection_count.to_string()),
            ],
        );
        let server = self.http_status.clone().unwrap_or_default();
        let server_label = if server.running {
            format!("HTTP :{}", server.port)
        } else {
            self.tr("HTTP off")
        };
        let shell_keys = cx.entity().downgrade();
        let production_items = [0usize, 3, 4, 5, 6];
        let tool_items = [1usize, 2];
        let system_items = [7usize, 8, 9];

        div()
            .id("shell-root")
            .track_focus(&self.shell_focus)
            .focusable()
            .on_key_down(move |event, _window, cx| {
                let key = event.keystroke.key.clone();
                let shift = event.keystroke.modifiers.shift;
                if key == "escape" {
                    let keys = shell_keys.clone();
                    let _ = keys.update(cx, |this, cx| {
                        this.show_add_connection = false;
                        this.show_donation = false;
                        this.show_shortcut_input_picker = false;
                        this.show_scan = false;
                        this.blank_confirm = false;
                        this.confirm_remove_host = None;
                        this.error = None;
                        cx.notify();
                    });
                    return;
                }
                let keys = shell_keys.clone();
                let _ = keys.update(cx, |this, cx| {
                    if this.nav != PAGE_SEEKER {
                        return;
                    }
                    match key.as_str() {
                        "space" => {
                            let running = this
                                .selected_video()
                                .map(|video| video.state == "Running")
                                .unwrap_or(false);
                            this.transport(if running { "Pause" } else { "Play" });
                        }
                        "left" => {
                            if shift {
                                this.seek_relative(-5000);
                            } else {
                                this.step_frames(-1);
                            }
                        }
                        "right" => {
                            if shift {
                                this.seek_relative(5000);
                            } else {
                                this.step_frames(1);
                            }
                        }
                        "i" => this.mark_at_playhead("in"),
                        "o" => this.mark_at_playhead("out"),
                        "r" => this.reset_marks(),
                        _ => return,
                    }
                    cx.notify();
                });
            })
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(linear_gradient(
                135.0,
                linear_color_stop(p.background, 0.0),
                linear_color_stop(p.sidebar, 1.0),
            ))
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
                                    .gap_3()
                                    .px_2()
                                    .pb_4()
                                    .when(narrow, |this| this.justify_center())
                                    .child(gpui_kit::img(logo_path()).size(px(30.)).rounded_lg())
                                    .when(!narrow, |this| {
                                        this.child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .text_lg()
                                                        .font_weight(gpui_kit::FontWeight::BOLD)
                                                        .child("vmix-utility"),
                                                )
                                                .child(
                                                    div().text_xs().text_color(p.muted_fg).child(
                                                        format!("v{}", env!("CARGO_PKG_VERSION")),
                                                    ),
                                                ),
                                        )
                                    }),
                            )
                            .when(!narrow, |this| {
                                this.child(section_label(production.clone(), p))
                            })
                            .children(
                                production_items
                                    .iter()
                                    .map(|index| self.nav_item(*index, narrow, p, cx)),
                            )
                            .when(!narrow, |this| this.child(section_label(tools.clone(), p)))
                            .children(
                                tool_items
                                    .iter()
                                    .map(|index| self.nav_item(*index, narrow, p, cx)),
                            )
                            .when(!narrow, |this| this.child(section_label(system.clone(), p)))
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
                                            .child(div().size_2().rounded_full().bg(if connected {
                                                p.success
                                            } else {
                                                p.danger
                                            }))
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
                                            .child(div().size_2().rounded_full().bg(
                                                if server.running { p.success } else { p.danger },
                                            ))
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
                                    .h(px(52.))
                                    .px_5()
                                    .flex()
                                    .items_center()
                                    .gap_3()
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
                                            .rounded_md()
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
                                            .child(
                                                Icon::new(IconName::Server)
                                                    .size(px(14.))
                                                    .text_color(p.muted_fg),
                                            )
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
                                            .rounded_md()
                                            .bg(p.muted_bg)
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.nav = PAGE_MULTIVIEW;
                                                cx.notify();
                                            }))
                                            .child(div().size_2().rounded_full().bg(
                                                if server.running { p.success } else { p.danger },
                                            ))
                                            .child(
                                                Icon::new(IconName::Monitor)
                                                    .size(px(14.))
                                                    .text_color(p.muted_fg),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .text_color(p.muted_fg)
                                                    .child(server_label.clone()),
                                            ),
                                    )
                                    .child(
                                        Button::new("top-settings")
                                            .icon(IconName::Settings)
                                            .ghost()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.nav = PAGE_SETTINGS;
                                                cx.notify();
                                            })),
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
                                                .min_w(px(0.))
                                                .flex()
                                                .flex_col()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .text_color(p.danger)
                                                        .child(self.friendly_error(&error)),
                                                )
                                                .when(self.show_error_detail, |this| {
                                                    this.child(
                                                        div()
                                                            .text_xs()
                                                            .font_family("Consolas")
                                                            .opacity(0.8)
                                                            .child(error.clone()),
                                                    )
                                                }),
                                        )
                                        .child(
                                            Button::new("toggle-error-details")
                                                .ghost()
                                                .label(if self.show_error_detail {
                                                    self.tr("Hide details")
                                                } else {
                                                    self.tr("Details")
                                                })
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.show_error_detail =
                                                        !this.show_error_detail;
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            div()
                                                .id("dismiss-error")
                                                .px_2()
                                                .cursor_pointer()
                                                .text_color(p.danger)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.error = None;
                                                    this.show_error_detail = false;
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
                                    .p(if narrow {
                                        px(16.)
                                    } else {
                                        match self.core.config.settings().ui_density {
                                            UIDensity::Compact => px(16.),
                                            UIDensity::Spacious => px(32.),
                                            UIDensity::Comfortable => px(24.),
                                        }
                                    })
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
                        this.child(self.tr_args(
                            "{count} inputs",
                            &[("count", self.inputs.len().to_string())],
                        ))
                    })
                    .child(server_label)
                    .when(!narrow, |this| {
                        this.child(div().flex_1().text_right().child(self.nav_label(self.nav)))
                    }),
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
                        .bg(p.glass)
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
            .when(self.show_add_connection, |this| {
                this.child(self.render_add_connection_modal(cx))
            })
            .when(self.show_donation, |this| {
                this.child(self.render_donation_modal(cx))
            })
    }
}
#[cfg(target_os = "windows")]
fn focus_existing_window() {
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };
    use windows::core::w;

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
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SW_HIDE, ShowWindow};
    use windows::core::w;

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
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let system_dark = matches!(cx.window_appearance(), WindowAppearance::Dark);
            let initial_theme = match core.config.settings().theme {
                AppThemeMode::Light => ThemeMode::Light,
                AppThemeMode::Dark => ThemeMode::Dark,
                AppThemeMode::Auto => {
                    if system_dark {
                        ThemeMode::Dark
                    } else {
                        ThemeMode::Light
                    }
                }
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
#[cfg(test)]
mod friendly_tests {
    use super::*;

    #[test]
    fn connection_refused_is_humanized() {
        let i18n = I18n::load("ja");
        let text = friendly_error_text(
            &i18n,
            "No connection could be made because the target machine actively refused it. (os error 10061)",
        );
        assert!(text.contains("vMix"));
        assert!(!text.contains("10061"));
        assert!(!text.contains("os error"));
    }

    #[test]
    fn embedded_technical_text_is_hidden() {
        let i18n = I18n::load("ja");
        let text = friendly_error_text(
            &i18n,
            "送信に失敗しました: error sending request for url (http://127.0.0.1:8088/api)",
        );
        assert!(text.contains("送信に失敗しました"));
        assert!(!text.contains("error sending"));
        assert!(!text.contains("127.0.0.1"));
    }

    #[test]
    fn list_item_uses_basename_unless_full_path_requested() {
        let full = r"C:\Users\Flowing\Pictures\green.jpg";
        assert_eq!(display_list_item(full, false), "green.jpg");
        assert_eq!(display_list_item(full, true), full);
        assert_eq!(display_list_item("clips/a.mp4", false), "a.mp4");
    }
}
