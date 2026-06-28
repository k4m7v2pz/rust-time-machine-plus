/// Storage backend abstraction — defines the `Store` trait for all data operations.
/// The `JsonStore` implementation uses a single JSON file as the backing store,
/// keeping the project database-free until MySQL/SQLite integration is added later.
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use log::info;
use serde::{Deserialize, Serialize};

use crate::models::*;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Unified error type for store operations.
#[derive(Debug)]
pub enum StoreError {
    Io(std::io::Error),
    Json(serde_json::Error),
    NotFound(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Io(e) => write!(f, "IO error: {}", e),
            StoreError::Json(e) => write!(f, "JSON error: {}", e),
            StoreError::NotFound(msg) => write!(f, "Not found: {}", msg),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        StoreError::Io(e)
    }
}

impl From<serde_json::Error> for StoreError {
    fn from(e: serde_json::Error) -> Self {
        StoreError::Json(e)
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

// ---------------------------------------------------------------------------
// Store trait
// ---------------------------------------------------------------------------

/// Abstract storage backend. Swap implementations (MySQL, SQLite, etc.)
/// by implementing this trait.
pub trait Store {
    /// Load all backup source roots.
    fn load_backup_roots(&mut self) -> Result<Vec<BackupRoot>>;
    /// Load all backup target roots.
    fn load_target_roots(&mut self) -> Result<Vec<TargetRoot>>;
    /// Load tracked files for a given root as (filepath → id) map.
    fn load_file_map(&mut self, root_id: i64) -> Result<HashMap<String, i64>>;
    /// Get the ID of an existing tracked file, or insert a new record and return its ID.
    fn get_or_create_file(&mut self, root_id: i64, file_path: &str) -> Result<i64>;
    /// Get the latest history entry for a tracked file (by `file_id`), or `None`.
    fn get_latest_history(&mut self, file_id: i64) -> Result<Option<FileHistory>>;
    /// Insert a new file history record, returns the new record ID.
    fn insert_history(&mut self, history: &FileHistory) -> Result<i64>;
    /// Update a history record's modify_time (used when hash matches but mtime differs).
    fn update_history_mtime(&mut self, history_id: i64, file_id: i64, mtime: i64) -> Result<()>;
    /// Create a new backup session and return its ID.
    fn begin_backup_session(&mut self) -> Result<i64>;
    /// Finalize a backup session with stats.
    fn finish_backup_session(&mut self, session_id: i64, file_count: i64, data_count: i64) -> Result<()>;
    /// Delete all files and history belonging to a backup root.
    #[allow(dead_code)]
    fn delete_by_root_id(&mut self, root_id: i64) -> Result<()>;
    /// Load a batch of history records (for integrity checking).
    fn load_history_batch(&mut self, offset: i64, limit: i64) -> Result<Vec<FileHistory>>;
    /// Remove a history record, and if it was the last one, also remove the parent file.
    #[allow(dead_code)]
    fn remove_history(&mut self, history_id: i64) -> Result<()>;
    /// Persist any in-memory state to disk.
    fn save(&mut self) -> Result<()>;
}

// ---------------------------------------------------------------------------
// JsonStore — serializes all state into a single JSON file
// ---------------------------------------------------------------------------

/// Complete state snapshot serialized to JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateSnapshot {
    pub next_root_id: i64,
    pub next_target_root_id: i64,
    pub next_file_id: i64,
    pub next_history_id: i64,
    pub next_session_id: i64,
    pub backup_roots: Vec<BackupRoot>,
    pub target_roots: Vec<TargetRoot>,
    pub tracked_files: Vec<TrackedFile>,
    pub file_histories: Vec<FileHistory>,
    pub backup_sessions: Vec<BackupSession>,
}

impl StateSnapshot {
    fn new(backup_root_paths: &[String], target_root_paths: &[String], target_dir: &str) -> Self {
        let mut sr = Self {
            next_root_id: 1,
            next_target_root_id: 1,
            next_file_id: 1,
            next_history_id: 1,
            next_session_id: 1,
            backup_roots: Vec::new(),
            target_roots: Vec::new(),
            tracked_files: Vec::new(),
            file_histories: Vec::new(),
            backup_sessions: Vec::new(),
        };
        for path in backup_root_paths {
            sr.backup_roots.push(BackupRoot {
                id: sr.next_root_id,
                root_path: path.clone(),
            });
            sr.next_root_id += 1;
        }
        for path in target_root_paths {
            sr.target_roots.push(TargetRoot {
                id: sr.next_target_root_id,
                target_root_path: path.clone(),
                target_root_dir: target_dir.to_string(),
            });
            sr.next_target_root_id += 1;
        }
        sr
    }
}

/// A `Store` implementation backed by a single JSON file.
pub struct JsonStore {
    path: String,
    state: StateSnapshot,
    dirty: bool,
}

impl JsonStore {
    /// Create a new JsonStore. If the state file exists, load it; otherwise
    /// initialize from the provided root paths.
    pub fn open(
        state_file: &str,
        backup_root_paths: &[String],
        target_root_paths: &[String],
        target_dir: &str,
    ) -> Result<Self> {
        let path = state_file.to_string();
        if Path::new(&path).exists() {
            let content = fs::read_to_string(&path)?;
            let state: StateSnapshot = serde_json::from_str(&content)?;
            info!("Loaded backup state from {}", path);
            Ok(Self {
                path,
                state,
                dirty: false,
            })
        } else {
            info!("Creating new backup state at {}", path);
            let state = StateSnapshot::new(backup_root_paths, target_root_paths, target_dir);
            let mut store = Self {
                path,
                state,
                dirty: true,
            };
            store.save()?;
            Ok(store)
        }
    }

