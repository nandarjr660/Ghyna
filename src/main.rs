//! Ghyna Rust — native Windows notch, legacy shell P1.
//!
//! Rest clock, interactive gradient eyes, charging cues and the 400x132
//! clock/calendar page ported 1:1 from Ghyna 1.1.15. No old Ghyna install,
//! data, or settings are touched here.

#![windows_subsystem = "windows"]

mod anim;
mod geometry;
mod icons;
mod render;

use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anim::SizeTween;
use chrono::{Datelike, Duration as ChronoDuration, Local, Timelike};
use geometry::NotchSize;
use ghyna_rust::clipboard::{self, ClipboardHistory};
use ghyna_rust::media::{self, MediaCommand, NowPlaying};
use ghyna_rust::notifications::{self, NotifEntry};
use ghyna_rust::paths::data_dir;
use ghyna_rust::peek;
use ghyna_rust::pomodoro::{Phase, Pomodoro};
use ghyna_rust::settings::{self, Settings};
use ghyna_rust::shelf::{self, ShelfItem};
use ghyna_rust::store;
use ghyna_rust::todo::{self, Task};
use ghyna_rust::water::{self, Drink};
use ghyna_rust::weather::{self, Weather};
use render::{
    log_line, ClipRow, ClockScene, DayCell, IslandScene, NotifRow, PageKind, PageScene,
    PeekScene, PlayerScene, PomoCard, Renderer, RestKind, RestScene, Scene, ShelfCard,
    TodoRow, WaterCard,
};
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreatePolygonRgn, DeleteObject, SetWindowRgn, ValidateRect, HBRUSH, HGDIOBJ, WINDING,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, LoadCursorW, MessageBoxW, PostQuitMessage,
    RegisterClassExW, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW,
    TranslateMessage, CREATESTRUCTW, HCURSOR, HICON, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST,
    IDC_ARROW, MB_ICONERROR, MB_OK, MSG, SM_CXSCREEN, SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE,
    SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_DESTROY, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_ERASEBKGND, WM_HOTKEY, WM_LBUTTONDOWN, WM_NCCREATE, WM_NCDESTROY,
    WM_NCHITTEST, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const TIMER_ID: usize = 1;
/// Idle cadence: enough for the eyes and the clock, cheap while resting.
const IDLE_FRAME_MS: u32 = 33;
/// While a size transition runs the loop matches legacy CSS at ~60 Hz
/// (port-plan: "Event loop 60 Hz untuk animasi; hemat saat idle").
const ANIM_FRAME_MS: u32 = 16;
const HOTKEY_QUIT: i32 = 1;
const HOTKEY_PANEL: i32 = 2;
const HOTKEY_PAGE_LEFT: i32 = 3;
const HOTKEY_PAGE_RIGHT: i32 = 4;
const DOUBLE_CLICK_NONE: u32 = 0; // documentation only; avoids magic numbers below

const DAYS_ID: [&str; 7] = [
    "Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu",
];
const MONTHS_ID: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];

struct App {
    hwnd: HWND,
    renderer: Option<Renderer>,
    init_error: Option<String>,
    render_error: Option<String>,
    size: NotchSize,
    /// Live silhouette transition; `None` when the size is settled.
    size_tween: Option<SizeTween>,
    /// Windows "Animation effects" (legacy `prefers-reduced-motion`).
    motion: bool,
    dpi: f32,
    scale: f32,
    win_x: i32,
    win_y: i32,

    start: Instant,
    last_tick: Instant,
    last_activity: Instant,
    showing_eyes: bool,
    sleeping: bool,

    panel_open: bool,
    force_open: bool,
    hover_since: Option<Instant>,
    outside_since: Option<Instant>,

    cursor_phys: (i32, i32),
    cursor_logical: (f32, f32),
    cursor_inside: bool,
    cursor_seen: bool,

    gaze: (f32, f32),
    blink_start: Option<Instant>,
    next_blink: Instant,
    rng: u32,

    time_text: String,
    date_short: String,
    date_long: String,
    month_text: String,
    year_text: String,
    week_days: [DayCell; 7],
    pct: Option<u32>,
    charging: bool,
    weather: Option<Weather>,
    weather_rx: Option<Receiver<Option<Weather>>>,
    weather_at: Option<Instant>,
    media: Option<NowPlaying>,
    media_rx: Option<Receiver<Option<NowPlaying>>>,
    media_tx: Option<Sender<MediaCommand>>,
    lyrics: Option<ghyna_rust::lyrics::Lyrics>,
    lyrics_rx: Option<Receiver<Option<ghyna_rust::lyrics::Lyrics>>>,
    lyrics_key: String,
    peek_entry: Option<(NotifEntry, Instant)>,
    notif_rx: Option<Receiver<NotifEntry>>,
    notifs: Vec<NotifEntry>,

    page_index: usize,
    settings: Settings,
    tasks: Vec<Task>,
    water_log: Vec<Drink>,
    pomodoro: Pomodoro,
    shelf: Vec<ShelfItem>,
    clips: Arc<Mutex<ClipboardHistory>>,
    clip_rx: Option<Receiver<u32>>,
    /// Item yang baru saja disalin balik ("Tersalin" selama 1200 ms, legacy).
    copied_clip: Option<(u32, Instant)>,
    shelf_tab: u8,

    dirty: bool,
}

impl App {
    fn new(hwnd: HWND) -> Self {
        let now = Instant::now();
        let dpi = unsafe { GetDpiForWindow(hwnd) } as f32;
        let dpi = if dpi > 0.0 { dpi } else { 96.0 };
        let (renderer, init_error) = match Renderer::new(hwnd, geometry::IDLE, dpi) {
            Ok(renderer) => (Some(renderer), None),
            Err(error) => (None, Some(error)),
        };

        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos() ^ d.as_secs() as u32)
            .unwrap_or(0x9E37_79B9)
            | 1;
        let rng = seed ^ 0x9E37_79B9;

