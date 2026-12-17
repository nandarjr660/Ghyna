//! Utilitas lirik dari LRCLIB yang tidak bergantung pada jaringan.
//!
//! Port dari `src/lib/lyrics.ts` Ghyna lama: pembersihan judul/artis pemutar,
//! parsing LRC, dan pencarian baris aktif.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use windows::Win32::Networking::WinHttp::{
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_FLAG_SECURE, WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, WINHTTP_PROTOCOL_FLAG_HTTP2,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub time: f64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lyrics {
    pub synced: Option<Vec<Line>>,
    pub plain: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    pub artist: String,
}

fn noise() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"\s*[(\[][^)\]]*?(?i:official|video|audio|lyrics?|lirik|visuali[sz]er|mv|m/v|hd|4k|remaster(?:ed)?|live|explicit)[^)\]]*?[)\]]"#).unwrap()
    })
}

fn trailing_noise() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:\s+(?:official|lyrics?|lirik|music|video|audio|visuali[sz]er|mv|hd|4k|live|explicit))+\s*$",
        )
        .unwrap()
    })
}

fn browser_source() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)chrome|msedge|edge|firefox|brave|opera|vivaldi|arc").unwrap()
    })
}

/// Pembersihan judul/artis agar cocok dengan LRCLIB. Browser melaporkan judul
/// video dan nama channel, jadi artis diambil dari judul.
pub fn clean_track(title: &str, artist: &str, source: &str) -> Track {
    static PIPE: OnceLock<Regex> = OnceLock::new();
    static TOPIC: OnceLock<Regex> = OnceLock::new();
    static VEVO: OnceLock<Regex> = OnceLock::new();
    static OFFICIAL: OnceLock<Regex> = OnceLock::new();
    static SPLIT: OnceLock<Regex> = OnceLock::new();
    static REMASTER: OnceLock<Regex> = OnceLock::new();
    static FEAT: OnceLock<Regex> = OnceLock::new();
    static QUOTES: OnceLock<Regex> = OnceLock::new();

    let pipe = PIPE.get_or_init(|| Regex::new(r"\s*\|.*$").unwrap());
    let topic = TOPIC.get_or_init(|| Regex::new(r"(?i)\s*-\s*Topic$").unwrap());
    let vevo = VEVO.get_or_init(|| Regex::new(r"(?i)\s*VEVO$").unwrap());
    let official = OFFICIAL.get_or_init(|| Regex::new(r"(?i)\s+Official$").unwrap());
    let split = SPLIT.get_or_init(|| Regex::new(r"^(.+?)\s+[-–—]\s+(.+)$").unwrap());
    let remaster = REMASTER.get_or_init(|| Regex::new(r"(?i)\s+-\s+.*remaster.*$").unwrap());
    let feat = FEAT.get_or_init(|| Regex::new(r"(?i)\s*[(\[]?\b(?:feat|ft)\.?\s.*$").unwrap());
    let quotes = QUOTES.get_or_init(|| Regex::new(r#"["“”]"#).unwrap());

    let mut t = noise().replace_all(title, "").into_owned();
    t = pipe.replace(&t, "").into_owned();
    t = trailing_noise().replace(&t, "").into_owned();
    t = t.trim().to_string();

    let mut a = topic.replace(artist, "").into_owned();
    a = vevo.replace(&a, "").into_owned();
    a = official.replace(&a, "").into_owned();
    a = a.trim().to_string();

    if let Some(caps) = split.captures(&t) {
        let left = caps[1].trim().to_string();
        let right = caps[2].trim().to_string();
        let same = |x: &str| x.to_lowercase() == a.to_lowercase();
        if same(&right) {
            t = left;
        } else if same(&left) || browser_source().is_match(source) {
            a = left;
            t = right;
        }
    }

    t = remaster.replace(&t, "").into_owned();
    t = feat.replace(&t, "").into_owned();
    t = quotes.replace_all(&t, "").into_owned();
    t = t.trim().to_string();

    Track {
        title: t,
        artist: a,
    }
}

/// Parse LRC: `[01:23.45] baris`. Satu baris bisa membawa beberapa stempel.
pub fn parse_lrc(lrc: &str) -> Vec<Line> {
    static STAMP: OnceLock<Regex> = OnceLock::new();
    static TAGS: OnceLock<Regex> = OnceLock::new();
    let stamp = STAMP.get_or_init(|| Regex::new(r"\[(\d+):(\d+(?:\.\d+)?)\]").unwrap());
    let tags = TAGS.get_or_init(|| Regex::new(r"\[[^\]]*\]").unwrap());

    let mut lines = Vec::new();
    for raw in lrc.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let matched: Vec<_> = stamp.captures_iter(raw).collect();
        if matched.is_empty() {
            continue;
        }
        let stripped = tags.replace_all(raw, "");
        let trimmed = stripped.trim();
        let text = if trimmed.is_empty() {
            "♪".to_string()
        } else {
            trimmed.to_string()
        };
        for caps in matched {
            let minutes: f64 = caps[1].parse().unwrap_or(0.0);
            let seconds: f64 = caps[2].parse().unwrap_or(0.0);
            lines.push(Line {
                time: minutes * 60.0 + seconds,
                text: text.clone(),
            });
        }
    }
    lines.sort_by(|a, b| a.time.total_cmp(&b.time));
    lines
}

/// Indeks baris yang sedang dinyanyikan pada `position` (toleransi 0.25 dtk).
pub fn current_line(lines: &[Line], position: f64) -> Option<usize> {
    let mut found = None;
    for (index, line) in lines.iter().enumerate() {
        if line.time <= position + 0.25 {
            found = Some(index);
        } else {
            break;
        }
    }
    found
}

/// Satu entri jawaban LRCLIB (`/get` atau elemen `/search`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Record {
    #[serde(default)]
    duration: f64,
    #[serde(rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics")]
    plain_lyrics: Option<String>,
}

fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len() * 3);
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// URL `/get` persis dengan album + durasi.
pub fn get_url(title: &str, artist: &str, album: &str, duration: f64) -> String {
    format!(
        "https://lrclib.net/api/get?track_name={}&artist_name={}&album_name={}&duration={}",
        url_encode(title),
        url_encode(artist),
        url_encode(album),
        duration.round() as i64
    )
}

/// URL `/search` berdasarkan judul + artis.
pub fn search_url(title: &str, artist: &str) -> String {
    format!(
        "https://lrclib.net/api/search?track_name={}&artist_name={}",
        url_encode(title),
        url_encode(artist)
    )
}

/// URL `/search?q=` untuk cadangan `artis judul`.
pub fn search_text_url(artist: &str, title: &str) -> String {
    format!(
        "https://lrclib.net/api/search?q={}",
        url_encode(&format!("{artist} {title}"))
    )
}

fn parse_record(value: &Value) -> Option<Record> {
    serde_json::from_value(value.clone()).ok()
}

fn parse_pool(json: &str) -> Vec<Record> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    items.iter().filter_map(parse_record).collect()
}

/// Memilih rekaman dari `/search` dengan urutan prioritas legacy:
/// lirik sinkron yang durasinya cocok, lalu sinkron apa pun, lalu `exact`,
/// lalu lirik polos.
fn pick_record(exact: Option<Record>, pool: &[Record], duration: f64) -> Option<Record> {
    let fits = |r: &Record| duration == 0.0 || (r.duration - duration).abs() < 6.0;
    pool.iter()
        .find(|r| r.synced_lyrics.is_some() && fits(r))
        .cloned()
        .or_else(|| pool.iter().find(|r| r.synced_lyrics.is_some()).cloned())
        .or(exact)
        .or_else(|| pool.iter().find(|r| r.plain_lyrics.is_some()).cloned())
}

fn record_lyrics(hit: Option<Record>) -> Lyrics {
    match hit {
        Some(r) => Lyrics {
            synced: r.synced_lyrics.as_deref().map(parse_lrc),
            plain: r.plain_lyrics,
        },
        None => Lyrics {
            synced: None,
            plain: None,
        },
    }
}

