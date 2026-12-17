//! Daftar tugas dan pengingatnya, diport dari `Todo` lama.

use serde::{Deserialize, Serialize};

use crate::water::{start_of_day_ms, MINUTE_MS};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: i64,
    pub text: String,
    /// "HH:MM" untuk pengingat hari ini, atau kosong.
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_at: Option<i64>,
    /// Awal hari (unix ms) saat pengingat sudah berbunyi.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminded_on: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reminder {
    pub task_id: i64,
    pub at_ms: i64,
    pub delay_ms: i64,
    pub text: String,
    pub time: String,
}

/// Seperti UI lama: tugas selesai dari hari sebelumnya dibuang saat load;
/// yang belum selesai selalu dipertahankan.
pub fn load_tasks(raw: Vec<Task>, now_ms: i64) -> Vec<Task> {
    let today = start_of_day_ms(now_ms);
    raw.into_iter()
        .filter(|t| !t.done || t.done_at.unwrap_or(0) >= today)
        .collect()
}

pub fn add_task(tasks: &mut Vec<Task>, text: &str, time: String, now_ms: i64) -> bool {
    let text = text.trim();
    if text.is_empty() {
        return false;
    }
    tasks.push(Task {
        id: now_ms,
        text: text.to_string(),
        time,
        done: false,
        done_at: None,
        reminded_on: None,
    });
    true
}

/// Ubah tugas; teks kosong mempertahankan teks lama dan reset pengingat.
pub fn update_task(tasks: &mut [Task], id: i64, text: &str, time: String) -> bool {
    let Some(task) = tasks.iter_mut().find(|t| t.id == id) else {
        return false;
    };
    let trimmed = text.trim();
    if !trimmed.is_empty() {
        task.text = trimmed.to_string();
    }
    task.time = time;
    task.reminded_on = None;
    true
}

pub fn toggle_task(tasks: &mut [Task], id: i64, now_ms: i64) -> bool {
    let Some(task) = tasks.iter_mut().find(|t| t.id == id) else {
        return false;
    };
    task.done = !task.done;
    task.done_at = if task.done { Some(now_ms) } else { None };
    true
}

pub fn remove_task(tasks: &mut Vec<Task>, id: i64) -> bool {
    let before = tasks.len();
    tasks.retain(|t| t.id != id);
    tasks.len() != before
}

pub fn done_today(tasks: &[Task]) -> usize {
    tasks.iter().filter(|t| t.done).count()
}

fn minutes_from_time(time: &str) -> Option<u32> {
    let mut parts = time.split(':');
    let hour: u32 = parts.next()?.trim().parse().ok()?;
    let minute: u32 = parts.next()?.trim().parse().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some(hour * 60 + minute)
}

/// Satu timer per tugas terbuka dengan jam yang belum diingatkan hari ini.
/// Jam yang sudah lewat langsung jatuh tempo (delay 0), sama seperti UI lama.
pub fn reminders(tasks: &[Task], now_ms: i64) -> Vec<Reminder> {
    let today = start_of_day_ms(now_ms);
    tasks
        .iter()
        .filter(|t| !t.done && !t.time.is_empty() && t.reminded_on != Some(today))
        .map(|t| {
            let at_ms = minutes_from_time(&t.time)
                .map(|minutes| today + i64::from(minutes) * MINUTE_MS)
                .unwrap_or(0);
            Reminder {
                task_id: t.id,
                at_ms,
                delay_ms: (at_ms - now_ms).max(0),
                text: t.text.clone(),
                time: t.time.clone(),
            }
        })
        .collect()
}

