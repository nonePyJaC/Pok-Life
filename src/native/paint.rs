//! GDI drawing primitives shared by every panel page. Coordinates are 96-DPI logical pixels;
//! callers map them to the monitor DPI with `MM_ANISOTROPIC`.

use super::wide;
use crate::theme::{Layer, Theme, HEADER_H, HEADER_W};
use std::cell::RefCell;
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::*,
};

pub(super) fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

/// GDI wants 0x00BBGGRR.
pub(super) fn rgb(c: u32) -> u32 {
    (c >> 16) | (c & 0xff00) | ((c & 255) << 16)
}

/// Linear blend from `a` to `b`, `t` in 0..=255.
pub(super) fn mix(a: u32, b: u32, t: u32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = ((a >> s) & 255, (b >> s) & 255);
        ((x * (255 - t) + y * t) / 255) << s
    };
    ch(16) | ch(8) | ch(0)
}

#[derive(Clone, PartialEq)]
pub(super) struct Portrait {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

impl From<&crate::sprite::Frame> for Portrait {
    fn from(f: &crate::sprite::Frame) -> Self {
        Self {
            width: f.width,
            height: f.height,
            pixels: f.pixels.clone(),
        }
    }
}

impl Portrait {
    fn bounds(&self) -> Option<(i32, i32, i32, i32)> {
        let mut b = (self.width, self.height, 0, 0);
        for (i, _) in self
            .pixels
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, p)| p[3] > 32)
        {
            let (x, y) = (i as i32 % self.width, i as i32 / self.width);
            b = (b.0.min(x), b.1.min(y), b.2.max(x + 1), b.3.max(y + 1));
        }
        (b.2 > b.0 && b.3 > b.1).then_some(b)
    }
}

pub(super) struct Paint {
    pub dc: HDC,
    fonts: RefCell<Vec<((i32, i32), HFONT)>>,
}

impl Drop for Paint {
    fn drop(&mut self) {
        for (_, font) in self.fonts.get_mut().drain(..) {
            // SAFETY: fonts were created by this painter and are no longer selected.
            unsafe { DeleteObject(font) };
        }
    }
}

pub(super) const LEFT: u32 = DT_LEFT;
pub(super) const CENTER: u32 = DT_CENTER;
pub(super) const RIGHT: u32 = DT_RIGHT;

/// SAFETY for all methods: `dc` must be a valid device context for the painter's lifetime.
impl Paint {
    pub fn new(dc: HDC) -> Self {
        Self {
            dc,
            fonts: RefCell::new(Vec::new()),
        }
    }

    fn font(&self, size: i32, weight: i32) -> HFONT {
        let mut fonts = self.fonts.borrow_mut();
        if let Some((_, f)) = fonts.iter().find(|(k, _)| *k == (size, weight)) {
            return *f;
        }
        let face = wide("Microsoft YaHei UI");
        let font = unsafe {
            CreateFontW(
                -size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                face.as_ptr(),
            )
        };
        fonts.push(((size, weight), font));
        font
    }

    pub unsafe fn fill(&self, r: RECT, color: u32) {
        SetDCBrushColor(self.dc, rgb(color));
        FillRect(self.dc, &r, GetStockObject(DC_BRUSH) as HBRUSH);
    }

    unsafe fn brush(&self, color: u32) {
        SelectObject(self.dc, GetStockObject(NULL_PEN));
        SelectObject(self.dc, GetStockObject(DC_BRUSH));
        SetDCBrushColor(self.dc, rgb(color));
    }

    pub unsafe fn round(&self, r: RECT, radius: i32, color: u32) {
        self.brush(color);
        RoundRect(
            self.dc,
            r.left,
            r.top,
            r.right + 1,
            r.bottom + 1,
            radius * 2,
            radius * 2,
        );
    }

    pub unsafe fn ellipse(&self, r: RECT, color: u32) {
        self.brush(color);
        Ellipse(self.dc, r.left, r.top, r.right + 1, r.bottom + 1);
    }

    pub unsafe fn poly(&self, coords: &[(i32, i32)], color: u32) {
        self.brush(color);
        let pts: Vec<_> = coords.iter().map(|&(x, y)| POINT { x, y }).collect();
        Polygon(self.dc, pts.as_ptr(), pts.len() as i32);
    }

    /// Chunky pixel panel: notched outline, body, top highlight and bottom shade.
    pub unsafe fn frame(&self, r: RECT, outline: u32, body: u32) {
        let (x, y, w, h) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
        if w < 8 || h < 8 {
            return self.fill(r, body);
        }
        self.fill(rect(x + 2, y, w - 4, h), outline);
        self.fill(rect(x, y + 2, w, h - 4), outline);
        self.fill(rect(x + 2, y + 2, w - 4, h - 4), body);
        self.fill(rect(x + 4, y + 2, w - 8, 2), mix(body, 0xffffff, 110));
        self.fill(rect(x + 2, y + h - 5, w - 4, 3), mix(body, outline, 70));
    }