/// HTTP GET ke LRCLIB lewat WinHTTP (hanya host `lrclib.net/api/`).
fn fetch_json(url: &str) -> Option<String> {
    if !url.starts_with("https://lrclib.net/api/") {
        return None;
    }
    let rest = url.strip_prefix("https://")?;
    let index = rest.find('/')?;
    let (host, path) = (&rest[..index], &rest[index..]);
    let agent: Vec<u16> = "GhynaRust/1.1\0".encode_utf16().collect();
    let host_w: Vec<u16> = host.encode_utf16().chain(std::iter::once(0)).collect();
    let verb: Vec<u16> = "GET\0".encode_utf16().collect();
    let path_w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let headers: Vec<u16> = concat!(
        "User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36\r\n",
        "Accept: application/json, text/plain, */*\r\n",
        "Accept-Language: id-ID,id;q=0.9,en;q=0.8\r\n"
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

fn cache_path() -> std::path::PathBuf {
    crate::paths::data_dir().join("lyrics-cache.json")
}

fn load_cache() -> BTreeMap<String, Lyrics> {
    std::fs::read_to_string(cache_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_cache(cache: &BTreeMap<String, Lyrics>) {
    let path = cache_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(cache) {
        let _ = std::fs::write(path, text);
    }
}

/// Cari lirik di LRCLIB seperti `findLyrics` legacy: utamakan lirik sinkron
/// yang durasinya cocok; hasil yang ditemukan disimpan di cache, yang kosong
/// tidak. `None` bila jaringan gagal total/format rusak.
pub fn find_lyrics(title: &str, artist: &str, album: &str, duration: f64) -> Option<Lyrics> {
    let key = format!("lyrics:v1:{}|{}|{}", artist, title, duration.round() as i64);
    let mut cache = load_cache();
    if let Some(cached) = cache.get(&key) {
        return Some(cached.clone());
    }

    let mut hit: Option<Record> = None;
    if duration > 0.0 && !album.is_empty() {
        if let Some(body) = fetch_json(&get_url(title, artist, album, duration)) {
            hit = serde_json::from_str::<Value>(&body)
                .ok()
                .as_ref()
                .and_then(parse_record);
        }
    }
    if !hit
        .as_ref()
        .and_then(|r| r.synced_lyrics.as_ref())
        .is_some()
    {
        let mut pool = fetch_json(&search_url(title, artist))
            .map(|body| parse_pool(&body))
            .unwrap_or_default();
        if pool.is_empty() {
            pool = fetch_json(&search_text_url(artist, title))
                .map(|body| parse_pool(&body))
                .unwrap_or_default();
        }
        hit = pick_record(hit, &pool, duration);
    }

    let lyrics = record_lyrics(hit);
    if lyrics.synced.is_some() || lyrics.plain.is_some() {
        cache.insert(key, lyrics.clone());
        save_cache(&cache);
    }
    Some(lyrics)
}

/// Ambil JSON LRCLIB untuk satu URL (dipakai pengujian/URL manual).
pub fn fetch_json_url(url: &str) -> Option<String> {
    fetch_json(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_browser_video_title_and_channel() {
        let t = clean_track(
            "Tulus - Hati-Hati di Jalan (Official Video)",
            "TulusVEVO",
            "chrome",
        );
        assert_eq!(t.title, "Hati-Hati di Jalan");
        assert_eq!(t.artist, "Tulus");
    }

    #[test]
    fn keeps_title_artist_order_and_drops_noise_suffixes() {
        let t = clean_track(
            "Hati-Hati di Jalan - Tulus | Official Music Video",
            "Tulus - Topic",
            "Spotify.exe",
        );
        assert_eq!(t.title, "Hati-Hati di Jalan");
        assert_eq!(t.artist, "Tulus");

        let feat = clean_track("Lagu Baru (feat. Budi) [Official Audio]", "Penyanyi", "app");
        assert_eq!(feat.title, "Lagu Baru");
    }

    #[test]
    fn parses_multi_timestamp_lrc_and_empty_lines() {
        let text = "[00:01.00][00:02.50]Halo\r\n[ar:Artis]\r\n[00:03.00]\r\n[00:04.25]Akhir";
        let lines = parse_lrc(text);
        assert_eq!(
            lines,
            vec![
                Line {
                    time: 1.0,
                    text: "Halo".into()
                },
                Line {
                    time: 2.5,
                    text: "Halo".into()
                },
                Line {
                    time: 3.0,
                    text: "♪".into()
                },
                Line {
                    time: 4.25,
                    text: "Akhir".into()
                },
            ]
        );
    }

    #[test]
    fn finds_current_line_with_offset() {
        let lines = parse_lrc("[00:01.00]Satu\n[00:05.00]Dua");
        assert_eq!(current_line(&lines, 0.0), None);
        assert_eq!(current_line(&lines, 0.76), Some(0));
        assert_eq!(current_line(&lines, 4.74), Some(0));
        assert_eq!(current_line(&lines, 4.76), Some(1));
        assert_eq!(current_line(&lines, 99.0), Some(1));
    }

    #[test]
    fn builds_lrclib_urls() {
        assert_eq!(
            get_url("Hati-Hati di Jalan", "Tulus", "Manusia", 255.4),
            "https://lrclib.net/api/get?track_name=Hati-Hati%20di%20Jalan&artist_name=Tulus&album_name=Manusia&duration=255"
        );
        assert_eq!(
            search_url("A B", "C&D"),
            "https://lrclib.net/api/search?track_name=A%20B&artist_name=C%26D"
        );
        assert_eq!(
            search_text_url("Tulus", "Hati"),
            "https://lrclib.net/api/search?q=Tulus%20Hati"
        );
        assert!(fetch_json_url("https://evil.example/api/get").is_none());
        assert!(fetch_json_url("https://lrclib.net/other").is_none());
    }

    #[test]
    fn picks_best_record_like_legacy() {
        let rec = |duration: f64, synced: Option<&str>, plain: Option<&str>| Record {
            duration,
            synced_lyrics: synced.map(str::to_string),
            plain_lyrics: plain.map(str::to_string),
        };
        let pool = vec![
            rec(100.0, None, Some("plain satu")),
            rec(240.0, Some("[00:01.00]jauh"), None),
            rec(253.0, Some("[00:02.00]cocok"), None),
        ];
        let picked = pick_record(None, &pool, 255.0).unwrap();
        assert_eq!(picked.synced_lyrics.as_deref(), Some("[00:02.00]cocok"));
        let exact = rec(255.0, None, None);
        let picked = pick_record(Some(exact), &pool[..1], 255.0).unwrap();
        assert_eq!(picked.synced_lyrics, None);
        let picked = pick_record(None, &pool[..1], 255.0).unwrap();
        assert_eq!(picked.plain_lyrics.as_deref(), Some("plain satu"));
        let lyrics = record_lyrics(Some(pool[2].clone()));
        assert_eq!(lyrics.synced.unwrap()[0].text, "cocok");
        assert_eq!(lyrics.plain, None);
    }
}
