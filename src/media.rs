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
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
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
        loop {
            let state = manager
                .as_ref()
                .and_then(|manager| current_now_playing(manager, &mut art_cache));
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
                .map(|d| (d.universal_time - 116_444_736_000_000_000) as f64 / 10_000.0)
                .unwrap_or(0.0),
        ),
        Err(_) => (0.0, 0.0, 0.0),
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
