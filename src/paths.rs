//! Where files live.

use std::{env, path::PathBuf, sync::OnceLock};

static OVERRIDE: OnceLock<PathBuf> = OnceLock::new();

/// Uses `file` instead of the standard location (the `--config` option).
pub fn set_config_file(file: PathBuf) {
    let _ = OVERRIDE.set(std::path::absolute(&file).unwrap_or(file));
}

/// `%APPDATA%\SparkMediaflyout` or `$XDG_CONFIG_HOME/spark-mediaflyout`.
pub fn config_dir() -> PathBuf {
    if let Some(dir) = OVERRIDE.get().and_then(|f| f.parent()) {
        return dir.to_owned();
    }
    let var = |k: &str| env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        var("APPDATA").unwrap_or_else(env::temp_dir).join("SparkMediaflyout")
    } else {
        var("XDG_CONFIG_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".config")))
            .unwrap_or_else(env::temp_dir)
            .join("spark-mediaflyout")
    }
}

pub fn config_file() -> PathBuf {
    OVERRIDE.get().cloned().unwrap_or_else(|| config_dir().join("config.toml"))
}

/// Window position and other remembered state, kept apart from settings.
pub fn state_file() -> PathBuf {
    config_dir().join("state.toml")
}

/// The file given with `--config`, if any.
pub fn custom_config_file() -> Option<PathBuf> {
    OVERRIDE.get().cloned()
}