    /// Flat soft card with a 1px line, used for dense lists.
    pub unsafe fn card(&self, r: RECT, line: u32, body: u32) {
        self.round(r, 6, line);
        self.round(
            rect(
                r.left + 1,
                r.top + 1,
                r.right - r.left - 2,
                r.bottom - r.top - 2,
            ),
            5,
            body,
        );
    }

    pub unsafe fn text(&self, s: &str, r: RECT, size: i32, weight: i32, color: u32, align: u32) {
        self.draw_text(
            s,
            r,
            size,
            weight,
            color,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | align,
        );
    }

    /// Wrapped text clipped to `r`.
    pub unsafe fn para(&self, s: &str, r: RECT, size: i32, color: u32) {
        self.draw_text(
            s,
            r,
            size,
            400,
            color,
            DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS | DT_LEFT,
        );
    }

    unsafe fn draw_text(&self, s: &str, r: RECT, size: i32, weight: i32, color: u32, flags: u32) {
        let old = SelectObject(self.dc, self.font(size, weight));
        SetTextColor(self.dc, rgb(color));
        SetBkMode(self.dc, TRANSPARENT as i32);
        let mut bounds = r;
        let text: Vec<u16> = s.encode_utf16().collect();
        DrawTextW(
            self.dc,
            text.as_ptr(),
            text.len() as i32,
            &mut bounds,
            flags | DT_NOPREFIX,
        );
        SelectObject(self.dc, old);
    }

    pub unsafe fn text_width(&self, s: &str, size: i32, weight: i32) -> i32 {
        let old = SelectObject(self.dc, self.font(size, weight));
        let mut bounds = rect(0, 0, 2000, 100);
        let text: Vec<u16> = s.encode_utf16().collect();
        DrawTextW(
            self.dc,
            text.as_ptr(),
            text.len() as i32,
            &mut bounds,
            DT_SINGLELINE | DT_CALCRECT | DT_NOPREFIX,
        );
        SelectObject(self.dc, old);
        bounds.right - bounds.left
    }

    /// Rounded chip sized to its label; returns the chip's right edge.
    pub unsafe fn chip(&self, s: &str, x: i32, y: i32, h: i32, bg: u32, fg: u32) -> i32 {
        let w = self.text_width(s, 12, 500) + 16;
        self.round(rect(x, y, w, h), h / 2, bg);
        self.text(s, rect(x, y, w, h), 12, 500, fg, CENTER);
        x + w
    }

    pub unsafe fn bar(&self, r: RECT, value: i32, color: u32, track: u32) {
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        self.round(r, h / 2, track);
        let amount = (w * value.clamp(0, 100) + 50) / 100;
        if amount > 0 {
            self.round(rect(r.left, r.top, amount.max(h), h), h / 2, color);
            self.fill(
                rect(r.left + h / 2, r.top + 1, (amount - h).max(0), 1),
                mix(color, 0xffffff, 90),
            );
        }
    }

    /// Draws a sprite centred on `cx` with its feet on `base`, scaled to fit `max_w × max_h`.
    /// `tint` paints a flat silhouette instead of the real colours.
    pub unsafe fn portrait(
        &self,
        pic: &Portrait,
        cx: i32,
        base: i32,
        max_w: i32,
        max_h: i32,
        tint: Option<u32>,
        shadow: Option<u32>,
    ) {
        let Some((l, t, r, b)) = pic.bounds() else {
            return;
        };
        let limit = if max_h >= 130 && pic.width <= 16 {
            11
        } else {
            5
        };
        let scale = (max_w / (r - l)).min(max_h / (b - t)).clamp(1, limit);
        let left = cx - (r - l) * scale / 2;
        let top = base - (b - t) * scale;
        if let Some(shadow) = shadow {
            self.ellipse(
                rect(
                    cx - (r - l) * scale / 2 + 2,
                    base - 4,
                    (r - l) * scale - 4,
                    8,
                ),
                shadow,
            );
        }
        for y in t..b {
            // Merge horizontal runs of the same colour to keep the GDI call count low.
            let mut x = l;
            while x < r {
                let i = ((y * pic.width + x) * 4) as usize;
                let p = &pic.pixels[i..i + 4];
                if p[3] <= 32 {
                    x += 1;
                    continue;
                }
                let channel = |v: u8| u32::from(v) * 255 / u32::from(p[3]);
                let color =
                    tint.unwrap_or(channel(p[2]) << 16 | channel(p[1]) << 8 | channel(p[0]));
                let start = x;
                x += 1;
                while x < r {
                    let j = ((y * pic.width + x) * 4) as usize;
                    let q = &pic.pixels[j..j + 4];
                    if q[3] <= 32 || tint.is_none() && q[..3] != p[..3] {
                        break;
                    }
                    x += 1;
                }
                self.fill(
                    rect(
                        left + (start - l) * scale,
                        top + (y - t) * scale,
                        (x - start) * scale,
                        scale,
                    ),
                    color,
                );
            }
        }
    }

