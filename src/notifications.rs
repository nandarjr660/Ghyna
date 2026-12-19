//! Mirrors Windows toast notifications into the notch's Notif page.
//!
//! The official `UserNotificationListener` change event only fires for packaged
//! (MSIX) callers, so we poll the per-app notification registry for
//! `LastNotificationAddedTime` and only ask the listener for a fresh list when
//! that stamp moves, or every 30 s as a safety net. Entries leave the page on a
//! 60 s TTL in memory only; nothing is written to disk.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use rusqlite::{params, Connection};
use windows::core::{Interface, PCWSTR};
use windows::Foundation::Size;
use windows::Storage::Streams::IRandomAccessStreamReference;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Notifications::{
    INotificationActivationCallback, NOTIFICATION_USER_INPUT_DATA,
};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

use crate::media;
use crate::paths::data_dir;
use crate::settings;

/// How long a mirrored toast stays on the page (legacy `NOTIF_TTL`).
pub const NOTIF_TTL_MS: i64 = 60_000;
/// Maximum entries kept in memory (legacy `NOTIF_MAX`).
pub const NOTIF_MAX: usize = 8;

const SETTINGS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const WAKE: Duration = Duration::from_millis(200);
const FULL_SCAN: Duration = Duration::from_secs(30);
const REWALK: Duration = Duration::from_secs(10);

/// A single mirrored toast as the panel renders it.
#[derive(Clone, Debug)]
pub struct NotifEntry {
    pub id: Option<u32>,
    pub app: String,
    pub title: String,
    pub body: String,
    pub icon: Option<String>,
    pub photo: Option<String>,
    pub aumid: String,
    pub at_ms: i64,
}

/// Starts the background listener. Returns the channel new entries arrive on.
pub fn spawn_worker() -> Receiver<NotifEntry> {
    let (tx, rx) = channel();
    thread::Builder::new()
        .name("ghyna-notifications".into())
        .spawn(move || run(tx))
        .expect("spawn notification worker");
    rx
}

fn run(tx: std::sync::mpsc::Sender<NotifEntry>) {
    unsafe {
        // The listener is a free-threaded WinRT object; MTA keeps its async
        // operations pumping without a message loop.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let Ok(listener) = UserNotificationListener::Current() else {
        log("notifications: listener unavailable");
        return;
    };
    let unspecified = UserNotificationListenerAccessStatus::Unspecified;
    if listener.GetAccessStatus().unwrap_or(unspecified)
        != UserNotificationListenerAccessStatus::Allowed
    {
        // The request can only show its consent UI from an interactive
        // thread, so block here once at startup.
        let status = listener
            .RequestAccessAsync()
            .and_then(|op| op.join())
            .unwrap_or(unspecified);
        if status != UserNotificationListenerAccessStatus::Allowed {
            log("notifications: access denied");
            return;
        }
    }

    // Old toasts must not be re-emitted when we start.
    let mut seen: HashSet<u32> = list(&listener).iter().filter_map(|n| n.Id().ok()).collect();
    let mut logos: HashMap<String, Option<String>> = HashMap::new();
    let mut stamps = Stamps::new();
    let mut stamp = stamps.latest();
    let mut last_full = Instant::now();
    log("notifications: listening");

    loop {
        thread::sleep(WAKE);
        let now = stamps.latest();
        let woken = now != stamp;
        if !woken && last_full.elapsed() < FULL_SCAN {
            continue;
        }
        stamp = now;
        last_full = Instant::now();

        let mut fresh = new_ones(&listener, &mut seen);
        if woken && fresh.is_empty() {
            // The registry can lead the listener's list; give it a moment.
            thread::sleep(Duration::from_millis(120));
            fresh = new_ones(&listener, &mut seen);
        }
        if fresh.is_empty() {
            continue;
        }

        let config = settings::load();
        if !config.mirror_notifications {
            continue;
        }
        let allowed = config.notification_filter.then(|| {
            config
                .notification_apps
                .iter()
                .cloned()
                .collect::<HashSet<_>>()
        });

        // Bursts are capped at the four newest, emitted oldest first.
        for n in fresh.iter().rev().take(4).rev() {
            if let Some(entry) = describe(n, &mut logos, allowed.as_ref()) {
                if tx.send(entry).is_err() {
                    return;
                }
            }
        }
    }
}

fn list(listener: &UserNotificationListener) -> Vec<UserNotification> {
    listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|op| op.join())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

