//! Utilitas cuaca BMKG yang tidak bergantung pada jaringan.
//!
//! Port dari `src/lib/weather.ts` Ghyna lama: pemetaan ikon berdasarkan
//! deskripsi dan waktu lokal, serta format jam prakiraan.

use chrono::{DateTime, Local, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use windows::Devices::Geolocation::Geolocator;
use windows::Foundation::TimeSpan;
use windows::Win32::Networking::WinHttp::{
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_FLAG_SECURE, WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, WINHTTP_PROTOCOL_FLAG_HTTP2,
};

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

/// Satu hasil pencarian kota untuk pengaturan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
    pub detail: String,
}

fn text_field(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// URL endpoint BMKG `presentwx` untuk koordinat tertentu.
pub fn present_url(latitude: f64, longitude: f64) -> String {
    format!("https://cuaca.bmkg.go.id/api/presentwx/coord?lon={longitude}&lat={latitude}")
}

/// URL prakiraan BMKG untuk kode wilayah `adm4`.
pub fn forecast_url(adm4: &str) -> String {
    format!(
        "https://api.bmkg.go.id/publik/prakiraan-cuaca?adm4={}",
        percent_encode(adm4)
    )
}

/// URL pencarian kota Open-Meteo.
pub fn geocode_url(name: &str) -> String {
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=6&language=id",
        percent_encode(name)
    )
}

fn percent_encode(input: &str) -> String {
    let mut out = String::new();
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Parse respons `presentwx` menjadi cuaca saat ini (tanpa prakiraan).
pub fn weather_from_present(json: &str) -> Option<Weather> {
    let root: Value = serde_json::from_str(json).ok()?;
    present_parts(&root).map(|(weather, _)| weather)
}

fn present_parts(root: &Value) -> Option<(Weather, Option<String>)> {
    let data = root.get("data")?;
    let lokasi = data.get("lokasi").filter(|v| !v.is_null())?;
    let current = data.get("cuaca").filter(|v| !v.is_null())?;

    let description = current
        .get("weather_desc")
        .and_then(Value::as_str)
        .unwrap_or("Kondisi tidak diketahui");
    let local_datetime = current.get("local_datetime").and_then(Value::as_str);
    let icon = icon_for(description, local_datetime, None);
    let temp = current
        .get("t")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .round() as i32;
    let humidity = current
        .get("hu")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .round() as i32;
    let wind = current
        .get("ws")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .round() as i32;

    let joined = [text_field(lokasi, "desa"), text_field(lokasi, "kecamatan")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ");
    let location = if !joined.is_empty() {
        joined
    } else {
        text_field(lokasi, "kotkab").unwrap_or_else(|| "Lokasi saat ini".to_string())
    };

    Some((
        Weather {
            temp,
            icon,
            description: description.to_string(),
            location,
            humidity,
            wind,
            forecast: Vec::new(),
        },
        text_field(lokasi, "adm4"),
    ))
}

fn forecast_local_time(entry: &Value) -> Option<NaiveDateTime> {
    let raw = entry.get("datetime").and_then(Value::as_str)?;
    for format in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M"] {
        if let Ok(parsed) = NaiveDateTime::parse_from_str(raw.trim(), format) {
            return Some(parsed);
        }
    }
    DateTime::parse_from_rfc3339(raw.trim())
        .ok()
        .map(|parsed| parsed.with_timezone(&Local).naive_local())
}

/// Parse respons prakiraan BMKG: entri datar mulai `now_local`, maksimal 5.
pub fn forecast_hours(json: &str, now_local: NaiveDateTime) -> Vec<WeatherHour> {
    let Ok(root) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let Some(days) = root
        .pointer("/data/0/cuaca")
        .and_then(Value::as_array)
        .cloned()
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for day in &days {
        let Some(entries) = day.as_array() else {
            continue;
        };
        for entry in entries {
            let Some(at) = forecast_local_time(entry) else {
                continue;
            };
            if at < now_local {
                continue;
            }
            let description = entry
                .get("weather_desc")
                .and_then(Value::as_str)
                .unwrap_or("");
            let local_datetime = entry.get("local_datetime").and_then(Value::as_str);
            out.push(WeatherHour {
                time: display_time(
                    local_datetime,
                    entry.get("datetime").and_then(Value::as_str),
                ),
                temp: entry
                    .get("t")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0)
                    .round() as i32,
                icon: icon_for(description, local_datetime, None),
            });
            if out.len() >= 5 {
                return out;
            }
        }
    }
    out
}

