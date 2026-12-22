//! Legacy inline-SVG icon set drawn as native Direct2D strokes.
//!
//! The legacy app ships no icon font: every glyph is an inline
//! `<svg viewBox="0 0 24 24">` with `fill:none; stroke:currentColor`.
//! This module keeps the same 24x24 user units, parses the `d` attribute
//! into a small segment list, and strokes it with a round cap/join style so
//! the rendered weight matches the web originals instead of a Segoe glyph.

#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::HashMap;

use windows::core::{Interface, Result};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
    D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND,
    D2D1_DASH_STYLE_SOLID, D2D1_LINE_JOIN_ROUND, D2D1_QUADRATIC_BEZIER_SEGMENT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, ID2D1DeviceContext, ID2D1Factory, ID2D1Geometry,
    ID2D1GeometrySink, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};

/// Legacy icon paths (viewBox `0 0 24 24`, stroke-only).
/// `shelf`/`clipboard_tab` reproduce the external legacy tab assets that are
/// not vendored in the research checkout.
const ICONS: &[(&str, &str)] = &[
    ("chevron_prev", "M15 6l-6 6 6 6"),
    ("chevron_next", "M9 6l6 6-6 6"),
    ("bell", "M6 9a6 6 0 1 1 12 0c0 4 1.5 5.5 2 6H4c.5-.5 2-2 2-6ZM10 19a2 2 0 0 0 4 0"),
    ("check", "m5 12 4 4L19 6"),
    ("close", "M6 6l12 12M18 6 6 18"),
    ("clock", "M20 12a8 8 0 1 1-16 0 8 8 0 0 1 16 0zM12 7v5l3 2"),
    ("drop", "M12 3c3.5 4.2 6 7.4 6 10.5a6 6 0 0 1-12 0C6 10.4 8.5 7.2 12 3z"),
    (
        "trash",
        "M4 7h16M10 4h4l1 3H9l1-3Zm3 3 1 13h8l1-13M10 10v7M14 10v7",
    ),
    ("folder", "M3 7h7l2 2h9v11H3z"),
    ("file", "M6 3h8l4 4v14H6zM14 3v5h5M9 13h6M9 17h5"),
    (
        "copy",
        "M9 9H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2zM15 15h4a2 2 0 0 0 2-2v-4a2 2 0 0 0-2-2h-4a2 2 0 0 0-2 2v4a2 2 0 0 0 2 2zM9 15v4a2 2 0 0 0 2 2h4a2 2 0 0 0 2-2v-4",
    ),
    (
        "clipboard",
        "M8 5H6v15h12V5h-2M10.5 3h3a1.5 1.5 0 0 1 1.5 1.5v1a1.5 1.5 0 0 1-1.5 1.5h-3A1.5 1.5 0 0 1 9 5.5v-1A1.5 1.5 0 0 1 10.5 3zM9 12h6M9 15h4",
    ),
    (
        "clipboard_tab",
        "M8 5H6v15h12V5h-2M10.5 3h3a1.5 1.5 0 0 1 1.5 1.5v1a1.5 1.5 0 0 1-1.5 1.5h-3A1.5 1.5 0 0 1 9 5.5v-1A1.5 1.5 0 0 1 10.5 3zM9 14h6",
    ),
    (
        "clipboard_img",
        "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM10 9a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0zM4 18l5-5 4 4 3-3 4 4",
    ),
    ("text_lines", "M5 7h14M5 12h10M5 17h7"),
    ("cabinet", "M4 3h16v18H4zM4 12h16M10 7.5h4M10 16.5h4"),
];

#[derive(Clone, Copy)]
enum Seg {
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Quad(f32, f32, f32, f32),
    /// x, y, rx, ry, rotation, large-arc, sweep
    Arc(f32, f32, f32, f32, f32, bool, bool),
}

struct Sub {
    sx: f32,
    sy: f32,
    segs: Vec<Seg>,
    closed: bool,
}

enum Tok {
    Cmd(char),
    Num(f32),
}

/// Lexer for SVG path data: commands and numbers, nothing else.
fn lex(d: &str) -> Vec<Tok> {
    let b = d.as_bytes();
    let mut i = 0usize;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() || c == b',' {
            i += 1;
            continue;
        }
        if c.is_ascii_alphabetic() {
            out.push(Tok::Cmd(c as char));
            i += 1;
            continue;
        }
        let start = i;
        if c == b'-' || c == b'+' {
            i += 1;
        }
        let mut digits = false;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            digits = true;
        }
        if i < b.len() && b[i] == b'.' {
            i += 1;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
                digits = true;
            }
        }
        if digits && i < b.len() && (b[i] == b'e' || b[i] == b'E') {
            let save = i;
            i += 1;
            if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
                i += 1;
            }
            let mut exp = false;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
                exp = true;
            }
            if !exp {
                i = save;
            }
        }
        if !digits {
            i += 1;
            continue;
        }
        if let Ok(v) = std::str::from_utf8(&b[start..i]).unwrap_or("").parse::<f32>() {
            out.push(Tok::Num(v));
        }
    }
    out
}

