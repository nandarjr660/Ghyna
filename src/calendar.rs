//! Kalender ICS (Google/Outlook "secret address") untuk agenda dan pengingat.
//!
//! Port dari `src/lib/calendar.ts` Ghyna lama: zona waktu IANA, acara
//! sepanjang hari, pengulangan harian/mingguan, EXDATE, RECURRENCE-ID, dan
//! pembatalan.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Timelike, Utc};
use chrono_tz::Tz;
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalEvent {
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub location: String,
    pub link: String,
}

const DAY_MS: i64 = 24 * 3_600_000;

fn meeting_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?i)https://(?:teams\.microsoft\.com|teams\.live\.com|meet\.google\.com|(?:[\w-]+\.)?zoom\.us|[\w-]+\.webex\.com)/[^\s"<>\\,;]+"#,
        )
        .unwrap()
    })
}

/// Tautan video-meeting pertama dalam teks sebuah acara.
pub fn meeting_link(texts: &[&str]) -> String {
    for text in texts {
        if let Some(m) = meeting_re().find(text) {
            return m.as_str().to_string();
        }
    }
    String::new()
}

#[derive(Debug, Clone)]
struct Prop {
    value: String,
    params: HashMap<String, String>,
}

type Props = HashMap<String, Vec<Prop>>;

fn vevents(ics: &str) -> Vec<Props> {
    let unfolded = ics
        .replace("\r\n ", "")
        .replace("\r\n\t", "")
        .replace("\n ", "")
        .replace("\n\t", "");

    let mut events = Vec::new();
    let mut current: Option<Props> = None;
    for raw in unfolded.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line == "BEGIN:VEVENT" {
            current = Some(Props::new());
        } else if line == "END:VEVENT" {
            if let Some(props) = current.take() {
                events.push(props);
            }
        } else if let Some(props) = current.as_mut() {
            let Some(colon) = line.find(':') else {
                continue;
            };
            let mut head = line[..colon].split(';');
            let name = head.next().unwrap_or("").to_uppercase();
            let params = head
                .filter_map(|p| p.split_once('='))
                .map(|(k, v)| (k.to_uppercase(), v.to_string()))
                .collect();
            props.entry(name).or_default().push(Prop {
                value: line[colon + 1..].to_string(),
                params,
            });
        }
    }
    events
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some('n') | Some('N') => {
                chars.next();
                out.push(' ');
            }
            Some(',' | ';' | '\\') => {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            }
            Some(other) => {
                chars.next();
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn local_ms(y: i32, month: u32, day: u32, h: u32, mi: u32, s: u32) -> Option<i64> {
    let naive = NaiveDate::from_ymd_opt(y, month, day)?.and_hms_opt(h, mi, s)?;
    let resolved = Local
        .from_local_datetime(&naive)
        .single()
        .or_else(|| Local.from_local_datetime(&naive).earliest())?;
    Some(resolved.timestamp_millis())
}

/// "20261019T090000Z", "20261019T090000" (+TZID), atau "20261019" (all day).
fn parse_date(value: &str, tz: Option<&str>) -> Option<(i64, bool)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2})(Z)?)?$").unwrap()
    });
    let caps = re.captures(value.trim())?;
    let y: i32 = caps[1].parse().ok()?;
    let month: u32 = caps[2].parse().ok()?;
    let day: u32 = caps[3].parse().ok()?;
    let Some(hour) = caps.get(4) else {
        return Some((local_ms(y, month, day, 0, 0, 0)?, true));
    };
    let h: u32 = hour.as_str().parse().ok()?;
    let mi: u32 = caps[5].parse().ok()?;
    let s: u32 = caps[6].parse().ok()?;
    let naive = NaiveDate::from_ymd_opt(y, month, day)?.and_hms_opt(h, mi, s)?;
    if caps.get(7).is_some() {
        return Some((Utc.from_utc_datetime(&naive).timestamp_millis(), false));
    }
    if let Some(tz_name) = tz {
        if let Ok(zone) = tz_name.parse::<Tz>() {
            let resolved = zone
                .from_local_datetime(&naive)
                .single()
                .or_else(|| zone.from_local_datetime(&naive).earliest())?;
            return Some((resolved.timestamp_millis(), false));
        }
    }
    Some((local_ms(y, month, day, h, mi, s)?, false))
}

