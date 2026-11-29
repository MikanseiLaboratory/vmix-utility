use gpui_kit::component::{ActiveTheme, Theme, ThemeMode};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AppContext as _, Bounds, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, TitlebarOptions, Window, WindowBounds,
    WindowOptions, div, px, rgb, size,
};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use vmix_utility_core::logging::{snapshot, LogLine};
use vmix_utility_core::types::{VmixConnection, VmixInput};
use vmix_utility_core::Core;

const NAV: [(&str, &str); 10] = [
    ("Connections", "接続"),
    ("Shortcut Generator", "Shortcut Generator"),
    ("Blank Generator", "Blank作成"),
    ("Input Manager", "Input管理"),
    ("List Manager", "List管理"),
    ("Video Seeker", "Video Seeker"),
    ("Multiview", "Multiview"),
    ("Logs", "ログ"),
    ("Settings", "設定"),
    ("About", "アプリについて"),
];

const PAGE_CONNECTIONS: usize = 0;
const PAGE_INPUTS: usize = 3;
const PAGE_LOGS: usize = 7;

const SIDEBAR: u32 = 0x171a21;
const CARD: u32 = 0x171a21;
const BORDER: u32 = 0x262c38;
const MUTED: u32 = 0x8b93a7;
const ACCENT: u32 = 0x2563eb;

enum AppEvent {
    Statuses(Vec<VmixConnection>),
    Connected(Result<VmixConnection, String>),
    Disconnected(Result<(), String>),
    Inputs {
        host: String,
        result: Result<Vec<VmixInput>, String>,
    },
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
}

impl Shell {
    fn new(
        core: Arc<Core>,
        runtime: Arc<tokio::runtime::Runtime>,
        tx: UnboundedSender<AppEvent>,
        rx: UnboundedReceiver<AppEvent>,
        cx: &mut Context<Self>,
    ) -> Self {
        let selected_host = core.config.connections().first().map(|connection| connection.host.clone());

        let mut rx = rx;
        cx.spawn(async move |this, cx| {
            while let Some(event) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    this.handle_event(event);
                    cx.notify();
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
                }
                self.error = None;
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
            AppEvent::Disconnected(result) => match result {
                Ok(()) => {
                    if let Some(host) = self.selected_host.clone() {
                        self.statuses.retain(|status| status.host != host);
                        self.inputs.clear();
                    }
                    self.connecting = None;
                    self.error = None;
                }
                Err(error) => {
                    self.connecting = None;
                    self.error = Some(error);
                }
            },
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
        }
    }

    fn load_inputs(&self) {
        let Some(host) = self.selected_host.clone() else {
            return;
        };
        let port = self
            .statuses
            .iter()
            .find(|status| status.host == host)
            .map(|status| status.port)
            .unwrap_or(8088);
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

    fn select_nav(&mut self, index: usize) {
        self.nav = index;
        if index == PAGE_INPUTS {
            self.load_inputs();
        }
    }

    fn render_connections(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                            .child("Connections"),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_full()
                            .bg(rgb(0x1f2937))
                            .text_sm()
                            .text_color(rgb(MUTED))
                            .child(format!("{} configured", self.statuses.len())),
                    ),
            )
            .child(
                div()
                    .text_color(rgb(MUTED))
                    .child("vMix の接続を管理します。接続状態は 750ms ごとに更新されます。"),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(rgb(0x3b1d1d))
                        .text_color(rgb(0xfca5a5))
                        .child(error),
                )
            })
            .children(self.statuses.iter().enumerate().map(|(index, status)| {
                let host = status.host.clone();
                let port = status.port;
                let connected = status.status == "Connected";
                let busy = self.connecting.as_deref() == Some(status.host.as_str());
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .rounded_lg()
                    .bg(rgb(CARD))
                    .border_1()
                    .border_color(rgb(BORDER))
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
                                            .child(status.label.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(rgb(MUTED))
                                            .child(format!("{}:{}", status.host, status.port)),
                                    ),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .rounded_full()
                                    .bg(if connected { rgb(0x123524) } else { rgb(0x3b1d1d) })
                                    .text_sm()
                                    .text_color(if connected { rgb(0x6ee7b7) } else { rgb(0xfca5a5) })
                                    .child(if connected { "Connected" } else { "Disconnected" }),
                            )
                            .child(
                                div()
                                    .id(("connection-action", index))
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(if busy { rgb(0x374151) } else { rgb(ACCENT) })
                                    .text_color(rgb(0xffffff))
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
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_4()
                            .text_sm()
                            .text_color(rgb(MUTED))
                            .child(format!(
                                "vMix {} / {}",
                                if status.version.is_empty() { "?" } else { &status.version },
                                if status.edition.is_empty() { "?" } else { &status.edition },
                            ))
                            .child(format!("Preset: {}", status.preset.as_deref().unwrap_or("-")))
                            .child(format!("PGM {} / PVW {}", status.active_input, status.preview_input)),
                    )
            }))
    }

    fn render_inputs(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                            .child("Input Manager"),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_full()
                            .bg(rgb(0x1f2937))
                            .text_sm()
                            .text_color(rgb(MUTED))
                            .child(format!("{} inputs", self.inputs.len())),
                    )
                    .child(
                        div()
                            .id("refresh-inputs")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(0x1f2937))
                            .text_color(rgb(0xe6e8ee))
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
                    .text_color(rgb(MUTED))
                    .child("選択中の接続の入力を表示します。"),
            )
            .child(
                div()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(CARD))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .text_sm()
                            .text_color(rgb(MUTED))
                            .border_b_1()
                            .border_color(rgb(BORDER))
                            .child(div().w(px(48.)).child("#"))
                            .child(div().flex_1().child("Title"))
                            .child(div().w(px(110.)).child("Type"))
                            .child(div().w(px(90.)).child("State")),
                    )
                    .children(self.inputs.iter().map(|input| {
                        div()
                            .flex()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .border_b_1()
                            .border_color(rgb(BORDER))
                            .child(
                                div()
                                    .w(px(48.))
                                    .text_color(rgb(MUTED))
                                    .child(input.number.to_string()),
                            )
                            .child(div().flex_1().child(input.title.clone()))
                            .child(
                                div()
                                    .w(px(110.))
                                    .text_color(rgb(MUTED))
                                    .child(input.input_type.clone()),
                            )
                            .child(div().w(px(90.)).child(input.state.clone()))
                    })),
            )
    }

    fn render_logs(&self) -> impl IntoElement {
        let lines = snapshot(None, Some(400));
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .child("Logs"),
            )
            .child(
                div()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(CARD))
                    .flex()
                    .flex_col()
                    .children(lines.iter().map(render_log_line)),
            )
    }

    fn render_placeholder(&self) -> impl IntoElement {
        let (title_en, title_ja) = NAV[self.nav];
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .child(title_en),
            )
            .child(div().text_sm().text_color(rgb(MUTED)).child(title_ja))
            .child(
                div()
                    .mt_4()
                    .p_4()
                    .rounded_lg()
                    .bg(rgb(CARD))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .text_color(rgb(MUTED))
                    .child("v3 実装中: この画面は次のラウンドで移植します。"),
            )
    }
}

