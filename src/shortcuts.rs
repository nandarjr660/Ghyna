//! Aksi tombol halaman Pintasan lama.
//!
//! Port aturan murni dari `shortcuts.rs` Ghyna v1.1.15. Aplikasi baru belum
//! memasang halaman Pintasan; modul ini menyiapkan kontrak dan eksekusi
//! shell-nya agar tidak ada aksi yang dikarang di luar perilaku lama.

use std::path::PathBuf;

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::settings::{get_settings, Shortcut};

/// Apa yang dilakukan sebuah entri pintasan. Dipisahkan dari eksekusinya agar
/// pemetaan dapat diuji.
#[derive(Debug, PartialEq)]
pub enum Plan {
    Lock,
    Sleep,
    /// Dibuka lewat shell: aplikasi, file, folder, tautan, atau `ms-screenclip:`.
    Open(String),
    Nothing,
}

pub fn plan(shortcut: &Shortcut, downloads: Option<String>) -> Plan {
    match shortcut.action.as_str() {
        "lock" => Plan::Lock,
        "sleep" => Plan::Sleep,
        "screenshot" => Plan::Open("ms-screenclip:".into()),
        "downloads" => downloads.map(Plan::Open).unwrap_or(Plan::Nothing),
        "open" => {
            let target = shortcut.target.trim().trim_matches('"').to_string();
            if target.is_empty() {
                Plan::Nothing
            } else {
                Plan::Open(target)
            }
        }
        _ => Plan::Nothing,
    }
}

/// Folder Downloads pengguna saat ini. Modul unduhan native nanti dapat
/// menggantinya dengan Known Folder Windows yang sama.
fn downloads_dir() -> Option<String> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|home| home.join("Downloads").to_string_lossy().to_string())
}

fn shell_open(target: &str) -> bool {
    let result = unsafe {
        ShellExecuteW(
            None,
            &HSTRING::from("open"),
            &HSTRING::from(target),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    result.0 as usize > 32
}

pub fn run_shortcut(index: usize) -> Result<(), String> {
    let settings = get_settings();
    let shortcut = settings.shortcuts.get(index).ok_or("Pintasan tidak ada")?;
    match plan(shortcut, downloads_dir()) {
        Plan::Lock => unsafe { windows::Win32::System::Shutdown::LockWorkStation() }
            .map_err(|e| e.to_string()),
        Plan::Sleep => {
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(400));
                unsafe {
                    let _ = windows::Win32::System::Power::SetSuspendState(0, 0, 0);
                }
            });
            Ok(())
        }
        Plan::Open(target) => {
            if shell_open(&target) {
                Ok(())
            } else {
                Err(format!("Tidak bisa membuka {target}"))
            }
        }
        Plan::Nothing => Err("Pintasan belum diatur".into()),
    }
}

/// Membuka tautan rapat kalender ("Gabung"). Hanya tautan web.
pub fn run_link(url: String) -> Result<(), String> {
    if !is_web_link(&url) {
        return Err("Bukan link web".into());
    }
    if shell_open(&url) {
        Ok(())
    } else {
        Err("Link tidak bisa dibuka".into())
    }
}

fn is_web_link(url: &str) -> bool {
    url.starts_with("https://") && !url.chars().any(|c| c.is_whitespace() || c == '"')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(action: &str, target: &str) -> Shortcut {
        Shortcut {
            name: "x".into(),
            action: action.into(),
            target: target.into(),
        }
    }

    #[test]
    fn only_web_links_are_opened() {
        assert!(is_web_link("https://meet.google.com/abc-defg-hij"));
        assert!(!is_web_link("file:///C:/Windows/System32/cmd.exe"));
        assert!(!is_web_link("https://x.com/a b"));
        assert!(!is_web_link("ms-settings:"));
    }

    #[test]
    fn maps_actions() {
        assert_eq!(plan(&s("lock", ""), None), Plan::Lock);
        assert_eq!(plan(&s("sleep", ""), None), Plan::Sleep);
        assert_eq!(
            plan(&s("screenshot", ""), None),
            Plan::Open("ms-screenclip:".into())
        );
        assert_eq!(
            plan(&s("downloads", ""), Some(r"C:\Users\me\Downloads".into())),
            Plan::Open(r"C:\Users\me\Downloads".into())
        );
        assert_eq!(
            plan(&s("open", r#" "C:\Tools\backup.bat" "#), None),
            Plan::Open(r"C:\Tools\backup.bat".into())
        );
        assert_eq!(
            plan(&s("open", "https://mail.google.com"), None),
            Plan::Open("https://mail.google.com".into())
        );
    }

    #[test]
    fn empty_or_unknown_does_nothing() {
        assert_eq!(plan(&s("open", "  "), None), Plan::Nothing);
        assert_eq!(plan(&s("format-c", ""), None), Plan::Nothing);
        assert_eq!(plan(&s("downloads", ""), None), Plan::Nothing);
    }

    #[test]
    fn defaults_are_the_five_buttons() {
        let names: Vec<_> = crate::settings::default_shortcuts()
            .into_iter()
            .map(|s| s.action)
            .collect();
        assert_eq!(
            names,
            ["lock", "sleep", "screenshot", "downloads", "camera"]
        );
    }
}
