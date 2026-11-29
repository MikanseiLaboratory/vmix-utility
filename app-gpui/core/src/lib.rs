//! Tauri-independent core for vmix-utility v3.
//!
//! The GPUI application and the legacy Tauri application can share this crate.
//! Modules are being moved here incrementally; see ../COVERAGE.md.

#[macro_export]
macro_rules! app_log {
    (debug, $($arg:tt)*) => { log::debug!($($arg)*) };
    (info, $($arg:tt)*) => { log::info!($($arg)*) };
    (warn, $($arg:tt)*) => { log::warn!($($arg)*) };
    (error, $($arg:tt)*) => { log::error!($($arg)*) };
}

pub mod http_client;
pub mod network_scanner;
pub mod types;
pub mod vmix_cache;
