//! Daftar Shelf (maks. 24 item) dan aturan buang salinannya.
//!
//! Diport dari kelas `Shelf` di `productivity.svelte.ts` lama. Operasi file
//! sebenarnya tetap di `store.rs`; modul ini hanya menyimpan aturan daftar
//! agar bisa diuji tanpa direktori pengguna.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::store;

pub const MAX_ITEMS: usize = 24;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShelfItem {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub dir: bool,
}

fn item_name(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(path)
        .to_string()
}

/// Saring item tersimpan yang file/foldernya masih ada, lalu bersihkan salinan
/// lama di folder Shelf. `saved` dipertahankan apa adanya (ukuran lama tidak
/// dihitung ulang), sama seperti UI lama.
pub fn restore_saved(saved: Vec<ShelfItem>, sizes: &[Option<u64>]) -> Vec<ShelfItem> {
    saved
        .into_iter()
        .zip(sizes)
        .filter(|(_, size)| size.is_some())
        .map(|(item, _)| item)
        .collect()
}

/// Tambahkan path baru ke depan (maks. 24), abaikan duplikat dan path yang
/// ukurannya tidak tersedia (`None`). `size == 0` untuk file bermuatan nol
/// tidak dianggap folder; folder dikenali dari ukuran 0 tanpa titik.
pub fn add_paths(items: &mut Vec<ShelfItem>, paths: &[String], sizes: &[Option<u64>]) {
    let fresh: Vec<(usize, &String)> = paths
        .iter()
        .enumerate()
        .filter(|(_, path)| !items.iter().any(|item| &item.path == *path))
        .collect();
    if fresh.is_empty() {
        return;
    }
    let added: Vec<ShelfItem> = fresh
        .into_iter()
        .filter_map(|(i, path)| {
            let size = (*sizes.get(i)?)?;
            let name = item_name(path);
            let dir = size == 0 && !name.contains('.');
            Some(ShelfItem {
                path: path.clone(),
                name,
                size,
                dir,
            })
        })
        .collect();
    added
        .into_iter()
        .rev()
        .for_each(|item| items.insert(0, item));
    items.truncate(MAX_ITEMS);
}

/// Muat daftar Shelf dari disk: hanya path yang masih ada, lalu GC salinan
/// Shelf yang tidak terdaftar.
pub fn load_from(dir: &Path) -> Vec<ShelfItem> {
    let saved: Vec<ShelfItem> = store::load_data_from(dir, "shelf")
        .ok()
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    let sizes = store::shelf_add(&saved.iter().map(|i| i.path.clone()).collect::<Vec<_>>());
    let items = restore_saved(saved, &sizes);
    store::shelf_gc_from(
        dir,
        &items.iter().map(|i| i.path.clone()).collect::<Vec<_>>(),
        std::time::SystemTime::now(),
    );
    items
}

pub fn save_to(dir: &Path, items: &[ShelfItem]) -> Result<(), String> {
    let value = serde_json::to_value(items).map_err(|e| e.to_string())?;
    store::save_data_to(dir, "shelf", &value)
}

/// Tambahkan path lalu simpan. Path duplikat diabaikan tanpa menulis ulang.
pub fn add_and_save(dir: &Path, items: &mut Vec<ShelfItem>, paths: &[String]) {
    let before = items.len();
    let sizes = store::shelf_add(paths);
    add_paths(items, paths, &sizes);
    if items.len() != before || !paths.is_empty() {
        let _ = save_to(dir, items);
    }
}

/// Buang item dari daftar. `discard` true hanya menghapus file yang berada di
/// folder `<data>/Shelf`; false dipakai saat item di-drag keluar.
pub fn remove_and_save(dir: &Path, items: &mut Vec<ShelfItem>, path: &str, discard: bool) {
    items.retain(|item| item.path != path);
    let _ = save_to(dir, items);
    if discard {
        store::shelf_discard_from(dir, &[path.to_string()]);
    }
}

pub fn clear_and_save(dir: &Path, items: &mut Vec<ShelfItem>) {
    let paths: Vec<String> = items.iter().map(|i| i.path.clone()).collect();
    items.clear();
    let _ = save_to(dir, items);
    store::shelf_discard_from(dir, &paths);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, size: u64) -> ShelfItem {
        let name = item_name(path);
        ShelfItem {
            path: path.into(),
            dir: size == 0 && !name.contains('.'),
            name,
            size,
        }
    }

    #[test]
    fn restore_keeps_only_existing_paths() {
        let saved = vec![item("a.txt", 3), item("hilang.txt", 1), item("folder", 0)];
        let restored = restore_saved(saved, &[Some(3), None, Some(0)]);
        assert_eq!(
            restored.iter().map(|i| i.path.as_str()).collect::<Vec<_>>(),
            ["a.txt", "folder"]
        );
    }

    #[test]
    fn add_prepends_new_items_and_skips_duplicates_and_missing() {
        let mut items = vec![item("lama.txt", 2)];
        add_paths(
            &mut items,
            &[
                "lama.txt".into(),
                "C:\\x\\folder".into(),
                "C:\\x\\zero.bin".into(),
                "C:\\x\\hilang.txt".into(),
            ],
            &[Some(2), Some(0), Some(0), None],
        );
        assert_eq!(
            items.iter().map(|i| i.path.as_str()).collect::<Vec<_>>(),
            ["C:\\x\\folder", "C:\\x\\zero.bin", "lama.txt"]
        );
        assert!(items[0].dir);
        assert!(!items[1].dir);
    }

    #[test]
    fn batch_keeps_input_order_and_list_is_capped_at_24() {
        let mut items = Vec::new();
        let paths: Vec<String> = (0..30).map(|i| format!("f{i}.txt")).collect();
        let sizes: Vec<Option<u64>> = (0..30).map(|_| Some(1)).collect();
        add_paths(&mut items, &paths, &sizes);
        assert_eq!(items.len(), MAX_ITEMS);
        // Satu panggilan add(paths) mempertahankan urutan input di depan.
        assert_eq!(items[0].path, "f0.txt");
        assert_eq!(items[23].path, "f23.txt");
        // Panggilan tunggal berikutnya menaruh item terbaru paling depan.
        add_paths(&mut items, &["baru.txt".into()], &[Some(1)]);
        assert_eq!(items.len(), MAX_ITEMS);
        assert_eq!(items[0].path, "baru.txt");
    }

    #[test]
    fn save_load_remove_and_clear_keep_external_files() {
        let dir = std::env::temp_dir().join(format!("ghyna-rust-shelf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let outside = dir.join("outside.txt");
        let inside = dir.join("Shelf").join("copied.txt");
        std::fs::create_dir_all(inside.parent().unwrap()).unwrap();
        std::fs::write(&outside, b"abc").unwrap();
        std::fs::write(&inside, b"abc").unwrap();
        let mut items = Vec::new();
        add_and_save(
            &dir,
            &mut items,
            &[
                outside.to_string_lossy().into_owned(),
                inside.to_string_lossy().into_owned(),
            ],
        );
        assert_eq!(items.len(), 2);
        assert_eq!(load_from(&dir).len(), 2);
        remove_and_save(&dir, &mut items, &inside.to_string_lossy(), true);
        assert!(!inside.exists());
        assert!(outside.exists());
        clear_and_save(&dir, &mut items);
        assert!(items.is_empty());
        assert!(load_from(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