const WEEKDAYS: [&str; 7] = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];

fn local_from_ms(ms: i64) -> Option<DateTime<Local>> {
    Local.timestamp_millis_opt(ms).single()
}

/// Waktu mulai kemunculan (bisa berulang) sebelum `until`.
fn occurrences(start: i64, rrule: Option<&str>, until: i64) -> Vec<i64> {
    let Some(rrule) = rrule else {
        return vec![start];
    };
    let fields: HashMap<String, String> = rrule
        .split(';')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.trim().to_uppercase(), v.trim().to_string()))
        .collect();
    let field = |key: &str| fields.get(key).map(String::as_str);
    let interval: i64 = field("INTERVAL")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1)
        .max(1);
    let last = match field("UNTIL") {
        Some(raw) => parse_date(raw, None)
            .map(|(t, _)| until.min(t))
            .unwrap_or(until),
        None => until,
    };
    let count: usize = field("COUNT")
        .and_then(|v| v.parse().ok())
        .unwrap_or(usize::MAX);
    let mut out = Vec::new();

    match field("FREQ") {
        Some("DAILY") => {
            let mut t = start;
            let mut n = 0usize;
            while t <= last && n < count && out.len() < 2000 {
                out.push(t);
                let Some(next) = t.checked_add(interval.saturating_mul(DAY_MS)) else {
                    break;
                };
                t = next;
                n += 1;
            }
        }
        Some("WEEKLY") => {
            let Some(start_local) = local_from_ms(start) else {
                return out;
            };
            let days: Vec<usize> = match field("BYDAY") {
                Some(raw) => raw
                    .split(',')
                    .filter_map(|d| {
                        let tail: String = d
                            .chars()
                            .rev()
                            .take(2)
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect();
                        WEEKDAYS.iter().position(|w| *w == tail.to_uppercase())
                    })
                    .collect(),
                None => vec![start_local.weekday().num_days_from_sunday() as usize],
            };
            let mut sorted_days = days;
            sorted_days.sort_unstable();
            let week_start = start_local.date_naive()
                - Duration::days(start_local.weekday().num_days_from_sunday() as i64);
            let hour = start_local.hour();
            let minute = start_local.minute();
            let mut n = 0usize;
            let mut week = 0i64;
            while out.len() < 2000 {
                for day in &sorted_days {
                    let date = week_start + Duration::days(week * 7 + *day as i64);
                    let Some(naive) = date.and_hms_opt(hour, minute, 0) else {
                        continue;
                    };
                    let Some(t) = Local
                        .from_local_datetime(&naive)
                        .single()
                        .or_else(|| Local.from_local_datetime(&naive).earliest())
                        .map(|dt| dt.timestamp_millis())
                    else {
                        continue;
                    };
                    if t < start {
                        continue;
                    }
                    if t > last || n >= count {
                        return out;
                    }
                    out.push(t);
                    n += 1;
                    if out.len() >= 2000 {
                        return out;
                    }
                }
                week += interval;
            }
        }
        _ => out.push(start),
    }
    out
}

fn until_for_window(now: i64) -> i64 {
    let Some(now_local) = local_from_ms(now) else {
        return now + 2 * DAY_MS;
    };
    let date = now_local.date_naive() + Duration::days(2);
    let tomorrow_end =
        local_ms(date.year(), date.month(), date.day(), 0, 0, 0).unwrap_or(now + 2 * DAY_MS);
    tomorrow_end
}

