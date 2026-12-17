//! File JSON kecil untuk tugas, air, Shelf, dan file milik Shelf.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::paths::{data_dir, data_file_in};

fn data_file(dir: &Path, name: &str) -> Result<PathBuf, String> {
    data_file_in(dir, name)
}

/// Baca JSON bernama; file hilang/rusak menjadi `Null`.
pub fn load_data_from(dir: &Path, name: &str) -> Result<Value, String> {
    let path = data_file(dir, name)?;
    Ok(std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null))
}

pub fn load_data(name: &str) -> Result<Value, String> {
    load_data_from(&data_dir(), name)
}

pub fn save_data_to(dir: &Path, name: &str, value: &Value) -> Result<(), String> {
    let path = data_file(dir, name)?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(
        path,
        serde_json::to_string(value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

pub fn save_data(name: &str, value: &Value) -> Result<(), String> {
    save_data_to(&data_dir(), name, value)
}

/// Ukuran file (atau 0 untuk folder) untuk pratinjau Shelf.
pub fn shelf_add(paths: &[String]) -> Vec<Option<u64>> {
    paths
        .iter()
        .map(|p| {
            let meta = std::fs::metadata(p).ok()?;
            Some(if meta.is_dir() { 0 } else { meta.len() })
        })
        .collect()
}

/// Hapus hanya file yang disalin Ghyna ke folder Shelf; file pengguna di
/// luar folder itu tidak disentuh.
pub fn shelf_discard_from(dir: &Path, paths: &[String]) {
    let root = dir.join("Shelf");
    for path in paths {
        let path = PathBuf::from(path);
        if path.starts_with(&root) && path.is_file() {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn shelf_discard(paths: &[String]) {
    shelf_discard_from(&data_dir(), paths);
}

/// Hapus salinan Shelf yang tidak lagi terdaftar dan berumur lebih dari 10
/// menit, agar aplikasi chat masih sempat membaca file yang baru di-drag.
pub fn shelf_gc_from(dir: &Path, keep: &[String], now: SystemTime) {
    let root = dir.join("Shelf");
    let keep: HashSet<String> = keep.iter().map(|p| p.to_lowercase()).collect();
    let Some(cutoff) = now.checked_sub(Duration::from_secs(600)) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || keep.contains(&path.to_string_lossy().to_lowercase()) {
            continue;
        }
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t < cutoff);
        if old {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn shelf_gc(keep: &[String]) {
    shelf_gc_from(&data_dir(), keep, SystemTime::now());
}

/// Buka file/folder yang diletakkan pengguna di Shelf.
pub fn open_path(path: &str) {
    if Path::new(path).exists() {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(1);

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ghyna-rust-store-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn round_trips_json_and_rejects_bad_names() {
        let dir = temp_dir();
        let value = serde_json::json!({"items": [{"text": "Kirim laporan", "done": false}]});
        save_data_to(&dir, "todo", &value).unwrap();
        assert_eq!(load_data_from(&dir, "todo").unwrap(), value);
        assert_eq!(load_data_from(&dir, "missing").unwrap(), Value::Null);
        assert!(load_data_from(&dir, "../escape").is_err());
        assert!(save_data_to(&dir, "a/b", &value).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shelf_discard_only_removes_files_inside_shelf_dir() {
        let dir = temp_dir();
        let shelf = dir.join("Shelf");
        std::fs::create_dir_all(&shelf).unwrap();
        let copied = shelf.join("copied.png");
        let own = dir.join("own.png");
        std::fs::write(&copied, b"x").unwrap();
        std::fs::write(&own, b"x").unwrap();

        shelf_discard_from(
            &dir,
            &[
                copied.to_string_lossy().into_owned(),
                own.to_string_lossy().into_owned(),
            ],
        );

        assert!(!copied.exists());
        assert!(own.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shelf_add_reports_file_size_and_zero_for_directory() {
        let dir = temp_dir();
        let file = dir.join("a.bin");
        std::fs::write(&file, [1u8, 2, 3, 4, 5]).unwrap();
        let dir_s = dir.to_string_lossy().into_owned();
        let file_s = file.to_string_lossy().into_owned();
        assert_eq!(
            shelf_add(&[
                file_s,
                dir_s.clone(),
                dir.join("missing").to_string_lossy().into_owned()
            ]),
            vec![Some(5), Some(0), None]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
