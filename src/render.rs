//! Native Direct2D + DirectComposition renderer for the Ghyna Rust notch.
//!
//! P1 legacy shell: green-to-black notch with concave ears, rest clock and
//! gradient eyes, plus the 400x132 clock/calendar page. Everything is drawn
//! in DIPs; the composition surface is physical pixels.

use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::ManuallyDrop;

use crate::geometry::{self, NotchSize};
use base64::Engine as _;
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateDevice, ID2D1Bitmap1, D2D1_BITMAP_BRUSH_PROPERTIES1, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_BUFFER_PRECISION_8BPC_UNORM,
    D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED, D2D1_COLOR_SPACE_SRGB,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_INTERPOLATION_MODE_LINEAR, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Brush, ID2D1Device, ID2D1DeviceContext, ID2D1Factory, ID2D1Geometry, ID2D1GeometrySink,
    ID2D1LinearGradientBrush, ID2D1RadialGradientBrush, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionSurface, IDCompositionTarget,
    IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory5, IDWriteFactory6, IDWriteFontCollection,
    IDWriteFontCollection1, IDWriteInMemoryFontFileLoader, IDWriteTextFormat,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE, DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM,
};
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory2, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};

use ghyna_rust::weather::Weather;

const FRAUNCES: &[u8] = include_bytes!("../assets/fonts/Fraunces.ttf");
const HANKEN: &[u8] = include_bytes!("../assets/fonts/HankenGrotesk.ttf");

/// Appends a diagnostic line to `%LOCALAPPDATA%\GhynaRust\ghyna.log`.
pub fn log_line(msg: &str) {
    use std::io::Write as _;
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let dir = std::path::PathBuf::from(base).join("GhynaRust");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("ghyna.log"))
    {
        let _ = writeln!(file, "[{stamp}] {msg}");
    }
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

// Design tokens (design.md section 5.1).
fn c_transparent() -> D2D1_COLOR_F {
    rgba(0, 0, 0, 0.0)
}
fn c_shell() -> D2D1_COLOR_F {
    rgba(0x0B, 0x0A, 0x09, 1.0)
}
fn c_shell_deep() -> D2D1_COLOR_F {
    rgba(0x05, 0x05, 0x05, 1.0)
}
fn c_ink() -> D2D1_COLOR_F {
    rgba(0xF5, 0xE9, 0xD7, 1.0)
}
fn c_ink2() -> D2D1_COLOR_F {
    rgba(0xF5, 0xE9, 0xD7, 0.72)
}
fn c_ink3() -> D2D1_COLOR_F {
    rgba(0xF5, 0xE9, 0xD7, 0.56)
}
fn c_line() -> D2D1_COLOR_F {
    rgba(0xF5, 0xE9, 0xD7, 0.14)
}
fn c_brass() -> D2D1_COLOR_F {
    rgba(0xE6, 0xB4, 0x6A, 0.38)
}
fn c_accent() -> D2D1_COLOR_F {
    rgba(0xE0, 0x7A, 0x52, 1.0)
}
fn c_honey() -> D2D1_COLOR_F {
    rgba(0xE9, 0xB4, 0x5F, 1.0)
}
fn c_moss() -> D2D1_COLOR_F {
    rgba(0x9D, 0xB0, 0x8B, 1.0)
}
fn c_danger() -> D2D1_COLOR_F {
    rgba(0xE0, 0x8A, 0x7E, 1.0)
}
fn c_espresso() -> D2D1_COLOR_F {
    rgba(0x24, 0x1A, 0x16, 1.0)
}

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

fn set_color(brush: &ID2D1SolidColorBrush, color: &D2D1_COLOR_F) {
    unsafe {
        brush.SetColor(color as *const D2D1_COLOR_F);
    }
}

