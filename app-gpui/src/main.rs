use gpui_kit::component::{ActiveTheme, Theme, ThemeMode};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AppContext as _, Bounds, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, TitlebarOptions, Window, WindowBounds,
    WindowOptions, div, px, rgb, size,
};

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

struct Shell {
    selected: usize,
}

impl Render for Shell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.selected;
        let (title_en, title_ja) = NAV[selected];
        let theme = cx.theme();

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
                            .bg(rgb(0x171a21))
                            .p_3()
                            .border_1()
                            .border_color(rgb(0x262c38))
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .child("vmix-utility"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(0x8b93a7))
                                    .child("v3 / GPUI Kit"),
                            )
                            .child(div().h(px(12.)))
                            .children(NAV.iter().enumerate().map(|(ix, (en, ja))| {
                                div()
                                    .id(ix)
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .when(ix == selected, |this| this.bg(rgb(0x2b3242)))
                                    .hover(|this| this.bg(rgb(0x222836)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.selected = ix;
                                        cx.notify();
                                    }))
                                    .child(format!("{en}  /  {ja}"))
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .p_6()
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .child(title_en),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(0x8b93a7))
                                    .child(title_ja),
                            )
                            .child(div().h(px(8.)))
                            .child(div().text_lg().child("GPUI Kit shell POC"))
                            .child(div().text_color(rgb(0xaab2c5)).child(
                                "v2 の機能は app-gpui/COVERAGE.md で全件マッピング済み。ここはナビゲーションとレイアウトの POC です。",
                            ))
                            .child(
                                div()
                                    .mt_4()
                                    .p_4()
                                    .rounded_lg()
                                    .bg(rgb(0x171a21))
                                    .border_1()
                                    .border_color(rgb(0x262c38))
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .child("v2 inventory"),
                                    )
                                    .child("33 Tauri commands")
                                    .child("10 navigation pages + 2 secondary windows")
                                    .child("5 Tauri plugins / tray / multi-window / updater")
                                    .child("axum HTTP/WebSocket server + Multiview web UI (keep)"),
                            )
                            .child(
                                div()
                                    .text_color(rgb(0x8b93a7))
                                    .child("Next: core extraction -> Connections -> tray/updater -> packaging"),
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
                    .text_color(rgb(0x8b93a7))
                    .child("GPUI Kit POC / Windows / vMix connection: not wired yet"),
            )
    }
}

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            let bounds = Bounds::centered(None, size(px(1120.), px(720.)), cx);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("vmix-utility v3 (GPUI Kit POC)".into()),
                        appears_transparent: false,
                        traffic_light_position: None,
                    }),
                    ..Default::default()
                },
                cx,
                |_, cx| cx.new(|_| Shell { selected: 0 }),
            )
            .expect("failed to open window");
            cx.activate(true);
        });
}
