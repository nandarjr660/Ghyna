//! Catatan minum dan jadwal pengingat air, diport dari `Water` lama.

use chrono::{Datelike, Local, TimeZone, Timelike};
use serde::{Deserialize, Serialize};

use crate::settings::Settings;

pub const MINUTE_MS: i64 = 60_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drink {
    /// Unix ms saat minum dicatat.
    pub t: i64,
    pub ml: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reminder {
    /// Unix ms target; UI lama memakai setTimeout dengan delay minimal 1 menit.
    pub at_ms: i64,
    pub delay_ms: i64,
}

/// Awal hari lokal dalam unix ms.
pub fn start_of_day_ms(now_ms: i64) -> i64 {
    let Some(dt) = Local.timestamp_millis_opt(now_ms).single() else {
        return now_ms;
    };
    let naive = dt
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .expect("valid midnight");
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|d| d.timestamp_millis())
        .unwrap_or_else(|| {
            // Tengah malam yang terlewati DST: pakai offset hari itu.
            let offset_ms = i64::from(dt.offset().local_minus_utc()) * 1000;
            naive.and_utc().timestamp_millis() - offset_ms
        })
}

fn active_window(settings: &Settings, now_ms: i64) -> (i64, i64) {
    let day = start_of_day_ms(now_ms);
    let open = day + i64::from(settings.water_from) * 60 * MINUTE_MS;
    let close = day + i64::from(settings.water_to) * 60 * MINUTE_MS;
    (open, close)
}

/// Total mililiter yang dicatat sejak awal hari lokal.
pub fn today_ml(log: &[Drink], now_ms: i64) -> u32 {
    let from = start_of_day_ms(now_ms);
    log.iter()
        .filter(|d| d.t >= from)
        .fold(0u32, |sum, d| sum.saturating_add(d.ml))
}

/// Mililiter per jam untuk jam aktif hari ini.
pub fn by_hour(log: &[Drink], water_from: u32, water_to: u32, now_ms: i64) -> Vec<(u32, u32)> {
    let count = water_to.saturating_sub(water_from).max(1);
    let mut hours: Vec<(u32, u32)> = (0..count).map(|i| (water_from + i, 0u32)).collect();
    let from = start_of_day_ms(now_ms);
    for d in log {
        if d.t < from {
            continue;
        }
        let Some(dt) = Local.timestamp_millis_opt(d.t).single() else {
            continue;
        };
        let hour = dt.hour();
        if let Some(slot) = hours.iter_mut().find(|(h, _)| *h == hour) {
            slot.1 = slot.1.saturating_add(d.ml);
        }
    }
    hours
}

/// Pertahankan catatan 7 hari terakhir lalu tambahkan satu gelas.
pub fn record_drink(log: &mut Vec<Drink>, ml: u32, now_ms: i64) {
    let week = now_ms - 7 * 24 * 60 * MINUTE_MS;
    log.retain(|d| d.t >= week);
    log.push(Drink { t: now_ms, ml });
}

/// Pengingat berikutnya: `remindEvery` menit setelah minum terakhir, dalam
/// jam aktif. Bila target tercapai sebelum tutup, jadwal jatuh di jam tutup
/// dan tidak berbunyi lagi hari itu.
pub fn next_reminder(log: &[Drink], settings: &Settings, now_ms: i64) -> Option<Reminder> {
    if !settings.water_enabled || settings.remind_every == 0 {
        return None;
    }
    let (open, close) = active_window(settings, now_ms);
    let last = log.iter().map(|d| d.t).fold(open, i64::max);
    let mut at = last + i64::from(settings.remind_every) * MINUTE_MS;
    if at >= close {
        at = open + 24 * 60 * MINUTE_MS + i64::from(settings.remind_every) * MINUTE_MS;
    }
    if today_ml(log, now_ms) >= settings.goal_ml && at < close {
        at = close;
    }
    Some(Reminder {
        at_ms: at,
        delay_ms: (at - now_ms).max(MINUTE_MS),
    })
}