fn draw_text(
    ctx: &ID2D1DeviceContext,
    brush: &ID2D1SolidColorBrush,
    text: &str,
    format: &IDWriteTextFormat,
    bounds: D2D_RECT_F,
) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return;
    }
    unsafe {
        ctx.DrawText(
            &wide,
            format,
            &bounds,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

/// Like `draw_text`, but lets Direct2D paint colour emoji glyphs (weather icons).
fn draw_emoji(
    ctx: &ID2D1DeviceContext,
    brush: &ID2D1SolidColorBrush,
    text: &str,
    format: &IDWriteTextFormat,
    bounds: D2D_RECT_F,
) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return;
    }
    unsafe {
        ctx.DrawText(
            &wide,
            format,
            &bounds,
            brush,
            D2D1_DRAW_TEXT_OPTIONS(
                D2D1_DRAW_TEXT_OPTIONS_CLIP.0 | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT.0,
            ),
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

fn build_path(factory: &ID2D1Factory, size: &NotchSize) -> Result<ID2D1Geometry> {
    let geometry1 = unsafe { factory.CreatePathGeometry() }?;
    let sink: ID2D1GeometrySink = unsafe { geometry1.Open() }?;
    let points = geometry::outline(size);
    if let Some(first) = points.first() {
        unsafe {
            sink.BeginFigure(Vector2::new(first.0, first.1), D2D1_FIGURE_BEGIN_FILLED);
            for p in points.iter().skip(1) {
                sink.AddLine(Vector2::new(p.0, p.1));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
        }
    }
    let geometry: ID2D1Geometry = geometry1.cast()?;
    Ok(geometry)
}

#[allow(clippy::too_many_arguments)]
fn make_format(
    factory: &IDWriteFactory5,
    collection: &IDWriteFontCollection1,
    family: PCWSTR,
    weight: i32,
    style: DWRITE_FONT_STYLE,
    size: f32,
    align: DWRITE_TEXT_ALIGNMENT,
    valign: DWRITE_PARAGRAPH_ALIGNMENT,
) -> Result<IDWriteTextFormat> {
    let format = unsafe {
        factory.CreateTextFormat(
            family,
            collection,
            DWRITE_FONT_WEIGHT(weight),
            style,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("id-ID"),
        )
    }?;
    unsafe {
        let _ = format.SetTextAlignment(align);
        let _ = format.SetParagraphAlignment(valign);
        let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
    }
    Ok(format)
}

#[allow(clippy::too_many_arguments)]
fn make_system_format(
    factory: &IDWriteFactory5,
    family: PCWSTR,
    weight: i32,
    style: DWRITE_FONT_STYLE,
    size: f32,
    align: DWRITE_TEXT_ALIGNMENT,
    valign: DWRITE_PARAGRAPH_ALIGNMENT,
) -> Result<IDWriteTextFormat> {
    let format = unsafe {
        factory.CreateTextFormat(
            family,
            None::<&IDWriteFontCollection>,
            DWRITE_FONT_WEIGHT(weight),
            style,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("id-ID"),
        )
    }?;
    unsafe {
        let _ = format.SetTextAlignment(align);
        let _ = format.SetParagraphAlignment(valign);
        let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
    }
    Ok(format)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PageKind {
    #[default]
    Todo,
    Water,
    Pomodoro,
    Shelf,
    Notif,
}

#[derive(Clone, Default)]
pub struct TodoRow {
    pub text: String,
    pub time: String,
    pub done: bool,
}

#[derive(Clone, Default)]
pub struct WaterCard {
    pub today_ml: u32,
    pub goal_ml: u32,
    pub glass_ml: u32,
    pub pct: u32,
    pub enabled: bool,
    pub status: String,
    pub hours: Vec<(u32, u32)>,
    pub current_hour: u32,
}

#[derive(Clone, Default)]
pub struct PomoCard {
    pub break_phase: bool,
    pub running: bool,
    pub time: String,
    pub progress: f32,
}

#[derive(Clone, Default)]
pub struct ShelfCard {
    pub name: String,
    pub dir: bool,
}

#[derive(Clone, Default)]
pub struct ClipRow {
    pub preview: String,
    pub image: bool,
}

#[derive(Clone, Default)]
pub struct NotifRow {
    pub app: String,
    pub title: String,
    pub body: String,
    /// Remaining share of the 60 s TTL, driving the bottom life bar.
    pub life: f32,
    /// `photo` (preferred) or `icon` data URL painted into the 24 px face.
    pub face: Option<String>,
}

#[derive(Clone, Default)]
pub struct PageScene {
    pub kind: PageKind,
    pub index: usize,
    pub count: usize,
    pub tasks: Vec<TodoRow>,
    pub agenda: Vec<(String, String)>,
    pub water: WaterCard,
    pub pomo: PomoCard,
    pub shelf: Vec<ShelfCard>,
    pub clips: Vec<ClipRow>,
    pub shelf_tab: u8,
    pub notifs: Vec<NotifRow>,
}

pub struct RestScene {
    pub time: String,
    pub pct: Option<u32>,
    pub charging: bool,
    pub kind: RestKind,
    pub weather: Option<Weather>,
}

pub enum RestKind {
    Clock,
    Eyes {
        look: (f32, f32),
        near: f32,
        closed: f32,
        sleeping: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DayCell {
    pub day: u32,
    pub today: bool,
    pub in_month: bool,
}

pub struct ClockScene {
    pub time: String,
    pub month: String,
    pub year: String,
    pub days: [DayCell; 7],
    pub agenda: String,
    pub pct: Option<u32>,
    pub charging: bool,
    pub weather: Option<Weather>,
}

pub enum Scene {
    Rest(RestScene),
    Clock(ClockScene),
    Page(PageScene),
}

pub struct Renderer {
    dcomp: IDCompositionDevice,
    visual: IDCompositionVisual,
    #[allow(dead_code)]
    target: IDCompositionTarget,
    #[allow(dead_code)]
    d3d: windows::Win32::Graphics::Direct3D11::ID3D11Device,
    #[allow(dead_code)]
    dxgi: IDXGIDevice,
    #[allow(dead_code)]
    d2d: ID2D1Device,
    dwrite: IDWriteFactory5,
    #[allow(dead_code)]
    loader: IDWriteInMemoryFontFileLoader,
    #[allow(dead_code)]
    collection: IDWriteFontCollection1,
    factory: ID2D1Factory,
    path: ID2D1Geometry,
    surface: IDCompositionSurface,
    /// Physical pixels the surface was allocated for; a surface that is big
    /// enough is reused so the size animation does not realloc every frame.
    surface_pw: u32,
    surface_ph: u32,
    size: NotchSize,
    dpi: f32,

    fmt_rest_time: IDWriteTextFormat,
    fmt_rest_pct: IDWriteTextFormat,
    fmt_rest_pct_left: IDWriteTextFormat,
    fmt_charge_time: IDWriteTextFormat,
    fmt_charge_pct: IDWriteTextFormat,
    fmt_clock_time: IDWriteTextFormat,
    fmt_month: IDWriteTextFormat,
    fmt_year: IDWriteTextFormat,
    fmt_day: IDWriteTextFormat,
    fmt_today: IDWriteTextFormat,
    fmt_agenda: IDWriteTextFormat,
    fmt_mono: IDWriteTextFormat,
    fmt_item: IDWriteTextFormat,
    fmt_detail: IDWriteTextFormat,
    fmt_bell: IDWriteTextFormat,
    fmt_weather_icon: IDWriteTextFormat,
    fmt_weather_temp: IDWriteTextFormat,
    fmt_weather_sun: IDWriteTextFormat,
    fmt_weather_clock_temp: IDWriteTextFormat,
    fmt_weather_desc: IDWriteTextFormat,
    fmt_weather_loc: IDWriteTextFormat,

    /// WIC factory for decoding notification face data URLs (needs COM).
    wic: Option<IWICImagingFactory>,
    /// Decoded face bitmaps keyed by data URL; `None` = decode failed.
    faces: RefCell<HashMap<String, Option<ID2D1Bitmap1>>>,
}

macro_rules! step {
    ($label:expr, $expr:expr) => {
        match $expr {
            Ok(value) => value,
            Err(error) => return Err(format!("{}: {:?}", $label, error)),
        }
    };
}

impl Renderer {
    /// Builds the native pipeline. Errors name the failing step and carry the
    /// original HRESULT so the startup dialog can report it honestly.
    pub fn new(hwnd: HWND, size: NotchSize, dpi: f32) -> std::result::Result<Self, String> {
        unsafe {
            let mut d3d_device: Option<windows::Win32::Graphics::Direct3D11::ID3D11Device> = None;
            step!(
                "D3D11CreateDevice",
                D3D11CreateDevice(
                    None::<&windows::Win32::Graphics::Dxgi::IDXGIAdapter>,
                    D3D_DRIVER_TYPE_HARDWARE,
                    windows::Win32::Foundation::HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d3d_device),
                    None,
                    None,
                )
            );
            let d3d = d3d_device.expect("D3D11 device");
            let dxgi: IDXGIDevice = step!("ID3D11Device::cast<IDXGIDevice>", d3d.cast());

            let dcomp: IDCompositionDevice =
                step!("DCompositionCreateDevice", DCompositionCreateDevice(&dxgi));
            let target = step!(
                "IDCompositionDevice::CreateTargetForHwnd",
                dcomp.CreateTargetForHwnd(hwnd, true)
            );
            let visual = step!("IDCompositionDevice::CreateVisual", dcomp.CreateVisual());
            step!("IDCompositionTarget::SetRoot", target.SetRoot(&visual));

            let d2d: ID2D1Device = step!("D2D1CreateDevice", D2D1CreateDevice(&dxgi, None));
            // Warm-up call; contexts are obtained per BeginDraw.
            step!(
                "ID2D1Device::CreateDeviceContext (warm-up)",
                d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
            );
            let factory: ID2D1Factory = step!("ID2D1Device::GetFactory", d2d.GetFactory());

            // DirectWrite with in-memory bundled fonts (design.md section 6.1).
            let dwrite: IDWriteFactory5 = step!(
                "DWriteCreateFactory(IDWriteFactory5)",
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
            );
            let loader = step!(
                "IDWriteFactory5::CreateInMemoryFontFileLoader",
                dwrite.CreateInMemoryFontFileLoader()
            );
            step!(
                "IDWriteFactory::RegisterFontFileLoader",
                dwrite.RegisterFontFileLoader(&loader)
            );

            let builder = step!(
                "IDWriteFactory5::CreateFontSetBuilder",
                dwrite.CreateFontSetBuilder()
            );
            let fraunces = step!(
                "CreateInMemoryFontFileReference(Fraunces)",
                loader.CreateInMemoryFontFileReference(
                    &dwrite,
                    FRAUNCES.as_ptr() as *const core::ffi::c_void,
                    FRAUNCES.len() as u32,
                    None::<&windows::core::IUnknown>,
                )
            );
            let hanken = step!(
                "CreateInMemoryFontFileReference(Hanken Grotesk)",
                loader.CreateInMemoryFontFileReference(
                    &dwrite,
                    HANKEN.as_ptr() as *const core::ffi::c_void,
                    HANKEN.len() as u32,
                    None::<&windows::core::IUnknown>,
                )
            );
            step!(
                "IDWriteFontSetBuilder1::AddFontFile(Fraunces)",
                builder.AddFontFile(&fraunces)
            );
            step!(
                "IDWriteFontSetBuilder1::AddFontFile(Hanken Grotesk)",
                builder.AddFontFile(&hanken)
            );
            let font_set = step!(
                "IDWriteFontSetBuilder::CreateFontSet",
                builder.CreateFontSet()
            );
            let factory6: IDWriteFactory6 =
                step!("IDWriteFactory5::cast<IDWriteFactory6>", dwrite.cast());
            let collection2 = step!(
                "IDWriteFactory6::CreateFontCollectionFromFontSet(TYPOGRAPHIC)",
                factory6.CreateFontCollectionFromFontSet(
                    &font_set,
                    DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC
                )
            );
            let collection: IDWriteFontCollection1 = step!(
                "IDWriteFontCollection2::cast<IDWriteFontCollection1>",
                collection2.cast()
            );

            // Verify the custom collection actually exposes both bundled
            // families before asking DirectWrite to build a text format.
            let family_count = collection.GetFontFamilyCount();
            let family_names = (0..family_count)
                .map(|i| {
                    collection
                        .GetFontFamily(i)
                        .and_then(|family| family.GetFamilyNames())
                        .and_then(|names| {
                            let len = names.GetStringLength(0)? as usize;
                            let mut buffer = vec![0u16; len + 1];
                            names.GetString(0, &mut buffer)?;
                            Ok(String::from_utf16_lossy(&buffer[..len]))
                        })
                        .unwrap_or_else(|error| format!("<family {i}: {error}>"))
                })
                .collect::<Vec<_>>();
            if family_count != 2 {
                return Err(format!(
                    "Font collection diagnostics: GetFontFamilyCount() = {family_count}, expected 2; names: {family_names:?}"
                ));
            }
            let mut index = 0u32;
            let mut exists = windows::core::BOOL(0);
            step!(
                "FindFamilyName(Fraunces)",
                collection.FindFamilyName(w!("Fraunces"), &mut index, &mut exists)
            );
            if !exists.as_bool() {
                return Err(format!(
                    "Font collection diagnostics: family 'Fraunces' not found; names: {family_names:?}"
                ));
            }
            let mut index = 0u32;
            let mut exists = windows::core::BOOL(0);
            step!(
                "FindFamilyName(Hanken Grotesk)",
                collection.FindFamilyName(w!("Hanken Grotesk"), &mut index, &mut exists)
            );
            if !exists.as_bool() {
                return Err(format!(
                    "Font collection diagnostics: family 'Hanken Grotesk' not found; names: {family_names:?}"
                ));
            }

            let fmt_rest_time = step!(
                "CreateTextFormat(Segoe UI 14 700)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    700,
                    DWRITE_FONT_STYLE_NORMAL,
                    14.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_rest_pct = step!(
                "CreateTextFormat(Segoe UI 11 600 right)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    600,
                    DWRITE_FONT_STYLE_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_rest_pct_left = step!(
                "CreateTextFormat(Segoe UI 11 600 left)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    600,
                    DWRITE_FONT_STYLE_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_charge_time = step!(
                "CreateTextFormat(Segoe UI 15 700)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    700,
                    DWRITE_FONT_STYLE_NORMAL,
                    15.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_charge_pct = step!(
                "CreateTextFormat(Segoe UI 12 800 left)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    800,
                    DWRITE_FONT_STYLE_NORMAL,
                    12.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_clock_time = step!(
                "CreateTextFormat(Segoe UI 34 750)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    750,
                    DWRITE_FONT_STYLE_NORMAL,
                    34.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_month = step!(
                "CreateTextFormat(Segoe UI 14 500)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    500,
                    DWRITE_FONT_STYLE_NORMAL,
                    14.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_year = step!(
                "CreateTextFormat(Segoe UI 14 750 right)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    750,
                    DWRITE_FONT_STYLE_NORMAL,
                    14.0,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_day = step!(
                "CreateTextFormat(Consolas 11 400)",
                make_system_format(
                    &dwrite,
                    w!("Consolas"),
                    400,
                    DWRITE_FONT_STYLE_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_today = step!(
                "CreateTextFormat(Consolas 11 800)",
                make_system_format(
                    &dwrite,
                    w!("Consolas"),
                    800,
                    DWRITE_FONT_STYLE_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_agenda = step!(
                "CreateTextFormat(Segoe UI 10.5 500)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    500,
                    DWRITE_FONT_STYLE_NORMAL,
                    10.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );

            let fmt_mono = step!(
                "CreateTextFormat(Consolas 8.5 400)",
                make_system_format(
                    &dwrite,
                    w!("Consolas"),
                    400,
                    DWRITE_FONT_STYLE_NORMAL,
                    8.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_item = step!(
                "CreateTextFormat(Segoe UI 11 600)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    600,
                    DWRITE_FONT_STYLE_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_detail = step!(
                "CreateTextFormat(Segoe UI 9.5 400)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    400,
                    DWRITE_FONT_STYLE_NORMAL,
                    9.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );

            // Segoe MDL2's outlined bell stands in for the legacy 18px stroke SVG.
            let fmt_bell = step!(
                "CreateTextFormat(Segoe MDL2 Assets 18)",
                make_system_format(
                    &dwrite,
                    w!("Segoe MDL2 Assets"),
                    400,
                    DWRITE_FONT_STYLE_NORMAL,
                    18.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );

            let fmt_weather_icon = step!(
                "CreateTextFormat(Segoe UI Emoji 10)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI Emoji"),
                    400,
                    DWRITE_FONT_STYLE_NORMAL,
                    10.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_weather_temp = step!(
                "CreateTextFormat(Segoe UI 11 600 left)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    600,
                    DWRITE_FONT_STYLE_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_weather_sun = step!(
                "CreateTextFormat(Segoe UI Emoji 24)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI Emoji"),
                    400,
                    DWRITE_FONT_STYLE_NORMAL,
                    24.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_weather_clock_temp = step!(
                "CreateTextFormat(Segoe UI 17 700)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    700,
                    DWRITE_FONT_STYLE_NORMAL,
                    17.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_weather_desc = step!(
                "CreateTextFormat(Segoe UI 10.5 400)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    400,
                    DWRITE_FONT_STYLE_NORMAL,
                    10.5,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_weather_loc = step!(
                "CreateTextFormat(Segoe UI 11 400)",
                make_system_format(
                    &dwrite,
                    w!("Segoe UI"),
                    400,
                    DWRITE_FONT_STYLE_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );

            let path = step!("CreatePathGeometry", build_path(&factory, &size));
            let scale = dpi / 96.0;
            let pw = ((size.outer_w() * scale).round() as i32).max(1) as u32;
            let ph = ((size.height * scale).round() as i32).max(1) as u32;
            let surface = step!(
                "IDCompositionDevice::CreateSurface",
                dcomp.CreateSurface(
                    pw,
                    ph,
                    DXGI_FORMAT(DXGI_FORMAT_B8G8R8A8_UNORM.0),
                    DXGI_ALPHA_MODE(DXGI_ALPHA_MODE_PREMULTIPLIED.0),
                )
            );
            step!(
                "IDCompositionVisual::SetContent",
                visual.SetContent(&surface)
            );
            step!("IDCompositionDevice::Commit", dcomp.Commit());

            // COM for the WIC face decoder; the render thread usually has no
            // apartment yet, and a mode clash is harmless here.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let wic: Option<IWICImagingFactory> =
                CoCreateInstance(&CLSID_WICImagingFactory2, None, CLSCTX_INPROC_SERVER).ok();
            log_line(if wic.is_some() {
                "renderer: wic ready"
            } else {
                "renderer: wic unavailable"
            });

            Ok(Self {
                dcomp,
                visual,
                target,
                d3d,
                dxgi,
                d2d,
                dwrite,
                loader,
                collection,
                factory,
                path,
                surface,
                surface_pw: pw,
                surface_ph: ph,
                size,
                dpi,
                fmt_rest_time,
                fmt_rest_pct,
                fmt_rest_pct_left,
                fmt_charge_time,
                fmt_charge_pct,
                fmt_clock_time,
                fmt_month,
                fmt_year,
                fmt_day,
                fmt_today,
                fmt_agenda,
                fmt_mono,
                fmt_item,
                fmt_detail,
                fmt_bell,
                fmt_weather_icon,
                fmt_weather_temp,
                fmt_weather_sun,
                fmt_weather_clock_temp,
                fmt_weather_desc,
                fmt_weather_loc,
                wic,
                faces: RefCell::new(HashMap::new()),
            })
        }
    }

    /// Decoded face for `url`, cached per data URL (negative results too).
    fn face_bitmap(&self, ctx: &ID2D1DeviceContext, url: &str) -> Option<ID2D1Bitmap1> {
        if let Some(hit) = self.faces.borrow().get(url) {
            return hit.clone();
        }
        // Only inline data reaches the renderer; the worker already turns
        // local files into data URLs, so remote URLs fall back to the bell.
        let decoded = url
            .starts_with("data:")
            .then(|| self.decode_face(ctx, url))
            .flatten();
        self.faces
            .borrow_mut()
            .insert(url.to_string(), decoded.clone());
        decoded
    }

    /// WIC decode of a `data:*;base64,` face into a premultiplied D2D bitmap.
    fn decode_face(&self, ctx: &ID2D1DeviceContext, url: &str) -> Option<ID2D1Bitmap1> {
        match self.try_decode_face(ctx, url) {
            Ok(bitmap) => Some(bitmap),
            Err(why) => {
                log_line(&format!("face: {why}"));
                None
            }
        }
    }

    fn try_decode_face(
        &self,
        ctx: &ID2D1DeviceContext,
        url: &str,
    ) -> std::result::Result<ID2D1Bitmap1, String> {
        let wic = self.wic.as_ref().ok_or("no wic factory")?;
        let comma = url.find(',').ok_or("malformed data url")?;
        let (head, payload) = (&url[..comma], &url[comma + 1..]);
        if !head.contains(";base64") {
            return Err("not a base64 data url".into());
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(payload)
            .map_err(|e| format!("base64: {e}"))?;
        unsafe {
            // `InitializeFromMemory` borrows `bytes`, so every read happens
            // before it drops; `CreateBitmapFromWicBitmap` copies the pixels.
            let stream = wic
                .CreateStream()
                .map_err(|e| format!("CreateStream: {e}"))?;
            stream
                .InitializeFromMemory(&bytes)
                .map_err(|e| format!("InitializeFromMemory: {e}"))?;
            let decoder = wic
                .CreateDecoderFromStream(&stream, core::ptr::null(), WICDecodeMetadataCacheOnLoad)
                .map_err(|e| format!("CreateDecoderFromStream: {e}"))?;
            let frame = decoder.GetFrame(0).map_err(|e| format!("GetFrame: {e}"))?;
            let converter = wic
                .CreateFormatConverter()
                .map_err(|e| format!("CreateFormatConverter: {e}"))?;
            converter
                .Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .map_err(|e| format!("converter Initialize: {e}"))?;
            ctx.CreateBitmapFromWicBitmap(&converter, None)
                .map_err(|e| format!("CreateBitmapFromWicBitmap: {e}"))
        }
    }

    /// Paints `bitmap` into the 24 px face with the legacy
    /// `object-fit: cover` — scaled up, centred, rounded-fill clipped.
    fn draw_face(&self, ctx: &ID2D1DeviceContext, bitmap: &ID2D1Bitmap1, left: f32, top: f32) {
        unsafe {
            let size = bitmap.GetSize();
            let iw = size.width.max(1.0);
            let ih = size.height.max(1.0);
            let scale = (24.0 / iw).max(24.0 / ih);
            let transform = Matrix3x2 {
                m11: scale,
                m12: 0.0,
                m21: 0.0,
                m22: scale,
                m31: left + (24.0 - iw * scale) * 0.5,
                m32: top + (24.0 - ih * scale) * 0.5,
            };
            let props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
            };
            if let Ok(face) = ctx.CreateBitmapBrush(bitmap, Some(&props), None) {
                face.SetTransform(&transform);
                ctx.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(left, top, left + 24.0, top + 24.0),
                        radiusX: 7.0,
                        radiusY: 7.0,
                    },
                    &face,
                );
            }
        }
    }

    pub fn size(&self) -> NotchSize {
        self.size
    }

    pub fn resize(&mut self, size: NotchSize, dpi: f32) -> Result<()> {
        let scale = dpi / 96.0;
        let pw = ((size.outer_w() * scale).round() as i32).max(1) as u32;
        let ph = ((size.height * scale).round() as i32).max(1) as u32;
        unsafe {
            // The window clips whatever the surface holds, so an oversized
            // surface is fine: the size animation then only rebuilds the path
            // instead of reallocating a buffer on every frame.
            if pw > self.surface_pw || ph > self.surface_ph {
                let surface = self.dcomp.CreateSurface(
                    pw,
                    ph,
                    DXGI_FORMAT(DXGI_FORMAT_B8G8R8A8_UNORM.0),
                    DXGI_ALPHA_MODE(DXGI_ALPHA_MODE_PREMULTIPLIED.0),
                )?;
                self.visual.SetContent(&surface)?;
                self.dcomp.Commit()?;
                self.surface = surface;
                self.surface_pw = pw;
                self.surface_ph = ph;
            }
            self.path = build_path(&self.factory, &size)?;
        }
        self.size = size;
        self.dpi = dpi;
        Ok(())
    }

    pub fn render(&mut self, scene: &Scene) -> Result<()> {
        unsafe {
            let mut offset = POINT::default();
            let dxgi_surface: IDXGISurface = self
                .surface
                .BeginDraw(None, &mut offset)
                .map_err(|e| windows::core::Error::new(e.code(), format!("BeginDraw: {e}")))?;
            let ctx: ID2D1DeviceContext = self
                .d2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(|e| {
                    windows::core::Error::new(e.code(), format!("CreateDeviceContext: {e}"))
                })?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: self.dpi,
                dpiY: self.dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: ManuallyDrop::new(None),
            };
            let bitmap = ctx
                .CreateBitmapFromDxgiSurface(&dxgi_surface, Some(&props))
                .map_err(|e| {
                    windows::core::Error::new(e.code(), format!("CreateBitmapFromDxgiSurface: {e}"))
                })?;
            ctx.SetTarget(&bitmap);
            ctx.SetDpi(self.dpi, self.dpi);
            // BeginDraw hands back a shared atlas surface; the composition
            // surface lives at `offset` pixels inside it. Transform is in
            // DIPs, so divide the pixel offset by the DPI scale.
            let scale = (self.dpi / 96.0).max(0.1);
            let tx = offset.x as f32 / scale;
            let ty = offset.y as f32 / scale;
            ctx.SetTransform(&Matrix3x2::translation(tx, ty));
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            ctx.BeginDraw();
            let draw_result: Result<()> = (|| {
                let transparent = c_transparent();
                ctx.Clear(Some(&transparent as *const D2D1_COLOR_F));

                let brush = ctx.CreateSolidColorBrush(&c_shell(), None).map_err(|e| {
                    windows::core::Error::new(e.code(), format!("CreateSolidColorBrush: {e}"))
                })?;

                // Legacy notch material: opaque silhouette with a radial tint at
                // the bottom centre fading to black at 82% of the ellipse.
                let black = c_black();
                set_color(&brush, &black);
                ctx.FillGeometry(&self.path, &brush, None::<&ID2D1Brush>);

                let w = self.size.outer_w();
                let h = self.size.height;
                let (charging, pct) = match scene {
                    Scene::Rest(rest) => (rest.charging, rest.pct),
                    Scene::Clock(clock) => (clock.charging, clock.pct),
                    Scene::Page(_) => (false, None),
                };
                let top = notch_tint(charging, pct);
                let stops = [
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: top,
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.82,
                        color: black,
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: black,
                    },
                ];
                let stop_collection = ctx
                    .CreateGradientStopCollection(
                        &stops,
                        D2D1_COLOR_SPACE_SRGB,
                        D2D1_COLOR_SPACE_SRGB,
                        D2D1_BUFFER_PRECISION_8BPC_UNORM,
                        D2D1_EXTEND_MODE_CLAMP,
                        D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
                    )
                    .map_err(|e| {
                        windows::core::Error::new(
                            e.code(),
                            format!("CreateGradientStopCollection: {e}"),
                        )
                    })?;
                let radial_props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: Vector2::new(w / 2.0, h),
                    gradientOriginOffset: Vector2::new(0.0, 0.0),
                    radiusX: w * 0.60,
                    radiusY: h * 1.35,
                };
                let radial = ctx
                    .CreateRadialGradientBrush(&radial_props, None, &stop_collection)
                    .map_err(|e| {
                        windows::core::Error::new(
                            e.code(),
                            format!("CreateRadialGradientBrush: {e}"),
                        )
                    })?;
                ctx.FillGeometry(&self.path, &radial, None::<&ID2D1Brush>);

                match scene {
                    Scene::Rest(rest) => self.draw_rest(&ctx, &brush, rest)?,
                    Scene::Clock(clock) => self.draw_clock(&ctx, &brush, clock)?,
                    Scene::Page(page) => self.draw_page(&ctx, &brush, page)?,
                }
                Ok(())
            })();

            // Always close the Direct2D and composition frames, even when a
            // drawing call failed, so the surface never stays locked.
            let ctx_end = ctx.EndDraw(None, None);
            ctx.SetTarget(None::<&windows::Win32::Graphics::Direct2D::ID2D1Image>);
            let surface_end = self.surface.EndDraw();
            if let Err(error) = draw_result {
                log_line(&format!("draw error: {error}"));
                return Err(error);
            }
            ctx_end.map_err(|e| {
                let error = windows::core::Error::new(e.code(), format!("Direct2D EndDraw: {e}"));
                log_line(&format!("ctx EndDraw error: {error}"));
                error
            })?;
            surface_end.map_err(|e| {
                let error = windows::core::Error::new(e.code(), format!("EndDraw: {e}"));
                log_line(&format!("surface EndDraw error: {error}"));
                error
            })?;
            self.dcomp.Commit().map_err(|e| {
                let error = windows::core::Error::new(e.code(), format!("Commit: {e}"));
                log_line(&format!("Commit error: {error}"));
                error
            })?;
        }
        Ok(())
    }

    unsafe fn draw_page(
        &self,
        ctx: &ID2D1DeviceContext,
        brush: &ID2D1SolidColorBrush,
        page: &PageScene,
    ) -> Result<()> {
        let e = self.size.ear;
        let body_w = self.size.body_w;
        let x0 = e + 18.0;
        let x1 = e + body_w - 18.0;

        // Shared legacy chrome: arrows, dots, and 400px panel.
        set_color(brush, &rgba(0xef, 0xfa, 0xf3, 0.72));
        if page.index > 0 {
            draw_text(
                ctx,
                brush,
                "‹",
                &self.fmt_month,
                rect(e + 4.0, 52.0, e + 18.0, 82.0),
            );
        }
        if page.index + 1 < page.count {
            draw_text(
                ctx,
                brush,
                "›",
                &self.fmt_month,
                rect(x1 + 2.0, 52.0, x1 + 16.0, 82.0),
            );
        }
        let dot_gap = 9.0;
        let dots_w = (page.count as f32 - 1.0).max(0.0) * dot_gap;
        let dot_x = e + body_w / 2.0 - dots_w / 2.0;
        for i in 0..page.count {
            let active = i == page.index;
            let mut color = rgba(0xef, 0xfa, 0xf3, if active { 0.92 } else { 0.28 });
            set_color(brush, &color);
            ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2::new(dot_x + i as f32 * dot_gap, 124.0),
                    radiusX: if active { 2.2 } else { 1.4 },
                    radiusY: if active { 2.2 } else { 1.4 },
                },
                brush,
            );
        }

        let (title, accent) = match page.kind {
            PageKind::Todo => ("Tugas", rgba(0x69, 0xd3, 0x8a, 1.0)),
            PageKind::Water => ("Air", rgba(0x72, 0xc8, 0xe5, 1.0)),
            PageKind::Pomodoro => ("Mode Fokus", rgba(0xff, 0xb3, 0x76, 1.0)),
            PageKind::Shelf => ("Shelf", rgba(0xb6, 0xd8, 0x9a, 1.0)),
            PageKind::Notif => ("Notifikasi", rgba(0x8f, 0xe6, 0xb4, 1.0)),
        };
        // Every page title reads near-white except Notifikasi, whose legacy
        // header sits in the global accent.
        if page.kind == PageKind::Notif {
            set_color(brush, &accent);
        } else {
            set_color(brush, &c_ghost());
        }
        draw_text(
            ctx,
            brush,
            title,
            &self.fmt_month,
            rect(x0, 8.0, x0 + 140.0, 26.0),
        );

        match page.kind {
            PageKind::Todo => {
                set_color(brush, &rgba(0xef, 0xfa, 0xf3, 0.46));
                draw_text(
                    ctx,
                    brush,
                    "+",
                    &self.fmt_month,
                    rect(x1 - 20.0, 8.0, x1, 26.0),
                );
                set_color(brush, &c_rule());
                ctx.FillRectangle(&rect(x0, 31.0, x1, 32.0), brush);
                if page.tasks.is_empty() {
                    set_color(brush, &rgba(0xef, 0xfa, 0xf3, 0.52));
                    draw_text(
                        ctx,
                        brush,
                        "Tidak ada tugas",
                        &self.fmt_agenda,
                        rect(x0, 42.0, x1, 62.0),
                    );
                } else {
                    for (i, task) in page.tasks.iter().take(3).enumerate() {
                        let y = 36.0 + i as f32 * 28.0;
                        set_color(
                            brush,
                            &rgba(0xef, 0xfa, 0xf3, if task.done { 0.38 } else { 0.86 }),
                        );
                        ctx.DrawEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2::new(x0 + 7.0, y + 10.0),
                                radiusX: 5.0,
                                radiusY: 5.0,
                            },
                            brush,
                            1.0,
                            None,
                        );
                        if task.done {
                            ctx.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: Vector2::new(x0 + 7.0, y + 10.0),
                                    radiusX: 3.2,
                                    radiusY: 3.2,
                                },
                                brush,
                            );
                        }
                        draw_text(
                            ctx,
                            brush,
                            &task.text,
                            &self.fmt_agenda,
                            rect(x0 + 18.0, y, x1 - 44.0, y + 20.0),
                        );
                        if !task.time.is_empty() {
                            set_color(brush, &rgba(0xef, 0xfa, 0xf3, 0.48));
                            draw_text(
                                ctx,
                                brush,
                                &task.time,
                                &self.fmt_agenda,
                                rect(x1 - 42.0, y, x1, y + 20.0),
                            );
                        }
                    }
                }
            }
            PageKind::Water => {
                set_color(brush, &c_ghost());
                draw_text(
                    ctx,
                    brush,
                    &format!("{} / {} ml", page.water.today_ml, page.water.goal_ml),
                    &self.fmt_weather_temp,
                    rect(x0, 34.0, x0 + 180.0, 58.0),
                );
                set_color(brush, &accent);
                ctx.FillRectangle(
                    &rect(
                        x0,
                        61.0,
                        x0 + 180.0 * page.water.pct.min(100) as f32 / 100.0,
                        63.5,
                    ),
                    brush,
                );
                set_color(brush, &rgba(0xef, 0xfa, 0xf3, 0.30));
                ctx.FillRectangle(&rect(x0, 61.0, x0 + 180.0, 63.5), brush);
                set_color(brush, &c_ghost());
                draw_text(
                    ctx,
                    brush,
                    &format!("+{} ml  Minum", page.water.glass_ml),
                    &self.fmt_agenda,
                    rect(x1 - 98.0, 36.0, x1, 62.0),
                );
                set_color(brush, &rgba(0xef, 0xfa, 0xf3, 0.42));
                draw_text(
                    ctx,
                    brush,
                    &page.water.status,
                    &self.fmt_agenda,
                    rect(x0, 68.0, x1, 86.0),
                );
                let bar_w = (x1 - x0 - 12.0) / page.water.hours.len().max(1) as f32;
                let max = page
                    .water
                    .hours
                    .iter()
                    .map(|(_, ml)| *ml)
                    .max()
                    .unwrap_or(1)
                    .max(1) as f32;
                for (i, (hour, ml)) in page.water.hours.iter().enumerate() {
                    let bx = x0 + i as f32 * bar_w;
                    let bh = 22.0 * (*ml as f32 / max);
                    let mut c = if *hour == page.water.current_hour {
                        accent
                    } else {
                        rgba(0xef, 0xfa, 0xf3, 0.20)
                    };
                    set_color(brush, &c);
                    ctx.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: rect(bx, 116.0 - bh, bx + (bar_w - 3.0).max(2.0), 116.0),
                            radiusX: 2.0,
                            radiusY: 2.0,
                        },
                        brush,
                    );
                }
            }
            PageKind::Pomodoro => {
                set_color(brush, &accent);
                let phase = if page.pomo.break_phase {
                    "Istirahat"
                } else {
                    "Fokus"
                };
                draw_text(
                    ctx,
                    brush,
                    phase,
                    &self.fmt_agenda,
                    rect(x0, 34.0, x0 + 130.0, 52.0),
                );
                set_color(brush, &c_ghost());
                draw_text(
                    ctx,
                    brush,
                    &page.pomo.time,
                    &self.fmt_clock_time,
                    rect(x0 + 10.0, 46.0, x0 + 180.0, 96.0),
                );
                set_color(brush, &c_rule());
                ctx.FillRectangle(&rect(x0, 101.0, x1, 103.5), brush);
                set_color(brush, &accent);
                ctx.FillRectangle(
                    &rect(x0, 101.0, x0 + (x1 - x0) * page.pomo.progress, 103.5),
                    brush,
                );
                let action = if page.pomo.running { "Jeda" } else { "Mulai" };
                set_color(brush, &c_ghost());
                draw_text(
                    ctx,
                    brush,
                    action,
                    &self.fmt_agenda,
                    rect(x1 - 62.0, 54.0, x1, 72.0),
                );
                draw_text(
                    ctx,
                    brush,
                    "Ulang",
                    &self.fmt_agenda,
                    rect(x1 - 62.0, 76.0, x1, 94.0),
                );
            }
            PageKind::Shelf => {
                let tabs = ["Shelf", "Clipboard"];
                let inactive = rgba(0xef, 0xfa, 0xf3, 0.44);
                for (i, tab) in tabs.iter().enumerate() {
                    set_color(
                        brush,
                        if i as u8 == page.shelf_tab {
                            &accent
                        } else {
                            &inactive
                        },
                    );
                    draw_text(
                        ctx,
                        brush,
                        tab,
                        &self.fmt_agenda,
                        rect(
                            x0 + i as f32 * 82.0,
                            31.0,
                            x0 + i as f32 * 82.0 + 70.0,
                            49.0,
                        ),
                    );
                }
                set_color(brush, &rgba(0xef, 0xfa, 0xf3, 0.72));
                if page.shelf_tab == 0 {
                    if page.shelf.is_empty() {
                        draw_text(
                            ctx,
                            brush,
                            "Shelf kosong",
                            &self.fmt_agenda,
                            rect(x0, 58.0, x1, 78.0),
                        );
                    } else {
                        for (i, item) in page.shelf.iter().take(4).enumerate() {
                            let col = i % 2;
                            let row = i / 2;
                            let cx = x0 + col as f32 * 170.0;
                            let cy = 58.0 + row as f32 * 30.0;
                            set_color(brush, &rgba(0xef, 0xfa, 0xf3, 0.72));
                            draw_text(
                                ctx,
                                brush,
                                &item.name,
                                &self.fmt_agenda,
                                rect(cx, cy, cx + 155.0, cy + 20.0),
                            );
                        }
                    }
                } else if page.clips.is_empty() {
                    draw_text(
                        ctx,
                        brush,
                        "Tidak ada riwayat clipboard",
                        &self.fmt_agenda,
                        rect(x0, 58.0, x1, 78.0),
                    );
                } else {
                    for (i, clip) in page.clips.iter().take(3).enumerate() {
                        let y = 58.0 + i as f32 * 28.0;
                        draw_text(
                            ctx,
                            brush,
                            if clip.image { "Gambar" } else { &clip.preview },
                            &self.fmt_agenda,
                            rect(x0, y, x1 - 30.0, y + 20.0),
                        );
                    }
                }
            }
            PageKind::Notif => {
                // Header row: the count chip hugs the title, the TTL hint sits
                // flush right — both on the same 22px line as the title.
                let label = if page.notifs.is_empty() {
                    "kosong".to_string()
                } else {
                    format!("{} aktif", page.notifs.len())
                };
                let chip_x = x0 + self.measure(title, &self.fmt_month) + 7.0;
                let chip_w = self.measure(&label, &self.fmt_mono) + 12.0;
                set_color(brush, &rgba(0xbe, 0xf0, 0xd2, 0.14));
                ctx.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(chip_x, 10.0, chip_x + chip_w, 25.0),
                        radiusX: 5.0,
                        radiusY: 5.0,
                    },
                    brush,
                );
                set_color(brush, &rgba(255, 255, 255, 0.07));
                ctx.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(chip_x + 0.5, 10.5, chip_x + chip_w - 0.5, 24.5),
                        radiusX: 4.5,
                        radiusY: 4.5,
                    },
                    brush,
                );
                set_color(brush, &c_muted());
                draw_text(
                    ctx,
                    brush,
                    &label,
                    &self.fmt_mono,
                    rect(chip_x + 6.0, 10.0, chip_x + chip_w, 25.0),
                );
                let hint = format!(
                    "hilang dalam {} dtk",
                    (ghyna_rust::notifications::NOTIF_TTL_MS + 999) / 1000
                );
                let hint_x = x1 - self.measure(&hint, &self.fmt_mono);
                set_color(brush, &c_muted());
                draw_text(
                    ctx,
                    brush,
                    &hint,
                    &self.fmt_mono,
                    rect(hint_x, 10.0, x1, 25.0),
                );

                if page.notifs.is_empty() {
                    // Empty state: a top rule, then a centred bell + two lines.
                    set_color(brush, &rgba(0xbe, 0xf0, 0xd2, 0.14));
                    ctx.FillRectangle(&rect(x0, 34.0, x1, 35.0), brush);

                    let l1 = "Belum ada notifikasi";
                    let l2 = "Notifikasi aplikasi tersimpan 60 detik.";
                    let l3 = "Notifikasi sistem dilewati.";
                    let w1 = self.measure(l1, &self.fmt_mono);
                    let w2 = self.measure(l2, &self.fmt_detail);
                    let w3 = self.measure(l3, &self.fmt_detail);
                    let text_w = w1.max(w2).max(w3);
                    let left = (x0 + x1) / 2.0 - (18.0 + 9.0 + text_w) / 2.0;
                    set_color(brush, &c_muted());
                    draw_text(
                        ctx,
                        brush,
                        "\u{e7ed}",
                        &self.fmt_bell,
                        rect(left, 67.0, left + 18.0, 85.0),
                    );
                    set_color(brush, &rgba(0xe2, 0xf4, 0xea, 0.68));
                    draw_text(
                        ctx,
                        brush,
                        l1,
                        &self.fmt_mono,
                        rect(left + 27.0, 56.0, left + 27.0 + w1, 70.0),
                    );
                    set_color(brush, &c_muted());
                    draw_text(
                        ctx,
                        brush,
                        l2,
                        &self.fmt_detail,
                        rect(left + 27.0, 72.0, left + 27.0 + w2, 84.0),
                    );
                    draw_text(
                        ctx,
                        brush,
                        l3,
                        &self.fmt_detail,
                        rect(left + 27.0, 84.0, left + 27.0 + w3, 96.0),
                    );
                    return Ok(());
                }

                // List: cards sized to their content, capped at the panel floor.
                let mut y = 34.0;
                for notif in page.notifs.iter() {
                    let body = notif.body.trim();
                    let h = if body.is_empty() { 24.0 } else { 36.0 };
                    if y + h > 118.0 {
                        break;
                    }
                    set_color(brush, &rgba(0xbe, 0xf0, 0xd2, 0.14));
                    ctx.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: rect(x0, y, x1, y + h),
                            radiusX: 6.0,
                            radiusY: 6.0,
                        },
                        brush,
                    );
                    set_color(brush, &rgba(255, 255, 255, 0.03));
                    ctx.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: rect(x0 + 1.0, y + 1.0, x1 - 1.0, y + h - 1.0),
                            radiusX: 5.0,
                            radiusY: 5.0,
                        },
                        brush,
                    );

                    // 24x24 app face: the toast image when it decodes, else
                    // the outlined bell on the tinted plate.
                    set_color(brush, &rgba(255, 255, 255, 0.08));
                    ctx.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: rect(x0 + 4.0, y + 4.0, x0 + 28.0, y + 28.0),
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        brush,
                    );
                    let face = notif
                        .face
                        .as_deref()
                        .and_then(|url| self.face_bitmap(ctx, url));
                    if let Some(bitmap) = face {
                        self.draw_face(ctx, &bitmap, x0 + 4.0, y + 4.0);
                    } else {
                        set_color(brush, &c_muted());
                        draw_text(
                            ctx,
                            brush,
                            "\u{e7ed}",
                            &self.fmt_bell,
                            rect(x0 + 7.0, y + 4.0, x0 + 27.0, y + 24.0),
                        );
                    }

                    // Title shrinks; the app label stays pinned to the right.
                    let app = notif.app.to_uppercase();
                    let app_w = self.measure(&app, &self.fmt_mono);
                    let app_x = (x1 - 6.0 - app_w).max(x0 + 36.0);
                    let line_y = y + 3.0;
                    set_color(brush, &rgba(0xef, 0xfa, 0xf3, 1.0));
                    self.draw_text_ellipsis(
                        ctx,
                        brush,
                        &notif.title,
                        &self.fmt_item,
                        x0 + 36.0,
                        line_y,
                        (app_x - 6.0 - (x0 + 36.0)).max(12.0),
                        14.0,
                    );
                    set_color(brush, &c_muted());
                    draw_text(
                        ctx,
                        brush,
                        &app,
                        &self.fmt_mono,
                        rect(app_x, line_y, x1 - 6.0, line_y + 14.0),
                    );
                    if !body.is_empty() {
                        set_color(brush, &rgba(0xe2, 0xf4, 0xea, 0.68));
                        self.draw_text_ellipsis(
                            ctx,
                            brush,
                            body,
                            &self.fmt_detail,
                            x0 + 36.0,
                            y + 17.0,
                            (x1 - 6.0) - (x0 + 36.0),
                            14.0,
                        );
                    }

                    // The remaining lifetime drains left to right along the base.
                    set_color(brush, &rgba(255, 255, 255, 0.05));
                    ctx.FillRectangle(&rect(x0, y + h - 1.5, x1, y + h), brush);
                    let life = notif.life.clamp(0.0, 1.0);
                    if life > 0.0 {
                        set_color(brush, &rgba(0x8f, 0xe6, 0xb4, 0.55));
                        ctx.FillRectangle(
                            &rect(x0, y + h - 1.5, x0 + (x1 - x0) * life, y + h),
                            brush,
                        );
                    }
                    y += h + 3.0;
                }
            }
        }
        Ok(())
    }

    unsafe fn draw_rest(
        &self,
        ctx: &ID2D1DeviceContext,
        brush: &ID2D1SolidColorBrush,
        rest: &RestScene,
    ) -> Result<()> {
        let h = self.size.height;
        let e = self.size.ear;
        let body_right = e + self.size.body_w;

        if rest.charging {
            // Charge layer: percentage left, eyes (or 15px time) centre,
            // outlined lightning cue right, 18px inset from the body edges.
            if let Some(pct) = rest.pct {
                set_color(brush, &rgba(0x8f, 0xd0, 0xe8, 1.0));
                draw_text(
                    ctx,
                    brush,
                    &format!("{pct}%"),
                    &self.fmt_charge_pct,
                    rect(e + 18.0, 0.0, e + 18.0 + 80.0, h),
                );
            }
            match &rest.kind {
                RestKind::Eyes {
                    look,
                    near,
                    closed,
                    sleeping,
                } => self.draw_eyes(
                    ctx,
                    brush,
                    rest.charging,
                    rest.pct,
                    *look,
                    *near,
                    *closed,
                    *sleeping,
                )?,
                RestKind::Clock => {
                    set_color(brush, &c_ghost());
                    draw_text(
                        ctx,
                        brush,
                        &rest.time,
                        &self.fmt_charge_time,
                        rect(e, 0.0, body_right, h),
                    );
                }
            }
            self.draw_bolt(ctx, brush, body_right - 18.0 - 16.0, (h - 16.0) / 2.0)?;
            return Ok(());
        }

        match &rest.kind {
            RestKind::Clock => {
                if let Some(weather) = &rest.weather {
                    // `.weather`: absolute left 12px, icon 10px + 3px gap, bold 11px temp.
                    set_color(brush, &c_ghost());
                    draw_emoji(
                        ctx,
                        brush,
                        &weather.icon,
                        &self.fmt_weather_icon,
                        rect(e + 12.0, 0.0, e + 12.0 + 16.0, h),
                    );
                    draw_text(
                        ctx,
                        brush,
                        &format!("{}°", weather.temp),
                        &self.fmt_weather_temp,
                        rect(e + 12.0 + 14.0, 0.0, e + 12.0 + 92.0, h),
                    );
                }
                set_color(brush, &c_ghost());
                draw_text(
                    ctx,
                    brush,
                    &rest.time,
                    &self.fmt_rest_time,
                    rect(e, 0.0, body_right, h),
                );
                if let Some(pct) = rest.pct {
                    let color = if pct <= 15 {
                        rgba(0xf0, 0x80, 0x80, 1.0)
                    } else {
                        c_muted()
                    };
                    set_color(brush, &color);
                    draw_text(
                        ctx,
                        brush,
                        &format!("{pct}%"),
                        &self.fmt_rest_pct,
                        rect(body_right - 12.0 - 64.0, 0.0, body_right - 12.0, h),
                    );
                }
            }
            RestKind::Eyes {
                look,
                near,
                closed,
                sleeping,
            } => self.draw_eyes(
                ctx,
                brush,
                rest.charging,
                rest.pct,
                *look,
                *near,
                *closed,
                *sleeping,
            )?,
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_eyes(
        &self,
        ctx: &ID2D1DeviceContext,
        brush: &ID2D1SolidColorBrush,
        charging: bool,
        pct: Option<u32>,
        look: (f32, f32),
        near: f32,
        closed: f32,
        sleeping: bool,
    ) -> Result<()> {
        let cx = self.size.outer_w() / 2.0;
        let cy = self.size.height / 2.0;
        let (top, bottom, glow) = eye_colors(charging, pct);

        if sleeping {
            // `.eyes.sleep`: no gaze/near transform; 8.4x2.8 pills shifted
            // down 4px, alpha .58, faint white glow.
            set_color(brush, &rgba(glow.0, glow.1, glow.2, 0.10));
            for side in [-1.0f32, 1.0] {
                ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2::new(cx + side * 11.7, cy + 4.0),
                        radiusX: 4.2 + 1.8,
                        radiusY: 1.4 + 1.8,
                    },
                    brush,
                );
            }
            for side in [-1.0f32, 1.0] {
                let starts = [
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: rgba(top.0, top.1, top.2, 0.58),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: rgba(bottom.0, bottom.1, bottom.2, 0.58),
                    },
                ];
                let coll = ctx.CreateGradientStopCollection(
                    &starts,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_BUFFER_PRECISION_8BPC_UNORM,
                    D2D1_EXTEND_MODE_CLAMP,
                    D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
                )?;
                let ex = cx + side * 11.7;
                let ey = cy + 4.0;
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2::new(ex, ey - 1.4),
                    endPoint: Vector2::new(ex, ey + 1.4),
                };
                let grad = ctx.CreateLinearGradientBrush(&props, None, &coll)?;
                ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2::new(ex, ey),
                        radiusX: 4.2,
                        radiusY: 1.4,
                    },
                    &grad,
                );
            }
            return Ok(());
        }

        let lx = look.0.clamp(-1.0, 1.0);
        let ly = look.1.clamp(-1.0, 1.0);
        let near = near.clamp(0.0, 1.0);
        let scale = 1.0 + near * 0.25;
        let shift_x = lx * 9.0;
        let shift_y = ly * 4.0;
        let eye_h = 12.4 * (1.0 - 0.9 * closed.clamp(0.0, 1.0));
        let rx = 4.2 * scale;
        let ry = eye_h / 2.0 * scale;

        // Soft white/blue glow approximating the legacy box-shadow.
        set_color(brush, &rgba(glow.0, glow.1, glow.2, 0.06));
        for side in [-1.0f32, 1.0] {
            let ex = cx + shift_x + side * 11.7 * scale;
            let ey = cy + shift_y;
            ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2::new(ex, ey),
                    radiusX: rx + 7.0,
                    radiusY: ry + 8.0,
                },
                brush,
            );
        }
        set_color(brush, &rgba(glow.0, glow.1, glow.2, 0.12));
        for side in [-1.0f32, 1.0] {
            let ex = cx + shift_x + side * 11.7 * scale;
            let ey = cy + shift_y;
            ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2::new(ex, ey),
                    radiusX: rx + 2.0,
                    radiusY: ry + 2.8,
                },
                brush,
            );
        }

        for side in [-1.0f32, 1.0] {
            let ex = cx + shift_x + side * 11.7 * scale;
            let ey = cy + shift_y;
            let starts = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: rgba(top.0, top.1, top.2, 1.0),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: rgba(bottom.0, bottom.1, bottom.2, 1.0),
                },
            ];
            let coll = ctx.CreateGradientStopCollection(
                &starts,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_BUFFER_PRECISION_8BPC_UNORM,
                D2D1_EXTEND_MODE_CLAMP,
                D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
            )?;
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2::new(ex, ey - ry),
                endPoint: Vector2::new(ex, ey + ry),
            };
            let grad = ctx.CreateLinearGradientBrush(&props, None, &coll)?;
            ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2::new(ex, ey),
                    radiusX: rx,
                    radiusY: ry,
                },
                &grad,
            );
        }
        Ok(())
    }

    /// Outlined lightning cue from the legacy charge layer SVG
    /// (`M13 2 5 13h6l-1 9 8-11h-6z`, 24 viewBox, 16x16, 2px stroke).
    unsafe fn draw_bolt(
        &self,
        ctx: &ID2D1DeviceContext,
        brush: &ID2D1SolidColorBrush,
        left: f32,
        top: f32,
    ) -> Result<()> {
        let s = 16.0 / 24.0;
        let raw = [
            (13.0, 2.0),
            (5.0, 13.0),
            (11.0, 13.0),
            (10.0, 22.0),
            (18.0, 11.0),
            (12.0, 11.0),
        ];
        let pts: Vec<(f32, f32)> = raw
            .iter()
            .map(|(x, y)| (left + x * s, top + y * s))
            .collect();
        let bolt = polygon_path(&self.factory, &pts)?;
        set_color(brush, &rgba(0x8f, 0xd0, 0xe8, 1.0));
        ctx.DrawGeometry(
            &bolt,
            brush,
            2.0 * s,
            None::<&windows::Win32::Graphics::Direct2D::ID2D1StrokeStyle>,
        );
        Ok(())
    }

    unsafe fn draw_clock(
        &self,
        ctx: &ID2D1DeviceContext,
        brush: &ID2D1SolidColorBrush,
        clock: &ClockScene,
    ) -> Result<()> {
        let h = self.size.height;
        let e = self.size.ear;
        let body_w = self.size.body_w;

        // Legacy `.clock-home`: inset 15px 18px 14px, columns 88 / 1fr / 88.
        let x0 = e + 18.0;
        let x1 = e + body_w - 18.0;
        let y0 = 15.0;
        let y1 = h - 14.0;
        let mid_x = x0 + 88.0;
        let mid_right = x1 - 88.0;

        // ---- time column (88 wide): HH / rule / MM stacked -----------------
        let (hours, minutes) = match clock.time.split_once(':') {
            Some((hh, mm)) => (hh, mm),
            None => (clock.time.as_str(), ""),
        };
        let pcx = x0 + 44.0;
        let line_h = 34.0 * 0.82;
        let gap = 9.0;
        let rule_h = 2.5;
        let block_h = line_h * 2.0 + gap * 2.0 + rule_h;
        let block_top = y0 + ((y1 - y0) - block_h) / 2.0;
        set_color(brush, &c_ghost());
        draw_text(
            ctx,
            brush,
            hours,
            &self.fmt_clock_time,
            rect(pcx - 56.0, block_top, pcx + 56.0, block_top + line_h),
        );
        set_color(brush, &c_rule());
        let rule_top = block_top + line_h + gap;
        ctx.FillRectangle(
            &rect(pcx - 26.0, rule_top, pcx + 26.0, rule_top + rule_h),
            brush,
        );
        set_color(brush, &c_ghost());
        draw_text(
            ctx,
            brush,
            minutes,
            &self.fmt_clock_time,
            rect(
                pcx - 56.0,
                rule_top + rule_h + gap,
                pcx + 56.0,
                rule_top + rule_h + gap + line_h,
            ),
        );

        // ---- calendar column (188 wide, borders 2.5px, padding 20) ---------
        set_color(brush, &c_rule());
        ctx.FillRectangle(&rect(mid_x, y0, mid_x + 2.5, y1), brush);
        ctx.FillRectangle(&rect(mid_right - 2.5, y0, mid_right, y1), brush);

        let content_l = mid_x + 2.5 + 20.0;
        let content_r = mid_right - 2.5 - 20.0;
        let content_w = content_r - content_l;

        // Header: month at 50% ghost, year weight 750. With the empty agenda
        // paragraph growing in the flex column, the block is top-aligned.
        let header_top = y0;
        let header_h = 14.0;
        set_color(brush, &rgba(0xef, 0xfa, 0xf3, 0.5));
        draw_text(
            ctx,
            brush,
            &clock.month,
            &self.fmt_month,
            rect(content_l, header_top, content_r, header_top + header_h),
        );
        set_color(brush, &c_ghost());
        draw_text(
            ctx,
            brush,
            &clock.year,
            &self.fmt_year,
            rect(content_l, header_top, content_r, header_top + header_h),
        );

        // Seven day cells, 25px tall, shrunk to 143/7 wide each.
        let days_top = header_top + header_h + 14.0;
        let days_h = 25.0;
        let cell_w = content_w / 7.0;
        let accent = accent_color(clock.charging, clock.pct);
        for (i, day) in clock.days.iter().enumerate() {
            let cell_l = content_l + i as f32 * cell_w;
            let cell = rect(cell_l, days_top, cell_l + cell_w, days_top + days_h);
            if day.today {
                // background: eye accent 30%, radius 3px, soft accent shadow.
                let mut halo_color = accent;
                halo_color.a = 0.07;
                set_color(brush, &halo_color);
                let halo = D2D1_ROUNDED_RECT {
                    rect: rect(
                        cell_l - 1.5,
                        days_top + 1.0,
                        cell_l + cell_w + 1.5,
                        days_top + days_h + 4.0,
                    ),
                    radiusX: 5.0,
                    radiusY: 5.0,
                };
                ctx.FillRoundedRectangle(&halo, brush);
                let mut bg_color = accent;
                bg_color.a = 0.30;
                set_color(brush, &bg_color);
                let bg = D2D1_ROUNDED_RECT {
                    rect: cell,
                    radiusX: 3.0,
                    radiusY: 3.0,
                };
                ctx.FillRoundedRectangle(&bg, brush);
                set_color(brush, &rgba(0xff, 0xff, 0xff, 1.0));
                draw_text(ctx, brush, &day.day.to_string(), &self.fmt_today, cell);
            } else {
                let mut color = if day.in_month {
                    rgba(0xef, 0xfa, 0xf3, 1.0)
                } else {
                    rgba(0xff, 0xff, 0xff, 0.34)
                };
                if i == 0 || i == 6 {
                    color.a *= 0.7;
                }
                set_color(brush, &color);
                draw_text(ctx, brush, &day.day.to_string(), &self.fmt_day, cell);
            }
        }

        let rule_top = days_top + days_h + 12.0;
        set_color(brush, &c_rule());
        ctx.FillRectangle(&rect(content_l, rule_top, content_r, rule_top + 2.5), brush);

        // Empty agenda paragraph: top-aligned under the rule, ellipsized.
        set_color(brush, &rgba(0xff, 0xff, 0xff, 0.64));
        self.draw_text_ellipsis(
            ctx,
            brush,
            &clock.agenda,
            &self.fmt_agenda,
            content_l,
            rule_top + 2.5,
            content_w,
            14.5,
        );

        // Right weather column (88 wide): icon 24px, bold temp, description, location.
        self.draw_clock_weather(ctx, brush, clock, mid_right, x1, y0, y1);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_clock_weather(
        &self,
        ctx: &ID2D1DeviceContext,
        brush: &ID2D1SolidColorBrush,
        clock: &ClockScene,
        left: f32,
        right: f32,
        top: f32,
        bottom: f32,
    ) {
        // Legacy placeholders when weather has not arrived yet.
        let (icon, temp, description, location) = match &clock.weather {
            Some(w) => (
                w.icon.clone(),
                format!("{}°C", w.temp),
                w.description.clone(),
                strip_rawalumbu(&w.location),
            ),
            None => (
                String::from("?"),
                String::from("--°C"),
                String::from("Memuat cuaca"),
                String::from("Pengasinan"),
            ),
        };

        // flex column, align center, justify center, gap 3px; icon line 24px + mb 4.
        let icon_h = 24.0;
        let icon_gap = 4.0 + 3.0;
        let temp_h = 17.0 * 1.1;
        let desc_h = 12.6;
        let loc_h = 13.3;
        let total = icon_h + icon_gap + temp_h + 3.0 + desc_h + 3.0 + loc_h;
        let mut y = top + ((bottom - top) - total) / 2.0;
        let width = right - left;

        set_color(brush, &c_ghost());
        draw_emoji(
            ctx,
            brush,
            &icon,
            &self.fmt_weather_sun,
            rect(left, y, right, y + icon_h),
        );
        y += icon_h + icon_gap;

        set_color(brush, &c_ghost());
        draw_text(
            ctx,
            brush,
            &temp,
            &self.fmt_weather_clock_temp,
            rect(left, y, right, y + temp_h),
        );
        y += temp_h + 3.0;

        set_color(brush, &rgba(255, 255, 255, 0.62));
        self.draw_text_ellipsis(
            ctx,
            brush,
            &description,
            &self.fmt_weather_desc,
            left,
            y,
            width,
            desc_h,
        );
        y += desc_h + 3.0;

        set_color(brush, &rgba(255, 255, 255, 0.42));
        self.draw_text_ellipsis(
            ctx,
            brush,
            &location,
            &self.fmt_weather_loc,
            left,
            y,
            width,
            loc_h,
        );
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_text_ellipsis(
        &self,
        ctx: &ID2D1DeviceContext,
        brush: &ID2D1SolidColorBrush,
        text: &str,
        format: &IDWriteTextFormat,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
    ) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        if wide.is_empty() {
            return;
        }
        let Ok(layout) = self.dwrite.CreateTextLayout(&wide, format, width, height) else {
            return;
        };
        if let Ok(sign) = self.dwrite.CreateEllipsisTrimmingSign(format) {
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            let _ = layout.SetTrimming(&trimming, &sign);
        }
        ctx.DrawTextLayout(
            Vector2::new(left, top),
            &layout,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
        );
    }

    /// Width of a single line, used to size chips that hug their label the way
    /// the legacy flex header did.
    unsafe fn measure(&self, text: &str, format: &IDWriteTextFormat) -> f32 {
        let wide: Vec<u16> = text.encode_utf16().collect();
        if wide.is_empty() {
            return 0.0;
        }
        let Ok(layout) = self.dwrite.CreateTextLayout(&wide, format, 4096.0, 64.0) else {
            return 0.0;
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if layout.GetMetrics(&mut metrics).is_ok() {
            metrics.widthIncludingTrailingWhitespace
        } else {
            0.0
        }
    }
}

fn c_black() -> D2D1_COLOR_F {
    rgba(0, 0, 0, 1.0)
}
fn c_ghost() -> D2D1_COLOR_F {
    rgba(0xef, 0xfa, 0xf3, 1.0)
}
fn c_muted() -> D2D1_COLOR_F {
    rgba(0xe2, 0xf4, 0xea, 0.46)
}
fn c_rule() -> D2D1_COLOR_F {
    rgba(255, 255, 255, 0.4)
}

/// Legacy `.replace(/,\s*Rawalumbu$/i, "")` for the weather location line.
fn strip_rawalumbu(location: &str) -> String {
    let lower = location.to_lowercase();
    let suffix = ", rawalumbu";
    if lower.ends_with(suffix) && location.len() >= suffix.len() {
        let cut = location.len() - suffix.len();
        if location.is_char_boundary(cut) {
            let trimmed = location[..cut].trim_end();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    location.to_string()
}

/// Radial notch tint at the bottom centre (legacy charging / battery states).
fn notch_tint(charging: bool, pct: Option<u32>) -> D2D1_COLOR_F {
    if charging {
        rgba(0x16, 0x4f, 0x78, 1.0)
    } else {
        match pct {
            Some(p) if p <= 15 => rgba(0x76, 0x1b, 0x1b, 1.0),
            Some(p) if p <= 20 => rgba(0x75, 0x43, 0x13, 1.0),
            _ => rgba(0x22, 0x6f, 0x36, 1.0),
        }
    }
}

/// `--eye-accent`: today cell background and calendar accent.
fn accent_color(charging: bool, pct: Option<u32>) -> D2D1_COLOR_F {
    if charging {
        rgba(0x8f, 0xd0, 0xe8, 1.0)
    } else {
        match pct {
            Some(p) if p <= 15 => rgba(0xff, 0x4d, 0x4d, 1.0),
            Some(p) if p <= 20 => rgba(0xff, 0x9f, 0x00, 1.0),
            _ => rgba(0x42, 0xc7, 0x63, 1.0),
        }
    }
}

/// Returns (top colour, bottom colour, glow colour) for the eye gradient.
fn eye_colors(charging: bool, pct: Option<u32>) -> ((u8, u8, u8), (u8, u8, u8), (u8, u8, u8)) {
    let white = (0xff, 0xff, 0xff);
    if charging {
        return (white, (0x8f, 0xd0, 0xe8), (0x8f, 0xd0, 0xe8));
    }
    match pct {
        Some(p) if p <= 15 => (white, (0xff, 0x4d, 0x4d), (0xff, 0x4d, 0x4d)),
        Some(p) if p <= 20 => (white, (0xff, 0x9f, 0x00), (0xff, 0x9f, 0x00)),
        _ => ((0xe3, 0xff, 0xe6), (0x42, 0xc7, 0x63), (0x42, 0xc7, 0x63)),
    }
}

fn polygon_path(factory: &ID2D1Factory, pts: &[(f32, f32)]) -> Result<ID2D1Geometry> {
    let geometry1 = unsafe { factory.CreatePathGeometry() }?;
    let sink: ID2D1GeometrySink = unsafe { geometry1.Open() }?;
    if let Some(first) = pts.first() {
        unsafe {
            sink.BeginFigure(Vector2::new(first.0, first.1), D2D1_FIGURE_BEGIN_FILLED);
            for p in pts.iter().skip(1) {
                sink.AddLine(Vector2::new(p.0, p.1));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
        }
    }
    let geometry: ID2D1Geometry = geometry1.cast()?;
    Ok(geometry)
}
