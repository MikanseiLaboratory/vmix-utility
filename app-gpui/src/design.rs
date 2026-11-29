//! Shared visual tokens for the GPUI app.
//!
//! Components read a [`Palette`] (copyable colors) instead of borrowing the
//! live `Theme` across closures. This keeps the UI consistent in light and
//! dark mode and avoids holding an immutable borrow of `cx` while building
//! clickable elements.

use gpui_kit::component::Theme;
use gpui_kit::{rgb, Hsla};

#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Hsla,
    pub sidebar: Hsla,
    pub surface: Hsla,
    pub glass: Hsla,
    pub glass_border: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub muted_fg: Hsla,
    pub muted_bg: Hsla,
    pub selection: Hsla,
    pub accent: Hsla,
    pub accent_fg: Hsla,
    pub success: Hsla,
    pub danger: Hsla,
    pub warning: Hsla,
}

pub fn palette(theme: &Theme) -> Palette {
    Palette {
        background: theme.background,
        sidebar: theme.sidebar,
        surface: theme.popover,
        glass: theme.popover,
        glass_border: theme.border,
        border: theme.border,
        text: theme.foreground,
        muted_fg: theme.muted_foreground,
        muted_bg: theme.muted,
        selection: theme.selection,
        accent: rgb(0x3b82f6).into(),
        accent_fg: rgb(0xffffff).into(),
        success: theme.success,
        danger: theme.danger,
        warning: theme.warning,
    }
}
