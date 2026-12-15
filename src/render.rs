//! Native Direct2D + DirectComposition renderer for the Ghyna Rust notch.
//!
//! Prototype scope (M1): matte black pill with concave ears, plinth + brass
//! line, real clock/battery, interactive eyes and a Kini panel skeleton.
//! Everything is drawn in DIPs; the composition surface is physical pixels.

use std::mem::ManuallyDrop;

use crate::geometry::{self, NotchSize, PLINTH_H};
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateDevice, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Brush, ID2D1Device, ID2D1DeviceContext, ID2D1Factory, ID2D1Geometry, ID2D1GeometrySink,
    ID2D1Layer, ID2D1SolidColorBrush,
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
    DWriteCreateFactory, IDWriteFactory5, IDWriteFactory6, IDWriteFontCollection1,
    IDWriteInMemoryFontFileLoader, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE, DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM,
};
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface};

const FRAUNCES: &[u8] = include_bytes!("../assets/fonts/Fraunces.ttf");
const HANKEN: &[u8] = include_bytes!("../assets/fonts/HankenGrotesk.ttf");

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

pub struct MiniScene {
    pub time: String,
    pub pct: Option<u32>,
    pub charging: bool,
    pub kind: MiniKind,
}

pub enum MiniKind {
    Clock,
    Eyes {
        gaze: (f32, f32),
        closed: f32,
        hover: bool,
    },
}

pub struct PanelScene {
    pub title: String,
    pub meta: String,
    pub clock: String,
    pub date: String,
    pub status: String,
    pub selected: usize,
    pub rail_hover: bool,
}

pub enum Scene {
    Mini(MiniScene),
    Panel(PanelScene),
}

