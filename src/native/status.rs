use super::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED};

pub(super) const CARD: i32 = 450;
const WIDTH: i32 = 560;
const HEIGHT: i32 = 468;
const HEADER_HEIGHT: i32 = 316;
const PAPER: u32 = 0xf9f8f2;
const INK: u32 = 0x253a35;
const MUTED: u32 = 0x566c63;

#[derive(Default, PartialEq)]
pub(super) struct Card {
    pub name: String,
    pub species: String,
    pub action: String,
    pub journey: Option<(Route, bool, i32)>,
    pub response: String,
    pub vitals: [i32; 4],
    pub history: String,
    pub supplies: String,
    pub portrait: Option<Portrait>,
}

#[derive(PartialEq)]
pub(super) struct Portrait {
    width: i32,
    height: i32,
    pixels: Vec<u8>,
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

pub(super) const ACTIONS: &[(usize, &str)] = &[
    (FEED, "喂树果"),
    (KIBBLE, "喂口粮"),
    (BATH, "洗澡"),
    (CLEAN, "打扫"),
    (NEXT, "切换宠物"),
    (PACK, "准备 / 撤回行囊"),
    (CANCEL, "取消照顾"),
    (HOUSE, "小屋"),
    (JOURNAL, "日记"),
    (DEX, "图鉴"),
    (SETTINGS, "设置"),
    (ADOPT, "领养"),
];

pub(super) fn actions(w: HWND, packed: bool, travelling: bool, caring: bool, pets: usize) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled};
    unsafe {
        for (id, enabled) in [(CANCEL, caring), (NEXT, pets > 1), (PACK, pets > 0)] {
            let button = GetDlgItem(w, id as i32);
            if (IsWindowEnabled(button) != 0) != enabled {
                EnableWindow(button, i32::from(enabled));
            }
        }
        let pack = GetDlgItem(w, PACK as i32);
        let label = if travelling {
            "旅行手记"
        } else if packed {
            "撤回行囊"
        } else {
            "准备行囊"
        };
        if button_text(pack) != label {
            SetWindowTextW(pack, wide(label).as_ptr());
        }
    }
}

unsafe fn button_text(hwnd: HWND) -> String {
    let mut value = [0u16; 64];
    let len = GetWindowTextW(hwnd, value.as_mut_ptr(), value.len() as i32);
    String::from_utf16_lossy(&value[..len as usize])
}

fn pos(i: usize) -> [i32; 4] {
    match i {
        0..=3 => [24 + i as i32 * 130, 319, 122, 43],
        4..=6 => [24 + (i as i32 - 4) * 172, 372, 166, 32],
        _ => [24 + (i as i32 - 7) * 104, 423, 96, 32],
    }
}

pub(super) unsafe fn layout(w: HWND, dpi: u32) {
    let scale = |v: i32| (v * dpi as i32 + 48) / 96;
    let mut outer = RECT {
        left: 0,
        top: 0,
        right: scale(WIDTH),
        bottom: scale(HEIGHT),
    };
    AdjustWindowRectExForDpi(&mut outer, GetWindowLongW(w, GWL_STYLE) as u32, 0, 0, dpi);
    SetWindowPos(
        w,
        null_mut(),
        0,
        0,
        outer.right - outer.left,
        outer.bottom - outer.top,
        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
    );
    let place = |id, [x, y, width, height]: [i32; 4]| {
        MoveWindow(
            GetDlgItem(w, id),
            scale(x),
            scale(y),
            scale(width),
            scale(height),
            1,
        );
    };
    place(CARD, [0, 0, WIDTH, HEADER_HEIGHT]);
    for (i, (id, _)) in ACTIONS.iter().enumerate() {
        place(*id as i32, pos(i));
    }
}

fn rgb(c: u32) -> u32 {
    (c >> 16) | (c & 0xff00) | ((c & 255) << 16)
}
fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

