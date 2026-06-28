/// Core backup orchestration — the Rust equivalent of the original `ServiceRun.java`.
use std::fs;
use std::path::Path;

use log::{error, info};
use chrono::Local;

use crate::config::Config;
use crate::copier;
use crate::hasher;
use crate::models::*;
use crate::scanner;
use crate::tracker::{self, Store};

/// The main backup service.
pub struct BackupService {
    store: Box<dyn Store>,
    backup_roots: Vec<BackupRoot>,
    target_roots: Vec<TargetRoot>,
    file_copy_count: i64,
    data_copy_count: i64,
    session_id: i64,
}

impl BackupService {
    /// Create a new service from config, initializing the store and loading roots.
    pub fn new(cfg: &Config) -> Result<Self, Box<dyn std::error::Error>> {
        // Convert paths to strings
        let backup_root_strs: Vec<String> = cfg
            .backup_roots
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();
        let target_root_strs: Vec<String> = cfg
            .target_roots
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();

        // Initialize the store
        let state_file = cfg.state_file.to_string_lossy().to_string();
        let mut store = tracker::JsonStore::open(
            &state_file,
            &backup_root_strs,
            &target_root_strs,
            &cfg.target_dir_name,
        )?;

        // Load roots from store
        let backup_roots = store.load_backup_roots()?;
        let target_roots = store.load_target_roots()?;

        // Validate source roots exist
        let valid_backup_roots: Vec<BackupRoot> = backup_roots
            .into_iter()
            .filter(|r| {
                if Path::new(&r.root_path).exists() {
                    true
                } else {
                    error!("Source root not found: {}", r.root_path);
                    false
                }
            })
            .collect();

        // Validate and prepare target roots (create if needed)
        let valid_target_roots: Vec<TargetRoot> = target_roots
            .into_iter()
            .filter(|r| {
                let p = Path::new(&r.target_root_path);
                if !p.exists() {
                    if let Err(e) = fs::create_dir_all(p) {
                        error!("Cannot create target root '{}': {}", r.target_root_path, e);
                        return false;
                    }
                }
                true
            })
            .collect();

        Ok(Self {
            store: Box::new(store),
            backup_roots: valid_backup_roots,
            target_roots: valid_target_roots,
            file_copy_count: 0,
            data_copy_count: 0,
            session_id: 0,
        })
    }

    // ── Public commands ─────────────────────────────────────────────

    /// Run a full backup: scan all source roots, copy changed/new files.
    pub fn run_backup(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        info!("=== Starting backup ===");

        self.session_id = self.store.begin_backup_session()?;
        if self.session_id == -1 {
            error!("Failed to begin backup session");
            return Ok(());
        }
        info!("Backup session ID: {}", self.session_id);

        // Process each source root
        let root_ids: Vec<i64> = self.backup_roots.iter().map(|r| r.id).collect();
        for root_id in &root_ids {
            if let Err(e) = self.backup_root(*root_id) {
                error!("Error backing up root {}: {}", root_id, e);
            }
        }

        // Finalize session
        self.store.finish_backup_session(
            self.session_id,
            self.file_copy_count,
            self.data_copy_count,
        )?;
        self.store.save()?;

        info!(
            "=== Backup complete: {} files, {} bytes ===",
            self.file_copy_count, self.data_copy_count
        );
        Ok(())
    }

