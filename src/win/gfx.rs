//! Drawing with Direct2D and DirectWrite. All sizes are in logical pixels.

use crate::svg::{self, Seg};
use std::collections::HashMap;
use windows::core::{w, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Gdi::{
    GetSysColor, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT,
    SYS_COLOR_INDEX,
};
use windows_numerics::Vector2;

pub type Color = D2D1_COLOR_F;

pub const fn rgba(hex: u32, a: f32) -> Color {
    Color {
        r: ((hex >> 16) & 255) as f32 / 255.0,
        g: ((hex >> 8) & 255) as f32 / 255.0,
        b: (hex & 255) as f32 / 255.0,
        a,
    }
}

const fn rgb(hex: u32) -> Color {
    rgba(hex, 1.0)
}

fn system(index: SYS_COLOR_INDEX) -> Color {
    let c = unsafe { GetSysColor(index) };
    rgb((c & 255) << 16 | (c & 0xFF00) | (c >> 16) & 255)
}

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub back: Color,
    pub text: Color,
    pub soft: Color,
    pub tile: Color,
    pub hover: Color,
    pub line: Color,
    pub on: Color,
    pub on_text: Color,
    pub track: Color,
    pub knob: Color,
    pub button: Color,
    pub button_text: Color,
    /// Strength of tiles that cannot be used.
    pub faded: f32,
}

impl Palette {
    pub fn current() -> Palette {
        if super::system::contrast_on() {
            // The colours the user picked for the contrast theme, and no others.
            let (text, highlight) = (system(COLOR_WINDOWTEXT), system(COLOR_HIGHLIGHT));
            let back = system(COLOR_WINDOW);
            return Palette {
                dark: back.r + back.g + back.b < 1.5,
                back,
                text,
                soft: text,
                tile: back,
                hover: back,
                line: text,
                on: highlight,
                on_text: system(COLOR_HIGHLIGHTTEXT),
                track: system(COLOR_GRAYTEXT),
                knob: system(COLOR_BTNTEXT),
                button: highlight,
                button_text: system(COLOR_HIGHLIGHTTEXT),
                faded: 0.7,
            };
        }
        let shared = Palette {
            dark: false,
            back: rgb(0xF6F7F5),
            text: rgb(0x10242B),
            soft: rgba(0x10242B, 0.74),
            tile: rgb(0xFFFFFF),
            hover: rgb(0xECEFED),
            line: rgba(0x0D2630, 0.14),
            on: rgb(0xF2A21B),
            on_text: rgb(0x1B1503),
            track: rgba(0x0D2630, 0.16),
            knob: rgb(0xFFFFFF),
            button: rgb(0x1F4B57),
            button_text: rgb(0xFFFFFF),
            faded: 0.55,
        };
        if !super::system::dark_on() {
            return shared;
        }
        Palette {
            dark: true,
            back: rgb(0x1B2326),
            text: rgb(0xEEF1EF),
            soft: rgba(0xEEF1EF, 0.74),
            tile: rgb(0x273135),
            hover: rgb(0x303C41),
            line: rgba(0xFFFFFF, 0.12),
            track: rgba(0xFFFFFF, 0.16),
            button: rgb(0x2F6B7B),
            ..shared
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn grow(&self, by: f32) -> Rect {
        Rect::new(self.x - by, self.y - by, self.w + 2.0 * by, self.h + 2.0 * by)
    }

    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }

    fn rounded(&self, radius: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT { rect: self.d2d(), radiusX: radius, radiusY: radius }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Title,
    Strong,
    Text,
    /// Like `Text`, over several lines.
    Para,
    Large,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Gfx {
    factory: ID2D1Factory,
    target: Option<ID2D1HwndRenderTarget>,
    round: ID2D1StrokeStyle,
    dash: ID2D1StrokeStyle,
    fonts: [IDWriteTextFormat; 5],
    icons: HashMap<&'static str, ID2D1PathGeometry>,
}

impl Gfx {
    pub fn new() -> Result<Gfx> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let style = |dash| D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0,
                dashStyle: dash,
                dashOffset: 0.0,
            };
            let font = |size: f32, weight, wrap| -> Result<IDWriteTextFormat> {
                let f = write.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-us"),
                )?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
                let dots = write.CreateEllipsisTrimmingSign(&f)?;
                let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                f.SetTrimming(&trim, &dots)?;
                Ok(f)
            };
            Ok(Gfx {
                round: factory.CreateStrokeStyle(&style(D2D1_DASH_STYLE_SOLID), None)?,
                dash: factory.CreateStrokeStyle(&style(D2D1_DASH_STYLE_DASH), None)?,
                fonts: [
                    font(15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?,
                    font(12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?,
                    font(12.0, DWRITE_FONT_WEIGHT_NORMAL, false)?,
                    font(12.0, DWRITE_FONT_WEIGHT_NORMAL, true)?,
                    font(18.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?,
                ],
                factory,
                target: None,
                icons: HashMap::new(),
            })
        }
    }

    /// Runs `draw` on a window of this size in real pixels.
    pub fn paint(&mut self, hwnd: HWND, width: u32, height: u32, scale: f32, draw: impl FnOnce(&mut Canvas)) {
        let size = D2D_SIZE_U { width, height };
        unsafe {
            if self.target.is_none() {
                let props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd,
                    pixelSize: size,
                    presentOptions: D2D1_PRESENT_OPTIONS_NONE,
                };
                self.target = self.factory.CreateHwndRenderTarget(&Default::default(), &props).ok();
            }
            let Some(target) = self.target.clone() else { return };
            let _ = target.Resize(&size);
            target.SetDpi(96.0 * scale, 96.0 * scale);
            let Ok(brush) = target.CreateSolidColorBrush(&rgb(0), None) else {
                self.target = None;
                return;
            };
            target.BeginDraw();
            draw(&mut Canvas { gfx: self, target: &target, brush, alpha: 1.0 });
            // The graphics driver was reset: start again with a new target.
            if target.EndDraw(None, None).is_err() {
                self.target = None;
            }
        }
    }

    fn icon(&mut self, path: &'static str) -> Option<ID2D1PathGeometry> {
        if let Some(g) = self.icons.get(path) {
            return Some(g.clone());
        }
        let g = unsafe { self.build(path).ok()? };
        self.icons.insert(path, g.clone());
        Some(g)
    }

    unsafe fn build(&self, path: &str) -> Result<ID2D1PathGeometry> {
        unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let sink = g.Open()?;
            let mut open = false;
            let at = |x: f32, y: f32| Vector2 { X: x, Y: y };
            let mut start = at(0.0, 0.0);
            for seg in svg::parse(path).unwrap_or_default() {
                if !open && !matches!(seg, Seg::Move(..) | Seg::Close) {
                    // After a close the next line starts where the figure began.
                    sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
                    open = true;
                }
                match seg {
                    Seg::Move(x, y) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        start = at(x, y);
                        open = false;
                    }
                    Seg::Line(x, y) => sink.AddLine(at(x, y)),
                    Seg::Cubic(c) => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: at(c[0], c[1]),
                        point2: at(c[2], c[3]),
                        point3: at(c[4], c[5]),
                    }),
                    Seg::Close => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        }
                        open = false;
                    }
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            Ok(g)
        }
    }
}

