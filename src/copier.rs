/// File copy utilities — uses efficient OS-level file copy.
use std::fs;
use std::path::Path;

/// Copy a file from source to destination, creating parent dirs if needed.
pub fn copy_file(source: &Path, dest: &Path) -> Result<u64, std::io::Error> {
    // Create parent directories if they don't exist
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(source, dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_copy_file() {
        let dir = std::env::temp_dir().join("tmptest_copy");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let src = dir.join("src.txt");
        let dst = dir.join("sub").join("dst.txt");
        fs::write(&src, "test data").unwrap();

        let n = copy_file(&src, &dst).unwrap();
        assert!(n > 0);
        assert!(dst.exists());
        assert_eq!(fs::read_to_string(&dst).unwrap(), "test data");

        let _ = fs::remove_dir_all(dir);
    }
}