struct Paint(HDC);
impl Paint {
    unsafe fn fill(&self, r: RECT, color: u32) {
        SetDCBrushColor(self.0, rgb(color));
        FillRect(self.0, &r, GetStockObject(DC_BRUSH) as HBRUSH);
    }
    unsafe fn shape(&self, color: u32) {
        SelectObject(self.0, GetStockObject(NULL_PEN));
        SelectObject(self.0, GetStockObject(DC_BRUSH));
        SetDCBrushColor(self.0, rgb(color));
    }
    unsafe fn round(&self, r: RECT, radius: i32, color: u32) {
        self.shape(color);
        RoundRect(
            self.0,
            r.left,
            r.top,
            r.right + 1,
            r.bottom + 1,
            radius * 2,
            radius * 2,
        );
    }
    unsafe fn hill(&self, coords: &[(i32, i32)], color: u32) {
        self.shape(color);
        let pts: Vec<_> = coords.iter().map(|&(x, y)| POINT { x, y }).collect();
        Polygon(self.0, pts.as_ptr(), pts.len() as i32);
    }
    unsafe fn text(&self, s: &str, r: RECT, size: i32, weight: i32, color: u32, align: u32) {
        let font = CreateFontW(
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
            wide("Microsoft YaHei UI").as_ptr(),
        );
        let old = SelectObject(self.0, font);
        SetTextColor(self.0, rgb(color));
        SetBkMode(self.0, TRANSPARENT as i32);
        let mut bounds = r;
        DrawTextW(
            self.0,
            wide(s).as_ptr(),
            -1,
            &mut bounds,
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | align,
        );
        SelectObject(self.0, old);
        DeleteObject(font);
    }
    unsafe fn landscape(&self) {
        self.fill(rect(0, 0, WIDTH, 132), 0x183d40);
        self.round(rect(455, 17, 39, 39), 20, 0xe8d9aa);
        self.round(rect(453, 13, 32, 32), 16, 0x183d40);
        for (x, y) in [
            (272, 26),
            (299, 53),
            (343, 18),
            (367, 41),
            (419, 25),
            (503, 45),
            (536, 17),
        ] {
            self.fill(rect(x, y, 2, 2), 0xc6d5bb);
        }
        self.hill(
            &[
                (237, 132),
                (294, 97),
                (319, 101),
                (372, 60),
                (394, 76),
                (412, 64),
                (474, 106),
                (518, 74),
                (560, 94),
                (560, 132),
            ],
            0x2e5b59,
        );
        self.hill(
            &[
                (178, 132),
                (252, 112),
                (298, 118),
                (363, 91),
                (418, 102),
                (476, 85),
                (560, 111),
                (560, 132),
            ],
            0x40716a,
        );
        for (x, y, h) in [
            (340, 108, 18),
            (357, 108, 28),
            (513, 112, 24),
            (534, 116, 32),
            (551, 119, 23),
        ] {
            self.hill(&[(x - 6, y), (x, y - h), (x + 6, y)], 0x274f4b);
            self.hill(&[(x - 9, y + 5), (x, y - h + 7), (x + 9, y + 5)], 0x274f4b);
        }
        self.hill(
            &[
                (0, 131),
                (151, 129),
                (239, 123),
                (295, 126),
                (368, 115),
                (430, 112),
                (498, 115),
                (560, 122),
                (560, 132),
                (0, 132),
            ],
            0x85a890,
        );
    }
    unsafe fn portrait(&self, pic: &Portrait) {
        let mut bounds = (pic.width, pic.height, 0, 0);
        for (i, _) in pic
            .pixels
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, p)| p[3] > 32)
        {
            let (x, y) = (i as i32 % pic.width, i as i32 / pic.width);
            bounds = (
                bounds.0.min(x),
                bounds.1.min(y),
                bounds.2.max(x + 1),
                bounds.3.max(y + 1),
            );
        }
        let (l, t, r, b) = bounds;
        if r <= l || b <= t {
            return;
        }
        let scale = (100 / (r - l)).min(78 / (b - t)).clamp(1, 4);
        let left = 427 - (r - l) * scale / 2;
        let top = 115 - (b - t) * scale;
        self.round(
            rect(427 - (r - l) * scale / 2, 111, (r - l) * scale, 7),
            4,
            0x688e77,
        );
        for y in t..b {
            for x in l..r {
                let i = ((y * pic.width + x) * 4) as usize;
                let p = &pic.pixels[i..i + 4];
                if p[3] > 32 {
                    let channel = |v: u8| u32::from(v) * 255 / u32::from(p[3]);
                    self.fill(
                        rect(left + (x - l) * scale, top + (y - t) * scale, scale, scale),
                        channel(p[2]) << 16 | channel(p[1]) << 8 | channel(p[0]),
                    );
                }
            }
        }
    }
    unsafe fn card(&self, c: &Card) {
        self.fill(rect(0, 0, WIDTH, HEADER_HEIGHT), PAPER);
        self.landscape();
        if let Some((route, rainy, _)) = c.journey {
            if route == Route::Creek {
                self.hill(
                    &[
                        (514, 103),
                        (506, 108),
                        (510, 111),
                        (478, 117),
                        (484, 119),
                        (454, 132),
                        (429, 132),
                        (471, 118),
                        (466, 116),
                        (504, 110),
                        (500, 108),
                    ],
                    0x8ac7cd,
                );
                self.fill(rect(469, 124, 11, 2), 0xd1e6d8);
            } else {
                for (x, y) in [
                    (324, 126),
                    (343, 123),
                    (392, 119),
                    (496, 119),
                    (511, 124),
                    (538, 127),
                ] {
                    self.fill(rect(x, y, 2, 5), 0x4f795c);
                    self.fill(rect(x - 1, y - 1, 4, 2), 0xe6c990);
                }
            }
            if rainy {
                for (x, y) in [
                    (285, 48),
                    (316, 30),
                    (351, 63),
                    (397, 22),
                    (488, 58),
                    (531, 36),
                ] {
                    self.fill(rect(x, y, 1, 5), 0x86b7ba);
                }
            }
        }
        if let Some(pic) = &c.portrait {
            self.portrait(pic);
        }
        self.text(
            &c.species,
            rect(26, 14, 265, 23),
            14,
            500,
            0xc2d8c8,
            DT_LEFT,
        );
        self.text(&c.name, rect(24, 36, 305, 49), 35, 700, 0xfffbeb, DT_LEFT);
        self.round(rect(27, 103, 7, 7), 4, 0xe9c97e);
        self.text(&c.action, rect(43, 92, 270, 28), 14, 500, 0xf0eddc, DT_LEFT);
        if let Some((_, _, percent)) = c.journey {
            self.fill(rect(26, 121, 235, 3), 0x476d66);
            self.fill(rect(26, 121, 235 * percent / 100, 3), 0xe9c97e);
            for mark in [0, 78, 157, 235] {
                self.fill(
                    rect(26 + mark, 120, 4, 5),
                    if mark <= 235 * percent / 100 {
                        0xffda8a
                    } else {
                        0x86a396
                    },
                );
            }
        }
        self.text("生活状态", rect(24, 145, 120, 24), 17, 700, INK, DT_LEFT);
        self.text(
            &c.history,
            rect(155, 145, 381, 24),
            13,
            400,
            MUTED,
            DT_RIGHT,
        );
        let colors = [0xbc7f4b, 0x739768, 0x649699, 0xb97e88];
        for (i, (label, value)) in ["饱腹", "体力", "清洁", "心情"]
            .iter()
            .zip(c.vitals)
            .enumerate()
        {
            let x = 24 + 130 * i as i32;
            self.text(label, rect(x, 178, 63, 25), 14, 400, MUTED, DT_LEFT);
            self.text(
                &value.to_string(),
                rect(x + 65, 175, 52, 29),
                20,
                600,
                INK,
                DT_RIGHT,
            );
            self.round(rect(x, 211, 117, 5), 2, 0xe5e7da);
            let amount = (117 * value.clamp(0, 100) + 50) / 100;
            if amount > 0 {
                self.round(rect(x, 211, amount, 5), 2, colors[i]);
            }
        }
        self.round(rect(24, 232, 512, 40), 7, 0xeaf0e5);
        self.fill(rect(35, 244, 3, 16), 0x7c9a7d);
        self.text(&c.response, rect(48, 232, 474, 40), 14, 400, INK, DT_LEFT);
        self.text("日常照顾", rect(24, 285, 125, 26), 17, 700, INK, DT_LEFT);
        self.text(
            &c.supplies,
            rect(147, 285, 389, 26),
            13,
            400,
            MUTED,
            DT_RIGHT,
        );
    }
}