/// Parse an SVG path into subpaths of line/curve/arc segments.
fn parse(d: &str) -> Vec<Sub> {
    let t = lex(d);
    let mut i = 0usize;
    let mut subs: Vec<Sub> = Vec::new();
    let mut segs: Vec<Seg> = Vec::new();
    let mut cur = (0f32, 0f32);
    let mut start = (0f32, 0f32);
    let mut open = false;
    let mut cmd = 'M';
    let mut ctrl: Option<(f32, f32)> = None;

    let num = |i: &mut usize| -> f32 {
        match t.get(*i) {
            Some(Tok::Num(v)) => {
                *i += 1;
                *v
            }
            _ => 0.0,
        }
    };

    while i < t.len() {
        let c = match &t[i] {
            Tok::Cmd(c) => {
                i += 1;
                *c
            }
            // Implicit repeat: M/m becomes L/l, everything else repeats as-is.
            Tok::Num(_) => match cmd {
                'M' => 'L',
                'm' => 'l',
                other => other,
            },
        };
        let rel = c.is_ascii_lowercase();
        let k = c.to_ascii_uppercase();
        match k {
            'M' => {
                if open {
                    subs.push(Sub {
                        sx: start.0,
                        sy: start.1,
                        segs: std::mem::take(&mut segs),
                        closed: false,
                    });
                }
                let x = num(&mut i) + if rel { cur.0 } else { 0.0 };
                let y = num(&mut i) + if rel { cur.1 } else { 0.0 };
                cur = (x, y);
                start = cur;
                open = true;
                ctrl = None;
                cmd = if rel { 'm' } else { 'M' };
            }
            'L' => {
                let x = num(&mut i) + if rel { cur.0 } else { 0.0 };
                let y = num(&mut i) + if rel { cur.1 } else { 0.0 };
                segs.push(Seg::Line(x, y));
                cur = (x, y);
                ctrl = None;
                cmd = c;
            }
            'H' => {
                let x = num(&mut i) + if rel { cur.0 } else { 0.0 };
                segs.push(Seg::Line(x, cur.1));
                cur = (x, cur.1);
                ctrl = None;
                cmd = c;
            }
            'V' => {
                let y = num(&mut i) + if rel { cur.1 } else { 0.0 };
                segs.push(Seg::Line(cur.0, y));
                cur = (cur.0, y);
                ctrl = None;
                cmd = c;
            }
            'C' => {
                let (ox, oy) = if rel { cur } else { (0.0, 0.0) };
                let a = num(&mut i) + ox;
                let b = num(&mut i) + oy;
                let c2 = num(&mut i) + ox;
                let d = num(&mut i) + oy;
                let e = num(&mut i) + ox;
                let f = num(&mut i) + oy;
                segs.push(Seg::Cubic(a, b, c2, d, e, f));
                ctrl = Some((c2, d));
                cur = (e, f);
                cmd = c;
            }
            'S' => {
                let (ox, oy) = if rel { cur } else { (0.0, 0.0) };
                let (cx, cy) = match ctrl {
                    Some((px, py)) => (2.0 * cur.0 - px, 2.0 * cur.1 - py),
                    None => cur,
                };
                let c2 = num(&mut i) + ox;
                let d = num(&mut i) + oy;
                let e = num(&mut i) + ox;
                let f = num(&mut i) + oy;
                segs.push(Seg::Cubic(cx, cy, c2, d, e, f));
                ctrl = Some((c2, d));
                cur = (e, f);
                cmd = c;
            }
            'Q' => {
                let (ox, oy) = if rel { cur } else { (0.0, 0.0) };
                let a = num(&mut i) + ox;
                let b = num(&mut i) + oy;
                let e = num(&mut i) + ox;
                let f = num(&mut i) + oy;
                segs.push(Seg::Quad(a, b, e, f));
                ctrl = Some((a, b));
                cur = (e, f);
                cmd = c;
            }
            'T' => {
                let (ox, oy) = if rel { cur } else { (0.0, 0.0) };
                let (ax, ay) = match ctrl {
                    Some((px, py)) => (2.0 * cur.0 - px, 2.0 * cur.1 - py),
                    None => cur,
                };
                let e = num(&mut i) + ox;
                let f = num(&mut i) + oy;
                segs.push(Seg::Quad(ax, ay, e, f));
                ctrl = Some((ax, ay));
                cur = (e, f);
                cmd = c;
            }
            'A' => {
                let (ox, oy) = if rel { cur } else { (0.0, 0.0) };
                let rx = num(&mut i);
                let ry = num(&mut i);
                let rot = num(&mut i);
                let large = num(&mut i) != 0.0;
                let sweep = num(&mut i) != 0.0;
                let x = num(&mut i) + ox;
                let y = num(&mut i) + oy;
                segs.push(Seg::Arc(x, y, rx, ry, rot, large, sweep));
                cur = (x, y);
                ctrl = None;
                cmd = c;
            }
            'Z' => {
                if open {
                    subs.push(Sub {
                        sx: start.0,
                        sy: start.1,
                        segs: std::mem::take(&mut segs),
                        closed: true,
                    });
                }
                cur = start;
                open = false;
                ctrl = None;
                cmd = c;
            }
            _ => break,
        }
    }
    if open {
        subs.push(Sub {
            sx: start.0,
            sy: start.1,
            segs,
            closed: false,
        });
    }
    subs
}

