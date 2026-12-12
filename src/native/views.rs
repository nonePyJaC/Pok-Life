//! Panel pages. The app builds a `View` snapshot; Windows paints it on `WM_PAINT` and for
//! owner-drawn buttons. All coordinates are 96-DPI logical pixels.

use super::icons::Icon;
use super::paint::{mix, rect, Paint, Portrait, CENTER, LEFT, RIGHT};
use super::*;
use crate::theme::{Theme, HEADER_H};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED};

pub(super) const WIDTH: i32 = 600;
pub(super) const HEIGHT: i32 = 484;
pub(super) const NAME_INPUT: i32 = 141;
pub(super) const ADOPT_LIST: i32 = 140;
const VIEW_PROP: &str = "PokeLifeView";
const FONT_PROP: &str = "PokeLifeFont";
pub(super) const JOURNAL_UNITS: usize = 5;
pub(super) const DEX_PER_PAGE: usize = 8;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Tab,
    Primary,
    Tool,
    Plain,
    /// Window text is `label|value`.
    Setting,
}

pub(super) struct Button {
    pub id: usize,
    pub label: &'static str,
    pub at: [i32; 4],
    pub kind: Kind,
    pub icon: Option<Icon>,
}

const fn b(id: usize, label: &'static str, at: [i32; 4], kind: Kind, icon: Option<Icon>) -> Button {
    Button {
        id,
        label,
        at,
        kind,
        icon,
    }
}

pub(super) const TABS: [(usize, &str, Icon); 6] = [
    (STATUS, "状态", Icon::Heart),
    (HOUSE, "小屋", Icon::House),
    (BAG, "背包", Icon::Pack),
    (JOURNAL, "日记", Icon::Book),
    (DEX, "图鉴", Icon::Dex),
    (SETTINGS, "设置", Icon::Gear),
];

fn grid4(i: i32, y: i32, h: i32) -> [i32; 4] {
    [16 + i * 144, y, 136, h]
}
pub(super) const BAG_PER_PAGE: usize = 6;
fn grid3(i: i32, y: i32, h: i32) -> [i32; 4] {
    [16 + i * 192, y, 184, h]
}