pub(super) unsafe fn background(w: HWND, dc: HDC) {
    let mut r = rect(0, 0, 0, 0);
    GetClientRect(w, &mut r);
    let p = Paint(dc);
    p.fill(r, PAPER);
    let dpi = GetDpiForWindow(w) as i32;
    p.fill(
        rect(24 * dpi / 96, 414 * dpi / 96, 512 * dpi / 96, 1),
        0xdadfd3,
    );
}

pub(super) unsafe fn draw(item: &DRAWITEMSTRUCT) -> bool {
    let parent = GetParent(item.hwndItem);
    let header = GetDlgItem(parent, CARD);
    if header.is_null() {
        return false;
    }
    let saved = SaveDC(item.hDC);
    let dpi = GetDpiForWindow(parent) as i32;
    let width = item.rcItem.right - item.rcItem.left;
    let height = item.rcItem.bottom - item.rcItem.top;
    let dc = CreateCompatibleDC(item.hDC);
    let bitmap = CreateCompatibleBitmap(item.hDC, width, height);
    let previous = SelectObject(dc, bitmap);
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, 96, 96, null_mut());
    SetViewportExtEx(dc, dpi, dpi, null_mut());
    let p = Paint(dc);
    if item.CtlID == CARD as u32 {
        let data = GetWindowLongPtrW(header, GWLP_USERDATA) as *const Card;
        if let Some(c) = data.as_ref() {
            p.card(c)
        } else {
            p.fill(rect(0, 0, WIDTH, HEADER_HEIGHT), PAPER)
        }
    } else if let Some((i, (_, _))) = ACTIONS
        .iter()
        .enumerate()
        .find(|(_, a)| a.0 == item.CtlID as usize)
    {
        let label = button_text(item.hwndItem);
        let [_, _, w, h] = pos(i);
        p.fill(rect(0, 0, w + 1, h + 1), PAPER);
        let down = item.itemState & ODS_SELECTED != 0;
        let (bg, fg) = match i {
            0 => (0x35604f, 0xffffff),
            1..=3 => (0xe7ebe1, INK),
            4..=6 => (0xf0f0e8, MUTED),
            _ => (PAPER, MUTED),
        };
        p.round(
            rect(0, 0, w - 1, h - 1),
            7,
            if down { 0xc3d0b9 } else { bg },
        );
        if i < 4 {
            // Each care tool uses a two-colour pixel silhouette matching the portrait.
            let glyph = [
                [
                    "....++..", "...++...", "..#+##..", ".######.", "########", "########",
                    ".######.", "..####..",
                ],
                [
                    "........", "...++...", "..+##+..", ".+####+.", "########", ".######.",
                    "..####..", "........",
                ],
                [
                    ".....++.", ".....+.+", "......+.", "..++....", ".+..+...", "+...+...",
                    "+.++....", ".++.....",
                ],
                [
                    "......+#", ".....+#.", "....+#..", "...##...", "..+###..", ".+####..",
                    "+####...", "###.....",
                ],
            ][i];
            let (shade, light) = [
                (0xe5ad82, 0xb5d996),
                (0xb38a58, 0xe6bf7e),
                (0x5f9299, 0x76aeb1),
                (0xa68857, 0xd3b375),
            ][i];
            for (y, row) in glyph.iter().enumerate() {
                for (x, mark) in row.bytes().enumerate() {
                    if mark != b'.' {
                        p.fill(
                            rect(15 + x as i32 * 2, 14 + y as i32 * 2, 2, 2),
                            if mark == b'+' { light } else { shade },
                        );
                    }
                }
            }
        }
        let disabled = item.itemState & windows_sys::Win32::UI::Controls::ODS_DISABLED != 0;
        p.text(
            &label,
            if i < 4 {
                rect(36, 0, w - 41, h)
            } else {
                rect(1, 0, w - 2, h)
            },
            if i < 4 { 16 } else { 14 },
            if i < 4 { 600 } else { 500 },
            if disabled {
                0x889188
            } else if down {
                INK
            } else {
                fg
            },
            DT_CENTER,
        );
        if item.itemState & ODS_FOCUS != 0 {
            DrawFocusRect(dc, &rect(3, 3, w - 6, h - 6));
        }
    }
    SetMapMode(dc, MM_TEXT);
    BitBlt(
        item.hDC,
        item.rcItem.left,
        item.rcItem.top,
        width,
        height,
        dc,
        0,
        0,
        SRCCOPY,
    );
    SelectObject(dc, previous);
    DeleteObject(bitmap);
    DeleteDC(dc);
    RestoreDC(item.hDC, saved);
    true
}