fn render_log_line(line: &LogLine) -> impl IntoElement {
    div()
        .px_3()
        .py_1()
        .text_xs()
        .font_family("Consolas")
        .text_color(rgb(0xaab2c5))
        .child(format!(
            "{} [{}] {} {}",
            line.timestamp, line.level, line.source, line.message
        ))
}

impl Render for Shell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let selected = self.nav;
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family("Yu Gothic UI")
            .child(
                div()
                    .flex()
                    .flex_1()
                    .child(
                        div()
                            .w(px(230.))
                            .h_full()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .bg(rgb(SIDEBAR))
                            .p_3()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .child("vmix-utility"),
                            )
                            .child(div().text_sm().text_color(rgb(MUTED)).child("v3 / GPUI"))
                            .child(div().h(px(12.)))
                            .children(NAV.iter().enumerate().map(|(index, (en, ja))| {
                                div()
                                    .id(index)
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .when(index == selected, |this| this.bg(rgb(0x2b3242)))
                                    .hover(|this| this.bg(rgb(0x222836)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.select_nav(index);
                                        cx.notify();
                                    }))
                                    .child(format!("{en}  /  {ja}"))
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .p_6()
                            .when(self.nav == PAGE_CONNECTIONS, |this| {
                                this.child(self.render_connections(cx))
                            })
                            .when(self.nav == PAGE_INPUTS, |this| {
                                this.child(self.render_inputs(cx))
                            })
                            .when(self.nav == PAGE_LOGS, |this| this.child(self.render_logs()))
                            .when(
                                self.nav != PAGE_CONNECTIONS
                                    && self.nav != PAGE_INPUTS
                                    && self.nav != PAGE_LOGS,
                                |this| this.child(self.render_placeholder()),
                            ),
                    ),
            )
            .child(
                div()
                    .h(px(30.))
                    .px_3()
                    .flex()
                    .items_center()
                    .bg(rgb(0x141821))
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(format!(
                        "GPUI v3 / {} connections / {} inputs",
                        self.statuses.len(),
                        self.inputs.len()
                    )),
            )
    }
}

fn main() {
    env_logger::init();
    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to create Tokio runtime"),
    );
    let core = Core::load();
    let (tx, rx) = unbounded_channel();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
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
                move |_window, cx| {
                    cx.new(|cx| {
                        Shell::new(
                            Arc::clone(&core),
                            Arc::clone(&runtime),
                            tx.clone(),
                            rx,
                            cx,
                        )
                    })
                },
            )
            .expect("failed to open window");
            cx.activate(true);
        });
}
