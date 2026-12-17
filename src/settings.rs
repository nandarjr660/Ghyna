//! Model dan penyimpanan pengaturan GhynaRust.
//!
//! Bentuk JSON mengikuti pengaturan Ghyna versi native lama
//! (`camelCase`, nilai default untuk field yang hilang), tetapi disimpan di
//! folder data GhynaRust.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::paths::data_dir;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct City {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// `None`: pakai lokasi Windows.
    pub weather_city: Option<City>,
    /// Durasi Pomodoro dalam menit.
    pub focus_minutes: u32,
    pub break_minutes: u32,
    /// Satu tekanan "Minum" menambah `glass_ml`; pengingat antara
    /// `water_from`..`water_to` bila belum ada catatan selama `remind_every`
    /// menit.
    pub glass_ml: u32,
    pub goal_ml: u32,
    pub water_from: u32,
    pub water_to: u32,
    pub remind_every: u32,
    /// Nonaktif: tanpa pengingat air dan halaman Air.
    pub water_enabled: bool,
    /// Tampilkan notifikasi Windows baru di notch.
    pub mirror_notifications: bool,
    /// Hanya cerminkan notifikasi dari aplikasi di `notification_apps`.
    pub notification_filter: bool,
    /// AUMID aplikasi yang diizinkan saat filter aktif.
    pub notification_apps: Vec<String>,
    /// Alamat ICS rahasia kalender (Google/Outlook), atau kosong.
    pub calendar_url: String,
    /// Tampilkan baris lirik di notch kecil.
    pub small_lyrics: bool,
    /// Tombol halaman Pintasan.
    pub shortcuts: Vec<Shortcut>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shortcut {
    pub name: String,
    pub action: String,
    pub target: String,
}

impl Default for Shortcut {
    fn default() -> Self {
        Self {
            name: String::new(),
            action: "open".into(),
            target: String::new(),
        }
    }
}

pub fn default_shortcuts() -> Vec<Shortcut> {
    [
        ("Kunci", "lock"),
        ("Sleep", "sleep"),
        ("Screenshot", "screenshot"),
        ("Downloads", "downloads"),
        ("Kamera", "camera"),
    ]
    .into_iter()
    .map(|(name, action)| Shortcut {
        name: name.into(),
        action: action.into(),
        target: String::new(),
    })
    .collect()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            weather_city: None,
            focus_minutes: 25,
            break_minutes: 5,
            glass_ml: 250,
            goal_ml: 2000,
            water_from: 8,
            water_to: 21,
            remind_every: 60,
            water_enabled: true,
            mirror_notifications: true,
            notification_filter: false,
            notification_apps: Vec::new(),
            calendar_url: String::new(),
            small_lyrics: true,
            shortcuts: default_shortcuts(),
        }
    }
}

fn path_in(dir: &Path) -> PathBuf {
    dir.join("settings.json")
}

/// Baca pengaturan; file rusak atau belum ada menghasilkan default.
pub fn load_from(dir: &Path) -> Settings {
    std::fs::read_to_string(path_in(dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn load() -> Settings {
    load_from(&data_dir())
}

/// Simpan pengaturan sebagai JSON rapi.
pub fn save_to(dir: &Path, settings: &Settings) -> Result<(), String> {
    let path = path_in(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

pub fn save(settings: &Settings) -> Result<(), String> {
    save_to(&data_dir(), settings)
}

/// Alamat kalender yang aman diambil: kosong atau HTTPS setelah webcal://
/// diganti. Mengembalikan `None` bila tidak ada.
pub fn calendar_source(settings: &Settings) -> Result<Option<String>, String> {
    let url = settings
        .calendar_url
        .trim()
        .replacen("webcal://", "https://", 1);
    if url.is_empty() {
        return Ok(None);
    }
    if !url.starts_with("https://") {
        return Err("Link kalender harus https:// atau webcal://".into());
    }
    Ok(Some(url))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(1);

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ghyna-rust-settings-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_match_legacy_values() {
        let s = Settings::default();
        assert_eq!(s.focus_minutes, 25);
        assert_eq!(s.break_minutes, 5);
        assert_eq!(s.glass_ml, 250);
        assert_eq!(s.goal_ml, 2000);
        assert_eq!(s.water_from, 8);
        assert_eq!(s.water_to, 21);
        assert_eq!(s.remind_every, 60);
        assert!(s.water_enabled);
        assert!(s.mirror_notifications);
        assert!(!s.notification_filter);
        assert!(s.notification_apps.is_empty());
        assert!(s.small_lyrics);
        assert_eq!(s.shortcuts.len(), 5);
        assert_eq!(s.shortcuts[0].name, "Kunci");
        assert_eq!(s.shortcuts[4].action, "camera");
    }

    #[test]
    fn missing_fields_and_broken_files_fall_back_safely() {
        let dir = temp_dir();
        std::fs::write(dir.join("settings.json"), r#"{"focusMinutes": 40}"#).unwrap();
        let loaded = load_from(&dir);
        assert_eq!(loaded.focus_minutes, 40);
        assert_eq!(loaded.break_minutes, 5);
        assert_eq!(loaded.shortcuts.len(), 5);

        std::fs::write(dir.join("settings.json"), "{not json").unwrap();
        assert_eq!(load_from(&dir), Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_camel_case_json_and_reloads_it() {
        let dir = temp_dir();
        let mut s = Settings::default();
        s.focus_minutes = 30;
        s.weather_city = Some(City {
            name: "Jakarta".into(),
            latitude: -6.2,
            longitude: 106.8,
        });
        save_to(&dir, &s).unwrap();
        let raw = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(raw.contains("\"focusMinutes\": 30"));
        assert!(raw.contains("\"weatherCity\""));
        assert_eq!(load_from(&dir), s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn calendar_requires_https_or_webcal() {
        let mut s = Settings::default();
        assert_eq!(calendar_source(&s), Ok(None));
        s.calendar_url = "webcal://example.test/cal.ics".into();
        assert_eq!(
            calendar_source(&s),
            Ok(Some("https://example.test/cal.ics".into()))
        );
        s.calendar_url = "http://example.test/cal.ics".into();
        assert!(calendar_source(&s).is_err());
        s.calendar_url = "file:///C:/secret.ics".into();
        assert!(calendar_source(&s).is_err());
    }
}
