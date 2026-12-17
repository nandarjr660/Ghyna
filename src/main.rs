//! Ghyna Rust — native Windows notch, legacy shell P1.
//!
//! Rest clock, interactive gradient eyes, charging cues and the 400x132
//! clock/calendar page ported 1:1 from Ghyna 1.1.15. No old Ghyna install,
//! data, or settings are touched here.

#![windows_subsystem = "windows"]

mod geometry;
mod render;

use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::{Datelike, Duration as ChronoDuration, Local};
use geometry::NotchSize;
use ghyna_rust::media::{self, MediaCommand, NowPlaying};
use ghyna_rust::settings;
use ghyna_rust::weather::{self, Weather};
use render::{log_line, ClockScene, DayCell, Renderer, RestKind, RestScene, Scene};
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
    RegisterClassExW, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage,
    CREATESTRUCTW, HCURSOR, HICON, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW, MB_ICONERROR,
    MB_OK, MSG, SM_CXSCREEN, SWP_NOACTIVATE, SW_SHOWNOACTIVATE, WM_DESTROY, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_ERASEBKGND, WM_HOTKEY, WM_LBUTTONDOWN, WM_NCCREATE, WM_NCDESTROY,
    WM_NCHITTEST, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const TIMER_ID: usize = 1;
const HOTKEY_QUIT: i32 = 1;
const HOTKEY_PANEL: i32 = 2;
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

        let mut app = Self {
            hwnd,
            renderer,
            init_error,
            render_error: None,
            size: geometry::IDLE,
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
            dirty: true,
        };
        app.refresh_clock();
        app.refresh_power();
        let (media_tx, media_rx) = media::spawn_worker();
        app.media_tx = Some(media_tx);
        app.media_rx = Some(media_rx);
        app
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
        self.resize_to_state();
    }

    fn resize_to_state(&mut self) {
        let new_size = if self.panel_open {
            geometry::PANEL
        } else if self.charging {
            geometry::CHARGING
        } else {
            geometry::IDLE
        };
        if new_size.outer_w() != self.size.outer_w() || new_size.height != self.size.height {
            self.size = new_size;
            self.dirty = true;
        }
        self.apply_layout(false);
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
            self.set_panel(true, false);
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

        if self.refresh_clock() {
            self.dirty = true;
        }
        if self.refresh_power() {
            self.dirty = true;
            if !self.panel_open {
                self.resize_to_state();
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
                }
            }
            if disconnected {
                self.media_rx = None;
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
        if self.panel_open {
            Scene::Clock(ClockScene {
                time: self.time_text.clone(),
                month: self.month_text.clone(),
                year: self.year_text.clone(),
                days: self.week_days,
                agenda: String::from("Tidak ada tugas atau agenda hari ini"),
                pct: self.pct,
                charging: self.charging,
                weather: self.weather.clone(),
            })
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
    app.resize_to_state();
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
        SetTimer(Some(hwnd), TIMER_ID, 33, None);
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