/// Buttons of a page. Tabs are included unless this is the very first adoption.
pub(super) fn buttons(page: Page, tabs: bool) -> Vec<Button> {
    use Icon::*;
    use Kind::*;
    let mut list: Vec<Button> = if tabs {
        TABS.iter()
            .enumerate()
            .map(|(i, &(id, label, icon))| {
                b(
                    id,
                    label,
                    [16 + i as i32 * 96, 128, 88, 34],
                    Tab,
                    Some(icon),
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    if page == Page::Adopt && !tabs {
        for (i, (label, icon)) in [
            ("妙蛙种子", Leaf),
            ("小火龙", Ember),
            ("杰尼龟", Shell),
            ("随机蛋", Egg),
        ]
        .into_iter()
        .enumerate()
        {
            list.push(b(
                PICK + i,
                label,
                grid4(i as i32, 126, 40),
                Tab,
                Some(icon),
            ));
        }
    }
    list.extend(match page {
        Page::Status => vec![
            b(PROFILE, "个性档案", [320, 248, 104, 28], Plain, None),
            b(FEED, "喂树果", grid4(0, 372, 46), Primary, Some(Berry)),
            b(KIBBLE, "喂口粮", grid4(1, 372, 46), Tool, Some(Bowl)),
            b(BATH, "洗澡", grid4(2, 372, 46), Tool, Some(Bath)),
            b(CLEAN, "打扫", grid4(3, 372, 46), Tool, Some(Broom)),
            b(NEXT, "切换宠物", grid4(0, 428, 34), Plain, Some(Swap)),
            b(PACK, "准备行囊", grid4(1, 428, 34), Plain, Some(Pack)),
            b(CANCEL, "取消照顾", grid4(2, 428, 34), Plain, Some(Cancel)),
            b(ADOPT, "领养", grid4(3, 428, 34), Plain, Some(Plus)),
        ],
        Page::House => vec![
            b(NURSERY, "孵蛋屋", [438, 382, 146, 40], Tool, Some(Egg)),
            b(
                FACILITIES,
                "日常照顾",
                [16, 428, 105, 42],
                Primary,
                Some(Bowl),
            ),
            b(PARTNERS, "邀请伙伴", [127, 428, 103, 42], Tool, Some(Heart)),
            b(KITCHEN, "备餐", [236, 428, 72, 42], Tool, None),
            b(DISPLAY, "展示柜", [314, 428, 82, 42], Tool, None),
            b(FURNISH, "布置", [402, 428, 76, 42], Tool, None),
            b(NEXT, "切换宠物", [484, 428, 100, 42], Plain, Some(Swap)),
        ],
        Page::Bag => vec![
            b(KITCHEN, "备餐喂食", [16, 428, 104, 42], Primary, Some(Bowl)),
            b(PACK, "准备行囊", [126, 428, 110, 42], Tool, Some(Pack)),
            b(ITEMS, "物品手册", [242, 428, 100, 42], Tool, None),
            b(MARKET, "收购摊", [348, 428, 86, 42], Tool, None),
            b(NEWER, "上一页", [440, 428, 69, 42], Plain, None),
            b(OLDER, "下一页", [515, 428, 69, 42], Plain, None),
        ],
        Page::Journal => vec![
            b(NEXT, "切换宠物", grid4(0, 432, 36), Plain, Some(Swap)),
            b(RECEIPTS, "归来清单", grid4(1, 432, 36), Primary, Some(Pack)),
            b(NEWER, "更新", grid4(2, 432, 36), Plain, Some(Left)),
            b(OLDER, "更早", grid4(3, 432, 36), Plain, Some(Right)),
        ],
        Page::Dex => vec![
            b(ADOPT, "领养", grid3(0, 436, 36), Primary, Some(Plus)),
            b(NEWER, "上一页", grid3(1, 436, 36), Plain, Some(Left)),
            b(OLDER, "下一页", grid3(2, 436, 36), Plain, Some(Right)),
        ],
        Page::Settings => {
            let items = [
                (THEME, "地区主题"),
                (SCALE, "画面尺寸"),
                (RANGE, "活动范围"),
                (VISIBLE, "桌面最多显示"),
                (FOCUS, "专注模式"),
                (FULLSCREEN, "全屏免打扰"),
                (SILENT, "静音"),
                (WEATHER, "虚拟天气"),
                (TOPMOST, "桌宠置顶"),
                (APPROACH, "靠近鼠标"),
                (BUBBLES, "表情气泡"),
                (PAUSE, "暂停动画"),
                (SOAP, "洗浴用品"),
                (BACKUP, "导出备份"),
            ];
            let mut v: Vec<_> = items
                .iter()
                .enumerate()
                .map(|(i, &(id, label))| {
                    b(
                        id,
                        label,
                        [
                            16 + (i as i32 % 2) * 288,
                            168 + (i as i32 / 2) * 31,
                            280,
                            28,
                        ],
                        Setting,
                        None,
                    )
                })
                .collect();
            v.push(b(
                HIDE_APP,
                "添加 / 移除",
                [432, 388, 152, 30],
                Plain,
                Some(Plus),
            ));
            v
        }
        Page::Nursery => vec![
            b(SLOT, "蛋窝 1", [320, 176, 264, 40], Tab, Some(Egg)),
            b(SLOT + 1, "蛋窝 2", [320, 224, 264, 40], Tab, Some(Egg)),
            b(SLOT + 2, "蛋窝 3", [320, 272, 264, 40], Tab, Some(Egg)),
            b(
                HATCH,
                "迎接新伙伴",
                [320, 414, 264, 46],
                Primary,
                Some(Heart),
            ),
        ],
        Page::Adopt => vec![b(
            CONFIRM,
            "确认领养",
            [320, 414, 264, 46],
            Primary,
            Some(Plus),
        )],
    });
    list
}

pub(super) fn inputs(page: Page) -> Option<[i32; 4]> {
    match page {
        Page::Adopt => Some([326, 220, 252, 24]),
        Page::Nursery => Some([326, 358, 252, 24]),
        Page::Settings => Some([22, 391, 398, 24]),
        _ => None,
    }
}
pub(super) const DROPDOWN: [i32; 4] = [320, 284, 264, 220];

fn spec(page: Page, id: usize) -> Option<Button> {
    buttons(page, !(PICK..=PICK_EGG).contains(&id))
        .into_iter()
        .find(|b| b.id == id)
}

#[derive(Default, Clone, PartialEq)]
pub(super) struct Head {
    pub kicker: String,
    pub title: String,
    pub line: String,
    pub portrait: Option<Portrait>,
    pub hatching: Option<u8>,
    pub notice: String,
}

#[derive(Clone, PartialEq)]
pub(super) struct StatusBody {
    pub vitals: [i32; 4],
    pub history: String,
    pub traits: [u8; 10],
    pub profile: Option<String>,
    pub mood: String,
    pub response: String,
    pub supplies: String,
}

#[derive(Clone, PartialEq)]
pub(super) struct HouseBody {
    pub companion: Option<Portrait>,
    pub flipped: bool,
    pub watered: bool,
    pub raining: bool,
    pub wall: [Option<WallGift>; 2],
    pub pet: Option<Portrait>,
    pub sleeping: bool,
    pub away: bool,
    pub shelf: Vec<(Icon, String, u32)>,
    pub featured: Option<usize>,
    pub note: String,
}

#[derive(Clone, PartialEq)]
pub(super) struct BagItem {
    pub icon: Icon,
    pub name: String,
    pub count: Option<u32>,
    pub note: String,
    pub tag: String,
}

#[derive(Clone, PartialEq)]
pub(super) struct Note {
    pub date: String,
    pub time: String,
    pub place: String,
    pub text: String,
    pub count: u32,
    pub postcard: Option<String>,
    pub important: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Found {
    Unknown,
    Seen,
    Adopted,
    Evolved,
}

#[derive(Clone, PartialEq)]
pub(super) struct DexCard {
    pub number: usize,
    pub name: String,
    pub found: Found,
    pub date: String,
    pub place: String,
    pub portrait: Option<Portrait>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Choice {
    pub name: String,
    pub portrait: Option<Portrait>,
    pub traits: [u8; 3],
    pub source: String,
}

#[derive(Clone, PartialEq)]
pub(super) enum Body {
    Empty(String),
    Status(StatusBody),
    House(HouseBody),
    Bag {
        items: Vec<BagItem>,
        line: String,
    },
    Journal {
        notes: Vec<Note>,
        page: (usize, usize),
    },
    Dex {
        cards: Vec<DexCard>,
        found: usize,
        total: usize,
    },
    Settings {
        apps: String,
        dir: String,
        notices: Vec<String>,
    },
    Adopt(Vec<Choice>),
    Nursery {
        nest: Option<(String, i64)>,
        selected: usize,
    },
}

pub(super) struct View {
    pub theme: Theme,
    pub page: Page,
    pub head: Head,
    pub body: Body,
}

impl View {
    pub fn same(&self, other: &View) -> bool {
        self.theme.id == other.theme.id
            && self.page == other.page
            && self.head == other.head
            && self.body == other.body
    }
}

/// Splits diary entries (newest first) into pages; a postcard takes two slots.
pub(super) fn journal_pages(postcards: &[bool]) -> Vec<std::ops::Range<usize>> {
    let mut pages = Vec::new();
    let (mut start, mut used) = (0, 0);
    for (i, &postcard) in postcards.iter().enumerate() {
        let units = if postcard { 2 } else { 1 };
        if used > 0 && used + units > JOURNAL_UNITS {
            pages.push(start..i);
            start = i;
            used = 0;
        }
        used += units;
    }
    pages.push(start..postcards.len());
    pages
}

/// SAFETY: `w` must be a live window owned by this thread.
pub(super) unsafe fn view<'a>(w: HWND) -> Option<&'a View> {
    (GetPropW(w, wide(VIEW_PROP).as_ptr()) as *const View).as_ref()
}

/// SAFETY: the view must outlive the window or be detached before it is dropped.
pub(super) unsafe fn attach(w: HWND, view: *const View) {
    SetPropW(w, wide(VIEW_PROP).as_ptr(), view as _);
}

pub(super) unsafe fn detach(w: HWND) {
    RemovePropW(w, wide(VIEW_PROP).as_ptr());
    let font = RemovePropW(w, wide(FONT_PROP).as_ptr());
    if !font.is_null() {
        DeleteObject(font as HGDIOBJ);
    }
}

/// Sizes the window and places every child for `dpi`, refreshing the input font.
pub(super) unsafe fn layout(w: HWND, dpi: u32, page: Page) {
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
    let place = |id: i32, [x, y, width, height]: [i32; 4]| {
        let child = GetDlgItem(w, id);
        if !child.is_null() {
            MoveWindow(child, scale(x), scale(y), scale(width), scale(height), 1);
        }
    };
    for button in buttons(page, GetDlgItem(w, PICK as i32).is_null()) {
        place(button.id as i32, button.at);
    }
    let font = CreateFontW(
        -scale(14),
        0,
        0,
        0,
        400,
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
    for id in [NAME_INPUT, ADOPT_LIST] {
        let child = GetDlgItem(w, id);
        if !child.is_null() {
            SendMessageW(child, WM_SETFONT, font as WPARAM, 1);
        }
    }
    if let Some(at) = inputs(page) {
        place(NAME_INPUT, at);
    }
    place(ADOPT_LIST, DROPDOWN);
    let previous = GetPropW(w, wide(FONT_PROP).as_ptr());
    SetPropW(w, wide(FONT_PROP).as_ptr(), font as _);
    if !previous.is_null() {
        DeleteObject(previous as HGDIOBJ);
    }
}

/// Colours edit fields and the drop-down to match the theme.
pub(super) unsafe fn control_color(w: HWND, dc: HDC) -> Option<LRESULT> {
    let view = view(w)?;
    let p = &view.theme.palette;
    SetTextColor(dc, paint::rgb(p.ink.0));
    SetBkColor(dc, paint::rgb(p.card.0));
    SetDCBrushColor(dc, paint::rgb(p.card.0));
    Some(GetStockObject(DC_BRUSH) as LRESULT)
}

/// Sets label and enabled state only when they change, to avoid flicker.
pub(super) unsafe fn sync(w: HWND, id: usize, enabled: bool, label: Option<&str>) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled};
    let button = GetDlgItem(w, id as i32);
    if button.is_null() {
        return;
    }
    if (IsWindowEnabled(button) != 0) != enabled {
        EnableWindow(button, i32::from(enabled));
    }
    if let Some(label) = label {
        if window_text(button) != label {
            SetWindowTextW(button, wide(label).as_ptr());
        }
    }
}

unsafe fn window_text(hwnd: HWND) -> String {
    let mut value = [0u16; 96];
    let len = GetWindowTextW(hwnd, value.as_mut_ptr(), value.len() as i32);
    String::from_utf16_lossy(&value[..len as usize])
}

/// Double-buffered paint into `target`, scaled from 96 DPI.
unsafe fn buffered(
    target: HDC,
    dpi: i32,
    width: i32,
    height: i32,
    x: i32,
    y: i32,
    f: impl FnOnce(&Paint),
) {
    let dc = CreateCompatibleDC(target);
    let bitmap = CreateCompatibleBitmap(target, width, height);
    let previous = SelectObject(dc, bitmap);
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, 96, 96, null_mut());
    SetViewportExtEx(dc, dpi, dpi, null_mut());
    {
        let p = Paint::new(dc);
        f(&p);
    }
    SetMapMode(dc, MM_TEXT);
    BitBlt(target, x, y, width, height, dc, 0, 0, SRCCOPY);
    SelectObject(dc, previous);
    DeleteObject(bitmap);
    DeleteDC(dc);
}

pub(super) unsafe fn paint(w: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(w, &mut ps);
    if let Some(view) = view(w) {
        let mut r = rect(0, 0, 0, 0);
        GetClientRect(w, &mut r);
        let dpi = GetDpiForWindow(w) as i32;
        let selected = SendMessageW(GetDlgItem(w, ADOPT_LIST), CB_GETCURSEL, 0, 0);
        buffered(dc, dpi, r.right, r.bottom, 0, 0, |p| {
            draw_view(p, view, selected.max(0) as usize)
        });
    }
    EndPaint(w, &ps);
}

unsafe fn draw_view(p: &Paint, v: &View, selected: usize) {
    let pal = &v.theme.palette;
    p.fill(rect(0, 0, WIDTH, HEIGHT + 40), pal.paper.0);
    header(p, v);
    match &v.body {
        Body::Empty(text) => {
            p.frame(rect(16, 176, 568, 120), pal.line.0, pal.card.0);
            p.para(text, rect(36, 196, 528, 80), 15, pal.ink.0);
        }
        Body::Status(s) => status(p, &v.theme, s),
        Body::House(h) => house(p, &v.theme, h),
        Body::Bag { items, line } => bag(p, &v.theme, items, line),
        Body::Journal { notes, .. } => journal(p, &v.theme, notes),
        Body::Dex {
            cards,
            found,
            total,
        } => dex(p, &v.theme, cards, *found, *total),
        Body::Settings { apps, dir, notices } => settings(p, &v.theme, apps, dir, notices),
        Body::Adopt(choices) => adopt(p, &v.theme, choices, selected),
        Body::Nursery { nest, .. } => nursery(p, &v.theme, nest.as_ref()),
    }
}

unsafe fn header(p: &Paint, v: &View) {
    let t = &v.theme;
    let pal = &t.palette;
    let h = &v.head;
    p.scenery(t, 0, 0);
    if let Some(frame @ 0..=8) = h.hatching {
        let wobble = [0, 0, -3, 2, 0, 4, -4, 2, 0][frame as usize];
        shell(p, 488 + wobble, 109, 5, frame >= 5);
    } else if let Some(pic) = &h.portrait {
        p.portrait(
            pic,
            488,
            114,
            120,
            88,
            None,
            Some(mix(pal.frame.0, t.sky[t.sky.len() - 1].0, 120)),
        );
    }
    if let Some(frame @ 9..) = h.hatching {
        let age = i32::from(frame - 9);
        for side in [-1, 1] {
            let spread = 40 + age * 2;
            let y = 84 - 5 * age + age * age / 2;
            if y < 108 {
                p.fill(rect(488 + side * spread - 7, y, 15, 8), 0xffebb9);
                p.fill(rect(488 + side * spread - 4, y - 4, 6, 5), 0xfff9e9);
            }
            p.icon(Icon::Star, 478 + side * spread, 40 - age, 2, pal.ink.0);
            p.icon(
                Icon::Star,
                484 + side * (spread + 10),
                66 - age,
                1,
                pal.ink.0,
            );
        }
    }
    p.text(
        &h.kicker,
        rect(24, 12, 330, 20),
        13,
        500,
        pal.header_muted.0,
        LEFT,
    );
    p.text(
        &h.title,
        rect(22, 32, 360, 46),
        32,
        700,
        pal.header_text.0,
        LEFT,
    );
    let line = if h.notice.is_empty() {
        &h.line
    } else {
        &h.notice
    };
    if !line.is_empty() {
        let w = (p.text_width(line, 13, 500) + 36).min(420);
        p.round(rect(20, 84, w, 24), 12, mix(pal.frame.0, t.sky[0].0, 80));
        p.round(rect(30, 93, 6, 6), 3, pal.gold.0);
        p.text(
            line,
            rect(42, 84, w - 28, 24),
            13,
            500,
            pal.header_text.0,
            LEFT,
        );
    }
    p.fill(rect(0, HEADER_H, WIDTH, 2), pal.frame.0);
}

unsafe fn section(p: &Paint, t: &Theme, title: &str, right: &str, y: i32) {
    let pal = &t.palette;
    p.fill(rect(16, y + 5, 4, 14), pal.accent.0);
    p.text(title, rect(26, y, 200, 24), 16, 700, pal.ink.0, LEFT);
    p.text(right, rect(200, y, 384, 24), 12, 400, pal.muted.0, RIGHT);
}

unsafe fn bubble(p: &Paint, t: &Theme, text: &str, r: RECT) {
    let pal = &t.palette;
    p.frame(r, pal.line.0, pal.soft.0);
    p.fill(
        rect(r.left + 12, r.top + 12, 3, r.bottom - r.top - 24),
        pal.accent.0,
    );
    p.para(
        text,
        rect(
            r.left + 24,
            r.top + 8,
            r.right - r.left - 36,
            r.bottom - r.top - 14,
        ),
        13,
        pal.ink.0,
    );
}

unsafe fn status(p: &Paint, t: &Theme, s: &StatusBody) {
    let pal = &t.palette;
    if let Some(profile) = &s.profile {
        section(p, t, "个性档案", &s.history, 174);
        for (i, (label, value)) in [
            "活泼",
            "亲人",
            "贪吃",
            "好奇",
            "勇敢",
            "独立",
            "爱干净",
            "社交",
            "慵懒",
            "敏感",
        ]
        .iter()
        .zip(s.traits)
        .enumerate()
        {
            let x = 16 + 116 * (i as i32 % 5);
            let y = 199 + 23 * (i as i32 / 5);
            p.text(label, rect(x, y, 48, 22), 13, 500, pal.muted.0, LEFT);
            p.text(
                &value.to_string(),
                rect(x + 52, y, 38, 22),
                14,
                700,
                pal.ink.0,
                RIGHT,
            );
        }
        p.chip(profile, 16, 251, 22, pal.soft.0, pal.ink.0);
    } else {
        section(p, t, "生活状态", &s.history, 174);
        for (i, (label, value)) in ["饱腹", "体力", "清洁", "心情"]
            .iter()
            .zip(s.vitals)
            .enumerate()
        {
            let x = 16 + 144 * i as i32;
            p.text(label, rect(x, 204, 70, 22), 13, 400, pal.muted.0, LEFT);
            p.text(
                &value.to_string(),
                rect(x + 60, 200, 76, 28),
                20,
                700,
                pal.ink.0,
                RIGHT,
            );
            p.bar(rect(x, 230, 136, 6), value, pal.bars[i].0, pal.line.0);
        }
        p.text("性格", rect(16, 250, 40, 24), 13, 600, pal.muted.0, LEFT);
        let mut x = 56;
        for (label, value) in ["活泼", "亲人", "贪吃"].iter().zip(s.traits) {
            x = p.chip(
                &format!("{label} {value}"),
                x,
                251,
                22,
                pal.soft.0,
                pal.ink.0,
            ) + 6;
        }
    }
    let mood = format!("情绪 · {}", s.mood);
    let w = p.text_width(&mood, 12, 500) + 16;
    p.chip(
        &mood,
        584 - w,
        251,
        22,
        mix(pal.accent.0, pal.paper.0, 200),
        pal.accent.0,
    );
    bubble(p, t, &s.response, rect(16, 284, 568, 46));
    section(p, t, "日常照顾", &s.supplies, 342);
}

unsafe fn house(p: &Paint, t: &Theme, h: &HouseBody) {
    let pal = &t.palette;
    let room = &t.room;
    let (x0, y0, w) = (16, 172, 568);
    p.frame(rect(x0 - 2, y0 - 2, w + 4, 206), pal.frame.0, room.wall.0);
    p.fill(rect(x0 + 2, y0 + 2, w - 4, 120), room.wall.0);
    for x in (x0 + 14..x0 + w - 4).step_by(28) {
        p.fill(rect(x, y0 + 2, 2, 120), mix(room.wall.0, room.trim.0, 24));
    }
    for (x, gift) in [84, 178].into_iter().zip(h.wall) {
        match gift {
            Some(WallGift::PressedFlowers) => {
                p.frame(rect(x - 17, 204, 38, 44), room.wood.0, 0xffefd3);
                p.fill(rect(x, 219, 2, 17), 0x718455);
                p.poly(&[(x, 232), (x - 7, 225), (x - 8, 222), (x, 226)], 0x648856);
                for (dx, dy) in [(-4, 0), (0, -4), (4, 0), (0, 4)] {
                    p.fill(rect(x + dx - 2, 215 + dy, 5, 5), 0xbf7792);
                }
                p.fill(rect(x - 1, 216, 4, 4), 0xf4c15f);
            }
            Some(WallGift::ShellChime) => {
                p.fill(rect(x - 15, 205, 32, 3), room.wood.0);
                for (dx, len) in [(-11, 12), (0, 25), (11, 17)] {
                    p.fill(rect(x + dx, 208, 1, len), pal.muted.0);
                    p.icon(Icon::Shell, x + dx - 4, 208 + len, 1, pal.ink.0);
                }
            }
            Some(WallGift::MarketFlags) => {
                p.fill(rect(x - 22, 211, 46, 2), room.wood.0);
                for (dx, c) in [(-20, 0xcc7562), (-5, 0xe1b052), (10, 0x679d89)] {
                    p.poly(&[(x + dx, 213), (x + dx + 12, 213), (x + dx + 5, 228)], c);
                }
            }
            None => {}
        }
    }
    // Window onto the theme's sky.
    p.fill(rect(232, 186, 112, 76), room.trim.0);
    p.sky(t, rect(236, 190, 104, 68));
    if let Some(c) = &t.celestial {
        p.ellipse(rect(316, 198, 14, 14), c.color.0);
    }
    if h.raining {
        p.fill(rect(236, 190, 104, 68), 0x7398ae);
        for i in 0..22 {
            let x = 242 + i * 23 % 92;
            let y = 192 + i * 13 % 56;
            p.poly(
                &[(x, y), (x + 2, y), (x - 1, y + 7), (x - 3, y + 7)],
                0xc9ebf4,
            );
        }
    }
    p.fill(rect(286, 190, 4, 68), room.trim.0);
    p.fill(rect(236, 222, 104, 4), room.trim.0);
    p.fill(rect(228, 262, 120, 6), room.wood.0);
    p.fill(rect(x0 + 2, y0 + 122, w - 4, 6), room.trim.0);
    p.fill(rect(x0 + 2, y0 + 128, w - 4, 72), room.floor.0);
    for y in (y0 + 140..y0 + 200).step_by(14) {
        p.fill(rect(x0 + 2, y, w - 4, 2), room.floor_line.0);
    }
    p.ellipse(rect(220, 318, 180, 34), room.rug.0);
    p.ellipse(rect(236, 323, 148, 24), mix(room.rug.0, 0xffffff, 50));
    let (bed, tub) = if h.flipped { (394, 40) } else { (40, 394) };
    p.fill(rect(bed, 268, 10, 72), room.wood.0);
    p.fill(rect(bed + 10, 300, 120, 26), room.wood.0);
    p.fill(rect(bed + 10, 290, 120, 16), pal.bars[3].0);
    p.fill(rect(bed + 14, 286, 30, 12), 0xfffaf0);
    for x in [bed + 10, bed + 124] {
        p.fill(rect(x, 326, 6, 14), room.wood.0);
    }
    p.fill(rect(tub + 100, 276, 5, 34), 0x557583);
    p.fill(rect(tub + 86, 276, 19, 5), 0x557583);
    p.round(rect(tub + 5, 303, 106, 37), 12, 0x50767e);
    p.round(rect(tub + 8, 305, 100, 32), 10, 0xe1f5ef);
    p.frame(rect(tub, 297, 116, 12), 0x50767e, 0xffffff);
    p.fill(rect(tub + 7, 300, 102, 5), 0x7bcadb);
    for (dx, y) in [(20, 291), (32, 287), (42, 294)] {
        p.ellipse(rect(tub + dx, y, 10, 10), 0xf4ffff);
    }
    p.icon(Icon::Bowl, 182, 326, 2, pal.ink.0);
    p.icon(Icon::Bath, 208, 325, 2, pal.ink.0);
    p.icon(Icon::Toy, 362, 334, 2, pal.ink.0);
    p.icon(Icon::Plant, 536, 280, 4, pal.ink.0);
    if h.watered {
        p.icon(Icon::Heart, 548, 266, 1, pal.ink.0);
    }
    // Shelf with every owned souvenir.
    for y in [214, 250] {
        p.fill(rect(388, y, 132, 5), room.wood.0);
        p.fill(rect(388, y + 5, 132, 2), mix(room.wood.0, 0, 80));
    }
    if h.shelf.is_empty() {
        p.text(
            "空的展示柜",
            rect(388, 222, 132, 26),
            12,
            400,
            pal.muted.0,
            CENTER,
        );
    }
    let first = h.featured.unwrap_or(0) / 8 * 8;
    for (slot, (icon, _, count)) in h.shelf.iter().skip(first).take(8).enumerate() {
        let i = first + slot;
        let (x, y) = (392 + (slot as i32 % 4) * 32, 192 + (slot as i32 / 4) * 36);
        if h.featured == Some(i) {
            p.round(
                rect(x - 3, y - 3, 26, 24),
                6,
                mix(pal.gold.0, room.wall.0, 120),
            );
        }
        p.icon(*icon, x, y, 2, pal.ink.0);
        if *count > 1 {
            p.text(
                &format!("{count}"),
                rect(x + 14, y + 10, 14, 12),
                10,
                700,
                pal.ink.0,
                RIGHT,
            );
        }
    }
    let shadow = Some(mix(room.floor.0, 0, 70));
    match (&h.pet, h.away, h.sleeping) {
        (_, true, _) => {
            p.frame(rect(250, 300, 120, 40), pal.line.0, pal.card.0);
            p.icon(Icon::Pack, 260, 310, 2, pal.ink.0);
            p.text(
                "出门旅行中",
                rect(284, 300, 84, 40),
                12,
                600,
                pal.ink.0,
                LEFT,
            );
        }
        (Some(pic), _, true) => {
            p.portrait(pic, bed + 72, 304, 90, 56, None, None);
            p.text(
                "Z z",
                rect(bed + 96, 252, 40, 22),
                14,
                700,
                pal.muted.0,
                LEFT,
            );
        }
        (Some(pic), _, false) => {
            if let Some(other) = &h.companion {
                p.portrait(pic, 264, 340, 62, 66, None, shadow);
                p.portrait(other, 334, 340, 62, 66, None, shadow);
                p.icon(Icon::Heart, 292, 275, 2, pal.ink.0);
            } else {
                p.portrait(pic, 304, 340, 100, 72, None, shadow)
            }
        }
        _ => {}
    }
    bubble(p, t, &h.note, rect(16, 382, 414, 40));
}

unsafe fn bag(p: &Paint, t: &Theme, items: &[BagItem], line: &str) {
    let pal = &t.palette;
    for (i, item) in items.iter().enumerate().take(BAG_PER_PAGE) {
        let (x, y) = (16 + (i as i32 % 2) * 288, 172 + (i as i32 / 2) * 70);
        p.frame(rect(x, y, 280, 64), pal.line.0, pal.card.0);
        p.frame(rect(x + 7, y + 7, 50, 50), pal.line.0, pal.soft.0);
        p.icon(item.icon, x + 12, y + 12, 4, pal.ink.0);
        p.text(
            &item.name,
            rect(x + 72, y + 6, 140, 22),
            14,
            700,
            pal.ink.0,
            LEFT,
        );
        let count = item.count.map_or("常备".to_owned(), |c| format!("× {c}"));
        p.text(
            &count,
            rect(x + 200, y + 6, 70, 22),
            14,
            700,
            if item.count == Some(0) {
                pal.muted.0
            } else {
                pal.accent.0
            },
            RIGHT,
        );
        p.para(&item.note, rect(x + 72, y + 28, 200, 32), 11, pal.muted.0);
        if !item.tag.is_empty() {
            let w = p.text_width(&item.tag, 12, 500) + 16;
            p.chip(
                &item.tag,
                x + 270 - w,
                y + 40,
                18,
                pal.accent.0,
                pal.accent_ink.0,
            );
        }
    }
    bubble(p, t, line, rect(16, 382, 568, 40));
}

unsafe fn journal(p: &Paint, t: &Theme, notes: &[Note]) {
    let pal = &t.palette;
    if notes.is_empty() {
        p.frame(rect(16, 176, 568, 90), pal.line.0, pal.card.0);
        p.icon(Icon::Book, 36, 196, 5, pal.ink.0);
        p.para(
            "还没有日记。照顾它、陪它出门旅行，这里会慢慢写满。",
            rect(104, 204, 460, 50),
            14,
            pal.muted.0,
        );
        return;
    }
    let mut y = 174;
    for note in notes {
        let h = if note.postcard.is_some() { 86 } else { 44 };
        if let Some(card) = &note.postcard {
            let paper = mix(0xfff8e6, pal.card.0, 80);
            p.frame(rect(16, y, 568, h), mix(pal.gold.0, pal.frame.0, 90), paper);
            let mut x = 24;
            while x < 576 {
                p.fill(rect(x, y + 5, 6, 2), pal.bars[(x as usize / 12) % 4].0);
                x += 12;
            }
            p.fill(rect(500, y + 12, 70, 50), mix(pal.bars[3].0, 0xffffff, 120));
            p.icon(Icon::Postcard, 515, y + 17, 4, pal.ink.0);
            p.text(
                &note.date,
                rect(492, y + 64, 86, 16),
                10,
                500,
                pal.muted.0,
                CENTER,
            );
            let (title, body) = card.split_once('\n').unwrap_or(("明信片", card));
            p.text(title, rect(30, y + 10, 460, 24), 15, 700, pal.ink.0, LEFT);
            p.fill(rect(30, y + 36, 456, 1), pal.line.0);
            p.para(body, rect(30, y + 42, 460, 40), 13, pal.ink.0);
        } else {
            p.card(rect(16, y, 568, h), pal.line.0, pal.card.0);
            let badge = if note.important {
                pal.accent.0
            } else {
                mix(pal.accent.0, pal.paper.0, 150)
            };
            p.round(rect(22, y + 5, 62, 34), 6, badge);
            let fg = if note.important {
                pal.accent_ink.0
            } else {
                pal.ink.0
            };
            p.text(
                &note.date[5..],
                rect(22, y + 6, 62, 18),
                12,
                700,
                fg,
                CENTER,
            );
            p.text(&note.time, rect(22, y + 22, 62, 16), 11, 400, fg, CENTER);
            let place_end = p.chip(&note.place, 94, y + 6, 18, pal.soft.0, pal.muted.0);
            if note.count > 1 {
                p.chip(
                    &format!("× {}", note.count),
                    place_end + 4,
                    y + 6,
                    18,
                    pal.soft.0,
                    pal.accent.0,
                );
            }
            p.text(
                &note.text,
                rect(94, y + 24, 482, 20),
                13,
                400,
                pal.ink.0,
                LEFT,
            );
        }
        y += h + 4;
    }
}

unsafe fn dex(p: &Paint, t: &Theme, cards: &[DexCard], found: usize, total: usize) {
    let pal = &t.palette;
    let percent = if total == 0 {
        0
    } else {
        (found * 100 / total) as i32
    };
    p.text(
        &format!("收集进度 {found} / {total}"),
        rect(16, 172, 200, 22),
        13,
        700,
        pal.ink.0,
        LEFT,
    );
    p.bar(rect(200, 180, 320, 8), percent, pal.accent.0, pal.line.0);
    p.text(
        &format!("{percent}%"),
        rect(528, 172, 56, 22),
        13,
        700,
        pal.accent.0,
        RIGHT,
    );
    for (i, card) in cards.iter().enumerate().take(DEX_PER_PAGE) {
        let (x, y) = (16 + (i as i32 % 4) * 144, 200 + (i as i32 / 4) * 116);
        let known = card.found != Found::Unknown;
        p.frame(
            rect(x, y, 136, 110),
            if known { pal.frame.0 } else { pal.line.0 },
            if known { pal.card.0 } else { pal.soft.0 },
        );
        p.round(
            rect(x + 8, y + 8, 120, 58),
            6,
            if known {
                mix(t.sky[t.sky.len() - 1].0, 0xffffff, 150)
            } else {
                mix(pal.line.0, pal.soft.0, 120)
            },
        );
        if let Some(pic) = &card.portrait {
            let tint = (!known).then_some(mix(pal.muted.0, pal.soft.0, 60));
            p.portrait(pic, x + 68, y + 62, 100, 50, tint, None);
        } else {
            p.text(
                "？",
                rect(x + 8, y + 8, 120, 58),
                28,
                700,
                pal.muted.0,
                CENTER,
            );
        }
        p.text(
            &format!("No.{:03}", card.number),
            rect(x + 10, y + 10, 60, 14),
            10,
            700,
            pal.muted.0,
            LEFT,
        );
        p.text(
            if known { &card.name } else { "？？？" },
            rect(x + 8, y + 68, 120, 20),
            14,
            700,
            pal.ink.0,
            LEFT,
        );
        let (label, color) = match card.found {
            Found::Evolved => ("已进化", pal.gold.0),
            Found::Adopted => ("已领养", pal.accent.0),
            Found::Seen => ("见过", pal.bars[2].0),
            Found::Unknown => ("未发现", pal.muted.0),
        };
        let w = p.text_width(label, 12, 500) + 12;
        p.round(
            rect(x + 128 - w, y + 70, w, 16),
            8,
            mix(color, pal.card.0, 170),
        );
        p.text(
            label,
            rect(x + 128 - w, y + 70, w, 16),
            11,
            600,
            color,
            CENTER,
        );
        let detail = if known {
            format!("{} · {}", card.date, card.place)
        } else {
            "还没有遇见".into()
        };
        p.text(
            &detail,
            rect(x + 8, y + 88, 120, 16),
            10,
            400,
            pal.muted.0,
            LEFT,
        );
    }
}

unsafe fn settings(p: &Paint, t: &Theme, apps: &str, dir: &str, notices: &[String]) {
    let pal = &t.palette;
    p.frame(rect(16, 386, 412, 34), pal.frame.0, pal.card.0);
    p.text(
        &format!("免打扰应用 · {apps}"),
        rect(16, 424, 568, 18),
        12,
        400,
        pal.ink.0,
        LEFT,
    );
    p.text(
        &format!("数据目录 · {dir}"),
        rect(16, 443, 568, 18),
        11,
        400,
        pal.muted.0,
        LEFT,
    );
    if let Some(first) = notices.first() {
        let more = if notices.len() > 1 {
            format!("（另有 {} 条）", notices.len() - 1)
        } else {
            String::new()
        };
        p.text(
            &format!("{first}{more}"),
            rect(16, 462, 568, 18),
            11,
            500,
            pal.bars[0].0,
            LEFT,
        );
    }
}

unsafe fn shell(p: &Paint, x: i32, y: i32, d: i32, cracked: bool) {
    let rows = [
        "......kkkk......",
        "....kkwwwwkk....",
        "...kwwwwwwwak...",
        "...kwwwwwaabk...",
        "..kwwwwwaaabbk..",
        "..kwwwwwwabbwk..",
        ".kwwwawwwwwwcck.",
        ".kwwaaawwwwwwck.",
        ".kwaaabwwwwwwck.",
        "kwwaabbwwwwaacck",
        "kwwwwwwwwwaabbck",
        "kwwwwwwwwwaaabck",
        "kcwwwaawwwwbbcck",
        ".kccabbwwwwccck.",
        ".kcccccccccccck.",
        "..kkcccccccckk..",
        "....kkkkkkkk....",
    ];
    for (j, row) in rows.iter().enumerate() {
        for (i, c) in row.bytes().enumerate() {
            let rgb = match c {
                b'k' => 0x453547,
                b'w' => 0xfffcf2,
                b'a' => 0x57c5a1,
                b'b' => 0x328579,
                b'c' => 0xf7d698,
                _ => continue,
            };
            p.fill(
                rect(x + (i as i32 - 8) * d, y + (j as i32 - 17) * d, d, d),
                rgb,
            );
        }
    }
    if cracked {
        for (j, dx) in [0, -1, 0, 1, 0, -1, -2, -1].into_iter().enumerate() {
            p.fill(
                rect(x + dx * d, y + (j as i32 - 17) * d, d + 1, d + 1),
                0x574356,
            );
        }
    }
}

unsafe fn egg_art(p: &Paint, t: &Theme, x: i32, y: i32, ready: bool) {
    let pal = &t.palette;
    p.ellipse(rect(x - 73, y - 10, 146, 26), 0x714831);
    p.ellipse(rect(x - 69, y - 7, 138, 19), 0xc58753);
    shell(p, x, y, 7, false);
    for (dx, dy) in [(-56, -6), (-33, 1), (-8, -3), (16, 2), (39, -6)] {
        p.fill(rect(x + dx, y + dy, 21, 6), 0xf7c871);
    }
    if ready {
        p.icon(Icon::Star, x + 49, y - 111, 3, pal.ink.0);
        p.icon(Icon::Star, x - 73, y - 72, 2, pal.ink.0);
    }
}

unsafe fn nursery(p: &Paint, t: &Theme, nest: Option<&(String, i64)>) {
    let pal = &t.palette;
    p.frame(rect(16, 176, 288, 284), pal.frame.0, pal.card.0);
    p.sky(t, rect(20, 180, 280, 172));
    p.fill(rect(20, 320, 280, 32), pal.bars[1].0);
    if let Some((origin, left)) = nest {
        egg_art(p, t, 160, 329, *left == 0);
        p.text(origin, rect(26, 363, 268, 22), 14, 600, pal.ink.0, CENTER);
        p.bar(
            rect(36, 398, 248, 8),
            ((eggs::INCUBATION - left) * 100 / eggs::INCUBATION) as i32,
            pal.accent.0,
            pal.line.0,
        );
        let text = if *left == 0 {
            "快听，蛋壳裂开了！".into()
        } else {
            format!("离线也能孵化 · 还需 {} 分 {} 秒", left / 60, left % 60)
        };
        p.text(&text, rect(24, 415, 272, 30), 13, 500, pal.muted.0, CENTER);
    } else {
        p.ellipse(rect(85, 304, 150, 29), 0x895b3f);
        p.ellipse(rect(94, 308, 132, 17), 0xdca465);
        p.icon(Icon::Leaf, 118, 216, 8, pal.ink.0);
        p.text(
            "等待一份旅途惊喜",
            rect(26, 361, 268, 28),
            17,
            700,
            pal.ink.0,
            CENTER,
        );
        p.para(
            "旅行归来可能捡到蛋。带回后自动孵化 10 分钟，离线也计时。",
            rect(34, 399, 252, 52),
            13,
            pal.muted.0,
        );
    }
    p.text(
        "给新伙伴起名",
        rect(320, 321, 264, 24),
        14,
        600,
        pal.ink.0,
        LEFT,
    );
    p.frame(rect(320, 352, 264, 36), pal.frame.0, pal.card.0);
}

unsafe fn adopt(p: &Paint, t: &Theme, choices: &[Choice], selected: usize) {
    let pal = &t.palette;
    p.frame(rect(16, 176, 288, 284), pal.frame.0, pal.card.0);
    p.sky(t, rect(20, 180, 280, 180));
    p.fill(rect(20, 330, 280, 30), pal.bars[1].0);
    p.ellipse(rect(80, 322, 160, 20), mix(pal.bars[1].0, 0, 60));
    let choice = choices.get(selected);
    let starter = choices.last().is_some_and(|c| c.portrait.is_none());
    let egg = choice.is_some_and(|c| c.portrait.is_none());
    if egg {
        egg_art(p, t, 160, 326, true);
    }
    if let Some(pic) = choice.and_then(|c| c.portrait.as_ref()) {
        p.portrait(pic, 160, 334, 200, 130, None, None);
    }
    if egg {
        p.text(
            "随机宝可梦蛋",
            rect(28, 368, 262, 28),
            18,
            700,
            pal.ink.0,
            CENTER,
        );
        p.text(
            "在蛋壳里悄悄动了一下……",
            rect(28, 404, 262, 28),
            13,
            400,
            pal.muted.0,
            CENTER,
        );
    } else if let Some(c) = choice {
        p.text(&c.name, rect(28, 368, 264, 26), 18, 700, pal.ink.0, LEFT);
        p.text(
            &c.source,
            rect(28, 396, 264, 18),
            11,
            400,
            pal.muted.0,
            LEFT,
        );
        for (i, (label, value)) in ["活泼", "亲人", "贪吃"].iter().zip(c.traits).enumerate() {
            let y = 418 + i as i32 * 13;
            p.text(label, rect(28, y - 4, 40, 14), 10, 500, pal.muted.0, LEFT);
            p.bar(
                rect(64, y, 220, 5),
                i32::from(value),
                pal.bars[i].0,
                pal.line.0,
            );
        }
    }
    p.text("名字", rect(320, 188, 100, 24), 15, 700, pal.ink.0, LEFT);
    p.frame(rect(320, 214, 264, 36), pal.frame.0, pal.card.0);
    if starter {
        let title = [
            "草系 · 妙蛙种子",
            "火系 · 小火龙",
            "水系 · 杰尼龟",
            "随机蛋 · 确认即孵化",
        ][selected.min(3)];
        p.text(title, rect(320, 267, 264, 24), 17, 700, pal.ink.0, LEFT);
        let desc = [
            "乐意陪在你身边，也喜欢交朋友。",
            "精力充沛，喜欢在桌面上跑动。",
            "爱和伙伴玩耍，也期待下一餐。",
            "常见有绿毛虫、波波和小拉达。特别有伊布和已安装的百变怪。",
        ][selected.min(3)];
        p.para(desc, rect(320, 301, 264, 48), 14, pal.muted.0);
        p.frame(rect(320, 354, 264, 46), pal.line.0, pal.soft.0);
        if !egg {
            p.text(
                "直接领养 · 还会收到 3 颗树果",
                rect(326, 355, 252, 44),
                13,
                600,
                pal.ink.0,
                CENTER,
            );
            return;
        }
        for (i, (label, percent)) in [("常见", "60%"), ("御三家", "30%"), ("特别", "10%")]
            .iter()
            .enumerate()
        {
            let x = 320 + 88 * i as i32;
            p.text(label, rect(x, 356, 88, 18), 12, 500, pal.muted.0, CENTER);
            p.text(percent, rect(x, 373, 88, 24), 15, 700, pal.ink.0, CENTER);
        }
        return;
    }
    p.text("物种", rect(320, 258, 100, 24), 15, 700, pal.ink.0, LEFT);
    p.para(
        "每只宠物都有自己的性格：同一物种的个体也会略有不同。确认后，它会出现在桌面上。",
        rect(320, 322, 264, 80),
        12,
        pal.muted.0,
    );
}

/// Owner-drawn buttons and tabs.
pub(super) unsafe fn draw_item(item: &DRAWITEMSTRUCT) -> bool {
    let parent = GetParent(item.hwndItem);
    let Some(view) = view(parent) else {
        return false;
    };
    let Some(spec) = spec(view.page, item.CtlID as usize) else {
        return false;
    };
    let pal = &view.theme.palette;
    let dpi = GetDpiForWindow(parent) as i32;
    let width = item.rcItem.right - item.rcItem.left;
    let height = item.rcItem.bottom - item.rcItem.top;
    let label = window_text(item.hwndItem);
    let down = item.itemState & ODS_SELECTED != 0;
    let disabled = item.itemState & ODS_DISABLED != 0;
    let [_, _, w, h] = spec.at;
    buffered(
        item.hDC,
        dpi,
        width,
        height,
        item.rcItem.left,
        item.rcItem.top,
        |p| {
            p.fill(rect(0, 0, w + 2, h + 2), pal.paper.0);
            let active = spec.kind == Kind::Tab
                && spec.id
                    == match view.page {
                        Page::Status => STATUS,
                        Page::House => HOUSE,
                        Page::Bag => BAG,
                        Page::Journal => JOURNAL,
                        Page::Dex => DEX,
                        Page::Settings => SETTINGS,
                        Page::Adopt => {
                            PICK + SendMessageW(GetDlgItem(parent, ADOPT_LIST), CB_GETCURSEL, 0, 0)
                                .max(0) as usize
                        }
                        Page::Nursery => match &view.body {
                            Body::Nursery {
                                selected,
                                nest: Some(_),
                            } => SLOT + selected,
                            _ => 0,
                        },
                    };
            let (outline, mut bg, mut fg) = match spec.kind {
                Kind::Primary => (pal.frame.0, pal.accent.0, pal.accent_ink.0),
                Kind::Tab if active => (pal.frame.0, pal.accent.0, pal.accent_ink.0),
                Kind::Tab => (pal.line.0, pal.soft.0, pal.ink.0),
                Kind::Tool => (pal.line.0, pal.card.0, pal.ink.0),
                Kind::Plain | Kind::Setting => (pal.line.0, pal.soft.0, pal.ink.0),
            };
            if down {
                bg = mix(bg, outline, 60);
            }
            if disabled {
                bg = mix(bg, pal.paper.0, 150);
                fg = mix(fg, bg, 130);
            }
            let offset = i32::from(down);
            p.frame(rect(0, offset, w, h - offset), outline, bg);
            match spec.kind {
                Kind::Setting => {
                    let (name, value) = label.split_once('|').unwrap_or((&label, ""));
                    p.text(name, rect(14, offset, w / 2, h), 13, 500, fg, LEFT);
                    let vw = p.text_width(value, 12, 600) + 18;
                    p.round(
                        rect(w - vw - 10, (h - 20) / 2 + offset, vw, 20),
                        10,
                        if disabled { bg } else { pal.accent.0 },
                    );
                    p.text(
                        value,
                        rect(w - vw - 10, offset, vw, h),
                        12,
                        600,
                        if disabled { fg } else { pal.accent_ink.0 },
                        CENTER,
                    );
                }
                _ => {
                    let size = if spec.kind == Kind::Tab || h < 40 || w <= 110 {
                        13
                    } else {
                        15
                    };
                    let scale = if h >= 40 { 2 } else { 1 }
                        + i32::from(w > 110 && h >= 40 && spec.kind != Kind::Tab);
                    let icon_w = spec.icon.map_or(0, |_| 10 * scale + 6);
                    let text_w = p.text_width(&label, size, 600);
                    let start = (w - icon_w - text_w) / 2;
                    let ink = if matches!(spec.kind, Kind::Primary) || active {
                        pal.accent_ink.0
                    } else {
                        pal.ink.0
                    };
                    if let Some(icon) = spec.icon {
                        p.icon(
                            icon,
                            start,
                            (h - 10 * scale) / 2 + offset,
                            scale,
                            if disabled { fg } else { ink },
                        );
                    }
                    p.text(
                        &label,
                        rect(start + icon_w, offset, text_w + 4, h),
                        size,
                        600,
                        fg,
                        LEFT,
                    );
                }
            }
            if item.itemState & ODS_FOCUS != 0 {
                p.fill(rect(6, h - 6, w - 12, 2), mix(fg, bg, 100));
            }
        },
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_pages_fit_postcards_and_cover_every_entry() {
        assert_eq!(journal_pages(&[]), vec![0..0]);
        let pages = journal_pages(&[false, true, false, true, true, false]);
        assert_eq!(pages, vec![0..3, 3..6]);
        assert_eq!(journal_pages(&[true, true, true]), vec![0..2, 2..3]);
    }

    #[test]
    fn page_buttons_fit_inside_the_window() {
        for page in [
            Page::Status,
            Page::House,
            Page::Bag,
            Page::Journal,
            Page::Dex,
            Page::Settings,
            Page::Adopt,
            Page::Nursery,
        ] {
            for b in buttons(page, true) {
                assert!(
                    ![NAME_INPUT, ADOPT_LIST].contains(&(b.id as i32)),
                    "{}",
                    b.label
                );
                let [x, y, w, h] = b.at;
                assert!(
                    x >= 0 && y >= 0 && x + w <= WIDTH && y + h <= HEIGHT,
                    "{}",
                    b.label
                );
            }
        }
    }
}

/// Renders the panel and its children into top-down BGRA pixels, without touching the screen.
pub(super) unsafe fn capture(w: HWND) -> Option<(i32, i32, Vec<u8>)> {
    use windows_sys::Win32::UI::Controls::{ODA_DRAWENTIRE, ODT_BUTTON};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    let view = view(w)?;
    let mut r = rect(0, 0, 0, 0);
    GetClientRect(w, &mut r);
    let screen = GetDC(null_mut());
    let dc = CreateCompatibleDC(screen);
    let bitmap = CreateCompatibleBitmap(screen, r.right, r.bottom);
    let old = SelectObject(dc, bitmap);
    let dpi = GetDpiForWindow(w) as i32;
    let selected = SendMessageW(GetDlgItem(w, ADOPT_LIST), CB_GETCURSEL, 0, 0).max(0) as usize;
    buffered(dc, dpi, r.right, r.bottom, 0, 0, |p| {
        draw_view(p, view, selected)
    });
    let mut child = GetWindow(w, GW_CHILD);
    while !child.is_null() {
        if GetWindowLongW(child, GWL_STYLE) as u32 & WS_VISIBLE == 0 {
            child = GetWindow(child, GW_HWNDNEXT);
            continue;
        }
        let mut cr = rect(0, 0, 0, 0);
        GetWindowRect(child, &mut cr);
        MapWindowPoints(null_mut(), w, &mut cr as *mut RECT as *mut POINT, 2);
        let id = GetDlgCtrlID(child);
        if spec(view.page, id as usize).is_some() {
            let item = DRAWITEMSTRUCT {
                CtlType: ODT_BUTTON,
                CtlID: id as u32,
                itemID: 0,
                itemAction: ODA_DRAWENTIRE,
                itemState: if IsWindowEnabled(child) == 0 {
                    ODS_DISABLED
                } else {
                    0
                },
                hwndItem: child,
                hDC: dc,
                rcItem: cr,
                itemData: 0,
            };
            draw_item(&item);
        } else {
            SetViewportOrgEx(dc, cr.left, cr.top, null_mut());
            SendMessageW(
                child,
                WM_PRINT,
                dc as WPARAM,
                (PRF_CLIENT | PRF_NONCLIENT | PRF_CHILDREN | PRF_ERASEBKGND) as LPARAM,
            );
            SetViewportOrgEx(dc, 0, 0, null_mut());
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
    SelectObject(dc, old);
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = r.right;
    info.bmiHeader.biHeight = -r.bottom;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    let mut pixels = vec![0u8; (r.right * r.bottom * 4) as usize];
    GetDIBits(
        dc,
        bitmap,
        0,
        r.bottom as u32,
        pixels.as_mut_ptr().cast(),
        &mut info,
        DIB_RGB_COLORS,
    );
    DeleteObject(bitmap);
    DeleteDC(dc);
    ReleaseDC(null_mut(), screen);
    Some((r.right, r.bottom, pixels))
}

/// Minimal 32-bit top-down BMP.
pub(super) fn bmp(width: i32, height: i32, pixels: &[u8]) -> Vec<u8> {
    let size = 54 + pixels.len() as u32;
    let mut out = Vec::with_capacity(size as usize);
    out.extend_from_slice(b"BM");
    for v in [size, 0, 54, 40] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&(-height).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    for v in [0u32, pixels.len() as u32, 2835, 2835, 0, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(pixels);
    out
}