fn new_ones(listener: &UserNotificationListener, seen: &mut HashSet<u32>) -> Vec<UserNotification> {
    let current = list(listener);
    let fresh = current
        .iter()
        .filter(|n| n.Id().is_ok_and(|id| !seen.contains(&id)))
        .cloned()
        .collect();
    *seen = current.iter().filter_map(|n| n.Id().ok()).collect();
    fresh
}

/// Reads the newest `LastNotificationAddedTime` across the notification keys.
struct Stamps {
    keys: Vec<RegKey>,
    scanned: Instant,
}

impl Stamps {
    fn new() -> Self {
        let mut s = Self {
            keys: Vec::new(),
            scanned: Instant::now() - REWALK,
        };
        s.scan();
        s
    }

    fn scan(&mut self) {
        self.keys.clear();
        // `RegKey` owns its handle and is not cloneable, so remember where each
        // hit lives and reopen it by path.
        let mut hits = Vec::new();
        if let Ok(root) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(SETTINGS_KEY) {
            walk(&root, String::new(), 6, &mut hits);
        }
        for rel in hits {
            let path = if rel.is_empty() {
                SETTINGS_KEY.to_string()
            } else {
                format!("{SETTINGS_KEY}\\{rel}")
            };
            if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(path) {
                self.keys.push(key);
            }
        }
        self.scanned = Instant::now();
    }

    fn latest(&mut self) -> u64 {
        if self.scanned.elapsed() > REWALK {
            self.scan();
        }
        self.keys
            .iter()
            .filter_map(|k| k.get_value::<u64, _>("LastNotificationAddedTime").ok())
            .max()
            .unwrap_or(0)
    }
}

/// Desktop AUMIDs live in nested `{guid}\path\app.exe` keys, so walk a few
/// levels down and record the path of every key that actually records arrivals.
fn walk(key: &RegKey, rel: String, depth: u8, out: &mut Vec<String>) {
    if key.get_value::<u64, _>("LastNotificationAddedTime").is_ok() {
        out.push(rel.clone());
    }
    if depth == 0 {
        return;
    }
    for name in key.enum_keys().flatten() {
        let child = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}\\{name}")
        };
        if let Ok(sub) = key.open_subkey(&name) {
            walk(&sub, child, depth - 1, out);
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Turns one WinRT toast into the panel entry, applying the app filter and
/// caching the 64 px app logo per AUMID.
fn describe(
    n: &UserNotification,
    logos: &mut HashMap<String, Option<String>>,
    allowed: Option<&HashSet<String>>,
) -> Option<NotifEntry> {
    let info = n.AppInfo().ok()?;
    let aumid = info
        .AppUserModelId()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    if let Some(allowed) = allowed {
        if aumid.is_empty() || !allowed.contains(&aumid) {
            return None;
        }
    }
    let display = info.DisplayInfo().ok()?;
    let app = display
        .DisplayName()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();

    let template = KnownNotificationBindings::ToastGeneric().ok()?;
    let binding = n
        .Notification()
        .ok()?
        .Visual()
        .ok()?
        .GetBinding(&template)
        .ok()?;
    let texts: Vec<String> = binding
        .GetTextElements()
        .ok()?
        .into_iter()
        .filter_map(|t| t.Text().ok().map(|s| s.to_string_lossy()))
        .filter(|s| !s.trim().is_empty())
        .collect();
    let title = texts.first().cloned().unwrap_or_else(|| app.clone());
    let body = texts
        .get(1..)
        .map(|rest| rest.join(" · "))
        .unwrap_or_default();
    let (title, body) = localize_low_battery(title, body);

    let key = if aumid.is_empty() {
        app.clone()
    } else {
        aumid.clone()
    };
    let icon = logos
        .entry(key)
        .or_insert_with(|| {
            display
                .GetLogo(Size {
                    Width: 64.0,
                    Height: 64.0,
                })
                .ok()
                .and_then(|logo| logo.cast::<IRandomAccessStreamReference>().ok())
                .and_then(|logo| media::read_art(logo))
        })
        .clone();

    let id = n.Id().ok();
    let photo = id.and_then(toast_picture);

    Some(NotifEntry {
        id,
        app,
        title,
        body,
        icon,
        photo,
        aumid,
        at_ms: now_ms(),
    })
}

/// Battery toasts arrive in the OS language and read badly in the notch, so
/// they are reworded to the legacy Indonesian copy.
fn localize_low_battery(title: String, body: String) -> (String, String) {
    let lower = format!("{title} {body}").to_lowercase();
    let battery = ["battery", "batterij", "batterie"]
        .iter()
        .any(|w| lower.contains(w));
    let low = ["low", "running out", "remaining"]
        .iter()
        .any(|w| lower.contains(w));
    if !battery || !low {
        return (title, body);
    }
    let title = if title.to_lowercase().contains("battery") {
        "Baterai lemah".to_string()
    } else {
        title
    };
    if body.is_empty() {
        return (title, "Segera sambungkan pengisi daya.".to_string());
    }
    let body = body
        .replace(
            "Your battery is running low.",
            "Baterai perangkat hampir habis.",
        )
        .replace(
            "Your battery is running low",
            "Baterai perangkat hampir habis",
        )
        .replace("Battery is low.", "Baterai perangkat lemah.")
        .replace("Battery is low", "Baterai perangkat lemah")
        .replace("Plug in your PC.", "Sambungkan pengisi daya ke PC.")
        .replace("Plug in your PC", "Sambungkan pengisi daya ke PC");
    (title, body)
}

// --- Clicking a row -------------------------------------------------------

/// Re-activates the toast's app and drops it from the Action Center. Falls back
/// to opening the app by AUMID when the activator cannot be reached.
pub fn open_app(aumid: &str, id: Option<u32>) {
    if aumid.is_empty() || aumid.contains('"') || aumid.starts_with('-') {
        return;
    }
    let aumid = aumid.to_string();
    thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        match activate(&aumid, id) {
            Ok(()) => {
                if let Some(id) = id {
                    if let Ok(listener) = UserNotificationListener::Current() {
                        let _ = listener.RemoveNotification(id);
                    }
                }
            }
            Err(why) => {
                log(&format!(
                    "notification click fell back to opening the app: {why}"
                ));
                let _ = std::process::Command::new("explorer")
                    .arg(format!("shell:AppsFolder\\{aumid}"))
                    .spawn();
            }
        }
    });
}

