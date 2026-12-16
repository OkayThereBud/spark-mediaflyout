//! A small logger: stderr always, plus an optional file beside the config.

use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use log::{LevelFilter, Log, Metadata, Record};

use crate::config::{Config, LogLevel};

/// Files above this size are rotated once, so the log can never grow unbounded.
const MAX_BYTES: u64 = 2 * 1024 * 1024;

struct Logger {
    file: Mutex<Option<File>>,
}

static LOGGER: Logger = Logger { file: Mutex::new(None) };

pub fn init() {
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

pub fn path() -> PathBuf {
    crate::paths::config_dir().join("mediaflyout.log")
}

/// Applies the logging settings. Safe to call whenever they change.
pub fn configure(cfg: &Config) {
    log::set_max_level(match cfg.advanced.log_level {
        LogLevel::Error => LevelFilter::Error,
        LogLevel::Warn => LevelFilter::Warn,
        LogLevel::Info => LevelFilter::Info,
        LogLevel::Debug => LevelFilter::Debug,
        LogLevel::Trace => LevelFilter::Trace,
    });
    let mut file = LOGGER.file.lock().unwrap_or_else(|e| e.into_inner());
    if !cfg.advanced.log_to_file {
        *file = None;
    } else if file.is_none() {
        let path = path();
        let _ = fs::create_dir_all(crate::paths::config_dir());
        if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
            let _ = fs::rename(&path, path.with_extension("old.log"));
        }
        match OpenOptions::new().create(true).append(true).open(&path) {
            Ok(f) => *file = Some(f),
            Err(e) => eprintln!("cannot open {}: {e}", path.display()),
        }
    }
}

impl Log for Logger {
    fn enabled(&self, m: &Metadata<'_>) -> bool {
        // Our own messages at the chosen level; dependencies only when it matters.
        let ours = m.target().starts_with("spark_mediaflyout");
        m.level() <= log::max_level() && (ours || m.level() <= log::Level::Warn || log::max_level() == LevelFilter::Trace)
    }

    fn log(&self, r: &Record<'_>) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let s = t.as_secs() % 86_400;
        let line = format!(
            "{:02}:{:02}:{:02}.{:03}Z {:5} {}: {}\n",
            s / 3600,
            s / 60 % 60,
            s % 60,
            t.subsec_millis(),
            r.level(),
            r.target(),
            r.args()
        );
        let _ = std::io::stderr().write_all(line.as_bytes());
        if let Some(f) = self.file.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = f.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {}
}
