//! In-memory log buffer used by the GPUI Logs page.
//!
//! File logging stays in the desktop shell; this buffer is UI-independent and
//! keeps the most recent lines for the page and the HTTP server log feed.

use chrono::Local;
use once_cell::sync::Lazy;
use serde::Serialize;
use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const LOG_BUFFER_CAPACITY: usize = 2000;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub timestamp: String,
    pub level: String,
    /// "app" for application logs, "server" for the HTTP/WebSocket server.
    pub source: String,
    pub message: String,
}

pub static LOG_BUFFER: Lazy<Arc<Mutex<VecDeque<LogLine>>>> =
    Lazy::new(|| Arc::new(Mutex::new(VecDeque::with_capacity(LOG_BUFFER_CAPACITY))));

static LOG_FILE: Lazy<Mutex<Option<File>>> = Lazy::new(|| Mutex::new(None));

pub fn set_log_file(path: Option<PathBuf>) {
    let mut guard = match LOG_FILE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = path.and_then(|path| {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        OpenOptions::new().create(true).append(true).open(path).ok()
    });
}

pub fn record(source: &str, level: &str, message: &str) {
    let line = LogLine {
        timestamp: Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
        level: level.to_lowercase(),
        source: source.to_string(),
        message: message.to_string(),
    };
    if let Ok(mut buffer) = LOG_BUFFER.lock() {
        if buffer.len() >= LOG_BUFFER_CAPACITY {
            buffer.pop_front();
        }
        buffer.push_back(line.clone());
    }
    if let Ok(mut guard) = LOG_FILE.lock() {
        if let Some(file) = guard.as_mut() {
            let _ = writeln!(
                file,
                "{} [{}] [{}] {}",
                line.timestamp, line.level, line.source, line.message
            );
        }
    }
}

pub fn snapshot(source: Option<&str>, limit: Option<usize>) -> Vec<LogLine> {
    let guard = match LOG_BUFFER.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let filtered: Vec<LogLine> = guard
        .iter()
        .filter(|line| match source {
            Some(source) if !source.is_empty() => line.source == source,
            _ => true,
        })
        .cloned()
        .collect();

    match limit {
        Some(limit) if limit > 0 && filtered.len() > limit => {
            filtered[filtered.len() - limit..].to_vec()
        }
        _ => filtered,
    }
}