fn activate(aumid: &str, id: Option<u32>) -> Result<(), String> {
    let Some(id) = id else {
        return Err("toast has no id".into());
    };
    let payload = toast_payload(id).ok_or("toast payload not in database")?;
    let xml = String::from_utf8_lossy(&payload).to_string();
    let toast = xml
        .find("<toast")
        .and_then(|s| xml[s..].find('>').map(|e| &xml[s..s + e + 1]))
        .ok_or("malformed toast xml")?;
    let launch = attr(toast, "launch").unwrap_or_default();

    if attr(toast, "activationType").as_deref() == Some("protocol") {
        if launch.contains(':') && !launch.starts_with('-') {
            let _ = std::process::Command::new("explorer").arg(&launch).spawn();
            return Ok(());
        }
        return Err("unsafe protocol launch".into());
    }

    let clsid = activator(aumid).ok_or("no toast activator registered")?;
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let callback: INotificationActivationCallback =
            CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER)
                .map_err(|e| format!("activator unavailable: {e}"))?;
        let wide: Vec<u16> = aumid.encode_utf16().chain(std::iter::once(0)).collect();
        let args: Vec<u16> = launch.encode_utf16().chain(std::iter::once(0)).collect();
        callback
            .Activate(
                PCWSTR(wide.as_ptr()),
                PCWSTR(args.as_ptr()),
                &[] as &[NOTIFICATION_USER_INPUT_DATA],
            )
            .map_err(|e| format!("activation failed: {e}"))?;
    }
    Ok(())
}

/// The CLSID the app registered for toast activation: either an explicit
/// `CustomActivator`, or the one declared in its package manifest.
fn activator(aumid: &str) -> Option<windows::core::GUID> {
    use windows::core::GUID;

    let classes = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Classes")
        .ok()?;
    if let Ok(key) = classes.open_subkey(format!("AppUserModelId\\{aumid}")) {
        if let Ok(text) = key.get_value::<String, _>("CustomActivator") {
            return GUID::try_from(text.trim_matches(|c| c == '{' || c == '}')).ok();
        }
    }

    // Packaged apps derive their identity from `{name}_{version}_{publisher}`.
    let base = aumid.split('!').next().unwrap_or(aumid);
    let (name, publisher) = base.rsplit_once('_')?;
    let repo = classes.open_subkey(
        "Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\Repository\\Packages",
    ).ok()?;
    for key in repo.enum_keys().flatten() {
        if !(key.starts_with(&format!("{name}_")) && key.ends_with(&format!("_{publisher}"))) {
            continue;
        }
        let Ok(full) = repo.get_value::<String, _>(format!("{key}\\PackageRootFolder")) else {
            continue;
        };
        let manifest = PathBuf::from(&full).join("AppxManifest.xml");
        let Ok(text) = std::fs::read_to_string(&manifest) else {
            continue;
        };
        if let Some(text) = attr(&text, "ToastActivatorCLSID") {
            return GUID::try_from(text.trim_matches(|c| c == '{' || c == '}')).ok();
        }
    }
    None
}