fn build(factory: &ID2D1Factory, subs: &[Sub], k: f32) -> Result<ID2D1Geometry> {
    let pg = unsafe { factory.CreatePathGeometry() }?;
    let sink: ID2D1GeometrySink = unsafe { pg.Open() }?;
    for s in subs {
        unsafe {
            sink.BeginFigure(Vector2::new(s.sx * k, s.sy * k), D2D1_FIGURE_BEGIN_FILLED);
            for g in &s.segs {
                match *g {
                    Seg::Line(x, y) => sink.AddLine(Vector2::new(x * k, y * k)),
                    Seg::Cubic(a, b, c, d, e, f) => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: Vector2::new(a * k, b * k),
                        point2: Vector2::new(c * k, d * k),
                        point3: Vector2::new(e * k, f * k),
                    }),
                    Seg::Quad(a, b, x, y) => sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                        point1: Vector2::new(a * k, b * k),
                        point2: Vector2::new(x * k, y * k),
                    }),
                    Seg::Arc(x, y, rx, ry, rot, large, sweep) => {
                        sink.AddArc(&D2D1_ARC_SEGMENT {
                            point: Vector2::new(x * k, y * k),
                            size: D2D_SIZE_F {
                                width: rx * k,
                                height: ry * k,
                            },
                            rotationAngle: rot,
                            sweepDirection: if sweep {
                                D2D1_SWEEP_DIRECTION_CLOCKWISE
                            } else {
                                D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                            },
                            arcSize: if large {
                                D2D1_ARC_SIZE_LARGE
                            } else {
                                D2D1_ARC_SIZE_SMALL
                            },
                        })
                    }
                }
            }
            sink.EndFigure(if s.closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
        }
    }
    unsafe { sink.Close()? };
    Ok(unsafe { pg.cast()? })
}

pub struct Icons {
    factory: ID2D1Factory,
    subs: HashMap<&'static str, Vec<Sub>>,
    geo: RefCell<HashMap<(&'static str, u32), ID2D1Geometry>>,
    round: ID2D1StrokeStyle,
}

impl Icons {
    pub fn new(factory: &ID2D1Factory) -> Result<Self> {
        let props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            dashStyle: D2D1_DASH_STYLE_SOLID,
            dashOffset: 0.0,
        };
        let round = unsafe { factory.CreateStrokeStyle(&props, None) }?;
        let mut subs = HashMap::new();
        for (name, d) in ICONS {
            subs.insert(*name, parse(d));
        }
        Ok(Self {
            factory: factory.clone(),
            subs,
            geo: RefCell::new(HashMap::new()),
            round,
        })
    }

    fn geometry(&self, name: &str, px: f32) -> Option<ID2D1Geometry> {
        let q = (px * 2.0).round().max(1.0) as u32;
        // Resolve the `'static` key from the icon table so the cache (which
        // outlives this call) can own it.
        let (key, subs) = self.subs.get_key_value(name)?;
        let key = *key;
        if let Some(g) = self.geo.borrow().get(&(key, q)) {
            return Some(g.clone());
        }
        // viewBox is 24 user units wide -> scale to the requested pixel box.
        let g = build(&self.factory, subs, q as f32 / 48.0).ok()?;
        self.geo.borrow_mut().insert((key, q), g.clone());
        Some(g)
    }

    /// Stroke `name` into the `px`-sized box whose top-left is `(x, y)`.
    ///
    /// Geometry is cached at the origin, so the context transform is nudged by
    /// `(x, y)` for the draw and restored right after.
    pub fn draw(
        &self,
        ctx: &ID2D1DeviceContext,
        brush: &ID2D1SolidColorBrush,
        name: &str,
        x: f32,
        y: f32,
        px: f32,
        stroke: f32,
    ) {
        let Some(g) = self.geometry(name, px) else {
            return;
        };
        let mut old = Matrix3x2::default();
        unsafe { ctx.GetTransform(&mut old) };
        let moved = Matrix3x2 {
            m11: old.m11,
            m12: old.m12,
            m21: old.m21,
            m22: old.m22,
            m31: x * old.m11 + y * old.m21 + old.m31,
            m32: x * old.m12 + y * old.m22 + old.m32,
        };
        unsafe { ctx.SetTransform(&moved) };
        let _ = unsafe { ctx.DrawGeometry(&g, brush, stroke, &self.round) };
        unsafe { ctx.SetTransform(&old) };
    }
}
