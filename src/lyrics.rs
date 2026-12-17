//! Utilitas lirik dari LRCLIB yang tidak bergantung pada jaringan.
//!
//! Port dari `src/lib/lyrics.ts` Ghyna lama: pembersihan judul/artis pemutar,
//! parsing LRC, dan pencarian baris aktif.

use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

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
}