// --- The toast database (read-only) ---------------------------------------

fn notification_db() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("Microsoft\\Windows\\Notifications\\wpndatabase.db"))
        .filter(|p| p.exists())
}

fn open_db(immutable: bool) -> Option<Connection> {
    let db = notification_db()?;
    let direct = Connection::open_with_flags(
        &db,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    );
    match direct {
        Ok(c) => Some(c),
        Err(_) => Connection::open_with_flags(
            sqlite_uri(&db, immutable),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
        )
        .ok(),
    }
}

fn sqlite_uri(path: &Path, immutable: bool) -> String {
    let mut out = String::from("file:///");
    for ch in path.to_string_lossy().chars() {
        match ch {
            '\\' => out.push('/'),
            '%' | '#' | '?' | ' ' => out.push_str(&format!("%{:02X}", ch as u32)),
            _ => out.push(ch),
        }
    }
    if immutable {
        out.push_str("?immutable=1");
    }
    out
}

fn toast_payload(id: u32) -> Option<Vec<u8>> {
    let db = open_db(false)?;
    let mut stmt = db
        .prepare(
            "select Payload from Notification where Id = ?1 and Type = 'toast' \
             order by ArrivalTime desc limit 1",
        )
        .ok()?;
    let mut rows = stmt.query(params![id]).ok()?;
    let row = rows.next().ok()??;
    row.get(0).ok()
}

/// Picks the most prominent `<image>` in the toast: the app logo override wins,
/// then the hero image, then anything else.
fn picture_from_xml(xml: &str) -> Option<String> {
    let flat = xml.replace(['\n', '\t'], " ");
    let mut best: Option<(u8, String)> = None;
    let mut rest = flat.as_str();
    while let Some(s) = rest.find("<image") {
        let Some(e) = rest[s..].find('>') else { break };
        let tag = &rest[s..s + e + 1];
        rest = &rest[s + e + 1..];
        if let Some(src) = attr(tag, "src") {
            if src.is_empty() {
                continue;
            }
            let score = match attr(tag, "placement").as_deref() {
                Some("appLogoOverride") => 3,
                Some("hero") => 2,
                _ => 1,
            };
            let better = match &best {
                None => true,
                Some((seen, _)) => score > *seen,
            };
            if better {
                best = Some((score, src));
            }
        }
    }
    best.map(|(_, src)| src)
}

fn picture_path(src: &str) -> Option<PathBuf> {
    let raw = src
        .trim()
        .trim_start_matches("file://")
        .trim_start_matches("file:");
    // `file:///C:/x` leaves `/C:/x`; drop the slashes so the drive letter wins.
    let decoded = percent_decode(raw.trim_start_matches('/'));
    if decoded.contains(':') {
        Some(PathBuf::from(decoded.replace('/', "\\")))
    } else {
        None
    }
}

/// Inline `data:` and remote images pass through untouched; local files are
/// read (and sniffed) before they are handed to the renderer.
fn read_picture(src: &str) -> Option<String> {
    if src.starts_with("data:image/") {
        return (src.len() <= 6 * 1024 * 1024).then(|| src.to_string());
    }
    if src.starts_with("http://") || src.starts_with("https://") {
        return Some(src.to_string());
    }
    let path = picture_path(src)?;
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > 4 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    let mime = image_mime(&bytes)?;
    Some(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    ))
}

fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', b'7', b'a', ..] | [b'G', b'I', b'F', b'8', b'9', b'a', ..] => {
            Some("image/gif")
        }
        [b'R', b'I', b'F', b'F', .., b'W', b'E', b'B', b'P'] => Some("image/webp"),
        [b'B', b'M', ..] => Some("image/bmp"),
        [0, 0, 1, 0, ..] => Some("image/x-icon"),
        _ => None,
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The database lags the listener by a moment, so try twice before giving up
/// on the toast's hero image.
fn toast_picture(id: u32) -> Option<String> {
    for attempt in 0..2 {
        if let Some(src) = toast_payload(id)
            .and_then(|payload| picture_from_xml(&String::from_utf8_lossy(&payload)))
            .and_then(|src| read_picture(&src))
        {
            return Some(src);
        }
        if attempt == 0 {
            thread::sleep(Duration::from_millis(100));
        }
    }
    None
}

