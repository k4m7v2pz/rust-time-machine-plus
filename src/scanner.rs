/// Recursive file scanner — lists all files under a root directory,
/// skipping hidden files/directories (names starting with `.`).
use std::path::Path;
use walkdir::WalkDir;

/// Recursively collect all file paths under `root`, skipping hidden entries.
pub fn scan_files(root: &Path) -> Vec<String> {
    WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            // Skip hidden files/directories (names starting with `.`)
            !e.file_name()
                .to_str()
                .map(|s| s.starts_with('.'))
                .unwrap_or(false)
        })
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().to_string_lossy().to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_scan_files_skips_hidden() {
        let dir = std::env::temp_dir().join("tmptest_scan");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".hidden")).unwrap();
        fs::write(dir.join("visible.txt"), "hi").unwrap();
        fs::write(dir.join(".hidden").join("secret.txt"), "secret").unwrap();
        fs::write(dir.join(".dotfile"), "dot").unwrap();

        let files = scan_files(&dir);
        assert!(files.iter().any(|f| f.ends_with("visible.txt")));
        assert!(!files.iter().any(|f| f.ends_with("secret.txt")));
        assert!(!files.iter().any(|f| f.ends_with(".dotfile")));

        let _ = fs::remove_dir_all(dir);
    }
}