    fn next_file_id(&mut self) -> i64 {
        let id = self.state.next_file_id;
        self.state.next_file_id += 1;
        self.dirty = true;
        id
    }

    fn next_history_id(&mut self) -> i64 {
        let id = self.state.next_history_id;
        self.state.next_history_id += 1;
        self.dirty = true;
        id
    }

    fn next_session_id(&mut self) -> i64 {
        let id = self.state.next_session_id;
        self.state.next_session_id += 1;
        self.dirty = true;
        id
    }
}

impl Store for JsonStore {
    fn load_backup_roots(&mut self) -> Result<Vec<BackupRoot>> {
        Ok(self.state.backup_roots.clone())
    }

    fn load_target_roots(&mut self) -> Result<Vec<TargetRoot>> {
        Ok(self.state.target_roots.clone())
    }

    fn load_file_map(&mut self, root_id: i64) -> Result<HashMap<String, i64>> {
        let map = self
            .state
            .tracked_files
            .iter()
            .filter(|f| f.backup_root_id == root_id)
            .map(|f| (f.file_path.clone(), f.id))
            .collect();
        Ok(map)
    }

    fn get_or_create_file(&mut self, root_id: i64, file_path: &str) -> Result<i64> {
        // Check if file already exists
        if let Some(f) = self
            .state
            .tracked_files
            .iter()
            .find(|f| f.backup_root_id == root_id && f.file_path == file_path)
        {
            return Ok(f.id);
        }
        // Create new
        let id = self.next_file_id();
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.state.tracked_files.push(TrackedFile {
            id,
            backup_root_id: root_id,
            file_path: file_path.to_string(),
            version_history_count: 0,
            last_backup_time: Some(now),
        });
        self.dirty = true;
        Ok(id)
    }

    fn get_latest_history(&mut self, file_id: i64) -> Result<Option<FileHistory>> {
        Ok(self
            .state
            .file_histories
            .iter()
            .filter(|h| h.file_id == file_id)
            .max_by_key(|h| h.id)
            .cloned())
    }

    fn insert_history(&mut self, history: &FileHistory) -> Result<i64> {
        let id = self.next_history_id();
        let mut h = history.clone();
        h.id = id;
        self.state.file_histories.push(h);
        // Update the parent tracked file's counters
        if let Some(f) = self
            .state
            .tracked_files
            .iter_mut()
            .find(|f| f.id == history.file_id)
        {
            f.version_history_count += 1;
            f.last_backup_time = Some(
                chrono::Local::now()
                    .format("%Y-%m-%d %H:%M:%S")
                    .to_string(),
            );
        }
        self.dirty = true;
        Ok(id)
    }

    fn update_history_mtime(&mut self, history_id: i64, file_id: i64, mtime: i64) -> Result<()> {
        if let Some(h) = self
            .state
            .file_histories
            .iter_mut()
            .find(|h| h.id == history_id && h.file_id == file_id)
        {
            h.modify_time = mtime;
            self.dirty = true;
            Ok(())
        } else {
            Err(StoreError::NotFound(format!(
                "history id={} file_id={}",
                history_id, file_id
            )))
        }
    }

    fn begin_backup_session(&mut self) -> Result<i64> {
        let id = self.next_session_id();
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.state.backup_sessions.push(BackupSession {
            id,
            begin_time: Some(now),
            end_time: None,
            file_copy_count: 0,
            data_copy_count: 0,
        });
        self.dirty = true;
        Ok(id)
    }

    fn finish_backup_session(&mut self, session_id: i64, file_count: i64, data_count: i64) -> Result<()> {
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        if let Some(s) = self
            .state
            .backup_sessions
            .iter_mut()
            .find(|s| s.id == session_id)
        {
            s.end_time = Some(now);
            s.file_copy_count = file_count;
            s.data_copy_count = data_count;
            self.dirty = true;
            Ok(())
        } else {
            Err(StoreError::NotFound(format!("session id={}", session_id)))
        }
    }

    fn delete_by_root_id(&mut self, root_id: i64) -> Result<()> {
        // Collect file IDs to delete
        let file_ids: Vec<i64> = self
            .state
            .tracked_files
            .iter()
            .filter(|f| f.backup_root_id == root_id)
            .map(|f| f.id)
            .collect();

        // Remove history records
        self.state
            .file_histories
            .retain(|h| !file_ids.contains(&h.file_id));

        // Remove tracked files
        self.state
            .tracked_files
            .retain(|f| f.backup_root_id != root_id);

        self.dirty = true;
        Ok(())
    }

    fn load_history_batch(&mut self, offset: i64, limit: i64) -> Result<Vec<FileHistory>> {
        let start = offset as usize;
        let end = (start + limit as usize).min(self.state.file_histories.len());
        if start >= self.state.file_histories.len() {
            return Ok(Vec::new());
        }
        Ok(self.state.file_histories[start..end].to_vec())
    }

    fn remove_history(&mut self, history_id: i64) -> Result<()> {
        // Find the history to get the file_id
        let file_id = self
            .state
            .file_histories
            .iter()
            .find(|h| h.id == history_id)
            .map(|h| h.file_id);

        // Remove the history
        self.state.file_histories.retain(|h| h.id != history_id);

        // If this was the last history for that file, remove the file too
        if let Some(fid) = file_id {
            let has_more = self
                .state
                .file_histories
                .iter()
                .any(|h| h.file_id == fid);
            if !has_more {
                self.state.tracked_files.retain(|f| f.id != fid);
            }
        }

        self.dirty = true;
        Ok(())
    }

    fn save(&mut self) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        let json = serde_json::to_string_pretty(&self.state)?;
        fs::write(&self.path, json)?;
        self.dirty = false;
        info!("Backup state saved to {}", self.path);
        Ok(())
    }
}