/// Acara yang belum berakhir, dimulai sebelum akhir besok, terdekat dulu.
pub fn upcoming(ics: &str, now: i64) -> Vec<CalEvent> {
    let until = until_for_window(now);
    let all = vevents(ics);

    let mut moved: HashMap<String, HashSet<i64>> = HashMap::new();
    for event in &all {
        let rid = event.get("RECURRENCE-ID").and_then(|v| v.first());
        let uid = event.get("UID").and_then(|v| v.first());
        if let (Some(rid), Some(uid)) = (rid, uid) {
            let tz = rid.params.get("TZID").map(String::as_str);
            if let Some((t, _)) = parse_date(&rid.value, tz) {
                moved.entry(uid.value.clone()).or_default().insert(t);
            }
        }
    }

    let mut events = Vec::new();
    for event in &all {
        if event
            .get("STATUS")
            .and_then(|v| v.first())
            .is_some_and(|p| p.value == "CANCELLED")
        {
            continue;
        }
        let Some(dtstart) = event.get("DTSTART").and_then(|v| v.first()) else {
            continue;
        };
        let Some((start, all_day)) = parse_date(
            &dtstart.value,
            dtstart.params.get("TZID").map(String::as_str),
        ) else {
            continue;
        };
        let length = match event.get("DTEND").and_then(|v| v.first()) {
            Some(dtend) => parse_date(&dtend.value, dtend.params.get("TZID").map(String::as_str))
                .map(|(end, _)| end - start)
                .unwrap_or(0),
            None if all_day => DAY_MS,
            None => 0,
        };
        let uid = event
            .get("UID")
            .and_then(|v| v.first())
            .map(|p| p.value.clone())
            .unwrap_or_default();
        let rrule = if event.contains_key("RECURRENCE-ID") {
            None
        } else {
            event
                .get("RRULE")
                .and_then(|v| v.first())
                .map(|p| p.value.as_str())
        };
        let mut skip: HashSet<i64> = HashSet::new();
        for exdate in event.get("EXDATE").into_iter().flatten() {
            let tz = exdate.params.get("TZID").map(String::as_str);
            for raw in exdate.value.split(',') {
                if let Some((t, _)) = parse_date(raw, tz) {
                    skip.insert(t);
                }
            }
        }
        if rrule.is_some() {
            if let Some(moved_times) = moved.get(&uid) {
                skip.extend(moved_times.iter().copied());
            }
        }

        let location = unescape(
            &event
                .get("LOCATION")
                .and_then(|v| v.first())
                .map(|p| p.value.as_str())
                .unwrap_or(""),
        );
        let description = event
            .get("DESCRIPTION")
            .and_then(|v| v.first())
            .map(|p| unescape(&p.value))
            .unwrap_or_default();
        let raw = |name: &str| {
            event
                .get(name)
                .and_then(|v| v.first())
                .map(|p| p.value.as_str())
                .unwrap_or("")
        };
        let link = meeting_link(&[
            &location,
            raw("URL"),
            raw("X-GOOGLE-CONFERENCE"),
            &description,
        ]);
        let title = unescape(
            event
                .get("SUMMARY")
                .and_then(|v| v.first())
                .map(|p| p.value.as_str())
                .unwrap_or("(tanpa judul)"),
        );

        for t in occurrences(start, rrule, until) {
            if skip.contains(&t) || t + length <= now || t >= until {
                continue;
            }
            events.push(CalEvent {
                title: title.clone(),
                start: t,
                end: t + length,
                all_day,
                location: location.clone(),
                link: link.clone(),
            });
        }
    }
    events.sort_by_key(|e| e.start);
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> i64 {
        Utc.with_ymd_and_hms(y, mo, d, h, mi, s)
            .single()
            .unwrap()
            .timestamp_millis()
    }

    #[test]
    fn finds_teams_meet_zoom_webex_links() {
        assert_eq!(
            meeting_link(&[
                "Join: https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc/0?context=x now"
            ]),
            "https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc/0?context=x"
        );
        assert_eq!(
            meeting_link(&["https://meet.google.com/abc-defg-hij"]),
            "https://meet.google.com/abc-defg-hij"
        );
        assert_eq!(
            meeting_link(&["Zoom: https://us02web.zoom.us/j/123456789?pwd=XyZ"]),
            "https://us02web.zoom.us/j/123456789?pwd=XyZ"
        );
        assert_eq!(
            meeting_link(&["https://acme.webex.com/meet/budi"]),
            "https://acme.webex.com/meet/budi"
        );
    }

    #[test]
    fn ignores_other_links_and_takes_first_matching_text() {
        assert_eq!(meeting_link(&["https://example.com/agenda"]), "");
        assert_eq!(
            meeting_link(&["Ruang 3", "https://meet.google.com/xyz-abcd-efg"]),
            "https://meet.google.com/xyz-abcd-efg"
        );
    }

    #[test]
    fn upcoming_carries_meeting_link_from_description() {
        let now = utc(2026, 10, 22, 1, 0, 0);
        let ics = [
            "BEGIN:VCALENDAR",
            "BEGIN:VEVENT",
            "UID:1",
            "SUMMARY:Daily stand-up",
            "DTSTART:20261022T020000Z",
            "DTEND:20261022T021500Z",
            "DESCRIPTION:Agenda\\nJoin: https://meet.google.com/abc-defg-hij\\nThanks",
            "END:VEVENT",
            "END:VCALENDAR",
        ]
        .join("\r\n");
        let events = upcoming(&ics, now);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].title, "Daily stand-up");
        assert_eq!(events[0].link, "https://meet.google.com/abc-defg-hij");
        assert_eq!(events[0].start, utc(2026, 10, 22, 2, 0, 0));
        assert_eq!(events[0].end, utc(2026, 10, 22, 2, 15, 0));
    }

    #[test]
    fn honours_cancelled_exdate_and_recurrence_id() {
        let now = utc(2026, 10, 22, 0, 0, 0);
        let ics = [
            "BEGIN:VCALENDAR",
            "BEGIN:VEVENT",
            "UID:r1",
            "SUMMARY:Rapat harian",
            "DTSTART:20261020T010000Z",
            "DTEND:20261020T013000Z",
            "RRULE:FREQ=DAILY;COUNT=5",
            "EXDATE:20261021T010000Z",
            "END:VEVENT",
            "BEGIN:VEVENT",
            "UID:r1",
            "RECURRENCE-ID:20261023T010000Z",
            "SUMMARY:Rapat pindah",
            "DTSTART:20261023T030000Z",
            "DTEND:20261023T033000Z",
            "END:VEVENT",
            "BEGIN:VEVENT",
            "UID:r1",
            "RECURRENCE-ID:20261024T010000Z",
            "SUMMARY:Dibatalkan",
            "DTSTART:20261024T010000Z",
            "DTEND:20261024T013000Z",
            "STATUS:CANCELLED",
            "END:VEVENT",
            "END:VCALENDAR",
        ]
        .join("\n");
        let events = upcoming(&ics, now);
        let starts: Vec<(String, i64)> =
            events.iter().map(|e| (e.title.clone(), e.start)).collect();
        assert_eq!(
            starts,
            vec![
                ("Rapat pindah".to_string(), utc(2026, 10, 23, 3, 0, 0)),
                ("Rapat harian".to_string(), utc(2026, 10, 24, 1, 0, 0)),
            ]
        );
    }

    #[test]
    fn all_day_event_uses_local_midnight() {
        let day = local_ms(2026, 10, 23, 0, 0, 0).unwrap();
        assert!(parse_date("20261023", None).unwrap().1);
        assert_eq!(parse_date("20261023", None).unwrap().0, day);
    }
}
