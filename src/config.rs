/// Application configuration — loaded from `config.toml`.
use serde::Deserialize;
use std::path::PathBuf;

/// Top-level config structure.
#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    /// Storage backend type: "json" or "mysql" (future).
    #[allow(dead_code)]
    #[serde(default = "default_storage_type")]
    pub storage_type: String,

    /// Subdirectory name created inside each target root for backup data.
    #[serde(default = "default_target_dir")]
    pub target_dir_name: String,

    /// Log level: error, warn, info, debug, trace.
    #[serde(default = "default_log_level")]
    pub log_level: String,

    /// Backup source directories.
    #[serde(default)]
    pub backup_roots: Vec<PathBuf>,

    /// Backup target directories.
    #[serde(default)]
    pub target_roots: Vec<PathBuf>,

    /// Path to the JSON state file (only used when storage_type = "json").
    #[serde(default = "default_state_file")]
    pub state_file: PathBuf,
}

fn default_storage_type() -> String {
    "json".into()
}
fn default_target_dir() -> String {
    "BACKUPDATABASE".into()
}
fn default_log_level() -> String {
    "info".into()
}
fn default_state_file() -> PathBuf {
    PathBuf::from("backup_state.json")
}

impl Config {
    /// Load config from a TOML file path.
    pub fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read config file '{}': {}", path, e))?;
        let cfg: Config = toml::from_str(&content)?;
        Ok(cfg)
    }
}
