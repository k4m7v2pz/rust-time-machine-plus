/// File hashing utilities — MD5, same as the original Java implementation.
use md5::{Digest, Md5};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

/// Compute the MD5 hex digest of a file.
pub fn md5_file(path: &Path) -> Result<String, std::io::Error> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut hasher = Md5::new();
    let mut buffer = [0u8; 8192];
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_md5_file() {
        let dir = std::env::temp_dir().join("tmptest_hash");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("test.txt");
        fs::write(&f, "hello").unwrap();

        let hash = md5_file(&f).unwrap();
        // md5("hello") = 5d41402abc4b2a76b9719d911017c592
        assert_eq!(hash, "5d41402abc4b2a76b9719d911017c592");

        let _ = fs::remove_dir_all(dir);
    }
}