/// Parse hasil pencarian kota Open-Meteo.
pub fn places_from_json(json: &str) -> Vec<Place> {
    let Ok(root) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let Some(results) = root.get("results").and_then(Value::as_array) else {
        return Vec::new();
    };
    results
        .iter()
        .filter_map(|r| {
            let name = r.get("name").and_then(Value::as_str)?.to_string();
            let latitude = r.get("latitude").and_then(Value::as_f64)?;
            let longitude = r.get("longitude").and_then(Value::as_f64)?;
            let lead = text_field(r, "admin4").or_else(|| text_field(r, "admin3"));
            let detail = [lead, text_field(r, "admin2"), text_field(r, "admin1")]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(", ");
            Some(Place {
                name,
                latitude,
                longitude,
                detail,
            })
        })
        .collect()
}

/// GET `https://host/path` lewat WinHTTP dengan header browser dan batas waktu.
fn fetch_text(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let agent: Vec<u16> = "GhynaRust/1.1\0".encode_utf16().collect();
    let host_w: Vec<u16> = host.encode_utf16().chain(std::iter::once(0)).collect();
    let verb: Vec<u16> = "GET\0".encode_utf16().collect();
    let path_w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let headers: Vec<u16> = concat!(
        "User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36\r\n",
        "Accept: application/json, text/plain, */*\r\n",
        "Accept-Language: id-ID,id;q=0.9,en;q=0.8\r\n",
        "Referer: https://www.bmkg.go.id/\r\n"
    )
    .encode_utf16()
    .collect();
    unsafe {
        let session = WinHttpOpen(
            windows::core::PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            windows::core::PCWSTR::null(),
            windows::core::PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return None;
        }
        // Cloudflare on BMKG rejects plain HTTP/1.1 WinHTTP clients with a
        // challenge; offering HTTP/2 via ALPN lets the request through.
        let h2 = WINHTTP_PROTOCOL_FLAG_HTTP2.to_ne_bytes();
        let _ = WinHttpSetOption(
            Some(session as *const std::ffi::c_void),
            WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL,
            Some(&h2),
        );
        let _ = WinHttpSetTimeouts(session, 5_000, 5_000, 5_000, 8_000);
        let connect = WinHttpConnect(session, windows::core::PCWSTR(host_w.as_ptr()), 443, 0);
        if connect.is_null() {
            let _ = WinHttpCloseHandle(session);
            return None;
        }
        let request = WinHttpOpenRequest(
            connect,
            windows::core::PCWSTR(verb.as_ptr()),
            windows::core::PCWSTR(path_w.as_ptr()),
            windows::core::PCWSTR::null(),
            windows::core::PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        let result = (|| -> Option<String> {
            if request.is_null() {
                return None;
            }
            let _ = WinHttpAddRequestHeaders(request, &headers, WINHTTP_ADDREQ_FLAG_ADD);
            WinHttpSendRequest(request, None, None, 0, 0, 0).ok()?;
            WinHttpReceiveResponse(request, std::ptr::null_mut()).ok()?;
            let mut body = Vec::new();
            let mut buffer = [0u8; 8192];
            loop {
                let mut read = 0u32;
                WinHttpReadData(
                    request,
                    buffer.as_mut_ptr() as *mut std::ffi::c_void,
                    buffer.len() as u32,
                    &mut read,
                )
                .ok()?;
                if read == 0 {
                    break;
                }
                body.extend_from_slice(&buffer[..read as usize]);
                if body.len() > 4 * 1024 * 1024 {
                    return None;
                }
            }
            Some(String::from_utf8_lossy(&body).into_owned())
        })();
        if !request.is_null() {
            let _ = WinHttpCloseHandle(request);
        }
        let _ = WinHttpCloseHandle(connect);
        let _ = WinHttpCloseHandle(session);
        result
    }
}

/// Ambil cuaca BMKG (saat ini + prakiraan bila `adm4` tersedia).
pub fn fetch_weather(latitude: f64, longitude: f64, now_local: NaiveDateTime) -> Option<Weather> {
    // Inisialisasi WinRT bila thread belum punya apartment.
    let _ = unsafe {
        windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        )
    };

    let present = fetch_text(&present_url(latitude, longitude))?;
    let root: Value = serde_json::from_str(&present).ok()?;
    let (mut weather, adm4) = present_parts(&root)?;
    if let Some(adm4) = adm4 {
        if let Some(forecast) = fetch_text(&forecast_url(&adm4)) {
            weather.forecast = forecast_hours(&forecast, now_local);
        }
    }
    Some(weather)
}