pub struct Canvas<'a> {
    gfx: &'a mut Gfx,
    target: &'a ID2D1HwndRenderTarget,
    brush: ID2D1SolidColorBrush,
    /// Applied to every colour that follows.
    pub alpha: f32,
}

impl Canvas<'_> {
    fn ink(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&Color { a: c.a * self.alpha, ..c }) };
        &self.brush
    }

    pub fn clear(&self, c: Color) {
        unsafe { self.target.Clear(Some(&c)) };
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        unsafe { self.target.FillRoundedRectangle(&r.rounded(radius), self.ink(c)) };
    }

    pub fn outline(&self, r: Rect, radius: f32, width: f32, c: Color) {
        unsafe {
            self.target.DrawRoundedRectangle(&r.grow(-width / 2.0).rounded(radius), self.ink(c), width, None);
        }
    }

    pub fn dashed(&self, r: Rect, radius: f32, c: Color) {
        unsafe {
            self.target.DrawRoundedRectangle(&r.grow(-0.75).rounded(radius), self.ink(c), 1.5, &self.gfx.dash);
        }
    }

    pub fn dot(&self, x: f32, y: f32, radius: f32, c: Color) {
        let e = D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: radius, radiusY: radius };
        unsafe { self.target.FillEllipse(&e, self.ink(c)) };
    }

    pub fn text(&self, s: &str, font: Font, align: Align, r: Rect, c: Color) {
        let f = &self.gfx.fonts[font as usize];
        let s: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let _ = f.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            self.target.DrawText(
                &s,
                f,
                &r.d2d(),
                self.ink(c),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    /// Draws a 24 by 24 icon with its top left corner at `x`, `y`.
    pub fn icon(&mut self, path: &'static str, x: f32, y: f32, size: f32, c: Color) {
        let Some(g) = self.gfx.icon(path) else { return };
        let k = size / 24.0;
        unsafe {
            let m = windows_numerics::Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: x, M32: y };
            self.target.SetTransform(&m);
            self.target.DrawGeometry(&g, self.ink(c), 1.7, &self.gfx.round);
            self.target.SetTransform(&windows_numerics::Matrix3x2::identity());
        }
    }
}