pub const TAB_LABELS: [&str; 8] = [
    "Kini", "Musik", "Tugas", "Fokus", "Air", "Rak", "Klip", "Notif",
];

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
    size: NotchSize,
    dpi: f32,

    fmt_clock: IDWriteTextFormat,
    fmt_battery: IDWriteTextFormat,
    fmt_title: IDWriteTextFormat,
    fmt_meta: IDWriteTextFormat,
    fmt_big_clock: IDWriteTextFormat,
    fmt_date: IDWriteTextFormat,
    fmt_tab_active: IDWriteTextFormat,
    fmt_tab_idle: IDWriteTextFormat,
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

            let fmt_clock = step!(
                "CreateTextFormat(Fraunces 16)",
                make_format(
                    &dwrite,
                    &collection,
                    w!("Fraunces"),
                    450,
                    DWRITE_FONT_STYLE_NORMAL,
                    16.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_battery = step!(
                "CreateTextFormat(Hanken 11 left)",
                make_format(
                    &dwrite,
                    &collection,
                    w!("Hanken Grotesk"),
                    500,
                    DWRITE_FONT_STYLE_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_title = step!(
                "CreateTextFormat(Fraunces 18)",
                make_format(
                    &dwrite,
                    &collection,
                    w!("Fraunces"),
                    480,
                    DWRITE_FONT_STYLE_NORMAL,
                    18.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                )
            );
            let fmt_meta = step!(
                "CreateTextFormat(Hanken 11 right)",
                make_format(
                    &dwrite,
                    &collection,
                    w!("Hanken Grotesk"),
                    500,
                    DWRITE_FONT_STYLE_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                )
            );
            let fmt_big_clock = step!(
                "CreateTextFormat(Fraunces 36)",
                make_format(
                    &dwrite,
                    &collection,
                    w!("Fraunces"),
                    380,
                    DWRITE_FONT_STYLE_NORMAL,
                    36.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                )
            );
            let fmt_date = step!(
                "CreateTextFormat(Hanken 12.5)",
                make_format(
                    &dwrite,
                    &collection,
                    w!("Hanken Grotesk"),
                    450,
                    DWRITE_FONT_STYLE_NORMAL,
                    12.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_tab_active = step!(
                "CreateTextFormat(Hanken 11 600)",
                make_format(
                    &dwrite,
                    &collection,
                    w!("Hanken Grotesk"),
                    600,
                    DWRITE_FONT_STYLE_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                )
            );
            let fmt_tab_idle = step!(
                "CreateTextFormat(Hanken 11 500)",
                make_format(
                    &dwrite,
                    &collection,
                    w!("Hanken Grotesk"),
                    500,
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
                size,
                dpi,
                fmt_clock,
                fmt_battery,
                fmt_title,
                fmt_meta,
                fmt_big_clock,
                fmt_date,
                fmt_tab_active,
                fmt_tab_idle,
            })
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
            let surface = self.dcomp.CreateSurface(
                pw,
                ph,
                DXGI_FORMAT(DXGI_FORMAT_B8G8R8A8_UNORM.0),
                DXGI_ALPHA_MODE(DXGI_ALPHA_MODE_PREMULTIPLIED.0),
            )?;
            self.visual.SetContent(&surface)?;
            self.dcomp.Commit()?;
            self.surface = surface;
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
            static OFFSET_REPORTED: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if !OFFSET_REPORTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                let pixels = bitmap.GetPixelSize();
                let _ = std::fs::write(
                    std::env::temp_dir().join("GhynaRust-surface-probe.txt"),
                    format!(
                        "offset=({}, {}), bitmap={}x{}, dpi={}, logical={}x{}\n",
                        offset.x,
                        offset.y,
                        pixels.width,
                        pixels.height,
                        self.dpi,
                        self.size.outer_w(),
                        self.size.height
                    ),
                );
            }
            ctx.SetTarget(&bitmap);
            ctx.SetDpi(self.dpi, self.dpi);
            ctx.SetTransform(&Matrix3x2::translation(
                -offset.x as f32 * 96.0 / self.dpi,
                -offset.y as f32 * 96.0 / self.dpi,
            ));
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            ctx.BeginDraw();
            let transparent = c_transparent();
            ctx.Clear(Some(&transparent as *const D2D1_COLOR_F));

            let brush = ctx.CreateSolidColorBrush(&c_shell(), None).map_err(|e| {
                windows::core::Error::new(e.code(), format!("CreateSolidColorBrush: {e}"))
            })?;
            // M1 diagnostic: opaque marker across the whole target. Remove
            // after confirming DirectComposition presents this surface.
            set_color(&brush, &rgba(255, 0, 0, 1.0));
            ctx.FillRectangle(
                &rect(0.0, 0.0, self.size.outer_w(), self.size.height),
                &brush,
            );
            set_color(&brush, &c_shell());
            // Filled silhouette (opaque warm black).
            ctx.FillGeometry(&self.path, &brush, None::<&ID2D1Brush>);

            // Plinth and brass line are clipped to the silhouette with a layer
            // mask sharing the same path as fill/region/hit-test.
            let mut params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: rect(0.0, 0.0, self.size.outer_w(), self.size.height),
                geometricMask: ManuallyDrop::new(Some(self.path.clone())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            ctx.PushLayer(&params, None::<&ID2D1Layer>);

            let h = self.size.height;
            let e = self.size.ear;
            let body_w = self.size.body_w;

            // Deep plinth band at the bottom 6 DIP.
            set_color(&brush, &c_shell_deep());
            ctx.FillRectangle(&rect(0.0, h - PLINTH_H, self.size.outer_w(), h), &brush);
            // 1px brass line on top of the plinth, inset 8 from body edges.
            set_color(&brush, &c_brass());
            ctx.FillRectangle(
                &rect(e + 8.0, h - PLINTH_H, e + body_w - 8.0, h - PLINTH_H + 1.0),
                &brush,
            );

            match scene {
                Scene::Mini(mini) => {
                    // Charging progress in moss, inside the plinth.
                    if mini.charging {
                        if let Some(pct) = mini.pct {
                            let frac = (pct.min(100) as f32) / 100.0;
                            if frac > 0.0 {
                                set_color(&brush, &c_moss());
                                ctx.FillRectangle(
                                    &rect(
                                        e + 8.0,
                                        h - 4.0,
                                        e + 8.0 + (body_w - 16.0) * frac,
                                        h - 2.0,
                                    ),
                                    &brush,
                                );
                            }
                        }
                    }
                    ctx.PopLayer();
                    release_layer(&mut params);
                    self.draw_mini(&ctx, &brush, mini)?;
                }
                Scene::Panel(panel) => {
                    ctx.PopLayer();
                    release_layer(&mut params);
                    self.draw_panel(&ctx, &brush, panel)?;
                }
            }

            ctx.EndDraw(None, None).map_err(|e| {
                windows::core::Error::new(e.code(), format!("Direct2D EndDraw: {e}"))
            })?;
            ctx.SetTarget(None::<&windows::Win32::Graphics::Direct2D::ID2D1Image>);
            self.surface
                .EndDraw()
                .map_err(|e| windows::core::Error::new(e.code(), format!("EndDraw: {e}")))?;
            self.dcomp
                .Commit()
                .map_err(|e| windows::core::Error::new(e.code(), format!("Commit: {e}")))?;
        }
        Ok(())
    }

    // Remaining token helpers are kept for the pages that follow M1.
    #[allow(dead_code)]
    fn _tokens() -> (D2D1_COLOR_F, D2D1_COLOR_F, D2D1_COLOR_F) {
        (c_honey(), c_danger(), c_accent())
    }

    unsafe fn draw_mini(
        &self,
        ctx: &ID2D1DeviceContext,
        brush: &ID2D1SolidColorBrush,
        mini: &MiniScene,
    ) -> Result<()> {
        let w = self.size.outer_w();
        let h = self.size.height;
        let content_h = h - PLINTH_H;
        let e = self.size.ear;
        let body_w = self.size.body_w;

        match &mini.kind {
            MiniKind::Clock => {
                let center = rect(e, 0.0, e + body_w, content_h);
                set_color(brush, &c_ink());
                draw_text(ctx, brush, &mini.time, &self.fmt_clock, center);

                if let Some(pct) = mini.pct {
                    let text = format!("{pct}%");
                    if mini.charging {
                        // Percentage on the left, moss battery icon on the right.
                        set_color(brush, &c_ink2());
                        draw_text(
                            ctx,
                            brush,
                            &text,
                            &self.fmt_battery,
                            rect(e + 12.0, 0.0, e + 48.0, content_h),
                        );
                        set_color(brush, &c_moss());
                        draw_battery_icon(ctx, brush, w - e - 26.0, content_h / 2.0, pct);
                    } else {
                        let color = if pct <= 15 { c_danger() } else { c_ink2() };
                        set_color(brush, &color);
                        draw_text(
                            ctx,
                            brush,
                            &text,
                            &self.fmt_battery,
                            rect(w - e - 52.0, 0.0, w - e - 12.0, content_h),
                        );
                    }
                }
            }
            MiniKind::Eyes {
                gaze,
                closed,
                hover,
            } => {
                let cx = w / 2.0;
                let cy = content_h / 2.0;
                // 10x14 parchment lozenges, 12 apart; hover widens by 1.
                let base_w: f32 = if *hover { 11.0 } else { 10.0 };
                let base_h: f32 = if *hover { 15.0 } else { 14.0 };
                let eye_h = lerp(2.0, base_h, 1.0 - closed.clamp(0.0, 1.0));
                let eye_w = base_w;
                let radius: f32 = (eye_w / 2.0).min(eye_h / 2.0);

                for side in [-1.0_f32, 1.0] {
                    let ex = cx + side * 11.0;
                    set_color(brush, &c_ink());
                    let eye = D2D1_ROUNDED_RECT {
                        rect: rect(
                            ex - eye_w / 2.0,
                            cy - eye_h / 2.0,
                            ex + eye_w / 2.0,
                            cy + eye_h / 2.0,
                        ),
                        radiusX: radius,
                        radiusY: radius,
                    };
                    ctx.FillRoundedRectangle(&eye, brush);

                    if *closed < 0.7 && eye_h > 4.0 {
                        // Espresso pupil 3.5 across, shifted by gaze within 1.5.
                        let px = ex + gaze.0.clamp(-1.5, 1.5);
                        let py = cy + gaze.1.clamp(-1.5, 1.5);
                        set_color(brush, &c_espresso());
                        let pupil = D2D1_ELLIPSE {
                            point: Vector2::new(px, py),
                            radiusX: 1.75,
                            radiusY: 1.75,
                        };
                        ctx.FillEllipse(&pupil, brush);
                    }
                }

                if mini.charging {
                    if let Some(pct) = mini.pct {
                        set_color(brush, &c_moss());
                        draw_battery_icon(ctx, brush, w - e - 26.0, cy, pct);
                    }
                }
            }
        }
        Ok(())
    }

    unsafe fn draw_panel(
        &self,
        ctx: &ID2D1DeviceContext,
        brush: &ID2D1SolidColorBrush,
        panel: &PanelScene,
    ) -> Result<()> {
        let e = self.size.ear;
        let body_w = self.size.body_w;
        let x0 = e + 16.0;
        let x1 = e + body_w - 16.0;

        // Header: title 18 Fraunces, meta 11 right, 24x2 terracotta underline.
        set_color(brush, &c_ink());
        draw_text(
            ctx,
            brush,
            &panel.title,
            &self.fmt_title,
            rect(x0, 12.0, x0 + 240.0, 44.0),
        );
        set_color(brush, &c_accent());
        ctx.FillRectangle(&rect(x0, 40.0, x0 + 24.0, 42.0), brush);
        set_color(brush, &c_ink2());
        draw_text(
            ctx,
            brush,
            &panel.meta,
            &self.fmt_meta,
            rect(x1 - 240.0, 16.0, x1, 34.0),
        );

        // Content (prototype shows real clock, date and battery status).
        set_color(brush, &c_ink());
        draw_text(
            ctx,
            brush,
            &panel.clock,
            &self.fmt_big_clock,
            rect(x0, 50.0, x0 + 300.0, 98.0),
        );
        set_color(brush, &c_ink2());
        draw_text(
            ctx,
            brush,
            &panel.date,
            &self.fmt_date,
            rect(x0, 100.0, x1, 118.0),
        );
        set_color(brush, &c_ink3());
        draw_text(
            ctx,
            brush,
            &panel.status,
            &self.fmt_date,
            rect(x0, 122.0, x1, 142.0),
        );

        // Divider above the tab rail.
        set_color(brush, &c_line());
        ctx.FillRectangle(&rect(x0, 152.0, x1, 153.0), brush);

        // Rail: two 24px arrow zones + eight 50px tabs = 448px content width.
        let rail_y = 156.0;
        let arrow_w = 24.0;
        let tabs_x = x0 + arrow_w;
        let tab_w = (x1 - x0 - 2.0 * arrow_w) / 8.0;

        if panel.rail_hover {
            set_color(brush, &c_ink3());
            // Left chevron.
            let la = D2D1_ROUNDED_RECT {
                rect: rect(x0 + 9.0, rail_y + 11.0, x0 + 11.0, rail_y + 21.0),
                radiusX: 1.0,
                radiusY: 1.0,
            };
            ctx.FillRoundedRectangle(&la, brush);
            // Right chevron.
            let ra = D2D1_ROUNDED_RECT {
                rect: rect(x1 - 11.0, rail_y + 11.0, x1 - 9.0, rail_y + 21.0),
                radiusX: 1.0,
                radiusY: 1.0,
            };
            ctx.FillRoundedRectangle(&ra, brush);
        }

        for (i, label) in TAB_LABELS.iter().enumerate() {
            let tx = tabs_x + tab_w * i as f32;
            let active = i == panel.selected;
            let fmt = if active {
                &self.fmt_tab_active
            } else {
                &self.fmt_tab_idle
            };
            let color = if active { c_ink() } else { c_ink3() };
            set_color(brush, &color);
            draw_text(
                ctx,
                brush,
                label,
                fmt,
                rect(tx, rail_y, tx + tab_w, rail_y + 32.0),
            );
            if active {
                let cx = tx + tab_w / 2.0;
                set_color(brush, &c_accent());
                ctx.FillRectangle(
                    &rect(cx - 12.0, rail_y + 29.0, cx + 12.0, rail_y + 31.0),
                    brush,
                );
            }
        }
        Ok(())
    }
}

fn release_layer(params: &mut D2D1_LAYER_PARAMETERS1) {
    unsafe {
        ManuallyDrop::drop(&mut params.geometricMask);
        ManuallyDrop::drop(&mut params.opacityBrush);
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

/// Simple moss battery glyph: 14px wide, fill proportional to charge.
fn draw_battery_icon(
    ctx: &ID2D1DeviceContext,
    brush: &ID2D1SolidColorBrush,
    x: f32,
    cy: f32,
    pct: u32,
) {
    let w = 13.0;
    let h = 8.0;
    let top = cy - h / 2.0;
    unsafe {
        let body = D2D1_ROUNDED_RECT {
            rect: rect(x, top, x + w, top + h),
            radiusX: 2.0,
            radiusY: 2.0,
        };
        ctx.FillRoundedRectangle(&body, brush);
        // Terminal nub.
        let nub = D2D1_ROUNDED_RECT {
            rect: rect(x + w + 1.0, cy - 2.0, x + w + 2.0, cy + 2.0),
            radiusX: 0.6,
            radiusY: 0.6,
        };
        ctx.FillRoundedRectangle(&nub, brush);

        // Hollow the body by painting the shell colour inside.
        let inner = D2D1_ROUNDED_RECT {
            rect: rect(x + 1.4, top + 1.4, x + w - 1.4, top + h - 1.4),
            radiusX: 1.0,
            radiusY: 1.0,
        };
        let shell = c_shell();
        set_color(brush, &shell);
        ctx.FillRoundedRectangle(&inner, brush);

        // Fill level.
        let frac = (pct.min(100) as f32) / 100.0;
        if frac > 0.0 {
            let max_w = w - 2.8 - 1.0;
            let fill = D2D1_ROUNDED_RECT {
                rect: rect(
                    x + 1.4,
                    top + 1.4,
                    x + 1.4 + (max_w * frac).max(0.8),
                    top + h - 1.4,
                ),
                radiusX: 0.6,
                radiusY: 0.6,
            };
            let moss = c_moss();
            set_color(brush, &moss);
            ctx.FillRoundedRectangle(&fill, brush);
        }
    }
}
