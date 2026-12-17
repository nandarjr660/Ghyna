//! Utilitas cuaca BMKG yang tidak bergantung pada jaringan.
//!
//! Port dari `src/lib/weather.ts` Ghyna lama: pemetaan ikon berdasarkan
//! deskripsi dan waktu lokal, serta format jam prakiraan.

use chrono::{Local, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherHour {
    pub time: String,
    pub temp: i32,
    pub icon: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Weather {
    pub temp: i32,
    pub icon: String,
    pub description: String,
    pub location: String,
    pub humidity: i32,
    pub wind: i32,
    pub forecast: Vec<WeatherHour>,
}

fn hour_from_local_datetime(local_datetime: &str) -> Option<u32> {
    local_datetime.get(11..13)?.parse().ok()
}

/// Memilih ikon cuaca dengan urutan prioritas yang sama seperti UI lama.
/// `local_hour` dipakai bila `local_datetime` tidak menyediakan jam.
pub fn icon_for(
    description: &str,
    local_datetime: Option<&str>,
    local_hour: Option<u32>,
) -> String {
    let d = description.to_lowercase();
    let hour = local_datetime
        .and_then(hour_from_local_datetime)
        .or(local_hour)
        .unwrap_or_else(|| Local::now().hour());
    let night = !(6..18).contains(&hour);

    let icon = if d.contains("badai") || d.contains("petir") {
        "⛈️"
    } else if d.contains("hujan lebat") || d.contains("hujan deras") {
        "🌧️"
    } else if d.contains("hujan") || d.contains("gerimis") {
        "🌦️"
    } else if d.contains("kabut") || d.contains("asap") {
        "🌫️"
    } else if d.contains("cerah berawan") {
        if night {
            "☁️"
        } else {
            "🌤️"
        }
    } else if d.contains("berawan") {
        "☁️"
    } else if d.contains("cerah") {
        if night {
            "🌙"
        } else {
            "☀️"
        }
    } else if night {
        "☁️"
    } else {
        "🌤️"
    };
    icon.to_string()
}

/// Format jam `HH:MM` untuk satu entri prakiraan.
pub fn display_time(local_datetime: Option<&str>, datetime: Option<&str>) -> String {
    if let Some(local) = local_datetime {
        if let Some(slice) = local.get(11..16) {
            if slice.as_bytes().get(2) == Some(&b':') {
                return slice.to_string();
            }
        }
    }
    if let Some(raw) = datetime {
        for format in [
            "%Y-%m-%dT%H:%M:%S",
            "%Y-%m-%dT%H:%M",
            "%Y-%m-%d %H:%M:%S",
            "%Y-%m-%d %H:%M",
        ] {
            if let Ok(parsed) = NaiveDateTime::parse_from_str(raw, format) {
                return parsed.format("%H:%M").to_string();
            }
        }
        if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(raw) {
            return parsed.with_timezone(&Local).format("%H:%M").to_string();
        }
    }
    "--:--".to_string()
}

/// Menghitung warna glow dari buffer RGBA 32×32 hasil sampel cover.
///
/// Port langsung dari `sampleGlow` di `cover-glow.ts`: warna dengan saturasi
/// cukup dan luminance dekat tengah dipakai sebagai rata-rata berbobot, lalu
/// diangkat agar terang. Buffer tanpa piksel layak menghasilkan `None`.
pub fn sample_glow(rgba: &[u8]) -> Option<[u8; 3]> {
    debug_assert_eq!(rgba.len() % 4, 0);
    let mut ar = 0.0;
    let mut ag = 0.0;
    let mut ab = 0.0;
    let mut weight = 0.0;

    for px in rgba.chunks_exact(4) {
        let r = f64::from(px[0]);
        let g = f64::from(px[1]);
        let b = f64::from(px[2]);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let saturation = if max > 0.0 { (max - min) / max } else { 0.0 };
        let luminance = (max + min) / 510.0;
        let w = (saturation - 0.12).max(0.0) * (1.0 - (luminance - 0.45).abs() * 1.6).max(0.0);
        if w <= 0.0 {
            continue;
        }
        ar += r * w;
        ag += g * w;
        ab += b * w;
        weight += w;
    }

    if weight <= 0.0 {
        return None;
    }
    ar /= weight;
    ag /= weight;
    ab /= weight;
    let peak = ar.max(ag).max(ab);
    let lift = if peak > 0.0 {
        (150.0 / peak).min(2.4)
    } else {
        1.0
    };
    Some([
        (ar * lift).round().clamp(0.0, 255.0) as u8,
        (ag * lift).round().clamp(0.0, 255.0) as u8,
        (ab * lift).round().clamp(0.0, 255.0) as u8,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_priority_matches_old_ui() {
        assert_eq!(icon_for("Hujan Lebat", None, Some(10)), "🌧️");
        assert_eq!(icon_for("Hujan Ringan", None, Some(10)), "🌦️");
        assert_eq!(icon_for("Cerah Berawan", None, Some(10)), "🌤️");
        assert_eq!(icon_for("Cerah Berawan", None, Some(20)), "☁️");
        assert_eq!(icon_for("Berawan", None, Some(10)), "☁️");
        assert_eq!(icon_for("Cerah", None, Some(10)), "☀️");
        assert_eq!(icon_for("Cerah", None, Some(4)), "🌙");
        assert_eq!(icon_for("Badai Petir", None, Some(10)), "⛈️");
        assert_eq!(icon_for("Tidak diketahui", None, Some(20)), "☁️");
    }

    #[test]
    fn local_hour_overrides_fallback() {
        assert_eq!(
            icon_for("Cerah", Some("2026-12-17T19:00:00"), Some(9)),
            "🌙"
        );
    }

    #[test]
    fn display_time_prefers_local_datetime() {
        assert_eq!(
            display_time(Some("2026-12-17T10:30:00"), Some("2026-12-17T03:30:00")),
            "10:30"
        );
        assert_eq!(display_time(None, Some("2026-12-17T03:30:00")), "03:30");
        assert_eq!(display_time(None, None), "--:--");
    }

    #[test]
    fn glow_ignores_grey_and_lifts_saturated_color() {
        let grey = [128u8, 128, 128, 255].repeat(4);
        assert_eq!(sample_glow(&grey), None);

        let green = [40u8, 160, 90, 255].repeat(4);
        let glow = sample_glow(&green).expect("warna hijau harus menghasilkan glow");
        assert!(glow[1] > glow[0] && glow[1] > glow[2], "{glow:?}");
        assert_eq!(glow[1], 255);
    }

    #[test]
    fn glow_lifts_to_target_peak() {
        let bright = [255u8, 0, 0, 255];
        let glow = sample_glow(&bright).expect("merah harus menghasilkan glow");
        assert_eq!(glow, [150, 0, 0]);
    }
}