/// Cari kota untuk pengaturan (Open-Meteo geocoding).
pub fn search_city(name: &str) -> Vec<Place> {
    let _ = unsafe {
        windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        )
    };
    fetch_text(&geocode_url(name))
        .map(|body| places_from_json(&body))
        .unwrap_or_default()
}

/// Koordinat dari Windows Location, bila diizinkan.
pub fn locate() -> Option<(f64, f64)> {
    let _ = unsafe {
        windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        )
    };
    let second = 10_000_000i64;
    let position = Geolocator::new()
        .ok()?
        .GetGeopositionAsyncWithAgeAndTimeout(
            TimeSpan {
                duration: 30 * 60 * second,
            },
            TimeSpan {
                duration: 10 * second,
            },
        )
        .ok()?
        .join()
        .ok()?;
    let point = position.Coordinate().ok()?.Point().ok()?.Position().ok()?;
    Some((point.Latitude, point.Longitude))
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
        assert_eq!(glow[1], 150);
    }

    #[test]
    fn present_json_matches_legacy_shape() {
        let json = r#"{
            "data": {
                "lokasi": {"adm4": "32.76.05.1001", "desa": "Pengasinan", "kecamatan": "Rawalumbu", "kotkab": "Bekasi", "provinsi": "Jawa Barat"},
                "cuaca": {"weather_desc": "Cerah Berawan", "t": 31.6, "hu": 64.4, "ws": 3.6, "local_datetime": "2026-12-17T19:00:00"}
            }
        }"#;
        let w = weather_from_present(json).expect("present valid");
        assert_eq!(w.temp, 32);
        assert_eq!(w.icon, "☁️");
        assert_eq!(w.description, "Cerah Berawan");
        assert_eq!(w.location, "Pengasinan, Rawalumbu");
        assert_eq!(w.humidity, 64);
        assert_eq!(w.wind, 4);
        assert!(w.forecast.is_empty());

        let fallback = r#"{"data":{"lokasi":{"kotkab":"Kota Bogor"},"cuaca":{"t":25}}}"#;
        let w = weather_from_present(fallback).expect("present minimal");
        assert_eq!(w.description, "Kondisi tidak diketahui");
        assert_eq!(w.location, "Kota Bogor");
        assert_eq!(w.temp, 25);
        assert!(weather_from_present(r#"{"data":{"lokasi":{}}}"#).is_none());
        assert!(weather_from_present("not json").is_none());
    }

    #[test]
    fn forecast_flattens_upcoming_entries() {
        let json = r#"{
            "data": [{
                "cuaca": [
                    [
                        {"datetime": "2026-12-17 18:00:00", "local_datetime": "2026-12-17T18:00:00", "t": 30.2, "weather_desc": "Cerah"},
                        {"datetime": "2026-12-17 19:00:00", "local_datetime": "2026-12-17T19:00:00", "t": 29.5, "weather_desc": "Hujan Ringan"}
                    ],
                    [
                        {"datetime": "2026-12-17 20:00:00", "local_datetime": "2026-12-17T20:00:00", "t": 28.8, "weather_desc": "Berawan"},
                        {"datetime": "2026-12-17 21:00:00", "local_datetime": "2026-12-17T21:00:00", "t": 28.0, "weather_desc": "Hujan Lebat"},
                        {"datetime": "2026-12-17 22:00:00", "local_datetime": "2026-12-17T22:00:00", "t": 27.4, "weather_desc": "Badai Petir"},
                        {"datetime": "2026-12-17 23:00:00", "local_datetime": "2026-12-17T23:00:00", "t": 27.0, "weather_desc": "Kabut"}
                    ],
                    [
                        {"datetime": "2026-12-18 00:00:00", "local_datetime": "2026-12-18T00:00:00", "t": 26.0, "weather_desc": "Cerah"}
                    ]
                ]
            }]
        }"#;
        let now =
            NaiveDateTime::parse_from_str("2026-12-17 19:00:00", "%Y-%m-%d %H:%M:%S").unwrap();
        let hours = forecast_hours(json, now);
        assert_eq!(hours.len(), 5);
        assert_eq!(hours[0].time, "19:00");
        assert_eq!(hours[0].temp, 30);
        assert_eq!(hours[0].icon, "🌦️");
        assert_eq!(hours[1].time, "20:00");
        assert_eq!(hours[1].icon, "☁️");
        assert_eq!(hours[3].time, "22:00");
        assert_eq!(hours[3].icon, "⛈️");
        assert_eq!(hours[4].time, "23:00");
        assert_eq!(hours[4].icon, "🌫️");
        assert!(forecast_hours("garbage", now).is_empty());
        assert!(forecast_hours(r#"{"data":[]}"#, now).is_empty());
    }

    #[test]
    fn places_json_maps_detail_precedence() {
        let json = r#"{
            "results": [
                {"name": "Pengasinan", "latitude": -6.31, "longitude": 106.98, "admin1": "Jawa Barat", "admin2": "Kota Bekasi", "admin3": "Rawalumbu", "admin4": "Pengasinan"},
                {"name": "Pengasinan", "latitude": -6.4, "longitude": 106.8, "admin1": "Jawa Barat", "admin2": "Kota Depok", "admin3": "Sawangan"},
                {"name": "Tanpa Koordinat", "admin1": "X"}
            ]
        }"#;
        let places = places_from_json(json);
        assert_eq!(places.len(), 2);
        assert_eq!(places[0].detail, "Pengasinan, Kota Bekasi, Jawa Barat");
        assert_eq!(places[1].detail, "Sawangan, Kota Depok, Jawa Barat");
        assert_eq!(places[1].latitude, -6.4);
        assert!(places_from_json("{}").is_empty());
    }

    #[test]
    fn urls_encode_parameters() {
        assert_eq!(
            present_url(-6.2088, 106.8456),
            "https://cuaca.bmkg.go.id/api/presentwx/coord?lon=106.8456&lat=-6.2088"
        );
        assert_eq!(
            forecast_url("32.76.05.1001"),
            "https://api.bmkg.go.id/publik/prakiraan-cuaca?adm4=32.76.05.1001"
        );
        assert!(geocode_url("Kota Baru").ends_with("name=Kota%20Baru&count=6&language=id"));
    }

    #[test]
    fn glow_lifts_to_target_peak() {
        let bright = [255u8, 0, 0, 255];
        let glow = sample_glow(&bright).expect("merah harus menghasilkan glow");
        assert_eq!(glow, [150, 0, 0]);
    }
}