pub fn mark_reminded(tasks: &mut [Task], id: i64, now_ms: i64) -> bool {
    let today = start_of_day_ms(now_ms);
    let Some(task) = tasks.iter_mut().find(|t| t.id == id) else {
        return false;
    };
    task.reminded_on = Some(today);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone};

    fn local_ms(y: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
        Local
            .with_ymd_and_hms(y, month, day, hour, minute, 0)
            .earliest()
            .expect("valid local time")
            .timestamp_millis()
    }

    #[test]
    fn completed_tasks_before_today_are_dropped_on_load() {
        let now = local_ms(2026, 12, 17, 9, 0);
        let yesterday = local_ms(2026, 12, 16, 23, 0);
        let earlier_today = local_ms(2026, 12, 17, 7, 0);
        let raw = vec![
            Task {
                id: 1,
                text: "lama".into(),
                time: String::new(),
                done: true,
                done_at: Some(yesterday),
                reminded_on: None,
            },
            Task {
                id: 2,
                text: "hari ini".into(),
                time: String::new(),
                done: true,
                done_at: Some(earlier_today),
                reminded_on: None,
            },
            Task {
                id: 3,
                text: "terbuka".into(),
                time: String::new(),
                done: false,
                done_at: None,
                reminded_on: None,
            },
        ];
        let tasks = load_tasks(raw, now);
        assert_eq!(tasks.iter().map(|t| t.id).collect::<Vec<_>>(), vec![2, 3]);
    }

    #[test]
    fn add_update_toggle_remove_match_legacy_rules() {
        let now = local_ms(2026, 12, 17, 9, 0);
        let mut tasks = Vec::new();
        assert!(!add_task(&mut tasks, "   ", String::new(), now));
        assert!(add_task(
            &mut tasks,
            "  Kirim laporan  ",
            "10:30".into(),
            now
        ));
        assert_eq!(tasks[0].text, "Kirim laporan");
        assert_eq!(tasks[0].id, now);

        assert!(update_task(&mut tasks, now, "   ", "11:00".into()));
        assert_eq!(tasks[0].text, "Kirim laporan");
        assert_eq!(tasks[0].time, "11:00");
        assert_eq!(tasks[0].reminded_on, None);

        assert!(toggle_task(&mut tasks, now, now + 5));
        assert!(tasks[0].done);
        assert_eq!(tasks[0].done_at, Some(now + 5));
        assert_eq!(done_today(&tasks), 1);
        assert!(toggle_task(&mut tasks, now, now + 10));
        assert!(!tasks[0].done);
        assert_eq!(tasks[0].done_at, None);

        assert!(remove_task(&mut tasks, now));
        assert!(tasks.is_empty());
        assert!(!remove_task(&mut tasks, now));
    }

    #[test]
    fn reminders_skip_done_and_respected_and_fire_past_due_immediately() {
        let now = local_ms(2026, 12, 17, 12, 0);
        let tasks = vec![
            Task {
                id: 1,
                text: "pagi".into(),
                time: "09:00".into(),
                done: false,
                done_at: None,
                reminded_on: None,
            },
            Task {
                id: 2,
                text: "nanti".into(),
                time: "14:30".into(),
                done: false,
                done_at: None,
                reminded_on: None,
            },
            Task {
                id: 3,
                text: "selesai".into(),
                time: "13:00".into(),
                done: true,
                done_at: Some(now),
                reminded_on: None,
            },
            Task {
                id: 4,
                text: "sudah diingatkan".into(),
                time: "13:00".into(),
                done: false,
                done_at: None,
                reminded_on: Some(start_of_day_ms(now)),
            },
            Task {
                id: 5,
                text: "tanpa jam".into(),
                time: String::new(),
                done: false,
                done_at: None,
                reminded_on: None,
            },
        ];
        let due = reminders(&tasks, now);
        assert_eq!(due.len(), 2);
        assert_eq!(due[0].task_id, 1);
        assert_eq!(due[0].delay_ms, 0);
        assert_eq!(due[1].task_id, 2);
        assert_eq!(due[1].at_ms, local_ms(2026, 12, 17, 14, 30));
        assert_eq!(due[1].delay_ms, 150 * MINUTE_MS);
    }

    #[test]
    fn marking_reminded_stops_second_schedule_for_today() {
        let now = local_ms(2026, 12, 17, 12, 0);
        let mut tasks = vec![Task {
            id: 7,
            text: "Telepon".into(),
            time: "13:00".into(),
            done: false,
            done_at: None,
            reminded_on: None,
        }];
        assert_eq!(reminders(&tasks, now).len(), 1);
        assert!(mark_reminded(&mut tasks, 7, now));
        assert_eq!(tasks[0].reminded_on, Some(start_of_day_ms(now)));
        assert!(reminders(&tasks, now).is_empty());

        assert!(update_task(&mut tasks, 7, "Telepon", "13:00".into()));
        assert!(tasks[0].reminded_on.is_none());
        assert_eq!(reminders(&tasks, now).len(), 1);
    }

    #[test]
    fn task_json_uses_camel_case_and_omits_unset_times() {
        let task = Task {
            id: 1,
            text: "x".into(),
            time: String::new(),
            done: false,
            done_at: None,
            reminded_on: None,
        };
        let json = serde_json::to_string(&task).unwrap();
        assert_eq!(json, r#"{"id":1,"text":"x","time":"","done":false}"#);
        let back: Task =
            serde_json::from_str(r#"{"id":2,"text":"y","time":"09:00","done":true,"doneAt":5}"#)
                .unwrap();
        assert_eq!(back.done_at, Some(5));
        assert_eq!(back.reminded_on, None);
    }
}
