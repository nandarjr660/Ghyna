//! Model media sesi Windows dan perhitungan posisi playback.
//!
//! Bentuk data mengikuti `NowPlaying`/`src/lib/media.ts` Ghyna lama. Sesi
//! dibaca dari Windows GSMTC di thread latar agar UI tidak pernah menunggu
//! pemutar.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::Networking::WinHttp::{
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_FLAG_SECURE, WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, WINHTTP_PROTOCOL_FLAG_HTTP2,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: Option<String>,
    /// AUMID aplikasi pemutar.
    pub source: String,
    pub playing: bool,
    /// Detik menurut laporan terakhir pemutar.
    pub position: f64,
    pub duration: f64,
    /// Unix ms saat `position` dilaporkan pemutar.
    pub updated_at: i64,
    /// Unix ms saat Ghyna menerima state ini.
    pub received_at: i64,
}

/// Perintah kontrol playback untuk thread GSMTC.
#[derive(Debug, Clone, Copy)]
pub enum MediaCommand {
    Toggle,
    Next,
    Previous,
    Seek(f64),
}

/// Mulai thread pemantau GSMTC. Thread mengirim state terbaru (atau `None`)
/// secara berkala dan menerima perintah kontrol playback.
pub fn spawn_worker() -> (Sender<MediaCommand>, Receiver<Option<NowPlaying>>) {
    let (command_tx, command_rx) = mpsc::channel::<MediaCommand>();
    let (update_tx, update_rx) = mpsc::channel::<Option<NowPlaying>>();
    thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let manager = Manager::RequestAsync()
            .and_then(|operation| operation.join())
            .ok();
        let mut art_cache: Option<(String, String)> = None;
        let mut cover_cache: Option<(String, Option<String>)> = None;
        loop {
            let state = manager
                .as_ref()
                .and_then(|manager| current_now_playing(manager, &mut art_cache))
                .map(|mut now| {
                    apply_cover_fallback(&mut now, &mut cover_cache);
                    now
                });
            if update_tx.send(state).is_err() {
                break;
            }
            loop {
                match command_rx.recv_timeout(Duration::from_millis(400)) {
                    Ok(cmd) => {
                        if let Some(manager) = manager.as_ref() {
                            apply_command(manager, cmd);
                        }
                        while let Ok(next) = command_rx.try_recv() {
                            if let Some(manager) = manager.as_ref() {
                                apply_command(manager, next);
                            }
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        }
    });
    (command_tx, update_rx)
}

fn apply_command(manager: &Manager, command: MediaCommand) {
    let Ok(session) = manager.GetCurrentSession() else {
        return;
    };
    match command {
        MediaCommand::Toggle => {
            let _ = session
                .TryTogglePlayPauseAsync()
                .and_then(|operation| operation.join());
        }
        MediaCommand::Next => {
            let _ = session
                .TrySkipNextAsync()
                .and_then(|operation| operation.join());
        }
        MediaCommand::Previous => {
            let _ = session
                .TrySkipPreviousAsync()
                .and_then(|operation| operation.join());
        }
        MediaCommand::Seek(seconds) => {
            let _ = session
                .TryChangePlaybackPositionAsync((seconds * 10_000_000.0) as i64)
                .and_then(|operation| operation.join());
        }
    }
}

fn current_now_playing(
    manager: &Manager,
    art_cache: &mut Option<(String, String)>,
) -> Option<NowPlaying> {
    let session = manager.GetCurrentSession().ok()?;
    let props = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let title = props.Title().ok()?.to_string_lossy();
    if title.is_empty() {
        return None;
    }
    let artist = props
        .Artist()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let album = props
        .AlbumTitle()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let playing = session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .is_ok_and(|status| status == Status::Playing);

    let secs = |ticks: i64| ticks as f64 / 10_000_000.0;
    let (position, duration, updated_at) = match session.GetTimelineProperties() {
        Ok(timeline) => (
            timeline.Position().map(|p| secs(p.duration)).unwrap_or(0.0),
            timeline.EndTime().map(|p| secs(p.duration)).unwrap_or(0.0),
            // DateTime menghitung 100ns sejak 1601.
            timeline
                .LastUpdatedTime()
                .map(|d| (d.universal_time - 116_444_736_000_000_000) / 10_000)
                .unwrap_or(0),
        ),
        Err(_) => (0.0, 0.0, 0),
    };

    let key = format!("{title}\u{1}{artist}");
    let cached = art_cache
        .as_ref()
        .filter(|(k, _)| *k == key)
        .map(|(_, art)| art.clone());
    let art = cached.or_else(|| {
        let art = read_art(props.Thumbnail().ok()?)?;
        *art_cache = Some((key, art.clone()));
        Some(art)
    });

    Some(NowPlaying {
        title,
        artist,
        album,
        art,
        source: session
            .SourceAppUserModelId()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default(),
        playing,
        position,
        duration,
        updated_at,
        received_at: unix_ms(),
    })
}

fn unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Browser players publish their own logo through GSMTC; legacy replaces it
/// with the real cover from the iTunes catalogue when the source is a browser.
fn is_browser_source(source: &str) -> bool {
    let lower = source.to_ascii_lowercase();
    [
        "chrome", "msedge", "edge", "firefox", "brave", "opera", "vivaldi", "arc",
    ]
    .iter()
    .any(|name| lower.contains(name))
}

fn apply_cover_fallback(now: &mut NowPlaying, cache: &mut Option<(String, Option<String>)>) {
    if now.art.is_some() && !is_browser_source(&now.source) {
        return;
    }
    let track = crate::lyrics::clean_track(&now.title, &now.artist, &now.source);
    let key = format!("{}|{}|{}", track.artist, track.title, now.album);
    let lookup = match cache {
        Some((cached_key, result)) if *cached_key == key => result.clone(),
        _ => {
            let result = lookup_cover(&track.title, &track.artist, &now.album);
            *cache = Some((key, result.clone()));
            result
        }
    };
    if let Some(url) = lookup {
        now.art = Some(url);
    }
}

/// Ask the iTunes Search API for the real cover of `title` by `artist`.
pub fn lookup_cover(title: &str, artist: &str, album: &str) -> Option<String> {
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    let term = if artist.trim().is_empty() {
        title.to_string()
    } else {
        format!("{} {}", title, artist.trim())
    };
    let body = http_get(&cover_search_url(&term), 1_000_000, "application/json")?;
    let json = String::from_utf8_lossy(&body);
    let artwork = pick_artwork(&json, title, artist.trim(), album.trim())?;
    let bytes = http_get(&artwork, 5_000_000, "image/*")?;
    let data = data_url(&sniff_image(&bytes), &bytes);
    Some(data)
}

/// URL pencarian iTunes Search (batas 8 lagu, sama seperti backend lama).
pub fn cover_search_url(term: &str) -> String {
    let mut encoded = String::new();
    for byte in term.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    format!("https://itunes.apple.com/search?term={encoded}&entity=song&limit=8")
}

/// Score the iTunes results like legacy `lookup_cover` and return the
/// `600x600bb` artwork URL when a confident title/artist match exists.
pub fn pick_artwork(json: &str, title: &str, artist: &str, album: &str) -> Option<String> {
    let root: serde_json::Value = serde_json::from_str(json).ok()?;
    let clean = |s: &str| {
        s.to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let want_title = clean(title);
    let want_artist = clean(artist);
    let want_album = clean(album);

    let mut best: Option<(i32, &serde_json::Value)> = None;
    for item in root.get("results")?.as_array()? {
        let track = clean(item["trackName"].as_str().unwrap_or(""));
        let by = clean(item["artistName"].as_str().unwrap_or(""));
        let from = clean(item["collectionName"].as_str().unwrap_or(""));
        if track.is_empty() || (!track.contains(&want_title) && !want_title.contains(&track)) {
            continue;
        }
        let mut score = if track == want_title { 180 } else { 100 };
        if !want_artist.is_empty() {
            let artist_ok = by == want_artist
                || by.contains(&want_artist)
                || want_artist.contains(&by)
                || want_artist
                    .split_whitespace()
                    .any(|word| word.len() > 2 && by.contains(word));
            if !artist_ok {
                continue;
            }
            score += if by == want_artist { 60 } else { 25 };
        }
        if !want_album.is_empty() && from == want_album {
            score += 15;
        }
        if best
            .as_ref()
            .is_none_or(|(best_score, _)| score > *best_score)
        {
            best = Some((score, item));
        }
    }
    let (score, item) = best?;
    if score < 150 {
        return None;
    }
    let artwork = item["artworkUrl100"].as_str()?;
    Some(
        artwork
            .replace("100x100bb", "600x600bb")
            .replace("100x100", "600x600"),
    )
}

fn sniff_image(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        "image/jpeg"
    } else if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.len() >= 12 && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

/// HTTPS GET via WinHTTP (browser UA, HTTP/2 ALPN, automatic proxy).
fn http_get(url: &str, max_bytes: usize, accept: &str) -> Option<Vec<u8>> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let agent: Vec<u16> = "GhynaRust/1.1\0".encode_utf16().collect();
    let host_w: Vec<u16> = host.encode_utf16().chain(std::iter::once(0)).collect();
    let verb: Vec<u16> = "GET\0".encode_utf16().collect();
    let path_w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let header_text = format!(
        concat!(
            "User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36\r\n",
            "Accept: {}\r\n",
            "Accept-Language: id-ID,id;q=0.9,en;q=0.8\r\n"
        ),
        accept
    );
    let headers: Vec<u16> = header_text
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let session = WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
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
        let connect = WinHttpConnect(session, PCWSTR(host_w.as_ptr()), 443, 0);
        if connect.is_null() {
            let _ = WinHttpCloseHandle(session);
            return None;
        }
        let request = WinHttpOpenRequest(
            connect,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        let result = (|| -> Option<Vec<u8>> {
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
                if body.len() > max_bytes {
                    return None;
                }
            }
            Some(body)
        })();
        if !request.is_null() {
            let _ = WinHttpCloseHandle(request);
        }
        let _ = WinHttpCloseHandle(connect);
        let _ = WinHttpCloseHandle(session);
        result
    }
}

/// Baca thumbnail stream menjadi data URL (sama seperti backend lama).
pub fn read_art(thumbnail: IRandomAccessStreamReference) -> Option<String> {
    let stream = thumbnail.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()? as u32;
    if size == 0 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    reader.LoadAsync(size).ok()?.join().ok()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let mime = stream
        .ContentType()
        .map(|s| s.to_string_lossy())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "image/png".into());
    Some(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Posisi playback pada `now_ms`, diekstrapolasi selama masih diputar.
pub fn position_at(media: &NowPlaying, now_ms: i64) -> f64 {
    if !media.playing {
        return media.position;
    }
    let fresh = media.updated_at > 0 && now_ms - media.updated_at < 6 * 3_600_000;
    let since = if fresh {
        media.updated_at
    } else {
        media.received_at
    };
    let pos = media.position + (now_ms - since) as f64 / 1000.0;
    let clamped = if media.duration > 0.0 {
        pos.min(media.duration)
    } else {
        pos
    };
    clamped.max(0.0)
}

/// "m:ss" untuk label progress pemutar.
pub fn format_time(seconds: f64) -> String {
    let s = seconds.max(0.0).floor() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing() -> NowPlaying {
        NowPlaying {
            title: "Lagu".into(),
            artist: "Artis".into(),
            album: String::new(),
            art: None,
            source: "Spotify.exe".into(),
            playing: true,
            position: 30.0,
            duration: 120.0,
            updated_at: 1_000_000,
            received_at: 1_000_500,
        }
    }

    #[test]
    fn cover_search_encodes_term() {
        assert_eq!(
            cover_search_url("Lagu Artis"),
            "https://itunes.apple.com/search?term=Lagu%20Artis&entity=song&limit=8"
        );
    }

    #[test]
    fn picks_confident_itunes_artwork() {
        let json = r#"{
            "results": [
                {"trackName": "Lagu Lain", "artistName": "Artis", "collectionName": "Album", "artworkUrl100": "http://x/a/100x100bb.jpg"},
                {"trackName": "Lagu", "artistName": "Orang Salah", "collectionName": "Album", "artworkUrl100": "http://x/wrong/100x100bb.jpg"},
                {"trackName": "Lagu", "artistName": "Artis", "collectionName": "Album Lain", "artworkUrl100": "http://x/b/100x100bb.jpg"},
                {"trackName": "Lagu", "artistName": "Artis", "collectionName": "Album", "artworkUrl100": "http://x/c/100x100bb.jpg"}
            ]
        }"#;
        assert_eq!(
            pick_artwork(json, "Lagu", "Artis", "").as_deref(),
            Some("http://x/b/600x600bb.jpg")
        );
        assert_eq!(
            pick_artwork(json, "Lagu", "Artis", "Album").as_deref(),
            Some("http://x/c/600x600bb.jpg")
        );
        // Loose title without the artist is not enough.
        assert!(pick_artwork(json, "Lagu", "Nama Asing", "").is_none());
        assert!(pick_artwork("{}", "Lagu", "Artis", "").is_none());
    }

    #[test]
    fn sniffs_cover_mime_and_builds_data_url() {
        assert_eq!(sniff_image(&[0xff, 0xd8, 0xff, 0x00]), "image/jpeg");
        assert_eq!(sniff_image(b"\x89PNG\r\n"), "image/png");
        let webp = b"RIFF\x00\x00\x00\x00WEBPVP8 ";
        assert_eq!(sniff_image(webp), "image/webp");
        assert!(data_url("image/png", &[1, 2, 3]).starts_with("data:image/png;base64,"));
    }

    #[test]
    fn paused_uses_reported_position() {
        let mut m = playing();
        m.playing = false;
        assert_eq!(position_at(&m, 1_010_000), 30.0);
    }

    #[test]
    fn playing_extrapolates_from_reported_time() {
        let m = playing();
        assert!((position_at(&m, 1_005_000) - 35.0).abs() < 1e-9);
        assert_eq!(position_at(&m, 9_000_000), 120.0);
        assert_eq!(position_at(&m, 500_000), 0.0);
    }

    #[test]
    fn stale_timestamp_falls_back_to_received_time() {
        let mut m = playing();
        m.updated_at = 0;
        // 0.75 detik setelah diterima
        assert!((position_at(&m, 1_001_250) - 30.75).abs() < 1e-9);
    }

    #[test]
    fn formats_time() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(65.9), "1:05");
        assert_eq!(format_time(-3.0), "0:00");
    }
}