    /// Banded pixel sky filling `r`.
    pub unsafe fn sky(&self, theme: &Theme, r: RECT) {
        let h = r.bottom - r.top;
        let colors = &theme.sky;
        let bands = 12.min(h / 4).max(1);
        for i in 0..bands {
            let y0 = r.top + h * i / bands;
            let y1 = r.top + h * (i + 1) / bands;
            let pos = i * 255 * (colors.len() as i32 - 1).max(0) / (bands - 1).max(1);
            let (seg, t) = ((pos / 255) as usize, (pos % 255) as u32);
            let a = colors[seg.min(colors.len() - 1)].0;
            let b = colors[(seg + 1).min(colors.len() - 1)].0;
            self.fill(
                RECT {
                    left: r.left,
                    top: y0,
                    right: r.right,
                    bottom: y1,
                },
                mix(a, b, t),
            );
        }
    }

    /// Header scenery for a theme on its 600 × 120 canvas, offset to `(ox, oy)`.
    pub unsafe fn scenery(&self, theme: &Theme, ox: i32, oy: i32) {
        self.sky(theme, rect(ox, oy, HEADER_W, HEADER_H));
        if let Some(c) = &theme.celestial {
            let (x, y) = (ox + c.x, oy + c.y);
            if c.crescent {
                self.ellipse(rect(x - c.r, y - c.r, c.r * 2, c.r * 2), c.color.0);
                self.ellipse(
                    rect(x - c.r - c.r / 3, y - c.r - c.r / 4, c.r * 2, c.r * 2),
                    theme.sky[0].0,
                );
            } else {
                self.ellipse(
                    rect(x - c.r - 6, y - c.r - 6, c.r * 2 + 12, c.r * 2 + 12),
                    mix(theme.sky[theme.sky.len() / 2].0, c.color.0, 90),
                );
                self.ellipse(rect(x - c.r, y - c.r, c.r * 2, c.r * 2), c.color.0);
            }
        }
        for layer in &theme.layers {
            self.layer(layer, ox, oy);
        }
    }

    unsafe fn layer(&self, layer: &Layer, ox: i32, oy: i32) {
        match layer {
            Layer::Polygon { color, points } => {
                let pts: Vec<_> = points.iter().map(|p| (ox + p[0], oy + p[1])).collect();
                self.poly(&pts, color.0);
            }
            Layer::Pines { color, at } => {
                for &[x, base, h] in at {
                    let (x, base) = (ox + x, oy + base);
                    let w = (h / 3).max(5);
                    for k in 0..3 {
                        let top = base - h + k * h / 4;
                        let bottom = base - h / 2 + k * h / 4 + h / 8;
                        let half = w * (k + 2) / 4;
                        self.poly(&[(x - half, bottom), (x, top), (x + half, bottom)], color.0);
                    }
                    self.fill(
                        rect(x - 1, base - h / 8, 3, h / 8 + 2),
                        mix(color.0, 0x000000, 60),
                    );
                }
            }
            Layer::Trees { color, trunk, at } => {
                for &[x, base, r] in at {
                    let (x, base) = (ox + x, oy + base);
                    self.fill(rect(x - 2, base - r, 4, r), trunk.0);
                    self.ellipse(rect(x - r, base - r * 2 - r / 2, r * 2, r * 2), color.0);
                    self.ellipse(
                        rect(x - r / 2, base - r * 2 - r / 3, r, r / 2),
                        mix(color.0, 0xffffff, 40),
                    );
                }
            }
            Layer::Palms { color, trunk, at } => {
                for &[x, base, h] in at {
                    let (x, base) = (ox + x, oy + base);
                    for k in 0..h / 4 {
                        self.fill(
                            rect(x + k * k / (h / 2).max(1), base - k * 4 - 4, 4, 5),
                            trunk.0,
                        );
                    }
                    let tx = x + (h / 4) * (h / 4) / (h / 2).max(1);
                    let ty = base - h;
                    for (dx, dy) in [(-22, 8), (-14, 14), (20, 7), (12, 15), (-4, -8), (8, -6)] {
                        self.poly(
                            &[(tx, ty), (tx + dx, ty + dy), (tx + dx / 2, ty + dy / 2 + 3)],
                            color.0,
                        );
                    }
                }
            }
            Layer::Dots { color, size, at } => {
                for &[x, y] in at {
                    self.fill(rect(ox + x, oy + y, *size, *size), color.0);
                }
            }
            Layer::Band { color, y, h } => self.fill(rect(ox, oy + y, HEADER_W, *h), color.0),
            Layer::Waves { color, y, step } => {
                let mut x = (y * 7) % step;
                while x < HEADER_W {
                    self.fill(rect(ox + x, oy + y, step / 3, 2), color.0);
                    x += step;
                }
            }
            Layer::Clouds { color, at } => {
                for &[x, y, w] in at {
                    let (x, y) = (ox + x, oy + y);
                    self.round(rect(x, y, w, 10), 5, color.0);
                    self.round(rect(x + w / 4, y - 6, w / 2, 10), 5, color.0);
                }
            }
        }
    }
}
