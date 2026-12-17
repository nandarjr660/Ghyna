//! Status Pomodoro native yang diport dari `productivity.svelte.ts` lama.
//!
//! Seperti UI lama, timer tidak dipersist ke disk; status hanya hidup selama
//! aplikasi berjalan.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Focus,
    Break,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pomodoro {
    pub phase: Phase,
    pub running: bool,
    /// Detik tersisa saat jeda; saat berjalan dihitung dari `ends_at`.
    pub left: i64,
    /// Waktu selesai dalam unix ms saat `running`.
    pub ends_at: i64,
    pub focus_min: u32,
    pub break_min: u32,
}

impl Default for Pomodoro {
    fn default() -> Self {
        Self {
            phase: Phase::Focus,
            running: false,
            left: 25 * 60,
            ends_at: 0,
            focus_min: 25,
            break_min: 5,
        }
    }
}

impl Pomodoro {
    pub fn new() -> Self {
        Self::default()
    }

    /// Terapkan durasi dari pengaturan. Timer yang belum berjalan dan masih
    /// penuh mengikuti durasi baru; timer yang sudah berjalan tidak di-reset.
    pub fn configure(&mut self, focus_min: u32, break_min: u32) {
        let idle = !self.running && self.left == self.length();
        self.focus_min = focus_min;
        self.break_min = break_min;
        if idle {
            self.left = self.length();
        }
    }

    pub fn length(&self) -> i64 {
        i64::from(match self.phase {
            Phase::Focus => self.focus_min,
            Phase::Break => self.break_min,
        }) * 60
    }

    pub fn remaining(&self, now_ms: i64) -> f64 {
        if self.running {
            ((self.ends_at - now_ms) as f64 / 1000.0).max(0.0)
        } else {
            self.left as f64
        }
    }

    /// 0..1 porsi fase saat ini yang sudah selesai.
    pub fn progress(&self, now_ms: i64) -> f64 {
        let length = self.length() as f64;
        if length <= 0.0 {
            0.0
        } else {
            1.0 - self.remaining(now_ms) / length
        }
    }

    pub fn start(&mut self, now_ms: i64) {
        if self.running {
            return;
        }
        self.ends_at = now_ms + self.left * 1000;
        self.running = true;
    }

    pub fn pause(&mut self, now_ms: i64) {
        if !self.running {
            return;
        }
        self.left = self.remaining(now_ms).ceil() as i64;
        self.running = false;
    }

    pub fn reset(&mut self) {
        self.running = false;
        self.phase = Phase::Focus;
        self.left = self.length();
    }

    pub fn select(&mut self, phase: Phase) {
        self.running = false;
        self.phase = phase;
        self.left = self.length();
    }

    pub fn set_minutes(&mut self, phase: Phase, minutes: f64) {
        let value = minutes.round().clamp(1.0, 120.0) as u32;
        match phase {
            Phase::Focus => self.focus_min = value,
            Phase::Break => self.break_min = value,
        }
        if !self.running && self.phase == phase {
            self.left = self.length();
        }
    }

    pub fn skip(&mut self) {
        self.running = false;
        self.switch_phase();
    }

    /// Akhiri fase yang sedang berjalan. Fokus otomatis memulai istirahat;
    /// istirahat selesai menunggu pengguna menyalakan fokus berikutnya.
    /// Mengembalikan fase baru (sama seperti peek `timer` di UI lama).
    pub fn finish(&mut self, now_ms: i64) -> Phase {
        self.running = false;
        let ended = self.phase;
        self.switch_phase();
        if ended == Phase::Focus {
            self.start(now_ms);
        }
        self.phase
    }

    fn switch_phase(&mut self) {
        self.phase = match self.phase {
            Phase::Focus => Phase::Break,
            Phase::Break => Phase::Focus,
        };
        self.left = self.length();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_paused_focus_of_25_minutes() {
        let p = Pomodoro::new();
        assert_eq!(p.phase, Phase::Focus);
        assert!(!p.running);
        assert_eq!(p.left, 1500);
        assert_eq!(p.length(), 1500);
    }

    #[test]
    fn start_pause_and_remaining_use_ceiling_seconds() {
        let mut p = Pomodoro::new();
        p.start(1_000);
        assert!(p.running);
        assert_eq!(p.ends_at, 1_501_000);
        assert!((p.remaining(11_000) - 1490.0).abs() < 1e-9);
        p.pause(11_500);
        assert!(!p.running);
        assert_eq!(p.left, 1490);
        assert!((p.progress(11_500) - 10.0 / 1500.0).abs() < 1e-9);
    }

    #[test]
    fn finishing_focus_auto_starts_break_but_break_waits() {
        let mut p = Pomodoro::new();
        p.start(0);
        let next = p.finish(1_500_000);
        assert_eq!(next, Phase::Break);
        assert_eq!(p.phase, Phase::Break);
        assert!(p.running);
        assert_eq!(p.left, 300);
        assert_eq!(p.ends_at, 1_800_000);

        p.pause(1_510_000);
        let next = p.finish(1_510_000);
        assert_eq!(next, Phase::Focus);
        assert_eq!(p.phase, Phase::Focus);
        assert!(!p.running);
        assert_eq!(p.left, 1500);
    }

    #[test]
    fn configure_only_resets_idle_full_timer() {
        let mut p = Pomodoro::new();
        p.configure(30, 10);
        assert_eq!(p.left, 1800);
        assert_eq!(p.focus_min, 30);
        p.pause(0);
        p.select(Phase::Focus);
        p.start(0);
        p.configure(40, 15);
        assert_eq!(p.focus_min, 40);
        assert_eq!(p.left, 1800);
    }

    #[test]
    fn minutes_are_clamped_and_select_resets_phase() {
        let mut p = Pomodoro::new();
        p.set_minutes(Phase::Focus, 0.0);
        assert_eq!(p.focus_min, 1);
        assert_eq!(p.left, 60);
        p.set_minutes(Phase::Focus, 500.0);
        assert_eq!(p.focus_min, 120);
        assert_eq!(p.left, 7200);

        p.start(0);
        p.select(Phase::Break);
        assert!(!p.running);
        assert_eq!(p.phase, Phase::Break);
        assert_eq!(p.left, 300);
        p.skip();
        assert_eq!(p.phase, Phase::Focus);
        assert!(!p.running);

        p.reset();
        assert_eq!(p.phase, Phase::Focus);
        assert_eq!(p.left, 7200);
    }
}
