//! Aturan pil terbelah untuk aktivitas yang sedang berjalan.
//!
//! Port langsung dari `src/lib/island.ts` Ghyna lama (v1.1.15): satu aktivitas
//! utama di depan, maksimal dua aktivitas lain di sisi kanannya.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Call {
    pub app: String,
    pub start: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Download {
    pub name: String,
    pub bytes: u64,
    pub speed: f64,
    pub total: u64,
    #[serde(default)]
    pub paused: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Activity {
    Call { call: Call },
    Timer,
    Download { download: Download },
    Music { lyric: bool },
}

impl Activity {
    fn priority(&self) -> u8 {
        match self {
            Activity::Call { .. } => 0,
            Activity::Timer => 1,
            Activity::Download { .. } => 2,
            Activity::Music { .. } => 3,
        }
    }

    fn is_sung(&self) -> bool {
        matches!(self, Activity::Music { lyric: true })
    }
}

/// Aktivitas utama dan yang tampil di sisi kanan.
///
/// `turn` (dari geser horizontal) memutar aktivitas utama. Bila ada musik
/// dengan baris lirik, musik itu didahulukan karena membutuhkan ruang.
pub fn arrange(activities: &[Activity], turn: i32) -> (Option<Activity>, Vec<Activity>) {
    if activities.is_empty() {
        return (None, Vec::new());
    }
    let mut list = activities.to_vec();
    list.sort_by_key(Activity::priority);
    if let Some(sung) = list.iter().position(Activity::is_sung) {
        let sung = list.remove(sung);
        list.insert(0, sung);
    }
    let n = list.len();
    let r = ((i64::from(turn) % n as i64) + n as i64) % n as i64;
    let r = r as usize;
    list.rotate_left(r);
    let main = list.first().cloned();
    let side = list.iter().skip(1).take(2).cloned().collect();
    (main, side)
}

/// Lebar aktivitas utama, px logis.
pub fn main_width(activity: &Activity) -> u32 {
    match activity {
        Activity::Music { lyric: true } => 380,
        Activity::Music { lyric: false } => 200,
        Activity::Call { .. } => 230,
        Activity::Download { .. } => 280,
        Activity::Timer => 200,
    }
}

/// Lebar aktivitas sisi (termasuk pemisah), px logis.
pub fn side_width(activity: &Activity) -> u32 {
    match activity {
        Activity::Call { .. } => 86,
        Activity::Timer => 84,
        Activity::Download { .. } => 92,
        Activity::Music { .. } => 56,
    }
}

pub fn island_width(main: &Activity, side: &[Activity]) -> u32 {
    main_width(main) + side.iter().map(side_width).sum::<u32>()
}

/// "12:34", atau "1:02:03" setelah lewat satu jam.
pub fn duration(ms: i64) -> String {
    let s = (ms.max(0) / 1000) as u64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let ss = format!("{:02}", s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{ss}")
    } else {
        format!("{m}:{ss}")
    }
}

fn id_number(value: f64, max_fraction: usize) -> String {
    let factor = 10_f64.powi(max_fraction as i32);
    let rounded = (value * factor).round() / factor;
    let int_part = rounded.trunc() as u64;
    let mut int_text = int_part.to_string();
    let mut grouped = String::new();
    while int_text.len() > 3 {
        let split = int_text.len() - 3;
        grouped.insert_str(0, &format!(".{}", &int_text[split..]));
        int_text.truncate(split);
    }
    grouped.insert_str(0, &int_text);

    if max_fraction == 0 {
        return grouped;
    }
    let fraction = ((rounded - int_part as f64) * factor).round() as u64;
    if fraction == 0 {
        grouped
    } else {
        let frac = format!("{fraction:0max_fraction$}");
        format!("{grouped},{}", frac.trim_end_matches('0'))
    }
}

/// Format ukuran gaya Indonesia: "12,4 MB", "1,5 GB", "512 B".
pub fn bytes(n: u64) -> String {
    let n = n as f64;
    let (value, unit) = if n >= 1e9 {
        (n / 1e9, "GB")
    } else if n >= 1e6 {
        (n / 1e6, "MB")
    } else if n >= 1e3 {
        (n / 1e3, "KB")
    } else {
        return format!("{} B", n as u64);
    };
    let fraction = if value < 10.0 { 1 } else { 0 };
    format!("{} {}", id_number(value, fraction), unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call() -> Activity {
        Activity::Call {
            call: Call {
                app: "Teams".into(),
                start: 0,
            },
        }
    }
    fn timer() -> Activity {
        Activity::Timer
    }
    fn download() -> Activity {
        Activity::Download {
            download: Download {
                name: "a.pdf".into(),
                bytes: 1,
                speed: 1.0,
                total: 0,
                paused: false,
            },
        }
    }
    fn music() -> Activity {
        Activity::Music { lyric: false }
    }
    fn sung() -> Activity {
        Activity::Music { lyric: true }
    }

    #[test]
    fn empty_has_no_main_or_side() {
        assert_eq!(arrange(&[], 0), (None, vec![]));
    }

    #[test]
    fn priority_is_call_then_timer_then_download_then_music() {
        assert_eq!(
            arrange(&[music(), download(), timer(), call()], 0),
            (Some(call()), vec![timer(), download()])
        );
        assert_eq!(
            arrange(&[music(), timer()], 0),
            (Some(timer()), vec![music()])
        );
    }

    #[test]
    fn sung_music_stays_in_front() {
        assert_eq!(
            arrange(&[timer(), sung(), call()], 0),
            (Some(sung()), vec![call(), timer()])
        );
    }

    #[test]
    fn shows_at_most_two_beside_main() {
        let (_, side) = arrange(&[call(), timer(), download(), music()], 0);
        assert_eq!(side.len(), 2);
    }

    #[test]
    fn turn_cycles_main_both_ways() {
        let acts = [call(), timer(), music()];
        assert_eq!(arrange(&acts, 1).0, Some(timer()));
        assert_eq!(arrange(&acts, 2).0, Some(music()));
        assert_eq!(arrange(&acts, 3).0, Some(call()));
        assert_eq!(arrange(&acts, -1).0, Some(music()));
    }

    #[test]
    fn widths_add_up() {
        assert_eq!(island_width(&music(), &[]), 200);
        assert_eq!(island_width(&sung(), &[timer()]), 380 + 84);
    }

    #[test]
    fn formats_durations() {
        assert_eq!(duration(0), "0:00");
        assert_eq!(duration(754_000), "12:34");
        assert_eq!(duration(3_723_000), "1:02:03");
    }

    #[test]
    fn formats_sizes_indonesian_style() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(12_400_000), "12 MB");
        assert_eq!(bytes(3_100_000), "3,1 MB");
        assert_eq!(bytes(1_500_000_000), "1,5 GB");
    }
}