/// Apakah timer yang jatuh pada `now_ms` harus berbunyi dan menampilkan
/// peek? Mengembalikan total hari ini bila ya.
pub fn reminder_fires(log: &[Drink], settings: &Settings, now_ms: i64) -> Option<u32> {
    let (open, close) = active_window(settings, now_ms);
    let today = today_ml(log, now_ms);
    if now_ms >= open && now_ms < close && today < settings.goal_ml {
        Some(today)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings::default()
    }

    fn local_ms(y: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
        use chrono::TimeZone;
        Local
            .with_ymd_and_hms(y, month, day, hour, minute, 0)
            .earliest()
            .expect("valid local time")
            .timestamp_millis()
    }

    #[test]
    fn today_and_by_hour_use_local_day_and_active_hours() {
        let now = local_ms(2026, 12, 17, 12, 0);
        let log = vec![
            Drink {
                t: local_ms(2026, 12, 16, 23, 0),
                ml: 900,
            },
            Drink {
                t: local_ms(2026, 12, 17, 8, 15),
                ml: 250,
            },
            Drink {
                t: local_ms(2026, 12, 17, 10, 30),
                ml: 300,
            },
        ];
        assert_eq!(today_ml(&log, now), 550);
        let hours = by_hour(&log, 8, 11, now);
        assert_eq!(hours, vec![(8, 250), (9, 0), (10, 300)]);
    }

    #[test]
    fn drink_prunes_older_than_seven_days_and_adds() {
        let now = local_ms(2026, 12, 17, 12, 0);
        let old = now - 8 * 24 * 60 * MINUTE_MS;
        let recent = now - 2 * 24 * 60 * MINUTE_MS;
        let mut log = vec![Drink { t: old, ml: 100 }, Drink { t: recent, ml: 200 }];
        record_drink(&mut log, 250, now);
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].t, recent);
        assert_eq!(log[1], Drink { t: now, ml: 250 });
    }

    #[test]
    fn reminder_waits_interval_then_moves_to_tomorrow_after_close() {
        let s = settings();
        let now = local_ms(2026, 12, 17, 9, 0);
        let log = vec![Drink {
            t: local_ms(2026, 12, 17, 8, 30),
            ml: 250,
        }];
        let r = next_reminder(&log, &s, now).unwrap();
        assert_eq!(r.at_ms, local_ms(2026, 12, 17, 9, 30));
        assert_eq!(r.delay_ms, 30 * MINUTE_MS);

        // Sudah lewat jadwal tetapi jam tutup belum lewat: UI lama menunggu
        // minimal 1 menit lalu memeriksa ulang, belum langsung besok.
        let late = local_ms(2026, 12, 17, 20, 30);
        let r = next_reminder(&log, &s, late).unwrap();
        assert_eq!(r.at_ms, local_ms(2026, 12, 17, 9, 30));
        assert_eq!(r.delay_ms, MINUTE_MS);

        // Bila minum terakhir + interval melewati jam tutup, pindah ke besok.
        let log2 = vec![Drink {
            t: local_ms(2026, 12, 17, 20, 30),
            ml: 250,
        }];
        let r = next_reminder(&log2, &s, late).unwrap();
        assert_eq!(r.at_ms, local_ms(2026, 12, 18, 9, 0));
        assert_eq!(r.delay_ms, r.at_ms - late);
    }

    #[test]
    fn goal_met_rests_until_close_and_fire_checks_window() {
        let mut s = settings();
        s.goal_ml = 500;
        let now = local_ms(2026, 12, 17, 9, 0);
        let log = vec![Drink {
            t: local_ms(2026, 12, 17, 8, 10),
            ml: 500,
        }];
        let r = next_reminder(&log, &s, now).unwrap();
        assert_eq!(r.at_ms, local_ms(2026, 12, 17, 21, 0));
        assert_eq!(reminder_fires(&log, &s, now), None);

        let empty = vec![];
        assert_eq!(
            reminder_fires(&empty, &s, local_ms(2026, 12, 17, 9, 0)),
            Some(0)
        );
        assert_eq!(
            reminder_fires(&empty, &s, local_ms(2026, 12, 17, 21, 0)),
            None
        );
    }

    #[test]
    fn disabled_or_zero_interval_has_no_reminder_but_goal_still_returns() {
        let now = local_ms(2026, 12, 17, 9, 0);
        let mut s = settings();
        s.water_enabled = false;
        assert_eq!(next_reminder(&[], &s, now), None);
        s.water_enabled = true;
        s.remind_every = 0;
        assert_eq!(next_reminder(&[], &s, now), None);

        // Catatan minum tetap bisa disimpan; hari dimulai dari nol.
        assert_eq!(today_ml(&[], now), 0);
        assert_eq!(start_of_day_ms(now), local_ms(2026, 12, 17, 0, 0));
    }

    #[test]
    fn timestamps_survive_chrono_local_roundtrip() {
        let now = local_ms(2026, 12, 17, 9, 0);
        let dt = Local.timestamp_millis_opt(now).single().unwrap();
        assert_eq!(dt.year(), 2026);
        assert_eq!(dt.hour(), 9);
        assert_eq!(dt.day(), 17);
    }
}
