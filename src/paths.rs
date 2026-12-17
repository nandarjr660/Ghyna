//! Lokasi data GhynaRust.
//!
//! Aplikasi native ini memakai folder sendiri dan tidak membaca atau menulis
//! data Ghyna lama secara otomatis.

use std::path::{Path, PathBuf};

pub const APP_DIR_NAME: &str = "GhynaRust";

/// Folder data per-pengguna: `%LOCALAPPDATA%\GhynaRust`.
pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(APP_DIR_NAME)
}

/// Nama file data yang aman: hanya huruf, angka, dan tanda hubung.
pub fn data_file_in(dir: &Path, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("invalid name".into());
    }
    Ok(dir.join(format!("{name}.json")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_data_names() {
        let dir = Path::new("C:/data");
        assert!(data_file_in(dir, "todo").is_ok());
        assert!(data_file_in(dir, "shelf-2026").is_ok());
        assert!(data_file_in(dir, "").is_err());
        assert!(data_file_in(dir, "../todo").is_err());
        assert!(data_file_in(dir, "a/b").is_err());
        assert!(data_file_in(dir, "a\\b").is_err());
    }
}