    /// Check data integrity (file existence and size, optionally MD5).
    pub fn check_data(&mut self, with_hash: bool) -> Result<(), Box<dyn std::error::Error>> {
        info!("=== Starting data integrity check (hash={}) ===", with_hash);
        let mut offset = 0i64;
        let batch = 1000i64;
        let mut broken_records: Vec<FileHistory> = Vec::new();

        loop {
            let histories = self.store.load_history_batch(offset, batch)?;
            if histories.is_empty() {
                break;
            }
            for h in &histories {
                // Find the target root path
                let target_path = self
                    .target_roots
                    .iter()
                    .find(|t| t.id == h.backup_target_root_id)
                    .map(|t| {
                        format!("{}{}", t.target_root_path, h.backup_target_path)
                    });

                let fullpath = match target_path {
                    Some(p) => p,
                    None => {
                        error!(
                            "Target root not found for history id={}, root_id={}",
                            h.id, h.backup_target_root_id
                        );
                        broken_records.push(h.clone());
                        continue;
                    }
                };

                let fp = Path::new(&fullpath);
                if !fp.exists() {
                    broken_records.push(h.clone());
                    continue;
                }
                let actual_len = match fs::metadata(fp) {
                    Ok(m) => m.len() as i64,
                    Err(_) => {
                        broken_records.push(h.clone());
                        continue;
                    }
                };
                if actual_len != h.file_size {
                    broken_records.push(h.clone());
                    continue;
                }
                if with_hash {
                    let actual_hash = match hasher::md5_file(fp) {
                        Ok(hash) => hash,
                        Err(_) => {
                            broken_records.push(h.clone());
                            continue;
                        }
                    };
                    if actual_hash != h.md5 {
                        error!(
                            "Hash mismatch for {}: recorded={} actual={}",
                            fullpath, h.md5, actual_hash
                        );
                        broken_records.push(h.clone());
                    }
                }
            }
            offset += histories.len() as i64;
            info!(
                "Checked {} records, found {} broken so far",
                offset,
                broken_records.len()
            );
        }

        info!(
            "Removing {} broken records...",
            broken_records.len()
        );
        for h in &broken_records {
            let fullpath = self
                .target_roots
                .iter()
                .find(|t| t.id == h.backup_target_root_id)
                .map(|t| format!("{}{}", t.target_root_path, h.backup_target_path));
            if let Some(p) = fullpath {
                let fp = Path::new(&p);
                if fp.exists() {
                    info!("Deleting broken file: {}", p);
                    let _ = fs::remove_file(fp);
                }
            }
            if let Err(e) = self.store.remove_history(h.id) {
                error!("Failed to remove history {}: {}", h.id, e);
            }
        }
        self.store.save()?;
        info!(
            "=== Data check complete, removed {} records ===",
            broken_records.len()
        );
        Ok(())
    }

    /// Delete all backups belonging to a specific source root by its ID.
    pub fn delete_by_root_id(
        &mut self,
        root_id: i64,
    ) -> Result<(), Box<dyn std::error::Error>> {
        info!("=== Deleting backups for root ID {} ===", root_id);

        // Load file map to iterate over files
        let file_map = self.store.load_file_map(root_id)?;
        let total = file_map.len();

        // Collect all history records and delete their files
        let mut counter = 0i64;
        let mut last_report = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;

        for (_file_path, file_id) in &file_map {
            // Get all histories for this file
            while let Ok(Some(h)) = self.store.get_latest_history(*file_id) {
                // Find full target path
                let target_path = self
                    .target_roots
                    .iter()
                    .find(|t| t.id == h.backup_target_root_id)
                    .map(|t| format!("{}{}", t.target_root_path, h.backup_target_path));
                if let Some(p) = target_path {
                    let fp = Path::new(&p);
                    if fp.exists() {
                        let _ = fs::remove_file(fp);
                    }
                }
                self.store.remove_history(h.id)?;
            }
            counter += 1;

            // Progress report once per second
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs() as i64;
            if now != last_report && total > 0 {
                last_report = now;
                info!(
                    "Delete progress: {} / {} ({}%)",
                    counter,
                    total,
                    counter * 100 / total as i64
                );
            }
        }

        self.store.save()?;
        info!("=== Deletion complete for root ID {} ===", root_id);
        Ok(())
    }

    // ── Internal helpers ────────────────────────────────────────────

