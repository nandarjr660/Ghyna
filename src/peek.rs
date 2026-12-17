//! Aturan peek dan riwayat notifikasi dari shell Ghyna lama.
//!
//! Port dari `src/routes/+page.svelte`: durasi tampil peek, klasifikasi peek
//! yang bisa diklik, penyaring toast sistem, dan tip cuaca.

use serde::Serialize;

/// Peek yang boleh diklik (membuka aplikasi/aksi) dan menahan diri saat hover.
pub fn is_clickable_kind(kind: &str) -> bool {
    matches!(
        kind,
        "notification" | "screenshot" | "update" | "download-done" | "meeting"
    )
}

/// Lama peek tampil sebelum ditutup otomatis (milidetik).
pub fn peek_ttl_ms(kind: &str, queue_len: usize) -> u64 {
    match kind {
        "meeting" => 30_000,
        "screenshot" | "update" | "download-done" => 6_000,
        "notification" => {
            if queue_len > 0 {
                3_200
            } else {
                4_500
            }
        }
        "todo" | "calendar" | "update-info" | "earbuds-low" | "weather-tip" => 5_000,
        _ => 2_200,
    }
}

/// Toast dari Windows sendiri dilewati agar tidak dobel dengan status native.
pub fn is_system_toast(aumid: &str) -> bool {
    let aumid = aumid.to_lowercase();
    if aumid.is_empty() {
        return false;
    }
    aumid.starts_with("windows.")
        || aumid.starts_with("notifyicongeneratedaumid_")
        || aumid.contains("immersivecontrolpanel")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WeatherTip {
    pub key: &'static str,
    pub icon: &'static str,
    pub tone: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
}

/// Tip ramah berdasarkan kondisi cuaca; urutan prioritas persis UI lama.
pub fn weather_tip(description: &str, temp: i32) -> WeatherTip {
    let text = description.to_lowercase();
    let storm = text.contains("petir") || text.contains("badai");
    let rain = text.contains("hujan") || text.contains("gerimis");
    let fog = text.contains("kabut");
    let cloudy = text.contains("berawan") || text.contains("mendung");

    if storm {
        WeatherTip {
            key: "storm",
            icon: "alert",
            tone: "#ff6b7f",
            title: "Badai dan petir",
            detail: "Sebisa mungkin tetap di dalam rumah ya",
        }
    } else if rain {
        WeatherTip {
            key: "rain",
            icon: "drop",
            tone: "#8fd0e8",
            title: "Hari ini akan hujan",
            detail: "Hari bakal hujan, sedia payung sebelum keluar ya",
        }
    } else if fog {
        WeatherTip {
            key: "fog",
            icon: "cloud",
            tone: "#aaa6ae",
            title: "Kabut cukup tebal",
            detail: "Hati-hati di jalan, nyalakan lampu kendaraan",
        }
    } else if cloudy {
        WeatherTip {
            key: "cloudy",
            icon: "cloud",
            tone: "#aaa6ae",
            title: "Hari ini mendung",
            detail: "Bawa jaket tipis sebelum keluar ya",
        }
    } else if temp >= 33 {
        WeatherTip {
            key: "hot",
            icon: "sun",
            tone: "#f0c070",
            title: "Panas yang berlebihan",
            detail: "Hari panas banget, minum air yg banyak ya",
        }
    } else if temp <= 21 {
        WeatherTip {
            key: "cold",
            icon: "wind",
            tone: "#8fd0e8",
            title: "Hari cukup dingin",
            detail: "Pakai jaket biar tidak kedinginan ya",
        }
    } else {
        WeatherTip {
            key: "clear",
            icon: "sun",
            tone: "#8fe6b4",
            title: "Cerah seharian",
            detail: "Jangan lupa sunscreen sebelum keluar ya",
        }
    }
}

/// Menampilkan tip hanya ketika kunci kondisi berubah dari tip terakhir.
#[derive(Debug, Default)]
pub struct WeatherTipTracker {
    last_key: Option<&'static str>,
}

impl WeatherTipTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn next(&mut self, description: &str, temp: i32) -> Option<WeatherTip> {
        let tip = weather_tip(description, temp);
        if self.last_key == Some(tip.key) {
            return None;
        }
        self.last_key = Some(tip.key);
        Some(tip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peek_ttls_match_legacy() {
        assert_eq!(peek_ttl_ms("meeting", 0), 30_000);
        assert_eq!(peek_ttl_ms("screenshot", 0), 6_000);
        assert_eq!(peek_ttl_ms("update", 0), 6_000);
        assert_eq!(peek_ttl_ms("download-done", 0), 6_000);
        assert_eq!(peek_ttl_ms("notification", 0), 4_500);
        assert_eq!(peek_ttl_ms("notification", 1), 3_200);
        assert_eq!(peek_ttl_ms("todo", 0), 5_000);
        assert_eq!(peek_ttl_ms("calendar", 0), 5_000);
        assert_eq!(peek_ttl_ms("update-info", 0), 5_000);
        assert_eq!(peek_ttl_ms("earbuds-low", 0), 5_000);
        assert_eq!(peek_ttl_ms("weather-tip", 0), 5_000);
        assert_eq!(peek_ttl_ms("volume", 0), 2_200);
        assert_eq!(peek_ttl_ms("caps", 0), 2_200);
    }

    #[test]
    fn clickable_kinds_match_legacy() {
        for kind in [
            "notification",
            "screenshot",
            "update",
            "download-done",
            "meeting",
        ] {
            assert!(is_clickable_kind(kind), "{kind}");
        }
        for kind in [
            "volume",
            "notification-unknown",
            "screenshot-x",
            "timer",
            "weather-tip",
        ] {
            assert!(!is_clickable_kind(kind), "{kind}");
        }
    }

    #[test]
    fn skips_system_toasts_only() {
        assert!(is_system_toast("Windows.SystemToast.Battery"));
        assert!(!is_system_toast("WindowsSecurity.SystemToast"));
        assert!(is_system_toast("NotifyIconGeneratedAumid_123"));
        assert!(is_system_toast("SomeApp!immersiveControlPanel"));
        assert!(!is_system_toast("WhatsApp.Desktop"));
        assert!(!is_system_toast(""));
    }

    #[test]
    fn weather_tip_priority_and_tracker() {
        assert_eq!(weather_tip("Hujan Lebat dan Petir", 40).key, "storm");
        assert_eq!(weather_tip("Hujan Deras", 20).key, "rain");
        assert_eq!(weather_tip("Gerimis", 20).key, "rain");
        assert_eq!(weather_tip("Kabut", 20).key, "fog");
        assert_eq!(weather_tip("Berawan", 20).key, "cloudy");
        assert_eq!(weather_tip("Mendung", 20).key, "cloudy");
        assert_eq!(weather_tip("Cerah", 35).key, "hot");
        assert_eq!(weather_tip("Cerah", 20).key, "cold");
        assert_eq!(weather_tip("Cerah", 28).key, "clear");

        let mut tracker = WeatherTipTracker::new();
        assert_eq!(tracker.next("Cerah", 28).unwrap().key, "clear");
        assert!(tracker.next("Cerah", 29).is_none());
        assert_eq!(tracker.next("Hujan", 28).unwrap().key, "rain");
    }
}