        let settings = settings::load();
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let raw_tasks: Vec<Task> = store::load_data("todo")
            .ok()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let tasks = todo::load_tasks(raw_tasks, now_ms);
        let water_log: Vec<Drink> = store::load_data("water")
            .ok()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let mut pomodoro = Pomodoro::new();
        pomodoro.configure(settings.focus_minutes, settings.break_minutes);
        let shelf = shelf::load_from(&data_dir());
        let (clips, clip_rx) = clipboard::spawn_worker();

        let mut app = Self {
            hwnd,
            renderer,
            init_error,
            render_error: None,
            size: geometry::IDLE,
            size_tween: None,
            motion: animations_enabled(),
            dpi,
            scale: dpi / 96.0,
            win_x: 0,
            win_y: 0,
            start: now,
            last_tick: now,
            last_activity: now,
            showing_eyes: false,
            sleeping: false,
            panel_open: false,
            force_open: false,
            hover_since: None,
            outside_since: None,
            cursor_phys: (0, 0),
            cursor_logical: (0.0, 0.0),
            cursor_inside: false,
            cursor_seen: false,
            gaze: (0.0, 0.0),
            blink_start: None,
            next_blink: now + Duration::from_millis(5200),
            rng,
            time_text: String::new(),
            date_short: String::new(),
            date_long: String::new(),
            month_text: String::new(),
            year_text: String::new(),
            week_days: [DayCell {
                day: 1,
                today: false,
                in_month: true,
            }; 7],
            pct: None,
            charging: false,
            weather: None,
            weather_rx: None,
            weather_at: None,
            media: None,
            media_rx: None,
            media_tx: None,
            lyrics: None,
            lyrics_rx: None,
            lyrics_key: String::new(),
            peek_entry: None,
            notif_rx: Some(notifications::spawn_worker()),
            notifs: Vec::new(),
            page_index: 0,
            settings,
            tasks,
            water_log,
            pomodoro,
            shelf,
            clips,
            clip_rx: Some(clip_rx),
            copied_clip: None,
            shelf_tab: 0,
            dirty: true,
        };
        app.refresh_clock();
        app.refresh_power();
        let (media_tx, media_rx) = media::spawn_worker();
        app.media_tx = Some(media_tx);
        app.media_rx = Some(media_rx);
        app
    }

    fn now_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }

    fn page_count(&self) -> usize {
        1 // clock
            + usize::from(!self.notifs.is_empty()) // notif follows the clock only while history lives
            + 1 // todo
            + usize::from(self.settings.water_enabled)
            + 1 // pomodoro
            + 1 // shelf
    }

    fn page_kind(&self, index: usize) -> Option<PageKind> {
        if index == 0 {
            return None;
        }
        let mut kinds = Vec::new();
        if !self.notifs.is_empty() {
            kinds.push(PageKind::Notif);
        }
        kinds.push(PageKind::Todo);
        if self.settings.water_enabled {
            kinds.push(PageKind::Water);
        }
        kinds.push(PageKind::Pomodoro);
        kinds.push(PageKind::Shelf);
        kinds.get(index - 1).copied()
    }

    /// Re-points the open page after the list grows or shrinks, so a toast
    /// arriving or expiring never throws the user onto a different tab.
    fn keep_page(&mut self, kind: Option<PageKind>) {
        let count = self.page_count();
        let found = match kind {
            Some(kind) => (0..count)
                .find(|&i| self.page_kind(i) == Some(kind))
                .unwrap_or(0),
            None => 0,
        };
        self.page_index = found;
    }

    fn save_tasks(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.tasks) {
            let _ = store::save_data("todo", &value);
        }
    }

    fn save_water(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.water_log) {
            let _ = store::save_data("water", &value);
        }
    }

    fn set_page(&mut self, index: usize) {
        let count = self.page_count();
        if count == 0 {
            return;
        }
        self.page_index = index.min(count - 1);
        self.dirty = true;
    }

    fn rand_range(&mut self, lo: u64, hi: u64) -> u64 {
        // xorshift32
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = if x == 0 { 0x1234_5678 } else { x };
        if hi <= lo {
            lo
        } else {
            lo + (self.rng as u64) % (hi - lo)
        }
    }

    fn refresh_clock(&mut self) -> bool {
        let st = unsafe { GetLocalTime() };
        let day = DAYS_ID
            .get(st.wDayOfWeek as usize)
            .copied()
            .unwrap_or("Hari");
        let month = MONTHS_ID
            .get(st.wMonth.saturating_sub(1) as usize)
            .copied()
            .unwrap_or("");
        let time_text = format!("{:02}:{:02}", st.wHour, st.wMinute);
        let date_short = format!("{}, {} {}", day, st.wDay, month);
        let date_long = format!("{}, {} {} {}", day, st.wDay, month, st.wYear);
        let year_text = st.wYear.to_string();
        let today = Local::now().date_naive();
        let mut week_days = [DayCell {
            day: 1,
            today: false,
            in_month: true,
        }; 7];
        for (i, offset) in (-3..=3).enumerate() {
            let date = today + ChronoDuration::days(offset);
            week_days[i] = DayCell {
                day: date.day(),
                today: offset == 0,
                in_month: date.month() == today.month(),
            };
        }
        let changed = time_text != self.time_text
            || date_short != self.date_short
            || date_long != self.date_long
            || month != self.month_text
            || year_text != self.year_text
            || week_days != self.week_days;
        if changed {
            self.time_text = time_text;
            self.date_short = date_short;
            self.date_long = date_long;
            self.month_text = month.to_string();
            self.year_text = year_text;
            self.week_days = week_days;
        }
        changed
    }

    fn refresh_power(&mut self) -> bool {
        let mut status = SYSTEM_POWER_STATUS::default();
        let ok = unsafe { GetSystemPowerStatus(&mut status) }.is_ok();
        let pct = if ok && status.BatteryLifePercent != 255 {
            Some(status.BatteryLifePercent.min(100) as u32)
        } else {
            None
        };
        let charging = ok && status.ACLineStatus != 0 && (status.BatteryFlag & 8) != 0;
        if pct != self.pct || charging != self.charging {
            self.pct = pct;
            self.charging = charging;
            true
        } else {
            false
        }
    }

    fn update_cursor(&mut self, now: Instant) -> bool {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return false;
        }
        let moved = !self.cursor_seen || pt.x != self.cursor_phys.0 || pt.y != self.cursor_phys.1;
        self.cursor_seen = true;
        self.cursor_phys = (pt.x, pt.y);
        let lx = (pt.x - self.win_x) as f32 / self.scale.max(0.1);
        let ly = (pt.y - self.win_y) as f32 / self.scale.max(0.1);
        self.cursor_logical = (lx, ly);
        self.cursor_inside = geometry::contains(&self.size, lx, ly);
        if self.cursor_inside {
            // Staying inside the silhouette is activity; eyes must not sleep
            // while the user is pointing at them.
            self.last_activity = now;
        } else if moved {
            // Movement outside still wakes a sleeping eye (design.md 9.1:
            // "Aktivitas baru membangunkan mata").
            let dx = lx - (self.size.outer_w() / 2.0);
            let dy = ly - (self.size.height / 2.0);
            if moved && (dx * dx + dy * dy).sqrt() <= 250.0 {
                self.last_activity = now;
            }
        }
        moved
    }

    fn set_panel(&mut self, open: bool, force: bool) {
        if self.panel_open == open && self.force_open == force {
            return;
        }
        self.panel_open = open;
        self.force_open = force;
        self.hover_since = None;
        self.outside_since = None;
        if open {
            self.blink_start = None;
        }
        self.dirty = true;
        self.resize_to_state(true);
    }

    /// Move the silhouette to the size its state calls for. `animate` is off
    /// only at launch, so the notch mounts already settled (legacy behavior).
    fn resize_to_state(&mut self, animate: bool) {
        let target = if self.panel_open {
            geometry::PANEL
        } else if self.peek_entry.is_some() {
            geometry::NOTIFY
        } else if self.media.as_ref().is_some_and(|m| m.playing) {
            geometry::ISLAND
        } else if self.charging {
            geometry::CHARGING
        } else {
            geometry::IDLE
        };
        // A transition already heading for this target keeps running.
        if let Some(tween) = self.size_tween {
            if same_size(tween.target(), target) {
                self.apply_layout(false);
                return;
            }
        }
        // Start (or retarget) from the size on screen right now so the
        // silhouette never jumps mid-flight.
        let from = match self.size_tween {
            Some(tween) => tween.size_at(Instant::now()).unwrap_or(tween.target()),
            None => self.size,
        };
        if same_size(from, target) {
            self.size_tween = None;
            self.size = target;
            self.set_frame_rate(IDLE_FRAME_MS);
            self.apply_layout(false);
            self.dirty = true;
            return;
        }
        if !self.motion || !animate {
            // Reduced motion (or launch): snap, like the legacy
            // `prefers-reduced-motion` branch.
            self.size_tween = None;
            self.size = target;
            self.set_frame_rate(IDLE_FRAME_MS);
            self.apply_layout(false);
            self.dirty = true;
            return;
        }
        self.size = from;
        self.size_tween = Some(SizeTween::new(from, target, Instant::now()));
        self.set_frame_rate(ANIM_FRAME_MS);
        self.apply_layout(false);
        self.dirty = true;
    }

    /// Animation frames run at 60 Hz during a transition and fall back to the
    /// idle cadence when the silhouette settles.
    fn set_frame_rate(&self, ms: u32) {
        unsafe {
            let _ = SetTimer(Some(self.hwnd), TIMER_ID, ms, None);
        }
    }

    /// Recreate the composition surface for the current logical size and DPI,
    /// rebuild the shaped region and re-centre the window at the top edge.
    fn apply_layout(&mut self, show_after: bool) {
        let dpi = unsafe { GetDpiForWindow(self.hwnd) } as f32;
        let dpi = if dpi > 0.0 { dpi } else { 96.0 };
        self.dpi = dpi;
        self.scale = dpi / 96.0;

        if let Some(r) = self.renderer.as_mut() {
            if let Err(error) = r.resize(self.size, self.dpi) {
                self.render_error = Some(format!("Resize surface: {error}"));
            }
        }

        let pw = ((self.size.outer_w() * self.scale).round() as i32).max(1);
        let ph = ((self.size.height * self.scale).round() as i32).max(1);
        let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let x = (screen_w - pw) / 2;
        let y = 0;
        self.win_x = x;
        self.win_y = y;

        let pts = geometry::region_points(&self.size, self.scale);
        let gdi_pts: Vec<POINT> = pts
            .into_iter()
            .map(|(px, py)| POINT { x: px, y: py })
            .collect();
        unsafe {
            if !gdi_pts.is_empty() {
                let hrgn = CreatePolygonRgn(&gdi_pts, WINDING);
                if !hrgn.0.is_null() {
                    if SetWindowRgn(self.hwnd, Some(hrgn), true) == 0 {
                        // Ownership only transfers when SetWindowRgn succeeds.
                        let _ = DeleteObject(HGDIOBJ(hrgn.0));
                    }
                }
            }
            let flags = if show_after {
                SWP_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW
            } else {
                SWP_NOACTIVATE
            };
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, pw, ph, flags);
        }
        self.dirty = true;
    }

    fn hit_test(&self, lparam: LPARAM) -> LRESULT {
        let raw = lparam.0;
        let sx = (raw & 0xFFFF) as i16 as i32;
        let sy = ((raw >> 16) & 0xFFFF) as i16 as i32;
        let lx = (sx - self.win_x) as f32 / self.scale.max(0.1);
        let ly = (sy - self.win_y) as f32 / self.scale.max(0.1);
        if geometry::contains(&self.size, lx, ly) {
            LRESULT(HTCLIENT as isize)
        } else {
            LRESULT(HTTRANSPARENT as isize)
        }
    }

    fn on_click(&mut self) {
        let now = Instant::now();
        self.last_activity = now;
        if !self.panel_open {
            if let Some((entry, _)) = self.peek_entry.as_ref() {
                notifications::open_app(&entry.aumid, entry.id);
                self.peek_entry = None;
                self.dirty = true;
                self.resize_to_state(true);
            } else {
                self.set_panel(true, false);
            }
            return;
        }

        let lx = self.cursor_logical.0;
        let ly = self.cursor_logical.1;
        let e = self.size.ear;
        let body_right = e + self.size.body_w;

        // Player controls on page Now (only if a GSMTC session is active).
        if self.page_index == 0 {
            if let Some(tx) = self.media_tx.as_ref() {
                if ly >= 94.0 && ly <= 116.0 {
                    if lx >= 178.0 && lx <= 198.0 {
                        let _ = tx.send(MediaCommand::Previous);
                        return;
                    }
                    if lx >= 204.0 && lx <= 224.0 {
                        let _ = tx.send(MediaCommand::Toggle);
                        return;
                    }
                    if lx >= 230.0 && lx <= 250.0 {
                        let _ = tx.send(MediaCommand::Next);
                        return;
                    }
                }
            }
        }

        // Legacy `.arrow`: 28×28 boxes 10px off each edge, vertically centred
        // (top:50% with -14px → y52..80) so they clear the header tabs.
        if self.page_index > 0
            && lx >= e + 10.0
            && lx <= e + 38.0
            && ly >= 52.0
            && ly <= 80.0
        {
            self.set_page(self.page_index - 1);
            return;
        }
        if self.page_index + 1 < self.page_count()
            && lx >= body_right - 38.0
            && lx <= body_right - 10.0
            && ly >= 52.0
            && ly <= 80.0
        {
            self.set_page(self.page_index + 1);
            return;
        }

        let now_ms = self.now_ms();
        match self.page_kind(self.page_index) {
            Some(PageKind::Todo) => {
                // Rows mirror the renderer: `.ul` starts at y44, 28px each,
                // clipped at the page floor (y118), within the 42px page pad.
                if lx >= e + 42.0 && lx <= body_right - 42.0 && ly >= 44.0 && ly < 118.0 {
                    let row = ((ly - 44.0) / 28.0) as usize;
                    if let Some(task) = self.tasks.get(row).cloned() {
                        todo::toggle_task(&mut self.tasks, task.id, now_ms);
                        self.save_tasks();
                        self.dirty = true;
                    }
                }
            }
            Some(PageKind::Water) => {
                // Renderer pads Water by 42px. Legacy `.drink` (y6..34)
                // records a glass; the whole `.reminder` button — label plus
                // switch, y9..31 — toggles the reminder.
                let rx1 = body_right - 42.0;
                let (drink_x, rem_x) = self
                    .renderer
                    .as_ref()
                    .map(|r| r.water_header(self.settings.glass_ml, rx1))
                    .unwrap_or((rx1 - 106.0, rx1 - 170.0));
                if ly >= 6.0 && ly <= 34.0 && lx >= drink_x && lx <= rx1 {
                    water::record_drink(&mut self.water_log, self.settings.glass_ml, now_ms);
                    self.save_water();
                    self.dirty = true;
                } else if ly >= 9.0 && ly <= 31.0 && lx >= rem_x && lx < drink_x - 4.0 {
                    self.settings.water_enabled = !self.settings.water_enabled;
                    let _ = settings::save(&self.settings);
                    self.dirty = true;
                }
            }
            Some(PageKind::Pomodoro) => {
                // Renderer pads Pomodoro by 42px; the legacy grid puts the
                // mode labels on y46.5..60.5 and the two58px actions at
                // x0+164 (timer 130 + 34) on y70.25..98.25.
                let rx0 = e + 42.0;
                let rx1 = body_right - 42.0;
                let act_x = rx0 + 164.0;
                if ly >= 70.0 && ly <= 98.5 && lx >= act_x && lx < act_x + 58.0 {
                    if self.pomodoro.running {
                        self.pomodoro.pause(now_ms);
                    } else {
                        self.pomodoro.start(now_ms);
                    }
                    self.dirty = true;
                } else if ly >= 70.0 && ly <= 98.5
                    && lx >= act_x + 66.0
                    && lx < act_x + 124.0
                {
                    self.pomodoro.reset();
                    self.dirty = true;
                } else if ly >= 46.0 && ly <= 61.0 {
                    let phase = if lx >= rx0 && lx <= rx0 + 80.0 {
                        Phase::Focus
                    } else if lx >= rx1 - 80.0 && lx <= rx1 {
                        Phase::Break
                    } else {
                        return;
                    };
                    self.pomodoro.select(phase);
                    self.dirty = true;
                }
            }
            Some(PageKind::Shelf) => {
                // The renderer pads the Shelf page by 40px on each side.
                let px0 = e + 40.0;
                let px1 = body_right - 40.0;
                if ly >= 9.0 && ly <= 44.0 && lx >= px1 - 45.0 {
                    // Legacy `.tabs`: flush right, 19px buttons with a 5px gap
                    // (tab0 px1-43..px1-24, tab1 px1-19..px1).
                    if lx < px1 - 24.0 {
                        self.shelf_tab = 0;
                    } else if lx >= px1 - 19.0 {
                        self.shelf_tab = 1;
                    }
                    self.dirty = true;
                } else if self.shelf_tab == 1
                    && lx >= px0
                    && lx <= px1
                    && ly >= 53.0
                    && ly < 117.0
                {
                    // Legacy `.clip-list`: rows of 27px with 5px gaps (pitch
                    // 32) off y53; a click writes the item back (copyClip).
                    let row = ((ly - 53.0) / 32.0) as usize;
                    if ly < 53.0 + row as f32 * 32.0 + 27.0 {
                        let id = self.clips.lock().unwrap().id_at(row);
                        if let Some(id) = id {
                            let data = self.clips.lock().unwrap().copy(id);
                            if let Some(data) = data {
                                if clipboard::write(&data) {
                                    self.copied_clip = Some((id, Instant::now()));
                                }
                            }
                        }
                    }
                }
            }
            Some(PageKind::Notif) => {
                // Rows mirror the renderer's layout: 34px top, content-sized
                // cards, 3px gaps, floor at the dot row.
                let mut y = 34.0;
                for entry in self.notifs.iter() {
                    let h = if entry.body.trim().is_empty() {
                        24.0
                    } else {
                        36.0
                    };
                    if y + h > 118.0 {
                        break;
                    }
                    // The renderer pads the Notif page by 40px on each side.
                    if lx >= e + 40.0 && lx <= body_right - 40.0 && ly >= y && ly < y + h {
                        notifications::open_app(&entry.aumid, entry.id);
                        break;
                    }
                    y += h + 3.0;
                }
            }
            None => {}
        }
        self.dirty = true;
    }

    fn on_hotkey(&mut self, id: i32) {
        if id == HOTKEY_QUIT {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        } else if id == HOTKEY_PANEL {
            if self.panel_open {
                self.set_panel(false, false);
            } else {
                self.set_panel(true, true);
            }
        } else if id == HOTKEY_PAGE_LEFT {
            if self.panel_open && self.page_index > 0 {
                self.set_page(self.page_index - 1);
            }
        } else if id == HOTKEY_PAGE_RIGHT {
            if self.panel_open && self.page_index + 1 < self.page_count() {
                self.set_page(self.page_index + 1);
            }
        }
    }

    fn blink_amount(&self, now: Instant) -> f32 {
        let Some(start) = self.blink_start else {
            return 0.0;
        };
        let ms = now.saturating_duration_since(start).as_millis() as u64;
        if ms < 80 {
            ms as f32 / 80.0
        } else if ms < 190 {
            1.0 - (ms - 80) as f32 / 110.0
        } else {
            0.0
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_tick);
        self.last_tick = now;

        // Drive the silhouette transition: width/height spring, radius and
        // ears ease-out (design.md 3.4).
        if let Some(tween) = self.size_tween {
            let stepped = tween.size_at(now);
            self.size = stepped.unwrap_or_else(|| tween.target());
            self.apply_layout(false);
            self.dirty = true;
            if stepped.is_none() {
                self.size_tween = None;
                self.set_frame_rate(IDLE_FRAME_MS);
            }
        }

        if self.refresh_clock() {
            self.dirty = true;
        }
        if self.refresh_power() {
            self.dirty = true;
            if !self.panel_open {
                self.resize_to_state(true);
            }
        }

        // Pomodoro advances while the window is open or resting.
        if self.pomodoro.running {
            let now_ms = self.now_ms();
            if self.pomodoro.remaining(now_ms) <= 0.0 {
                self.pomodoro.finish(now_ms);
                self.dirty = true;
            }
        }

        // Latest GSMTC state from the background media worker.
        if let Some(rx) = self.media_rx.as_ref() {
            let mut latest: Option<Option<NowPlaying>> = None;
            let mut disconnected = false;
            loop {
                match rx.try_recv() {
                    Ok(state) => latest = Some(state),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
            if let Some(result) = latest {
                if result != self.media {
                    log_line(&format!(
                        "media changed: {}",
                        match &result {
                            Some(m) => format!(
                                "playing={} title={:?} artist={:?} dur={:.1} art={}",
                                m.playing,
                                m.title,
                                m.artist,
                                m.duration,
                                m.art.is_some()
                            ),
                            None => "none".to_string(),
                        }
                    ));
                    self.media = result;
                    self.dirty = true;

                    if let Some(media) = self.media.as_ref() {
                        let key = format!("{}|{}|{}", media.artist, media.title, media.duration.round() as i64);
                        if key != self.lyrics_key {
                            self.lyrics_key = key;
                            self.lyrics = None;
                            let title = media.title.clone();
                            let artist = media.artist.clone();
                            let album = media.album.clone();
                            let duration = media.duration;
                            let (tx, rx) = mpsc::channel();
                            self.lyrics_rx = Some(rx);
                            std::thread::spawn(move || {
                                let result = ghyna_rust::lyrics::find_lyrics(&title, &artist, &album, duration);
                                let _ = tx.send(result);
                            });
                        }
                    } else {
                        self.lyrics_key.clear();
                        self.lyrics = None;
                        self.lyrics_rx = None;
                    }
                    self.resize_to_state(true);
                }
            }
            if disconnected {
                self.media_rx = None;
            }
        }

        if let Some(rx) = self.lyrics_rx.as_ref() {
            match rx.try_recv() {
                Ok(result) => {
                    self.lyrics_rx = None;
                    self.lyrics = result;
                    self.dirty = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.lyrics_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        // Mirrored toasts. System noise never reaches the page, and a focus
        // session owns the screen until it ends.
        let page = self.page_kind(self.page_index);
        let mut incoming = Vec::new();
        let mut changed = false;
        let mut drop_rx = false;
        if let Some(rx) = self.notif_rx.as_ref() {
            loop {
                match rx.try_recv() {
                    Ok(entry) => incoming.push(entry),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        drop_rx = true;
                        break;
                    }
                }
            }
        }
        if drop_rx {
            self.notif_rx = None;
        }
        if !incoming.is_empty() {
            let mut focus = self.pomodoro.running && self.pomodoro.phase == Phase::Focus;
            if focus && self.pomodoro.remaining(self.now_ms()) <= 0.0 {
                focus = false;
            }
            for entry in incoming {
                if focus || peek::is_system_toast(&entry.aumid) {
                    continue;
                }
                log_line(&format!(
                    "notif {} photo={} icon={}",
                    entry.title,
                    entry.photo.is_some(),
                    entry.icon.is_some()
                ));
                if !self.panel_open {
                    self.peek_entry = Some((entry.clone(), Instant::now()));
                    self.resize_to_state(true);
                }
                self.notifs.insert(0, entry);
                changed = true;
            }
            self.notifs.truncate(notifications::NOTIF_MAX);
        }
        let cutoff = self.now_ms() - notifications::NOTIF_TTL_MS;
        let before = self.notifs.len();
        self.notifs.retain(|entry| entry.at_ms > cutoff);
        if self.notifs.len() != before {
            changed = true;
        }
        if changed {
            // The list grows at the front and shrinks from the back, so the
            // open tab has to be re-found by name rather than by position.
            self.keep_page(page);
            self.dirty = true;
        }

        if let Some((_, at)) = self.peek_entry.as_ref() {
            if now.saturating_duration_since(*at) >= Duration::from_millis(peek::peek_ttl_ms("notification", 0)) {
                self.peek_entry = None;
                self.dirty = true;
                self.resize_to_state(true);
            }
        }

        // Item clipboard baru dari thread listener → render ulang.
        if let Some(rx) = self.clip_rx.as_ref() {
            let mut added = false;
            while rx.try_recv().is_ok() {
                added = true;
            }
            if added {
                self.dirty = true;
            }
        }
        // Legacy: label "Tersalin" hilang lagi setelah 1200 ms.
        if let Some((_, at)) = self.copied_clip {
            if now.saturating_duration_since(at) >= Duration::from_millis(1200) {
                self.copied_clip = None;
                self.dirty = true;
            }
        }

        // Weather every 30 minutes (chosen city, else Windows location).
        if let Some(rx) = self.weather_rx.as_ref() {
            match rx.try_recv() {
                Ok(result) => {
                    self.weather_rx = None;
                    if result != self.weather {
                        self.weather = result;
                        self.dirty = true;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.weather_rx = None;
                }
            }
        }
        let weather_due = self
            .weather_at
            .map(|at| now.saturating_duration_since(at) >= Duration::from_secs(30 * 60))
            .unwrap_or(true);
        if weather_due && self.weather_rx.is_none() {
            self.request_weather();
        }

        let moved = self.update_cursor(now);
        let inside = self.cursor_inside;

        // Hover opens the panel after 120 ms; leaving closes after 250 ms.
        if !self.panel_open {
            if inside {
                match self.hover_since {
                    None => {
                        self.hover_since = Some(now);
                        self.dirty = true;
                    }
                    Some(since)
                        if now.saturating_duration_since(since) >= Duration::from_millis(120) =>
                    {
                        if !self.force_open {
                            self.set_panel(true, false);
                        }
                    }
                    _ => {}
                }
            } else if self.hover_since.is_some() {
                self.hover_since = None;
                self.dirty = true;
            }
        } else if !self.force_open {
            if inside {
                self.outside_since = None;
            } else {
                match self.outside_since {
                    None => self.outside_since = Some(now),
                    Some(since)
                        if now.saturating_duration_since(since) >= Duration::from_millis(250) =>
                    {
                        self.set_panel(false, false);
                    }
                    _ => {}
                }
            }
        }

        // Clock -> eyes after 6 seconds (prototype; design.md 9.1).
        let should_show_eyes = now.saturating_duration_since(self.start) >= Duration::from_secs(6);
        if should_show_eyes != self.showing_eyes {
            self.showing_eyes = should_show_eyes;
            self.dirty = true;
        }

        if self.showing_eyes && !self.panel_open {
            let sleeping =
                now.saturating_duration_since(self.last_activity) > Duration::from_secs(30);
            if sleeping != self.sleeping {
                self.sleeping = sleeping;
                self.blink_start = None;
                self.dirty = true;
            }

            // Blink scheduling.
            if !self.sleeping {
                if self.blink_start.is_none() && now >= self.next_blink {
                    self.blink_start = Some(now);
                    self.dirty = true;
                }
                if let Some(since) = self.blink_start {
                    let ms = now.saturating_duration_since(since).as_millis() as u64;
                    if ms >= 190 {
                        self.blink_start = None;
                        let delay = self.rand_range(4500, 7000);
                        self.next_blink = now + Duration::from_millis(delay);
                        self.dirty = true;
                    } else {
                        self.dirty = true;
                    }
                }
            }

            // Gaze target: cursor direction from the notch centre, full
            // deflection once the cursor is ~300 DIP away (legacy emitter).
            let cx = self.size.outer_w() / 2.0;
            let cy = self.size.height / 2.0;
            let dx = self.cursor_logical.0 - cx;
            let dy = self.cursor_logical.1 - cy;
            let dist = (dx * dx + dy * dy).sqrt().max(1.0);
            if !self.sleeping && self.cursor_seen && !self.cursor_inside {
                let reach = (dist / 300.0).min(1.0);
                let tx = dx / dist * reach;
                let ty = dy / dist * reach;
                let k = 1.0 - (-dt.as_secs_f32() / 0.14).exp();
                let nx = self.gaze.0 + (tx - self.gaze.0) * k;
                let ny = self.gaze.1 + (ty - self.gaze.1) * k;
                let (nx, ny) = if (tx - nx).abs() < 0.01 && (ty - ny).abs() < 0.01 {
                    (tx, ty)
                } else {
                    (nx, ny)
                };
                if (nx - self.gaze.0).abs() > 0.005 || (ny - self.gaze.1).abs() > 0.005 {
                    self.gaze = (nx, ny);
                    self.dirty = true;
                }
            }
            if moved && inside {
                self.dirty = true;
            }
        } else if self.showing_eyes && self.panel_open {
            self.sleeping = false;
        }

        if self.dirty {
            self.render_now();
        }
    }

    /// Mulai pengambilan cuaca di thread latar (jaringan tidak memblokir UI).
    fn request_weather(&mut self) {
        self.weather_at = Some(Instant::now());
        let (tx, rx) = mpsc::channel();
        self.weather_rx = Some(rx);
        let city = settings::load().weather_city;
        std::thread::spawn(move || {
            let (lat, lon) = match city.as_ref() {
                Some(c) => (c.latitude, c.longitude),
                None => weather::locate().unwrap_or((-6.2088, 106.8456)),
            };
            let result = weather::fetch_weather(lat, lon, chrono::Local::now().naive_local());
            log_line(&format!(
                "weather fetch ({lat:.4},{lon:.4}) -> {}",
                match &result {
                    Some(w) => format!("ok {}\u{b0}C {}", w.temp, w.icon),
                    None => "none".to_string(),
                }
            ));
            let _ = tx.send(result);
        });
    }

    /// Cursor proximity to the eyes: 1 right at the notch, 0 from 250 DIP.
    fn companion_near(&self) -> f32 {
        if !self.cursor_seen {
            return 0.0;
        }
        let dx = self.cursor_logical.0 - self.size.outer_w() / 2.0;
        let dy = self.cursor_logical.1 - self.size.height / 2.0;
        let dist = (dx * dx + dy * dy).sqrt();
        (1.0 - dist / 250.0).clamp(0.0, 1.0)
    }

    fn build_scene(&self, now: Instant) -> Scene {
        if let Some((entry, _)) = self.peek_entry.as_ref() {
            if !self.panel_open {
                return Scene::Peek(PeekScene {
                    app: entry.app.clone(),
                    title: entry.title.clone(),
                    body: entry.body.clone(),
                });
            }
        }

        if !self.panel_open {
            if let Some(media) = self.media.as_ref() {
                if media.playing {
                    return Scene::Island(IslandScene {
                        title: media.title.clone(),
                        artist: media.artist.clone(),
                        playing: media.playing,
                        position: media::position_at(media, self.now_ms()),
                        duration: media.duration,
                    });
                }
            }
        }

        if self.panel_open {
            if self.page_index == 0 {
                if let Some(media) = self.media.as_ref() {
                    let position = media::position_at(media, self.now_ms());
                    let lyric = if let Some(lyrics) = self.lyrics.as_ref() {
                        if let Some(lines) = lyrics.synced.as_ref() {
                            ghyna_rust::lyrics::current_line(lines, position)
                                .and_then(|index| lines.get(index).map(|line| line.text.clone()))
                        } else {
                            lyrics.plain.clone()
                        }
                    } else {
                        Some("Mencari lirik…".to_string())
                    };
                    return Scene::Player(PlayerScene {
                        title: media.title.clone(),
                        artist: media.artist.clone(),
                        position,
                        duration: media.duration,
                        playing: media.playing,
                        art: media.art.clone(),
                        lyric,
                    });
                }
                let agenda = if self.tasks.is_empty() {
                    String::from("Tidak ada tugas atau agenda hari ini")
                } else {
                    let open = self.tasks.iter().filter(|t| !t.done).count();
                    format!("{open} tugas menunggu hari ini")
                };
                return Scene::Clock(ClockScene {
                    time: self.time_text.clone(),
                    month: self.month_text.clone(),
                    year: self.year_text.clone(),
                    days: self.week_days,
                    agenda,
                    pct: self.pct,
                    charging: self.charging,
                    weather: self.weather.clone(),
                });
            }

            let kind = self.page_kind(self.page_index).unwrap_or(PageKind::Todo);
            let now_ms = self.now_ms();
            let today_ml = water::today_ml(&self.water_log, now_ms);
            let pct = if self.settings.goal_ml == 0 {
                0
            } else {
                ((today_ml as f64 / self.settings.goal_ml as f64) * 100.0)
                    .round()
                    .clamp(0.0, 100.0) as u32
            };
            let hours = water::by_hour(
                &self.water_log,
                self.settings.water_from,
                self.settings.water_to,
                now_ms,
            );
            let remaining = self.pomodoro.remaining(now_ms).ceil() as i64;
            let pomo_time = format!("{:02}:{:02}", remaining / 60, remaining % 60);
            let tasks = self
                .tasks
                .iter()
                .take(3)
                .map(|task| TodoRow {
                    text: task.text.clone(),
                    time: task.time.clone(),
                    done: task.done,
                })
                .collect();
            let shelf = self
                .shelf
                .iter()
                .take(4)
                .map(|item| ShelfCard {
                    name: item.name.clone(),
                    dir: item.dir,
                })
                .collect();
            let copied_id = self.copied_clip.map(|(id, _)| id);
            let clips = self
                .clips
                .lock()
                .unwrap()
                .entries()
                .into_iter()
                .take(3)
                .map(|entry| ClipRow {
                    text: if entry.kind == "image" {
                        // Legacy: `Gambar · {width} × {height}`.
                        match (entry.width, entry.height) {
                            (Some(w), Some(h)) => format!("Gambar · {w} × {h}"),
                            _ => "Gambar".to_string(),
                        }
                    } else {
                        // Legacy collapses newlines onto one nowrap line.
                        entry.preview.replace('\r', " ").replace('\n', " ")
                    },
                    image: entry.kind == "image",
                    copied: copied_id == Some(entry.id),
                })
                .collect();
            let ttl = notifications::NOTIF_TTL_MS as f32;
            let notifs = self
                .notifs
                .iter()
                .map(|entry| NotifRow {
                    app: if entry.app.trim().is_empty() {
                        "Aplikasi".to_string()
                    } else {
                        entry.app.clone()
                    },
                    title: entry.title.clone(),
                    body: entry.body.clone(),
                    life: ((entry.at_ms + notifications::NOTIF_TTL_MS - now_ms) as f32 / ttl)
                        .clamp(0.0, 1.0),
                    face: entry.photo.clone().or_else(|| entry.icon.clone()),
                })
                .collect();

            return Scene::Page(PageScene {
                kind,
                index: self.page_index,
                count: self.page_count(),
                tasks,
                agenda: Vec::new(),
                water: WaterCard {
                    today_ml,
                    goal_ml: self.settings.goal_ml,
                    glass_ml: self.settings.glass_ml,
                    pct,
                    enabled: self.settings.water_enabled,
                    // Legacy: `!enabled ? "Pengingat nonaktif" : pct >= 100 ?
                    // "Target tercapai" : `${pct}% hari ini``.
                    status: if !self.settings.water_enabled {
                        "Pengingat nonaktif".to_string()
                    } else if pct >= 100 {
                        "Target tercapai".to_string()
                    } else {
                        format!("{pct}% hari ini")
                    },
                    hours,
                    current_hour: Local::now().hour(),
                },
                pomo: PomoCard {
                    break_phase: self.pomodoro.phase == Phase::Break,
                    running: self.pomodoro.running,
                    time: pomo_time,
                    progress: self.pomodoro.progress(now_ms).clamp(0.0, 1.0) as f32,
                },
                shelf,
                clips,
                shelf_tab: self.shelf_tab,
                notifs,
            });
        } else {
            let kind = if self.showing_eyes {
                let sleeping = self.sleeping;
                let closed = if sleeping {
                    1.0
                } else {
                    self.blink_amount(now)
                };
                RestKind::Eyes {
                    look: if sleeping { (0.0, 0.0) } else { self.gaze },
                    near: if sleeping { 0.0 } else { self.companion_near() },
                    closed,
                    sleeping,
                }
            } else {
                RestKind::Clock
            };
            Scene::Rest(RestScene {
                time: self.time_text.clone(),
                pct: self.pct,
                charging: self.charging,
                weather: self.weather.clone(),
                kind,
            })
        }
    }

    fn render_now(&mut self) {
        let now = Instant::now();
        let scene = self.build_scene(now);
        if let Some(r) = self.renderer.as_mut() {
            if let Err(error) = r.render(&scene) {
                let message = format!("Render frame: {error}");
                log_line(&message);
                self.render_error = Some(message);
            }
        }
        self.dirty = false;
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        let app = cs.lpCreateParams as *mut App;
        SetWindowLongPtrW(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            app as isize,
        );
        if !app.is_null() {
            (*app).hwnd = hwnd;
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let ptr =
        GetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA) as *mut App;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let app = &mut *ptr;

    match msg {
        WM_TIMER => {
            if wparam.0 == TIMER_ID {
                app.tick();
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            app.on_hotkey(wparam.0 as i32);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            app.on_click();
            LRESULT(0)
        }
        WM_NCHITTEST => app.hit_test(lparam),
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            app.apply_layout(false);
            app.tick();
            LRESULT(0)
        }
        WM_PAINT => {
            let _ = ValidateRect(Some(hwnd), None);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                0,
            );
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn same_size(a: NotchSize, b: NotchSize) -> bool {
    a.body_w == b.body_w && a.height == b.height && a.radius == b.radius && a.ear == b.ear
}

/// Windows "Animation effects" setting, the native stand-in for the legacy
/// `prefers-reduced-motion` media query (design.md 3: transitions off).
fn animations_enabled() -> bool {
    let mut enabled = 0i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut i32 as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && enabled != 0
    }
}

fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let hinstance: HINSTANCE = unsafe { GetModuleHandleW(None)?.into() };
    let class_name = w!("GhynaRustNotchPrototype");
    let cursor: HCURSOR = unsafe { LoadCursorW(None, IDC_ARROW)? };

    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: Default::default(),
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: HICON::default(),
        hCursor: cursor,
        hbrBackground: HBRUSH::default(),
        lpszMenuName: PCWSTR::null(),
        lpszClassName: class_name,
        hIconSm: HICON::default(),
    };
    let atom = unsafe { RegisterClassExW(&wc) };
    if atom == 0 {
        return Err(windows::core::Error::from_thread());
    }

    let ex_style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;

    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            class_name,
            w!("Ghyna Rust"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(hinstance),
            None,
        )?
    };

    let mut app = Box::new(App::new(hwnd));
    let app_ptr: *mut App = &mut *app;
    unsafe {
        SetWindowLongPtrW(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            app_ptr as isize,
        );
    }

    if app.renderer.is_none() {
        let detail = app
            .init_error
            .clone()
            .unwrap_or_else(|| String::from("Renderer tidak tersedia."));
        let message = format!(
            "Renderer Direct2D/DirectComposition gagal dibuat.\n\n{detail}\n\nPrototype tidak dapat berjalan di sesi ini."
        );
        let wide: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            MessageBoxW(
                Some(hwnd),
                PCWSTR(wide.as_ptr()),
                w!("Ghyna Rust"),
                MB_OK | MB_ICONERROR,
            );
            let _ = DestroyWindow(hwnd);
        }
        return Ok(());
    }

    // Initial layout and first render. Show the (still transparent) window
    // before rendering so the first committed frame is presented by DWM.
    app.resize_to_state(false);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    app.tick();
    if let Some(detail) = app.render_error.take() {
        let message = format!("Ghyna Rust belum dapat menggambar notch.\n\n{detail}");
        let wide: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            MessageBoxW(
                Some(hwnd),
                PCWSTR(wide.as_ptr()),
                w!("Ghyna Rust"),
                MB_OK | MB_ICONERROR,
            );
            let _ = DestroyWindow(hwnd);
        }
        return Ok(());
    }
    unsafe {
        let _ = RegisterHotKey(
            Some(hwnd),
            HOTKEY_QUIT,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            0x51, // Q
        );
        let _ = RegisterHotKey(
            Some(hwnd),
            HOTKEY_PANEL,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            0x50, // P
        );
        let _ = RegisterHotKey(
            Some(hwnd),
            HOTKEY_PAGE_LEFT,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            0x25, // Left
        );
        let _ = RegisterHotKey(
            Some(hwnd),
            HOTKEY_PAGE_RIGHT,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            0x27, // Right
        );
        SetTimer(Some(hwnd), TIMER_ID, IDLE_FRAME_MS, None);
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    drop(app);
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        unsafe {
            let text: Vec<u16> = format!("Ghyna Rust prototype gagal dimulai: {err}")
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            MessageBoxW(
                None,
                PCWSTR(text.as_ptr()),
                w!("Ghyna Rust"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}
