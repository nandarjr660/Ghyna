//! Model media sesi Windows dan perhitungan posisi playback.
//!
//! Bentuk data mengikuti `NowPlaying`/`src/lib/media.ts` Ghyna lama.

use serde::{Deserialize, Serialize};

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
