/// Data models shared across modules.
use serde::{Deserialize, Serialize};

/// A backup source root directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupRoot {
    pub id: i64,
    pub root_path: String,
}

/// A backup target root directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetRoot {
    pub id: i64,
    pub target_root_path: String,
    pub target_root_dir: String,
}

/// A tracked file in the backup system.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedFile {
    pub id: i64,
    pub backup_root_id: i64,
    pub file_path: String,
    pub version_history_count: i64,
    pub last_backup_time: Option<String>,
}

/// A single backup history record (one file copy).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileHistory {
    pub id: i64,
    pub file_id: i64,
    pub backup_session_id: i64,
    pub modify_time: i64,
    pub file_size: i64,
    pub copy_start_time: Option<String>,
    pub copy_end_time: Option<String>,
    pub backup_target_path: String,
    pub backup_target_root_id: i64,
    pub md5: String,
}

/// A backup session (one run of the backup process).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupSession {
    pub id: i64,
    pub begin_time: Option<String>,
    pub end_time: Option<String>,
    pub file_copy_count: i64,
    pub data_copy_count: i64,
}
