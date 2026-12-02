//! Tauri-independent core for vmix-utility v3.
//!
//! The GPUI application and the legacy Tauri application can share this crate.
//! See ../COVERAGE.md and ../PROGRESS.md for the migration status.

#[macro_export]
macro_rules! app_log {
    (debug, $($arg:tt)*) => {{
        let message = format!($($arg)*);
        log::debug!("{}", message);
        $crate::logging::record("app", "debug", &message);
    }};
    (info, $($arg:tt)*) => {{
        let message = format!($($arg)*);
        log::info!("{}", message);
        $crate::logging::record("app", "info", &message);
    }};
    (warn, $($arg:tt)*) => {{
        let message = format!($($arg)*);
        log::warn!("{}", message);
        $crate::logging::record("app", "warn", &message);
    }};
    (error, $($arg:tt)*) => {{
        let message = format!($($arg)*);
        log::error!("{}", message);
        $crate::logging::record("app", "error", &message);
    }};
}

pub mod config;
pub mod http_client;
pub mod logging;
pub mod mark_value;
pub mod network_scanner;
pub mod service;
pub mod types;
pub mod updater;
pub mod vmix;
pub mod vmix_cache;
pub mod web_server;

pub use config::ConfigStore;
pub use service::Core;
pub use vmix::ConnectionManager;
#[macro_export]
macro_rules! server_log {
    (debug, $($arg:tt)*) => {{
        let message = format!($($arg)*);
        log::debug!("{}", message);
        $crate::logging::record("server", "debug", &message);
    }};
    (info, $($arg:tt)*) => {{
        let message = format!($($arg)*);
        log::info!("{}", message);
        $crate::logging::record("server", "info", &message);
    }};
    (warn, $($arg:tt)*) => {{
        let message = format!($($arg)*);
        log::warn!("{}", message);
        $crate::logging::record("server", "warn", &message);
    }};
    (error, $($arg:tt)*) => {{
        let message = format!($($arg)*);
        log::error!("{}", message);
        $crate::logging::record("server", "error", &message);
    }};
}