    /// Backup all files under a single source root.
    fn backup_root(&mut self, root_id: i64) -> Result<(), Box<dyn std::error::Error>> {
        // Find the root path
        let root = match self.backup_roots.iter().find(|r| r.id == root_id) {
            Some(r) => r.clone(),
            None => {
                error!("Backup root ID {} not found", root_id);
                return Ok(());
            }
        };

        info!("Scanning files in: {}", root.root_path);
        let files = scanner::scan_files(Path::new(&root.root_path));
        info!("Found {} files in {}", files.len(), root.root_path);

        // Load existing tracked files from store
        let _file_map = self.store.load_file_map(root_id)?;

        info!("Processing files...");
        let total = files.len();
        let mut counter = 0usize;
        let mut last_report_ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;

        for file_path in &files {
            // Skip files in hidden directories (also handled by scanner, but double-check)
            if file_path.contains("/.") || file_path.contains("\\.") {
                continue;
            }
            counter += 1;

            // Progress report once per second
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs() as i64;
            if now != last_report_ts {
                last_report_ts = now;
                info!(
                    "Progress: {}%  {}/{}",
                    counter * 100 / total.max(1),
                    counter,
                    total
                );
            }

            let fpath = Path::new(file_path);
            let metadata = match fs::metadata(fpath) {
                Ok(m) => m,
                Err(e) => {
                    error!("Cannot read metadata for {}: {}", file_path, e);
                    continue;
                }
            };
            let mtime = metadata
                .modified()
                .ok()
                .and_then(|t| {
                    t.duration_since(std::time::UNIX_EPOCH)
                        .ok()
                        .map(|d| d.as_millis() as i64)
                })
                .unwrap_or(0);
            let fsize = metadata.len() as i64;

            // Get or create the tracked file record
            let file_id = self.store.get_or_create_file(root_id, file_path)?;

            // Check if file has changed since last backup
            let latest = self.store.get_latest_history(file_id)?;

            let needs_backup = match &latest {
                None => true,
                Some(h) => {
                    if h.modify_time == mtime && h.file_size == fsize {
                        // Unchanged — skip
                        false
                    } else if h.modify_time != mtime && h.file_size == fsize {
                        // Same size, different mtime — verify hash
                        match hasher::md5_file(fpath) {
                            Ok(current_hash) if current_hash == h.md5 => {
                                // Not actually changed — update mtime and skip
                                info!(
                                    "Correcting mtime for file_id={}, history_id={}",
                                    file_id, h.id
                                );
                                if let Err(e) =
                                    self.store.update_history_mtime(h.id, file_id, mtime)
                                {
                                    error!("Failed to update mtime: {}", e);
                                }
                                false
                            }
                            Ok(current_hash) => {
                                info!(
                                    "File changed (hash mismatch): {}  old={} new={}",
                                    file_path, h.md5, current_hash
                                );
                                true
                            }
                            Err(e) => {
                                error!("Hash error for {}: {}", file_path, e);
                                true
                            }
                        }
                    } else {
                        info!(
                            "File changed: {}  mtime: {}→{}  size: {}→{}",
                            file_path, h.modify_time, mtime, h.file_size, fsize
                        );
                        true
                    }
                }
            };

            if !needs_backup {
                continue;
            }

            // Execute the backup copy
            match self.execute_copy(file_path, file_id) {
                Ok(true) => {
                    self.file_copy_count += 1;
                    self.data_copy_count += fsize;
                }
                Ok(false) => {
                    error!("No space available for: {}", file_path);
                    break;
                }
                Err(e) => {
                    error!("Failed to copy {}: {}", file_path, e);
                    break;
                }
            }
        }

        self.store.save()?;
        info!("Finished processing root {}", root.root_path);
        Ok(())
    }

    /// Copy a file to the best available target, record history.
    fn execute_copy(
        &mut self,
        file_path: &str,
        file_id: i64,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        let fpath = Path::new(file_path);
        let metadata = fs::metadata(fpath)?;
        let file_size = metadata.len() as i64;
        let mtime = metadata
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis() as i64;

        // Compute MD5
        let md5_val = hasher::md5_file(fpath)?;

        // Find the target root with the most free space that can fit the file
        let best_target = self.find_best_target(file_size as u64);
        let target = match best_target {
            Some(t) => t,
            None => return Ok(false),
        };

        // Build target path: {target_root}/{target_dir}/{md5}_{timestamp}
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        let target_filename = format!("{}_{}", md5_val, timestamp);
        let target_subdir = format!("{}/{}", target.target_root_dir, target_filename);
        let target_full = format!("{}/{}", target.target_root_path, target_subdir);

        let target_full_path = Path::new(&target_full);

        // Copy the file
        info!("Copying {} → {}", file_path, target_full);

        let copy_start = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        copier::copy_file(fpath, target_full_path)?;
        let copy_end = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        // Record history
        let history = FileHistory {
            id: 0, // will be assigned by store
            file_id,
            backup_session_id: self.session_id,
            modify_time: mtime,
            file_size,
            copy_start_time: Some(copy_start),
            copy_end_time: Some(copy_end),
            backup_target_path: format!("/{}", target_subdir),
            backup_target_root_id: target.id,
            md5: md5_val,
        };
        self.store.insert_history(&history)?;

        Ok(true)
    }

    /// Pick the target root with the most free space that can fit the file.
    fn find_best_target(&self, needed: u64) -> Option<TargetRoot> {
        let mut candidates: Vec<(TargetRoot, u64)> = self
            .target_roots
            .iter()
            .filter_map(|t| {
                let p = Path::new(&t.target_root_path);
                if !p.exists() {
                    return None;
                }
                let free = free_space(p).unwrap_or(0);
                if free > needed {
                    Some((t.clone(), free))
                } else {
                    None
                }
            })
            .collect();

        candidates.sort_by(|a, b| b.1.cmp(&a.1)); // descending free space
        candidates.into_iter().next().map(|(t, _)| t)
    }
}

/// Cross-platform free space retrieval using libc::statvfs.
fn free_space(path: &Path) -> Option<u64> {
    let c_path = std::ffi::CString::new(path.to_string_lossy().as_bytes()).ok()?;
    unsafe {
        let mut stat: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c_path.as_ptr(), &mut stat) == 0 {
            return Some(stat.f_frsize as u64 * stat.f_bavail as u64);
        }
    }
    None
}