/// Reads ` name="value"` out of an XML tag or document, decoding the five
/// predefined entities.
fn attr(xml: &str, name: &str) -> Option<String> {
    let needle = format!(" {name}=\"");
    let start = xml.find(&needle)? + needle.len();
    let end = xml[start..].find('"')? + start;
    Some(
        xml[start..end]
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"),
    )
}

/// App names for the settings checklist: registry AUMIDs first, then whatever
/// the listener can display.
pub fn notification_apps() -> Vec<String> {
    let mut found: HashSet<String> = HashSet::new();
    if let Ok(root) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(SETTINGS_KEY) {
        let mut hits = Vec::new();
        walk(&root, String::new(), 6, &mut hits);
        for rel in hits {
            // The last path segment is the AUMID (or the exe under a guid key).
            let Some(aumid) = rel.rsplit('\\').next().filter(|s| !s.is_empty()) else {
                continue;
            };
            if let Some(name) = registry_name(aumid) {
                found.insert(name);
            }
        }
    }
    if let Ok(listener) = UserNotificationListener::Current() {
        for n in list(&listener) {
            if let Ok(name) = n
                .AppInfo()
                .and_then(|info| info.DisplayInfo())
                .and_then(|display| display.DisplayName())
            {
                let name = name.to_string_lossy();
                if !name.trim().is_empty() && !name.starts_with('@') {
                    found.insert(name);
                }
            }
        }
    }
    let mut names: Vec<String> = found.into_iter().collect();
    names.sort_by_key(|s| s.to_lowercase());
    names
}

/// The display name Windows stores for an AUMID, skipping resource indirections.
fn registry_name(aumid: &str) -> Option<String> {
    if aumid.is_empty() || aumid.contains('\\') {
        return None;
    }
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(format!("Software\\Classes\\AppUserModelId\\{aumid}"))
        .ok()?;
    let name = key.get_value::<String, _>("DisplayName").ok()?;
    let name = name.trim().to_string();
    (!name.is_empty() && !name.starts_with('@')).then_some(name)
}

/// Opens the Focus-assist / notification settings page.
pub fn open_dnd_settings() {
    let _ = std::process::Command::new("explorer")
        .arg("ms-settings:notifications")
        .spawn();
}

fn log(msg: &str) {
    let path = data_dir().join("ghyna.log");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let stamp = now_ms();
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "[{stamp}] {msg}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_prefers_the_app_override() {
        let xml = r#"<toast><visual><binding><image src="a.png"/><image src="b.png" placement="appLogoOverride"/></binding></visual></toast>"#;
        assert_eq!(picture_from_xml(xml).as_deref(), Some("b.png"));
    }

    #[test]
    fn picture_ignores_an_image_without_src() {
        let xml = r#"<toast><image placement="appLogoOverride"/><image src="c.png"/></toast>"#;
        assert_eq!(picture_from_xml(xml).as_deref(), Some("c.png"));
    }

    #[test]
    fn decodes_a_file_url_into_a_windows_path() {
        assert_eq!(
            picture_path("file:///C:/Users/a%20b/icon.png").as_deref(),
            Some(Path::new("C:\\Users\\a b\\icon.png"))
        );
    }

    #[test]
    fn detects_images_by_magic_bytes() {
        assert_eq!(image_mime(b"\x89PNG\r\n\x1a\n"), Some("image/png"));
        assert_eq!(image_mime(b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
        assert_eq!(image_mime(b"BM\0\0"), Some("image/bmp"));
        assert_eq!(image_mime(b"nope"), None);
    }

    #[test]
    fn battery_copy_is_localised() {
        let (t, b) = localize_low_battery(
            "Battery low".into(),
            "Your battery is running low. Plug in your PC.".into(),
        );
        assert_eq!(t, "Baterai lemah");
        assert!(b.contains("hampir habis"));
        assert!(b.contains("Sambungkan pengisi daya ke PC."));
    }

    #[test]
    fn unrelated_toasts_are_left_alone() {
        let (t, b) = localize_low_battery("Build finished".into(), "All checks passed".into());
        assert_eq!(t, "Build finished");
        assert_eq!(b, "All checks passed");
    }
}
