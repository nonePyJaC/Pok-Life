use crate::game::{eggs, Food};
mod desktop_icons;
mod explore;
mod goods;
mod icons;
mod paint;
mod play;
mod quick;
mod reaction;
mod views;
use crate::game::WallGift;
use crate::sprite::props::{self, Prop};
use paint::Portrait;

pub(crate) unsafe fn status_tab(msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN || msg.wParam != 9 {
        return false;
    }
    let root = GetAncestor(msg.hwnd, GA_ROOT);
    views::view(root).is_some() && IsDialogMessageW(root, msg) != 0
}

use crate::{
    desktop::{checked, FrameTimer, Layer, TestDesktop},
    game::{Activity, Care, Together, World},
    session::{Session, DITTO, EEVEE},
    sprite::{bath, AnimationSet, Pose},
    storage::{self, Store},
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::OnceLock,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::*,
    System::{
        LibraryLoader::GetModuleHandleW,
        Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::{
        HiDpi::*,
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE, VK_LBUTTON,
        },
        Shell::{
            Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
            NOTIFYICONDATAW,
        },
        WindowsAndMessaging::*,
    },
};

const TRAY: u32 = WM_APP + 1;
const FIND: u32 = WM_APP + 2;
const CONTROL_CLASS: &str = "PokeLifeControl";
const TITLE: &str = "PokéLife";
const TRAVEL_SECONDS: i64 = 30 * 60;

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static INPUT: RefCell<Vec<Input>> = const { RefCell::new(Vec::new()) };
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
}

#[derive(Clone, Copy)]
struct Input(HWND, u32, LPARAM);

pub(crate) fn post_input(window: HWND, message: u32, detail: LPARAM) {
    if ACTIVE.get() {
        INPUT.with_borrow_mut(|events| events.push(Input(window, message, detail)));
    }
}

unsafe extern "system" fn control(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_DRAWITEM
            if l != 0
                && views::draw_item(
                    &*(l as *const windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT),
                ) =>
        {
            1
        }
        WM_PAINT if views::view(window).is_some() => {
            views::paint(window);
            0
        }
        WM_ERASEBKGND if views::view(window).is_some() => 1,
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC => {
            views::control_color(window, w as HDC)
                .unwrap_or_else(|| DefWindowProcW(window, message, w, l))
        }
        WM_MOUSEWHEEL => {
            if views::view(window)
                .is_some_and(|v| matches!(v.page, Page::Journal | Page::Dex | Page::Bag))
            {
                let older = ((w >> 16) as u16 as i16) < 0;
                post_input(
                    window,
                    WM_COMMAND,
                    if older { OLDER } else { NEWER } as LPARAM,
                );
            }
            0
        }
        WM_NCDESTROY => {
            views::detach(window);
            DefWindowProcW(window, message, w, l)
        }
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if w != 0 {
                post_input(window, message, l);
            }
            0
        }
        WM_DPICHANGED => {
            window_icons(window, (w & 0xffff) as u32);
            if l != 0 {
                let r = *(l as *const RECT);
                SetWindowPos(
                    window,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                if let Some(page) = views::view(window).map(|v| v.page) {
                    views::layout(window, (w & 0xffff) as u32, page);
                }
            }
            0
        }
        WM_COMMAND => {
            match (w >> 16) as u32 {
                0 => post_input(window, message, w as u16 as LPARAM),
                CBN_SELCHANGE if w as u16 as i32 == views::ADOPT_LIST => {
                    InvalidateRect(window, null(), 0);
                }
                _ => {}
            }
            0
        }
        TRAY | FIND | WM_POWERBROADCAST | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            post_input(
                window,
                message,
                if message == WM_POWERBROADCAST {
                    w as LPARAM
                } else {
                    l
                },
            );
            1
        }
        message if message != 0 && message == TASKBAR.get() => {
            post_input(window, message, l);
            0
        }
        _ => DefWindowProcW(window, message, w, l),
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

pub(crate) fn error(message: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(message).as_ptr(),
            wide(TITLE).as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(self.0) != 0 {
                DestroyWindow(self.0);
            }
        }
    }
}

// LR_SHARED keeps ownership with Windows, including across tray recreation.
pub(crate) fn app_icon(metric: i32, dpi: u32) -> io::Result<HICON> {
    unsafe {
        let size = GetSystemMetricsForDpi(metric, dpi);
        let icon = LoadImageW(
            GetModuleHandleW(null()),
            1usize as *const u16,
            IMAGE_ICON,
            size,
            size,
            LR_SHARED,
        );
        checked(!icon.is_null())?;
        Ok(icon)
    }
}

fn window_icons(window: HWND, dpi: u32) {
    for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
        if let Ok(icon) = app_icon(metric, dpi) {
            unsafe {
                SendMessageW(window, WM_SETICON, kind as usize, icon as LPARAM);
            }
        }
    }
}

fn register() -> io::Result<()> {
    unsafe {
        let class = wide(CONTROL_CLASS);
        let data = WNDCLASSW {
            lpfnWndProc: Some(control),
            hIcon: app_icon(SM_CXICON, GetDpiForSystem())?,
            hInstance: GetModuleHandleW(null()),
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            ..std::mem::zeroed()
        };
        checked(RegisterClassW(&data) != 0)
    }
}

fn control_window(name: &str, style: u32, width: i32, height: i32) -> io::Result<Window> {
    let handle = unsafe {
        CreateWindowExW(
            0,
            wide(CONTROL_CLASS).as_ptr(),
            wide(name).as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width,
            height,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    };
    checked(!handle.is_null())?;
    window_icons(handle, unsafe { GetDpiForWindow(handle) });
    Ok(Window(handle))
}

struct Tray(NOTIFYICONDATAW);
impl Tray {
    fn add(window: HWND) -> io::Result<Self> {
        let mut icon: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        icon.cbSize = std::mem::size_of_val(&icon) as u32;
        icon.hWnd = window;
        icon.uID = 1;
        icon.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        icon.uCallbackMessage = TRAY;
        icon.hIcon = app_icon(SM_CXSMICON, unsafe { GetDpiForSystem() })?;
        for (out, text) in icon.szTip.iter_mut().zip(wide(TITLE)) {
            *out = text;
        }
        checked(unsafe { Shell_NotifyIconW(NIM_ADD, &icon) } != 0)?;
        Ok(Self(icon))
    }

    fn tip(&mut self, value: &str) {
        self.0.szTip.fill(0);
        for (out, text) in self.0.szTip[..127].iter_mut().zip(value.encode_utf16()) {
            *out = text;
        }
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &self.0);
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.0);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Status,
    Settings,
    Journal,
    House,
    Bag,
    Dex,
    Adopt,
    Nursery,
}

const STATUS: usize = 100;
const SETTINGS: usize = 101;
const JOURNAL: usize = 102;
const HOUSE: usize = 103;
const DEX: usize = 104;
const ADOPT: usize = 105;
const NEXT: usize = 106;
const FEED: usize = 107;
const KIBBLE: usize = 108;
const BATH: usize = 109;
const CLEAN: usize = 110;
const MOVE: usize = 111;
const CANCEL: usize = 112;
const PACK: usize = 113;
const HIDE: usize = 114;
const FOUND: usize = 115;
const EXIT: usize = 116;
const SLEEP: usize = 117;
const TOY: usize = 118;
const DISPLAY: usize = 119;
const SCALE: usize = 120;
const RANGE: usize = 121;
const FOCUS: usize = 122;
const FULLSCREEN: usize = 123;
const SILENT: usize = 124;
const WEATHER: usize = 125;
const VISIBLE: usize = 126;
const BACKUP: usize = 127;
const CONFIRM: usize = 128;
const PAUSE: usize = 129;
const HIDE_APP: usize = 130;
const OLDER: usize = 131;
const NEWER: usize = 132;
const IMITATE_EEVEE: usize = 133;
const RESTORE_FORM: usize = 134;
const BAG: usize = 135;
const THEME: usize = 136;
const DECORATE: usize = 137;
const KITCHEN: usize = 138;
const MARKET: usize = 139;
const ITEMS: usize = 142;
const RECEIPTS: usize = 143;
const ALBUM: usize = 159;
#[derive(PartialEq, Clone, Copy)]
enum Reading {
    Daily,
    Trips,
    Album,
}
const TOPMOST: usize = 144;
const APPROACH: usize = 145;
const FACILITIES: usize = 146;
const PARTNERS: usize = 147;
const FURNISH: usize = 148;
const HOME: usize = 149;
const SCRUB: usize = 150;
const BUBBLES: usize = 151;
const SOAP: usize = 152;
const PROFILE: usize = 153;
const NURSERY: usize = 154;
const HATCH: usize = 155;
const SLOT: usize = 156;
const SWITCH_STEPS: usize = 157;
const LAST_SLOT: usize = SLOT + eggs::CAPACITY - 1;
const PICK: usize = 160;
const PICK_EGG: usize = PICK + 3;
const ICON_GAME: usize = 171;
const LADDER_GAME: usize = 172;
const ROPE_GAME: usize = 173;
const FREE_PLAY: usize = 174;
const STOP_GAME: usize = 175;
const WAKE: usize = 176;

struct Panel {
    window: Window,
    page: Page,
    // Windows reads the boxed snapshot while painting. Drop the window first.
    view: Box<views::View>,
    name: HWND,
    dropdown: HWND,
    species: Vec<String>,
    text: String,
}

impl Panel {
    fn new(
        page: Page,
        session: &Session,
        eevee_ready: bool,
        at: Option<(i32, i32)>,
    ) -> io::Result<Self> {
        let title = match page {
            Page::Status => "宠物状态",
            Page::Settings => "设置",
            Page::Journal => "日记和明信片",
            Page::House => "小屋",
            Page::Bag => "背包",
            Page::Dex => "图鉴",
            Page::Adopt => "领养宠物",
            Page::Nursery => "孵蛋屋",
        };
        let window = control_window(
            &format!("{TITLE} · {title}"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
            views::WIDTH,
            views::HEIGHT,
        )?;
        let view = Box::new(views::View {
            theme: session.themes.get(&session.settings.theme).clone(),
            page,
            head: views::Head::default(),
            body: views::Body::Empty(String::new()),
        });
        // SAFETY: the window is destroyed before `view` is freed (field order), which detaches it.
        unsafe { views::attach(window.0, &*view) };
        let mut name = null_mut();
        let mut dropdown = null_mut();
        let mut species = Vec::new();
        if let Some(at) = views::inputs(page) {
            name = child(
                window.0,
                "EDIT",
                "",
                views::NAME_INPUT as usize,
                WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                at,
            )?;
            if page == Page::Settings {
                unsafe {
                    SendMessageW(
                        name,
                        EM_SETCUEBANNER_LOCAL,
                        0,
                        wide("应用文件名，例如 game.exe").as_ptr() as LPARAM,
                    );
                }
            }
        }
        if page == Page::Adopt {
            dropdown = child(
                window.0,
                "COMBOBOX",
                "",
                views::ADOPT_LIST as usize,
                WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                views::DROPDOWN,
            )?;
            species = session.adoptable_species(eevee_ready);
            for id in &species {
                let label = if id == eggs::MYSTERY {
                    "随机蛋"
                } else {
                    &session.content.species[id].name
                };
                unsafe {
                    SendMessageW(dropdown, CB_ADDSTRING, 0, wide(label).as_ptr() as LPARAM);
                }
            }
            unsafe {
                SendMessageW(dropdown, CB_SETCURSEL, 0, 0);
                if session.world.pets.is_empty() {
                    ShowWindow(dropdown, SW_HIDE);
                }
            }
        }
        for button in views::buttons(page, !session.world.pets.is_empty()) {
            child(
                window.0,
                "BUTTON",
                button.label,
                button.id,
                WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
                button.at,
            )?;
        }
        unsafe {
            views::layout(window.0, GetDpiForWindow(window.0), page);
            if let Some((x, y)) = at {
                SetWindowPos(
                    window.0,
                    null_mut(),
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            ShowWindow(window.0, SW_SHOWNORMAL);
            SetForegroundWindow(window.0);
            if !name.is_null() {
                SetFocus(name);
            }
        }
        Ok(Self {
            window,
            page,
            view,
            name,
            dropdown,
            species,
            text: String::new(),
        })
    }

    fn show(&mut self, next: views::View, summary: String) {
        self.text = summary;
        if !self.view.same(&next) {
            *self.view = next;
            unsafe {
                RedrawWindow(
                    self.window.0,
                    null(),
                    null_mut(),
                    RDW_INVALIDATE | RDW_ALLCHILDREN,
                );
            }
        }
    }

    fn adoption(&self) -> Option<(String, String)> {
        let selection = unsafe { SendMessageW(self.dropdown, CB_GETCURSEL, 0, 0) };
        let species = self.species.get(selection as usize)?;
        Some((self.input_text(), species.clone()))
    }

    fn input_text(&self) -> String {
        let mut value = [0u16; 128];
        let len = unsafe { GetWindowTextW(self.name, value.as_mut_ptr(), value.len() as i32) };
        String::from_utf16_lossy(&value[..len as usize])
    }
}

const EM_SETCUEBANNER_LOCAL: u32 = 0x1501;

fn child(
    parent: HWND,
    class: &str,
    text: &str,
    id: usize,
    style: u32,
    pos: [i32; 4],
) -> io::Result<HWND> {
    unsafe {
        let handle = CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | style,
            pos[0],
            pos[1],
            pos[2],
            pos[3],
            parent,
            id as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        checked(!handle.is_null())?;
        SendMessageW(
            handle,
            WM_SETFONT,
            GetStockObject(DEFAULT_GUI_FONT) as WPARAM,
            1,
        );
        Ok(handle)
    }
}

fn configure_menu_font() {
    if std::env::var_os("POKELIFE_UI_FONT").is_none() {
        return;
    }
    static CONFIGURED: OnceLock<()> = OnceLock::new();
    CONFIGURED.get_or_init(|| unsafe {
        let mut metrics: NONCLIENTMETRICSW = std::mem::zeroed();
        metrics.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
        if SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            &mut metrics as *mut _ as _,
            0,
        ) == 0
        {
            return;
        }

        let face = paint::ui_font_face();
        let name = &mut metrics.lfMenuFont.lfFaceName;
        name.fill(0);
        let length = face.len().saturating_sub(1).min(name.len() - 1);
        name[..length].copy_from_slice(&face[..length]);
        SystemParametersInfoW(
            SPI_SETNONCLIENTMETRICS,
            metrics.cbSize,
            &mut metrics as *mut _ as _,
            SPIF_SENDCHANGE,
        );
    });
}

fn menu(owner: HWND, items: &[(usize, &str)]) -> usize {
    unsafe {
        // TrackPopupMenu uses Wine's system menu font, not the custom GDI font used by Paint.
        configure_menu_font();
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        for (id, name) in items {
            let flags = if *id == 0 { MF_GRAYED } else { MF_STRING };
            AppendMenuW(menu, flags, *id, wide(name).as_ptr());
        }
        let mut point = POINT { x: 0, y: 0 };
        GetCursorPos(&mut point);
        SetForegroundWindow(owner);
        let choice = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            point.x,
            point.y,
            0,
            owner,
            null(),
        );
        PostMessageW(owner, WM_NULL, 0, 0);
        DestroyMenu(menu);
        choice as usize
    }
}

pub(crate) fn asset_root() -> io::Result<PathBuf> {
    let cwd = std::env::current_dir()?.join("private_assets");
    if cwd.is_dir() {
        return Ok(cwd);
    }
    let exe = std::env::current_exe()?;
    for dir in exe.ancestors().skip(1).take(2) {
        let local = dir.join("private_assets");
        if local.is_dir() {
            return Ok(local);
        }
    }
    Ok(cwd)
}

#[derive(Clone, Copy)]
struct Area {
    screen: RECT,
    work: RECT,
    dpi: u32,
}

fn work_area(at: (i32, i32)) -> Area {
    unsafe {
        let screen = MonitorFromPoint(POINT { x: at.0, y: at.1 }, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of_val(&info) as u32;
        if GetMonitorInfoW(screen, &mut info) == 0 {
            return Area {
                screen: RECT {
                    left: 0,
                    top: 0,
                    right: 1024,
                    bottom: 768,
                },
                work: RECT {
                    left: 0,
                    top: 0,
                    right: 1024,
                    bottom: 768,
                },
                dpi: 96,
            };
        }
        let (mut dpi, mut vertical) = (96, 96);
        GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical);
        Area {
            screen: info.rcMonitor,
            work: info.rcWork,
            dpi,
        }
    }
}

fn screen_fullscreen(area: Area) -> bool {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null()
            || window == GetShellWindow()
            || window == GetDesktopWindow()
            || IsIconic(window) != 0
        {
            return false;
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
        let name = String::from_utf16_lossy(&class[..len as usize]);
        if matches!(
            name.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | CONTROL_CLASS | "PokeLifePet"
        ) {
            return false;
        }
        let mut rect: RECT = std::mem::zeroed();
        let s = area.screen;
        GetWindowRect(window, &mut rect) != 0
            && (rect.left - s.left).abs() <= 2
            && (rect.top - s.top).abs() <= 2
            && (rect.right - s.right).abs() <= 2
            && (rect.bottom - s.bottom).abs() <= 2
    }
}

fn foreground_program(window: HWND) -> Option<String> {
    unsafe {
        if window.is_null() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if pid == std::process::id() {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut path = [0u16; 2048];
        let mut len = path.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&path[..len as usize]);
        path.rsplit('\\').next().map(str::to_lowercase)
    }
}

fn cursor_position() -> (i32, i32) {
    let mut pt = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut pt);
    }
    (pt.x, pt.y)
}

struct Animal {
    explorer: explore::Explorer,
    away: bool,
    journey_started: Option<Instant>,
    layer: Layer,
    foot: (i32, i32),
    home: i32,
    target: Option<i32>,
    direction: usize,
    pose: Pose,
    frame: usize,
    size: i32,
    appearance: String,
    next_frame: Instant,
    feedback: Instant,
    visible: bool,
    top_left: (i32, i32),
    body: RECT,
    bubble: Option<reaction::Bubble>,
    evolution_until: Option<Instant>,
    painted_feedback: u8,
    scaled: Option<crate::sprite::Frame>,
    hd_percent: i32,
    gait: Gait,
    painted_direction: usize,
}

/// A complete stride is two footfalls. Keep its phase when changing heading
/// or switching between a walk and a run, and stop stepping when stationary.
#[derive(Default)]
struct Gait {
    previous: Option<(i32, i32)>,
    phase: f64,
}

impl Gait {
    fn step(&mut self, foot: (i32, i32), percent: i32, running: bool, count: usize) -> usize {
        if let Some((x, y)) = self.previous.replace(foot) {
            let distance = f64::from(foot.0 - x).hypot(f64::from(foot.1 - y));
            let stride = (if running { 94. } else { 70. }) * f64::from(percent) / 100.;
            self.phase = (self.phase + distance.min(8.) / stride).fract();
        }
        (self.phase * count as f64) as usize
    }
}

impl Animal {
    fn new(id: u64, foot: (i32, i32), now: Instant, away: bool) -> io::Result<Self> {
        Ok(Self {
            explorer: explore::Explorer::new(id, now),
            away,
            journey_started: None,
            layer: Layer::new(foot)?,
            foot,
            home: foot.0,
            target: None,
            direction: 0,
            pose: Pose::Idle,
            frame: 0,
            size: 0,
            appearance: String::new(),
            next_frame: now,
            feedback: now,
            visible: false,
            top_left: foot,
            body: paint::rect(foot.0, foot.1, 0, 0),
            bubble: None,
            evolution_until: None,
            painted_feedback: 0,
            scaled: None,
            hd_percent: 100,
            gait: Gait::default(),
            painted_direction: 0,
        })
    }
}

struct Gesture {
    id: u64,
    pressed: Instant,
    start: (i32, i32),
    last: i32,
    direction: i32,
    turns: u8,
    sent: bool,
}

struct Drag {
    id: u64,
    before: (i32, i32),
    offset: (i32, i32),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CareOrigin {
    Menu,
    Shortcut,
    Place,
    Autonomous,
}

struct Placement {
    dragging: bool,
    expires: Instant,
}

enum Effect {
    Feeding {
        id: u64,
        care: Care,
        target: (i32, i32),
        placement: Option<Placement>,
        food: Layer,
        bite: u8,
        arrived: Option<Instant>,
    },
    Bath {
        id: u64,
        done: Instant,
        manual: Option<reaction::Scrub>,
    },
}

impl Effect {
    fn id(&self) -> u64 {
        match self {
            Self::Feeding { id, .. } | Self::Bath { id, .. } => *id,
        }
    }
}

fn species_art<'a>(
    cache: &'a mut BTreeMap<String, AnimationSet>,
    id: &str,
    content: &crate::content::Content,
    root: &Path,
    notices: &mut Vec<String>,
    pixel: bool,
) -> &'a AnimationSet {
    if !cache.contains_key(id) {
        let art = match (id, content.species.get(id)) {
            _ if content.hd.contains_key(id) => {
                let dir = &content.hd[id];
                AnimationSet::load_hd(dir, pixel).unwrap_or_else(|error| {
                    notices.push(format!("{id} 高清素材不可用：{error}"));
                    AnimationSet::original(false)
                })
            }
            ("bloom", _) => AnimationSet::original(true),
            ("sprout" | EEVEE, _) | (_, None) => AnimationSet::original(false),
            (_, Some(species)) if species.sprite.starts_with("companion_") => {
                AnimationSet::companion(species.sprite[10..].parse().unwrap_or_default())
            }
            (_, Some(species)) => AnimationSet::load(&root.join("packs").join(&species.sprite))
                .unwrap_or_else(|error| {
                    notices.push(format!("角色素材不可用，暂用露芽外观。{error}"));
                    AnimationSet::original(false)
                }),
        };
        cache.insert(id.to_owned(), art);
    }
    &cache[id]
}

struct App {
    session: Session,
    controller: Window,
    tray: Option<Tray>,
    panel: Option<Panel>,
    animals: BTreeMap<u64, Animal>,
    images: BTreeMap<String, AnimationSet>,
    /// Idle portraits for Pokédex and adoption cards, loaded without the full animation set.
    cards: BTreeMap<(String, bool), Option<Portrait>>,
    eevee: Option<AnimationSet>,
    mess: BTreeMap<u64, Layer>,
    balls: BTreeMap<u64, Layer>,
    selected: Option<u64>,
    moving: bool,
    drag: Option<Drag>,
    gesture: Option<Gesture>,
    shortcuts: Option<quick::Hover>,
    effect: Option<Effect>,
    quit: bool,
    draws: u64,
    started: Instant,
    smoke: Option<Smoke>,
    journal_page: usize,
    reading: Reading,
    show_traits: bool,
    hatching: Option<(u64, Instant)>,
    foreground: (HWND, Option<String>),
    edges: Vec<explore::Ledge>,
    refresh_edges: Instant,
    next_company: Instant,
    play: play::Director,
    next_food_check: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Smoke {
    Static,
    Walk,
    Sleep,
    Hidden,
}

impl App {
    fn start(
        controller: Window,
        mut session: Session,
        smoke: Option<Smoke>,
        eevee_dir: &Path,
    ) -> io::Result<Self> {
        let eevee = if session.content.hd.contains_key(EEVEE) {
            None
        } else {
            match AnimationSet::load(eevee_dir) {
                Ok(assets) => Some(assets),
                Err(error) => {
                    if error.kind() != io::ErrorKind::NotFound
                        || eevee_dir.is_dir()
                        || session.world.pets.iter().any(|pet| pet.species == EEVEE)
                    {
                        session
                            .asset_notices
                            .push(format!("伊布动画不可用：{error}"));
                    }
                    None
                }
            }
        };
        let selected = session.world.pets.first().map(|pet| pet.id);
        let tray = if smoke.is_none() {
            Some(Tray::add(controller.0)?)
        } else {
            None
        };
        let mut app = Self {
            session,
            controller,
            tray,
            smoke,
            selected,
            panel: None,
            animals: BTreeMap::new(),
            images: BTreeMap::new(),
            cards: BTreeMap::new(),
            eevee,
            mess: BTreeMap::new(),
            balls: BTreeMap::new(),
            moving: false,
            drag: None,
            gesture: None,
            shortcuts: None,
            effect: None,
            quit: false,
            draws: 0,
            started: Instant::now(),
            journal_page: 0,
            reading: Reading::Daily,
            show_traits: false,
            hatching: None,
            foreground: (null_mut(), None),
            edges: Vec::new(),
            refresh_edges: Instant::now(),
            next_company: Instant::now() + Duration::from_secs(45),
            play: play::Director::new(Instant::now()),
            next_food_check: Instant::now(),
        };
        if app.session.world.pets.is_empty() {
            app.page(Page::Adopt)?;
        }
        Ok(app)
    }

    fn page(&mut self, page: Page) -> io::Result<()> {
        self.reading = Reading::Daily;
        self.journal_page = 0;
        let at = self.panel.take().and_then(|panel| unsafe {
            let window = panel.window.0;
            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            let mut r: RECT = std::mem::zeroed();
            (GetWindowRect(window, &mut r) != 0).then_some((r.left, r.top))
        });
        self.panel = Some(Panel::new(page, &self.session, self.eevee_ready(), at)?);
        self.update_panel(Instant::now());
        Ok(())
    }

    fn eevee_ready(&self) -> bool {
        self.eevee.is_some() || self.session.content.hd.contains_key(EEVEE)
    }

    /// Eevee without its local art uses Sprout only if fallback is enabled.
    fn portrait(&mut self, key: &str, fallback: bool, pose: Pose) -> Option<Portrait> {
        if key == EEVEE && !self.session.content.hd.contains_key(EEVEE) {
            if let Some(eevee) = &self.eevee {
                return Some(eevee.frame(pose, 0, 0).into());
            }
            if !fallback {
                return None;
            }
        }
        let art = species_art(
            &mut self.images,
            key,
            &self.session.content,
            &self.session.store.root,
            &mut self.session.asset_notices,
            !self.session.settings.model_species.contains(key),
        );
        Some(art.frame(pose, 0, 0).into())
    }

    /// Use the local card when available, otherwise take a frame from the idle clip.
    fn card_portrait(&mut self, key: &str, fallback: bool) -> Option<Portrait> {
        let cache_key = (key.to_owned(), fallback);
        if let Some(pic) = self.cards.get(&cache_key) {
            return pic.clone();
        }
        let pack = self.session.content.hd.get(key).cloned().or_else(|| {
            self.session
                .content
                .species
                .get(key)
                .filter(|_| {
                    !matches!(key, "sprout" | "bloom" | EEVEE) && !self.images.contains_key(key)
                })
                .filter(|s| !s.sprite.starts_with("companion_"))
                .map(|s| self.session.store.root.join("packs").join(&s.sprite))
        });
        let pic = match pack {
            Some(dir) => AnimationSet::portrait(&dir)
                .ok()
                .map(|frame| Portrait::from(&frame))
                .or_else(|| {
                    fallback
                        .then(|| self.portrait("sprout", true, Pose::Idle))
                        .flatten()
                }),
            None => self.portrait(key, fallback, Pose::Idle),
        };
        self.cards.insert(cache_key, pic.clone());
        pic
    }

    fn diary_of_selected(&self) -> Vec<&crate::game::Entry> {
        self.session
            .world
            .diary
            .iter()
            .rev()
            .filter(|e| self.selected.is_none_or(|id| id == e.pet))
            .filter(|e| {
                !self
                    .session
                    .world
                    .journey(e.pet)
                    .is_some_and(|t| e.at >= t.departed && e.place == t.destination.name())
            })
            .collect()
    }

    fn page_count(&self) -> usize {
        match self.panel.as_ref().map(|p| p.page) {
            Some(Page::Bag) => self
                .session
                .content
                .items
                .len()
                .div_ceil(views::BAG_PER_PAGE)
                .max(1),
            Some(Page::Journal) if self.reading == Reading::Trips => self
                .diary_of_selected()
                .iter()
                .filter(|e| e.kind == "trip")
                .count()
                .max(1),
            Some(Page::Journal) if self.reading == Reading::Album => self
                .session
                .world
                .specimens
                .len()
                .div_ceil(views::ALBUM_SIZE)
                .max(1),
            Some(Page::Journal) => views::journal_pages(
                &self
                    .diary_of_selected()
                    .iter()
                    .map(|e| e.postcard.is_some())
                    .collect::<Vec<_>>(),
            )
            .len(),
            Some(Page::Dex) => self
                .session
                .content
                .species
                .len()
                .div_ceil(views::DEX_PER_PAGE)
                .max(1),
            _ => 1,
        }
    }

    fn first_foot(&self) -> (i32, i32) {
        if let Some(foot) = self.session.settings.position {
            let area = work_area(foot).work;
            return constrain(foot, area);
        }
        let area = work_area((0, 0)).work;
        (area.left + (area.right - area.left) / 2, area.bottom - 5)
    }

    fn selection(&mut self) -> Result<u64, String> {
        self.selected = self
            .selected
            .or_else(|| self.session.world.pets.first().map(|p| p.id));
        self.selected.ok_or_else(|| "请先领养宠物。".into())
    }

    fn inputs(&mut self) -> io::Result<bool> {
        let mut resumed = false;
        for Input(window, message, detail) in INPUT.with_borrow_mut(std::mem::take) {
            if message == WM_COMMAND {
                if self
                    .panel
                    .as_ref()
                    .is_some_and(|panel| panel.window.0 == window)
                {
                    self.command(detail as usize)?;
                }
            } else if message == WM_ENDSESSION {
                self.quit = true;
            } else if message == TRAY {
                let choice = match detail as u32 {
                    WM_LBUTTONUP => STATUS,
                    WM_RBUTTONUP | WM_CONTEXTMENU => menu(
                        self.controller.0,
                        &[
                            (STATUS, "状态"),
                            (HIDE, "显示 / 隐藏"),
                            (FOUND, "找回宠物"),
                            (HOUSE, "小屋"),
                            (BAG, "背包"),
                            (JOURNAL, "日记"),
                            (DEX, "图鉴"),
                            (SETTINGS, "设置"),
                            (EXIT, "退出"),
                        ],
                    ),
                    _ => 0,
                };
                self.command(choice)?;
            } else if message == FIND {
                self.command(FOUND)?;
            } else if message == WM_POWERBROADCAST {
                resumed |= matches!(detail as u32, PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND);
            } else if message == TASKBAR.get() && self.smoke.is_none() {
                self.tray = None;
                self.tray = Some(Tray::add(self.controller.0)?);
            } else {
                self.input_pet(window, message, detail)?;
            }
        }
        if self
            .panel
            .as_ref()
            .is_some_and(|p| unsafe { IsWindow(p.window.0) } == 0)
        {
            self.panel = None;
        }
        Ok(resumed)
    }

    fn command(&mut self, command: usize) -> io::Result<()> {
        let result = self.issue(command);
        self.finish_command(result)
    }

    fn finish_command(&mut self, result: Result<(), String>) -> io::Result<()> {
        if let Err(reason) = result {
            self.session.notice = reason;
            if self.panel.is_none() {
                self.page(Page::Status)?;
            }
        }
        self.update_panel(Instant::now());
        Ok(())
    }

    fn issue(&mut self, command: usize) -> Result<(), String> {
        let sys = |e: io::Error| e.to_string();
        match command {
            0 => {}
            STATUS => {
                self.show_traits = false;
                self.page(Page::Status).map_err(sys)?;
            }
            PROFILE => self.show_traits = !self.show_traits,
            ICON_GAME | LADDER_GAME | ROPE_GAME => {
                let id = self.selection()?;
                self.request_game(id, command, Instant::now())?
            }
            FREE_PLAY => {
                self.session
                    .setting(|s| s.desktop_play = !s.desktop_play)
                    .map_err(sys)?;
                if !self.session.settings.desktop_play {
                    self.play.cancel(Instant::now());
                }
            }
            STOP_GAME => self.play.cancel(Instant::now()),
            SOAP => {
                if matches!(self.effect, Some(Effect::Bath { .. })) {
                    return Err("等洗完这次澡再换香皂吧。".into());
                }
                self.session
                    .setting(|s| s.herbal = !s.herbal)
                    .map_err(sys)?;
            }
            SETTINGS => self.page(Page::Settings).map_err(sys)?,
            JOURNAL => self.page(Page::Journal).map_err(sys)?,
            HOUSE => self.page(Page::House).map_err(sys)?,
            BAG => self.page(Page::Bag).map_err(sys)?,
            THEME => {
                let next = self
                    .session
                    .themes
                    .next(&self.session.settings.theme)
                    .id
                    .clone();
                self.session.setting(|s| s.theme = next).map_err(sys)?;
            }
            DEX => self.page(Page::Dex).map_err(sys)?,
            ADOPT => self.page(Page::Adopt).map_err(sys)?,
            NURSERY => {
                self.session.notice.clear();
                self.page(Page::Nursery).map_err(sys)?;
            }
            SLOT..=LAST_SLOT if self.panel.as_ref().is_some_and(|p| p.page == Page::Nursery) => {
                self.journal_page = command - SLOT;
                self.session.notice.clear();
            }
            HATCH => {
                let Some(panel) = self.panel.as_ref().filter(|p| p.page == Page::Nursery) else {
                    return Ok(());
                };
                let name = panel.input_text();
                let trip = self
                    .session
                    .world
                    .eggs
                    .get(self.journal_page)
                    .ok_or("还没有旅行蛋。")?
                    .trip;
                let id = self.session.change(|w, c| w.hatch(trip, &name, c))?;
                self.welcome_hatchling(id).map_err(sys)?;
            }
            PICK..=PICK_EGG if self.session.world.pets.is_empty() => {
                if let Some(panel) = self.panel.as_ref().filter(|p| p.page == Page::Adopt) {
                    unsafe {
                        SendMessageW(panel.dropdown, CB_SETCURSEL, command - PICK, 0);
                        RedrawWindow(
                            panel.window.0,
                            null(),
                            null_mut(),
                            RDW_INVALIDATE | RDW_ALLCHILDREN,
                        );
                    }
                    self.session.notice.clear();
                }
            }
            CONFIRM => {
                let Some(panel) = self.panel.as_ref().filter(|p| p.page == Page::Adopt) else {
                    return Ok(());
                };
                let (name, species) = panel.adoption().ok_or("请选择一种宠物。")?;
                let id = self.session.change(|w, c| {
                    if w.pets.is_empty() {
                        w.start_with(&name, &species, c)
                    } else {
                        w.adopt(&name, &species, c)
                    }
                })?;
                if species == eggs::MYSTERY {
                    self.welcome_hatchling(id).map_err(sys)?;
                } else {
                    self.selected = Some(id);
                    self.panel = None;
                    self.session.notice.clear();
                }
            }
            IMITATE_EEVEE => {
                let id = self.selection()?;
                let now = Instant::now();
                self.session.imitate_eevee(id, self.eevee_ready(), now)?;
                self.session.notice.clear();
                self.update_panel(now);
            }
            RESTORE_FORM => {
                let id = self.selection()?;
                self.session.restore_form(id);
                self.session.notice = format!("{} 恢复了原形。", self.session.world.pet(id)?.name);
                self.update_panel(Instant::now());
            }
            NEXT => {
                self.session.notice.clear();
                self.journal_page = 0;
                let pets = &self.session.world.pets;
                if !pets.is_empty() {
                    let index = pets
                        .iter()
                        .position(|p| Some(p.id) == self.selected)
                        .unwrap_or(0);
                    self.selected = Some(pets[(index + 1) % pets.len()].id);
                }
            }
            FEED => self.start_care(Care::Feed(Food::Berry))?,
            KIBBLE => self.start_care(Care::Feed(Food::Kibble))?,
            BATH => self.start_care(Care::Bath)?,
            SCRUB => {
                let id = self.selection()?;
                if !self.animals.get(&id).is_some_and(|a| a.visible) {
                    return Err("请先让它回到桌面。".into());
                }
                self.start_care(Care::Bath)?;
                self.effect = Some(Effect::Bath {
                    id,
                    done: Instant::now() + Duration::from_secs(60),
                    manual: Some(reaction::Scrub::default()),
                });
                self.session.notice = "按住宠物左右搓洗，等水冲净后再擦干。".into();
            }
            BUBBLES => self
                .session
                .setting(|s| s.bubbles = !s.bubbles)
                .map_err(sys)?,
            HOME => self.start_care(Care::Home)?,
            FACILITIES => {
                let id = self.selection()?;
                let home = if self.session.world.pet(id)?.activity == Activity::Home {
                    "回到桌面"
                } else {
                    "回小屋休息"
                };
                let owner = self
                    .panel
                    .as_ref()
                    .map_or(self.controller.0, |p| p.window.0);
                match menu(
                    owner,
                    &[
                        (1, "床铺 · 睡觉"),
                        (2, "食盆 · 喂口粮"),
                        (3, "水碗 · 喝水"),
                        (4, "浴缸 · 洗澡"),
                        (5, "盆栽 · 浇水"),
                        (6, "皮球 · 玩耍"),
                        (8, "铃铛 · 玩耍"),
                        (7, home),
                    ],
                ) {
                    1 => self.issue(SLEEP)?,
                    2 => self.start_care(Care::Feed(Food::Kibble))?,
                    3 => self.start_care(Care::Drink)?,
                    4 => self.start_care(Care::Bath)?,
                    5 => self.start_care(Care::Plant)?,
                    6 => self.issue(TOY)?,
                    8 => self.start_care(Care::Bell)?,
                    7 => self.start_care(Care::Home)?,
                    _ => return Ok(()),
                }
            }
            PARTNERS => self.invite_friend()?,
            FURNISH => {
                let owner = self
                    .panel
                    .as_ref()
                    .map_or(self.controller.0, |p| p.window.0);
                match menu(owner, &[(1, "调整床铺和浴缸的位置"), (2, "布置旅行挂饰")])
                {
                    1 => self.session.change(|w, _| {
                        w.furniture_flipped = !w.furniture_flipped;
                        Ok(())
                    })?,
                    2 => self.issue(DECORATE)?,
                    _ => {}
                }
            }
            SLEEP => self.start_care(Care::Sleep)?,
            WAKE => {
                let id = self.selection()?;
                self.session.change(|w, _| w.wake(id))?;
                self.session.notice = "醒来啦！".into();
                self.shortcuts = None;
            }
            TOY => self.start_care(Care::Toy)?,
            CLEAN => {
                if let Some(id) = self.session.world.mess.first().copied() {
                    self.clean(id)?;
                } else {
                    self.session.notice = "桌面很干净。".into();
                }
            }
            CANCEL => {
                self.effect = None;
                self.session.notice = "已取消这次照顾。".into();
            }
            MOVE => {
                self.moving = true;
                self.session.notice = "下一次按住宠物即可移动。按 Esc 取消。".into();
            }
            PACK => {
                let id = self.selection()?;
                if self.session.world.away(id) {
                    self.journal_page = 0;
                    self.page(Page::Journal).map_err(sys)?;
                } else {
                    self.meal_menu(true, menu)?;
                }
            }
            KITCHEN => self.meal_menu(false, menu)?,
            MARKET => self.market_menu(menu)?,
            ITEMS => self.item_menu(menu)?,
            RECEIPTS | ALBUM => {
                let mode = if command == RECEIPTS {
                    Reading::Trips
                } else {
                    Reading::Album
                };
                self.session.notice.clear();
                self.reading = if self.reading == mode {
                    Reading::Daily
                } else {
                    mode
                };
                self.journal_page = 0;
            }
            EXIT => self.quit = true,
            HIDE => self
                .session
                .setting(|s| s.hidden = !s.hidden)
                .map_err(sys)?,
            FOUND => {
                self.session
                    .setting(|s| {
                        s.hidden = false;
                        s.focus = false;
                        s.position = None;
                        if s.visible_pets == 0 {
                            s.visible_pets = 1;
                        }
                    })
                    .map_err(sys)?;
                self.drag = None;
                self.moving = false;
                let foot = self.first_foot();
                for (k, sprite) in self.animals.values_mut().enumerate() {
                    sprite.foot = (foot.0 - 95 * k as i32, foot.1);
                    sprite.home = sprite.foot.0;
                    sprite.target = None;
                }
                if self
                    .session
                    .world
                    .pets
                    .iter()
                    .any(|p| p.activity == Activity::Home)
                {
                    self.session.change(|w, _| {
                        for p in &mut w.pets {
                            if p.activity == Activity::Home {
                                p.activity = Activity::Idle;
                                p.until = w.cursor + 3;
                                p.response = "回到桌面啦。".into();
                            }
                        }
                        Ok(())
                    })?;
                }
                if self.session.world.pets.is_empty() {
                    self.page(Page::Adopt).map_err(sys)?;
                }
            }
            DECORATE => {
                let Some(owner) = self.panel.as_ref().map(|p| p.window.0) else {
                    return Ok(());
                };
                let slot = match menu(owner, &[(1, "挂在床头"), (2, "挂在窗边")]) {
                    1 => 0,
                    2 => 1,
                    _ => return Ok(()),
                };
                let mut labels = vec![(1, "收起这里的挂饰".to_owned())];
                for (index, gift) in WallGift::ALL.iter().enumerate() {
                    let present = self.session.world.visited.contains(&gift.route());
                    labels.push(if present {
                        (index + 2, gift.name().into())
                    } else {
                        (
                            0,
                            format!("{} · 从{}带回", gift.name(), gift.route().name()),
                        )
                    });
                }
                let items: Vec<_> = labels.iter().map(|(id, s)| (*id, s.as_str())).collect();
                let gift = match menu(owner, &items) {
                    0 => return Ok(()),
                    1 => None,
                    id => Some(WallGift::ALL[id - 2]),
                };
                self.session.notice = self.session.change(|w, _| w.hang_gift(slot, gift))?;
            }
            DISPLAY => {
                let pet = self.selected;
                self.session.notice = self
                    .session
                    .change(|world, content| world.cycle_display(pet, content))?;
            }
            SWITCH_STEPS => {
                let id = self.selection()?;
                let key = self.session.world.pet(id)?.species.clone();
                let dir = self
                    .session
                    .content
                    .hd
                    .get(&key)
                    .ok_or("没有对应的高清素材")?;
                let use_pixel = self.session.settings.model_species.contains(&key);
                let path = if use_pixel {
                    dir.join("pixel")
                } else {
                    dir.clone()
                };
                let loaded = AnimationSet::load(&path).map_err(sys)?;
                self.session
                    .setting(|s| {
                        if use_pixel {
                            s.model_species.remove(&key);
                        } else {
                            s.model_species.insert(key.clone());
                        }
                    })
                    .map_err(sys)?;
                self.images.insert(key.clone(), loaded);
                for animal in self.animals.values_mut().filter(|a| a.appearance == key) {
                    animal.appearance.clear();
                    animal.gait = Gait::default();
                    animal.next_frame = Instant::now();
                }
            }
            SCALE => self
                .session
                .setting(|s| s.scale = if s.scale >= 4 { 2 } else { s.scale + 1 })
                .map_err(sys)?,
            RANGE => self
                .session
                .setting(|s| {
                    s.range = match s.range {
                        80 => 300,
                        300 => 900,
                        900 => 0,
                        _ => 80,
                    }
                })
                .map_err(sys)?,
            TOPMOST => self
                .session
                .setting(|s| s.topmost = !s.topmost)
                .map_err(sys)?,
            APPROACH => self
                .session
                .setting(|s| s.approach = !s.approach)
                .map_err(sys)?,
            FULLSCREEN => self
                .session
                .setting(|s| s.hide_fullscreen = !s.hide_fullscreen)
                .map_err(sys)?,
            PAUSE => self
                .session
                .setting(|s| s.paused = !s.paused)
                .map_err(sys)?,
            HIDE_APP => {
                let program = self
                    .panel
                    .as_ref()
                    .filter(|p| p.page == Page::Settings)
                    .map(Panel::input_text)
                    .unwrap_or_default()
                    .trim()
                    .to_lowercase();
                if !program.ends_with(".exe")
                    || program.len() <= 4
                    || program.contains(['\\', '/', ':'])
                    || program.chars().any(char::is_control)
                {
                    return Err("输入应用的文件名，例如 game.exe。".into());
                }
                self.session
                    .setting(|settings| {
                        if let Some(index) = settings
                            .hidden_apps
                            .iter()
                            .position(|name| name == &program)
                        {
                            settings.hidden_apps.remove(index);
                        } else if settings.hidden_apps.len() < 24 {
                            settings.hidden_apps.push(program);
                        }
                    })
                    .map_err(sys)?;
            }
            OLDER => {
                if self.journal_page + 1 < self.page_count() {
                    self.journal_page += 1;
                }
            }
            NEWER => self.journal_page = self.journal_page.saturating_sub(1),
            FOCUS => self.session.setting(|s| s.focus = !s.focus).map_err(sys)?,
            SILENT => self
                .session
                .setting(|s| s.silent = !s.silent)
                .map_err(sys)?,
            WEATHER => self
                .session
                .setting(|s| s.weather = !s.weather)
                .map_err(sys)?,
            VISIBLE => self
                .session
                .setting(|s| {
                    s.visible_pets = if s.visible_pets >= 8 {
                        0
                    } else {
                        s.visible_pets + 1
                    }
                })
                .map_err(sys)?,
            BACKUP => {
                let path = self
                    .session
                    .store
                    .root
                    .join(format!("backup-{}.json", storage::now()));
                self.session
                    .store
                    .export(&path, &self.session.world)
                    .map_err(sys)?;
                self.session.notice = format!("已导出至 {}", path.display());
            }
            _ => {}
        }
        Ok(())
    }

    fn input_pet(&mut self, window: HWND, message: u32, detail: LPARAM) -> io::Result<()> {
        if self.shortcuts.as_ref().is_some_and(|h| h.owns(window)) {
            return self.shortcut_input(message, detail);
        }
        if let Some(Effect::Feeding {
            food,
            placement: Some(placement),
            ..
        }) = &mut self.effect
        {
            if food.hwnd == window {
                if message == WM_LBUTTONDOWN {
                    placement.dragging = true;
                }
                if message == WM_RBUTTONUP {
                    self.effect = None;
                    self.session.notice = "已取消投喂。".into();
                }
                return Ok(());
            }
        }
        if message == WM_LBUTTONDOWN {
            if let Some(id) = self
                .mess
                .iter()
                .find_map(|(id, layer)| (layer.hwnd == window).then_some(*id))
            {
                if let Err(reason) = self.clean(id) {
                    self.session.notice = reason;
                }
                return Ok(());
            }
        }
        let Some(id) = self
            .animals
            .iter()
            .find_map(|(id, animal)| (animal.layer.hwnd == window).then_some(*id))
        else {
            return Ok(());
        };
        if let Some(Effect::Bath {
            id: target,
            manual: Some(scrub),
            ..
        }) = &mut self.effect
        {
            if *target == id
                && matches!(
                    message,
                    WM_LBUTTONDOWN
                        | WM_MOUSEMOVE
                        | WM_LBUTTONUP
                        | WM_CANCELMODE
                        | WM_CAPTURECHANGED
                )
            {
                let animal = &self.animals[&id];
                let down = message == WM_LBUTTONDOWN
                    || (message == WM_MOUSEMOVE
                        && unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } < 0);
                let point = down.then_some((detail as i16 as i32, (detail >> 16) as i16 as i32));
                scrub.touch(
                    point,
                    (animal.body.left + animal.body.right) / 2 - animal.top_left.0,
                    animal.size.max(1),
                    Instant::now(),
                );
                return Ok(());
            }
        }
        if matches!(message, WM_RBUTTONUP | WM_LBUTTONDOWN) {
            self.shortcuts = None;
        }
        match message {
            WM_RBUTTONUP => {
                self.selected = Some(id);
                let focus = unsafe { GetForegroundWindow() };
                let items = self.pet_menu_items(id, Instant::now());
                let choice = menu(self.controller.0, &items);
                if unsafe { GetForegroundWindow() == self.controller.0 && IsWindow(focus) != 0 } {
                    unsafe {
                        SetForegroundWindow(focus);
                    }
                }
                self.command(choice)?;
            }
            WM_LBUTTONDOWN => {
                self.selected = Some(id);
                if self.play.engaged(id) {
                    self.play.cancel(Instant::now());
                }
                let animal = self.animals.get_mut(&id).unwrap();
                animal.feedback = Instant::now() + Duration::from_millis(400);
                unsafe {
                    SetCapture(window);
                }
                if self.moving {
                    let (x, y) = cursor_position();
                    self.drag = Some(Drag {
                        id,
                        before: animal.foot,
                        offset: (animal.foot.0 - x, animal.foot.1 - y),
                    });
                    self.gesture = None;
                } else {
                    self.gesture = Some(Gesture {
                        id,
                        pressed: Instant::now(),
                        start: cursor_position(),
                        last: detail as i16 as i32,
                        direction: 0,
                        turns: 0,
                        sent: false,
                    });
                }
            }
            WM_MOUSEMOVE => {
                if self.can_hover(id) && unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } >= 0 {
                    self.hover_pet(id, Instant::now());
                }
                if let Some(g) = self.gesture.as_mut().filter(|g| g.id == id && !g.sent) {
                    if unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } >= 0 {
                        self.gesture = None;
                        unsafe {
                            ReleaseCapture();
                        }
                        return Ok(());
                    }
                    let x = detail as i16 as i32;
                    if (x - g.last).abs() >= 4 {
                        let direction = (x - g.last).signum();
                        if g.direction != 0 && direction != g.direction {
                            g.turns += 1;
                        }
                        g.last = x;
                        g.direction = direction;
                        if g.turns >= 2 {
                            g.sent = true;
                            match self
                                .session
                                .change(|world, content| world.care(id, Care::Pet, content))
                            {
                                Ok(()) => self.session.notice.clear(),
                                Err(reason) => self.session.notice = reason,
                            }
                        }
                    }
                }
            }
            WM_LBUTTONUP => {
                if self.gesture.take().is_some() {
                    unsafe {
                        ReleaseCapture();
                    }
                }
                if self.drag.as_ref().is_some_and(|d| d.id == id) {
                    self.finish_drag(false)?;
                }
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                self.gesture = None;
                if self.drag.as_ref().is_some_and(|d| d.id == id) {
                    self.finish_drag(true)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn hold_to_drag(&mut self, now: Instant) {
        let Some(g) = &self.gesture else { return };
        if g.sent
            || g.turns != 0
            || now.saturating_duration_since(g.pressed) < Duration::from_millis(300)
        {
            return;
        }
        let Some(a) = self
            .animals
            .get(&g.id)
            .filter(|a| a.visible && !a.away && a.journey_started.is_none())
        else {
            return;
        };
        self.drag = Some(Drag {
            id: g.id,
            before: a.foot,
            offset: (a.foot.0 - g.start.0, a.foot.1 - g.start.1),
        });
        self.gesture = None;
    }

    fn finish_drag(&mut self, cancel: bool) -> io::Result<()> {
        self.moving = false;
        let Some(drag) = self.drag.take() else {
            return Ok(());
        };
        unsafe {
            ReleaseCapture();
        }
        if let Some(animal) = self.animals.get_mut(&drag.id) {
            if cancel {
                animal.foot = drag.before;
                return Ok(());
            }
            let (x, y) = cursor_position();
            animal.foot = constrain(
                (x + drag.offset.0, y + drag.offset.1),
                work_area((x, y)).work,
            );
            animal.home = animal.foot.0;
            animal.target = None;
            animal.explorer.drop_pet();
            if self
                .session
                .world
                .pets
                .first()
                .is_some_and(|p| p.id == drag.id)
            {
                self.session.setting(|s| s.position = Some(animal.foot))?;
            }
        }
        Ok(())
    }

    fn clean(&mut self, id: u64) -> Result<(), String> {
        self.session.change(|world, _| {
            world.clear_mess(id);
            Ok(())
        })?;
        self.session.notice = "已清扫。".into();
        Ok(())
    }

    fn meal_menu(
        &mut self,
        pack: bool,
        choose: impl FnOnce(HWND, &[(usize, &str)]) -> usize,
    ) -> Result<(), String> {
        enum Choice {
            Pack(String, u8),
            Cook(String, u8),
            Invite,
            Eat(Food),
            Place(Food),
            Wait,
            Unpack,
        }
        let id = self.selection()?;
        let w = &self.session.world;
        let c = &self.session.content;
        let mut choices: Vec<(String, Choice, bool)> = Vec::new();
        if pack {
            choices.push((
                format!(
                    "{}的行囊 · 1～3 份，食物越多，通常走得越久",
                    w.pet(id)?.name
                ),
                Choice::Wait,
                false,
            ));
            if let Some(bag) = &w.pet(id)?.bag {
                let key = &bag.food;
                choices.push((
                    format!(
                        "送{}出门 · 已装{} ×{}",
                        w.pet(id)?.name,
                        c.items.get(key).map_or(key.as_str(), |i| i.name.as_str()),
                        bag.portions
                    ),
                    Choice::Invite,
                    true,
                ));
                choices.push(("等它自己出发".into(), Choice::Wait, true));
                choices.push(("撤包，退回食物".into(), Choice::Unpack, true));
            }
            for (key, item) in c.items.iter().filter(|(_, v)| v.travel) {
                let count = w.available(key) + w.pet(id)?.reserved(key);
                for n in 1..=count.min(crate::game::MAX_MEALS.into()) as u8 {
                    choices.push((
                        format!("装入{} ×{n} · 可用 {count} 份", item.name),
                        Choice::Pack(key.clone(), n),
                        true,
                    ));
                }
            }
        }
        if !pack {
            for food in [Food::Kibble, Food::Berry, Food::Bento, Food::Rice] {
                let key = food.key();
                if key == "kibble" || w.available(key) > 0 {
                    choices.push((
                        format!("喂{}吃{}", w.pet(id)?.name, c.items[key].name),
                        Choice::Eat(food),
                        true,
                    ));
                    if self.animals.get(&id).is_some_and(|a| a.visible) {
                        choices.push((
                            format!("拖放{} · 拖到它身边松开", c.items[key].name),
                            Choice::Place(food),
                            true,
                        ));
                    }
                }
            }
        }
        for (key, r) in &c.recipes {
            let mut missing = false;
            let parts: Vec<String> = r
                .ingredients
                .iter()
                .map(|(k, n)| {
                    if k == "kibble" {
                        format!("常备口粮 ×{n}")
                    } else {
                        let count = w.available(k);
                        missing |= count < *n;
                        format!("{} {count}/{n}", c.items[k].name)
                    }
                })
                .collect();
            let verb = if pack { "制作并装入" } else { "制作" };
            choices.push((
                format!(
                    "{verb}{} · {}{}",
                    c.items[key].name,
                    parts.join("、"),
                    if missing {
                        format!(" · {}", r.hint)
                    } else {
                        String::new()
                    }
                ),
                Choice::Cook(key.clone(), 1),
                !missing,
            ));
            if pack && key == "bento" {
                for count in 2..=crate::game::MAX_MEALS {
                    choices.push((
                        format!("制作并装入朴素便当 ×{count} · 走得更久"),
                        Choice::Cook(key.clone(), count),
                        true,
                    ));
                }
            }
        }
        let owner = self
            .panel
            .as_ref()
            .map_or(self.controller.0, |p| p.window.0);
        let items: Vec<_> = choices
            .iter()
            .enumerate()
            .map(|(i, (label, _, ok))| (if *ok { i + 1 } else { 0 }, label.as_str()))
            .collect();
        let picked = choose(owner, &items);
        if picked == 0 {
            return Ok(());
        }
        let (_, choice, enabled) = choices.remove(picked - 1);
        if !enabled {
            return Ok(());
        }
        if let Choice::Place(food) = choice {
            return self.care_for(id, Care::Feed(food), CareOrigin::Place);
        }
        if let Choice::Eat(food) = choice {
            return self.start_care(Care::Feed(food));
        }
        self.session.notice = self.session.change(|w, c| match choice {
            Choice::Eat(_) | Choice::Place(_) => unreachable!(),
            Choice::Pack(key, n) => w.pack_portions(id, &key, n, c),
            Choice::Cook(key, n) => {
                for _ in 0..n {
                    w.cook(&key, c)?;
                }
                if pack {
                    w.pack_portions(id, &key, n, c)
                } else {
                    Ok(format!("做好一份{}，已放进背包。", c.items[&key].name))
                }
            }
            Choice::Invite => w.invite(id),
            Choice::Wait => w.wait_to_travel(id),
            Choice::Unpack => w.unpack(id),
        })?;
        Ok(())
    }

    fn start_care(&mut self, care: Care) -> Result<(), String> {
        let id = self.selection()?;
        self.care_for(id, care, CareOrigin::Menu)
    }

    fn welcome_hatchling(&mut self, id: u64) -> io::Result<()> {
        self.selected = Some(id);
        self.show_traits = false;
        self.hatching = Some((id, Instant::now()));
        let pet = self.session.world.pet(id).map_err(io::Error::other)?;
        self.session.notice = format!(
            "蛋壳裂开了！{}是一只{}。",
            pet.name, self.session.content.species[&pet.species].name
        );
        self.page(Page::Status)
    }

    fn invite_friend(&mut self) -> Result<(), String> {
        let id = self.selection()?;
        let owner = self
            .panel
            .as_ref()
            .map_or(self.controller.0, |p| p.window.0);
        let others: Vec<_> = self
            .session
            .world
            .pets
            .iter()
            .filter(|p| p.id != id)
            .collect();
        if others.is_empty() {
            return Err("再领养一位伙伴，就能邀请它来玩。".into());
        }
        let labels: Vec<_> = others
            .iter()
            .enumerate()
            .map(|(i, p)| (i + 1, p.name.as_str()))
            .collect();
        let Some(index) = menu(owner, &labels).checked_sub(1) else {
            return Ok(());
        };
        let other = others[index].id;
        if self
            .effect
            .as_ref()
            .is_some_and(|e| [id, other].contains(&e.id()))
        {
            return Err("等照顾结束再邀请吧。".into());
        }
        let strained =
            self.session
                .world
                .quarrels
                .contains(&format!("{}:{}", id.min(other), id.max(other)));
        let action = if strained {
            if menu(owner, &[(1, "把小球推给对方，主动和好")]) == 0 {
                return Ok(());
            }
            Together::MakeUp
        } else {
            match menu(
                owner,
                &[
                    (1, "一起玩球"),
                    (2, "一起休息"),
                    (3, "送一颗树果 · 消耗 1 颗"),
                ],
            ) {
                1 => Together::Play,
                2 => Together::Rest,
                3 => Together::Gift,
                _ => return Ok(()),
            }
        };
        self.session.notice = self
            .session
            .change(|w, c| w.together(id, other, action, c))?;
        Ok(())
    }

    fn greet_neighbors(&mut self, now: Instant) -> Result<(), String> {
        let settings = &self.session.settings;
        if self.smoke.is_some() || settings.focus || settings.hidden || settings.paused {
            return Ok(());
        }
        let neighbors: Vec<_> = self
            .animals
            .iter()
            .filter(|(id, a)| {
                a.visible
                    && !self.hovering(**id)
                    && !self.play.engaged(**id)
                    && a.explorer.can_greet()
                    && self.effect.as_ref().is_none_or(|e| e.id() != **id)
                    && self.drag.as_ref().is_none_or(|d| d.id != **id)
                    && self.gesture.as_ref().is_none_or(|g| g.id != **id)
                    && self.session.world.ready_to_greet(**id)
            })
            .map(|(id, a)| (*id, a.foot))
            .collect();
        // Friends can arrange to meet even if their paths never intersect.
        if now >= self.next_company {
            self.next_company = now + Duration::from_secs(45);
            for (i, (a, at)) in neighbors.iter().enumerate() {
                let area = work_area(*at).work;
                for (b, other) in &neighbors[i + 1..] {
                    if !(area.left..area.right).contains(&other.0)
                        || !(area.top..area.bottom).contains(&other.1)
                    {
                        continue;
                    }
                    if settings.range > 0
                        && (self.animals[a].home - self.animals[b].home).abs()
                            > 2 * settings.range + 80
                    {
                        continue;
                    }
                    if let Some(action) = self.session.world.wants_company(*a, *b) {
                        self.session.change(|w, c| w.together(*a, *b, action, c))?;
                        return Ok(());
                    }
                }
            }
        }
        for (i, (a, at)) in neighbors.iter().enumerate() {
            if let Some((b, other)) = neighbors[i + 1..]
                .iter()
                .find(|(_, p)| (p.0 - at.0).abs() <= 66 && (p.1 - at.1).abs() <= 26)
            {
                self.session.change(|w, c| w.greet(*a, *b, c))?;
                for (id, right) in [(*a, at.0 <= other.0), (*b, at.0 > other.0)] {
                    let pet = self.animals.get_mut(&id).unwrap();
                    pet.direction = if right { 2 } else { 6 };
                    pet.next_frame = now;
                    pet.feedback = now + Duration::from_millis(900);
                    pet.explorer.interrupt(now);
                }
                break;
            }
        }
        Ok(())
    }

    fn seek_food(&mut self) -> Result<(), String> {
        if Instant::now() < self.next_food_check
            || self.smoke.is_some()
            || self.drag.is_some()
            || self.gesture.is_some()
            || self.effect.is_some()
            || self.session.settings.hidden
            || self.session.settings.focus
            || self.session.settings.paused
        {
            return Ok(());
        }
        let hungry = self
            .session
            .world
            .pets
            .iter()
            .find(|p| {
                !self.hovering(p.id)
                    && p.stats.satiety < 23.0 + f64::from(p.appetite) * 0.1
                    && self.animals.get(&p.id).is_some_and(|a| a.visible)
                    && self
                        .session
                        .world
                        .arrival(p.id, Care::Feed(Food::Kibble), &self.session.content)
                        .is_ok()
            })
            .map(|p| p.id);
        if let Some(id) = hungry {
            self.next_food_check = Instant::now() + Duration::from_secs(30);
            self.care_for(id, Care::Feed(Food::Kibble), CareOrigin::Autonomous)?;
        }
        Ok(())
    }

    fn care_for(&mut self, id: u64, care: Care, origin: CareOrigin) -> Result<(), String> {
        if self.effect.is_some() {
            return Err("正在照顾宠物。可以先取消当前操作。".into());
        }
        self.session
            .world
            .arrival(id, care, &self.session.content)?;
        let now = Instant::now();
        if self.play.engaged(id) {
            self.play.cancel(now);
        }
        match care {
            Care::Feed(portion)
                if origin != CareOrigin::Menu
                    || self.panel.as_ref().is_none_or(|p| p.page != Page::House) =>
            {
                let (x, y) = self
                    .animals
                    .get(&id)
                    .filter(|a| a.visible)
                    .map(|a| a.foot)
                    .ok_or("先显示宠物，再在桌面上投喂。")?;
                let area = work_area((x, y)).work;
                let offset = if x + 50 < area.right - 35 { 50 } else { -50 };
                let (x, y) = constrain((x + offset, y), area);
                let mut food = Layer::new((x - props::SIZE / 2, y - props::SIZE))
                    .map_err(|e| e.to_string())?;
                let prop = Prop::from(portion);
                food.submit(props::SIZE, props::SIZE, &props::pixels(prop, 0), None)
                    .map_err(|e| e.to_string())?;
                food.set_topmost(self.session.settings.topmost)
                    .map_err(|e| e.to_string())?;
                food.show(true).map_err(|e| e.to_string())?;
                self.effect = Some(Effect::Feeding {
                    id,
                    care,
                    target: (x, y),
                    placement: (origin == CareOrigin::Place).then_some(Placement {
                        dragging: false,
                        expires: now + Duration::from_secs(30),
                    }),
                    food,
                    bite: 0,
                    arrived: None,
                });
                self.session.notice = if origin == CareOrigin::Place {
                    "拖动桌面上的食物，松开后它会自己走过去。Esc 可取消。"
                } else if origin == CareOrigin::Autonomous {
                    "闻到口粮的香味，自己找到了食盆。"
                } else if matches!(portion, Food::Bento | Food::Rice) {
                    "料理放好了，等它过来尝一口。"
                } else if matches!(portion, Food::Berry) {
                    "树果放好了，等它走过来。"
                } else {
                    "口粮盛好了，等它到食盆旁。"
                }
                .into();
            }
            Care::Bath => {
                self.effect = Some(Effect::Bath {
                    id,
                    done: now + bath::DURATION,
                    manual: None,
                });
                self.session.notice = "泡沫打好了，正在洗澡。".into();
            }
            _ => {
                self.session
                    .change(|world, content| world.care(id, care, content))?;
                self.session.notice.clear();
            }
        }
        Ok(())
    }

    fn position_food(
        &mut self,
        now: Instant,
        point: (i32, i32),
        held: bool,
        cancel: bool,
    ) -> io::Result<()> {
        let Some(Effect::Feeding {
            id,
            care: Care::Feed(portion),
            food,
            placement,
            target,
            ..
        }) = &mut self.effect
        else {
            return Ok(());
        };
        let Some(state) = placement else {
            return Ok(());
        };
        let pet = self.session.world.pet(*id).map_err(io::Error::other)?;
        let foot = self.animals[id].foot;
        if cancel || now >= state.expires {
            self.effect = None;
            self.session.notice = "已收回食物。".into();
        } else if state.dragging {
            let area = work_area(foot).work;
            *target = constrain((point.0, point.1 + props::SIZE / 2), area);
            food.relocate(target.0 - props::SIZE / 2, target.1 - props::SIZE)?;
            if !held {
                let distance = f64::from(target.0 - foot.0).hypot(f64::from(target.1 - foot.1));
                let reach = 160.
                    + (100. - pet.stats.satiety) * 3.
                    + if portion.key() == pet.favorite_food() {
                        120.
                    } else {
                        0.
                    };
                let range = self.session.settings.range;
                if distance > reach
                    || (range > 0 && (target.0 - self.animals[id].home).abs() > range)
                    || !(area.left..area.right).contains(&point.0)
                    || !(area.top..area.bottom).contains(&point.1)
                {
                    self.session.notice = "食物离它太远了，已收回。".into();
                    self.effect = None;
                } else {
                    *placement = None;
                    self.session.notice = "发现食物了！".into();
                }
            }
        }
        Ok(())
    }

    fn advance_effect(&mut self, now: Instant) -> io::Result<()> {
        let done = match &mut self.effect {
            Some(Effect::Bath {
                id,
                done,
                manual: Some(scrub),
            }) => {
                if now >= *done {
                    self.effect = None;
                    self.session.notice = "手动洗澡已超时，随时可以重新开始。".into();
                    return Ok(());
                }
                scrub
                    .complete(self.animals[id].size.max(1))
                    .then_some((*id, Care::Bath))
            }
            Some(Effect::Bath { id, done, .. }) if now >= *done => Some((*id, Care::Bath)),
            Some(Effect::Feeding {
                id,
                care,
                target,
                arrived,
                food,
                bite,
                placement: None,
            }) => {
                if let Some(time) = *arrived {
                    let elapsed = now.saturating_duration_since(time);
                    let next_bite = (elapsed.as_millis() / 400).min(2) as u8;
                    if next_bite != *bite && elapsed < Duration::from_millis(1200) {
                        let Care::Feed(portion) = care else {
                            unreachable!("feeding effect")
                        };
                        let prop = Prop::from(*portion);
                        food.submit(
                            props::SIZE,
                            props::SIZE,
                            &props::pixels(prop, next_bite),
                            None,
                        )?;
                        *bite = next_bite;
                    }
                    if elapsed >= Duration::from_millis(1200) {
                        Some((*id, *care))
                    } else {
                        None
                    }
                } else {
                    if self.animals.get(id).is_some_and(|a| {
                        (a.foot.0 - target.0).abs() <= 12 && (a.foot.1 - target.1).abs() <= 12
                    }) {
                        *arrived = Some(now);
                    }
                    None
                }
            }
            _ => None,
        };
        if let Some((id, care)) = done {
            let care = if matches!(care, Care::Bath) && self.session.settings.herbal {
                Care::HerbalBath
            } else {
                care
            };
            self.effect = None;
            self.session.notice = self
                .session
                .change(|world, content| world.care(id, care, content))
                .err()
                .unwrap_or_default();
            if self.session.notice.is_empty() {
                if let Some(a) = self.animals.get_mut(&id) {
                    a.feedback = now + Duration::from_millis(1000);
                }
            }
            if self.session.notice.is_empty() && !self.session.settings.silent {
                unsafe {
                    windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(MB_OK);
                }
            }
        }
        Ok(())
    }

    fn pet_menu_items(&self, id: u64, now: Instant) -> Vec<(usize, &'static str)> {
        let mut items = vec![
            (STATUS, "状态"),
            (MOVE, "移动"),
            (FEED, "喂树果"),
            (KIBBLE, "喂口粮"),
            (KITCHEN, "选择料理 / 备餐"),
            (BATH, "洗澡"),
            (SCRUB, "手动洗澡 · 搓洗和擦干"),
            (CANCEL, "取消照顾"),
            (CLEAN, "打扫"),
            (HOME, "回小屋休息"),
            (PARTNERS, "邀请伙伴"),
            (ICON_GAME, "玩桌面图标"),
            (LADDER_GAME, "架梯子爬窗"),
            (ROPE_GAME, "抛绳子爬窗"),
            (
                FREE_PLAY,
                if self.session.settings.desktop_play {
                    "关闭自主桌面玩耍"
                } else {
                    "开启自主桌面玩耍"
                },
            ),
            (HIDE, "隐藏"),
        ];
        if self.climb_style(id, now) == play::Style::Fly {
            items.retain(|(cmd, _)| *cmd != ROPE_GAME);
            if let Some(item) = items.iter_mut().find(|(cmd, _)| *cmd == LADDER_GAME) {
                item.1 = "飞上窗沿";
            }
        }
        if self.play.engaged(id) {
            items.insert(1, (STOP_GAME, "收起玩具"));
        }
        if self
            .session
            .world
            .pet(id)
            .is_ok_and(|pet| pet.species == DITTO)
        {
            let appearance = if self.session.is_imitating(id, now) {
                (RESTORE_FORM, "恢复原形")
            } else if self.eevee_ready() {
                (IMITATE_EEVEE, "变成伊布")
            } else {
                (0, "变成伊布（缺少可用的伊布动画）")
            };
            items.insert(1, appearance);
        }
        if let Ok(pet) = self.session.world.pet(id) {
            let pixel = !self.session.settings.model_species.contains(&pet.species);
            if self
                .session
                .content
                .hd
                .get(&pet.species)
                .is_some_and(|root| {
                    AnimationSet::check(root).is_ok()
                        && AnimationSet::check(&root.join("pixel")).is_ok()
                })
            {
                items.insert(
                    2,
                    (
                        SWITCH_STEPS,
                        if pixel {
                            "切换立体动作"
                        } else {
                            "切换八向像素动作"
                        },
                    ),
                );
            }
        }
        if self
            .session
            .world
            .pet(id)
            .is_ok_and(|p| p.activity == Activity::Sleep)
        {
            items.retain(|(cmd, _)| {
                matches!(
                    *cmd,
                    0 | STATUS
                        | MOVE
                        | CLEAN
                        | HIDE
                        | IMITATE_EEVEE
                        | RESTORE_FORM
                        | SWITCH_STEPS
                        | FREE_PLAY
                )
            });
            items.insert(0, (WAKE, "唤醒"));
        }
        items
    }

    fn update_panel(&mut self, now: Instant) {
        let world = &self.session.world;
        let pet = self.selected.and_then(|id| world.pet(id).ok());
        let settings = &self.session.settings;
        if let Some(tray) = self.tray.as_mut() {
            let status = if pet.is_some_and(|p| world.away(p.id)) {
                "外出旅行中"
            } else if settings.hidden || settings.focus || settings.visible_pets == 0 {
                "已隐藏"
            } else if let Some(pet) = pet {
                pet.activity.label()
            } else {
                "等待领养"
            };
            tray.tip(&format!("{TITLE} · {status}"));
        }
        let Some((page, adopt_species)) = self.panel.as_ref().map(|p| (p.page, p.species.clone()))
        else {
            return;
        };
        let selected = self
            .selected
            .and_then(|id| self.session.world.pet(id).ok())
            .map(|p| (p.id, p.species.clone()));
        let imitating = selected
            .as_ref()
            .is_some_and(|(id, _)| self.session.is_imitating(*id, now));
        let pose = if page == Page::House {
            pet.map_or(Pose::Idle, |p| match p.activity {
                Activity::Sleep | Activity::Rest => Pose::Sleep,
                Activity::Drink => Pose::Eat,
                Activity::Play => Pose::Hop,
                _ => Pose::Idle,
            })
        } else {
            Pose::Idle
        };
        let pet_portrait = selected.as_ref().and_then(|(_, species)| {
            let key = if imitating {
                EEVEE.to_owned()
            } else {
                species.clone()
            };
            if page != Page::House && self.session.content.hd.contains_key(&key) {
                self.card_portrait(&key, true)
            } else {
                self.portrait(&key, true, pose)
            }
        });
        let species_keys: Vec<String> = match page {
            Page::Adopt => adopt_species,
            Page::Dex => {
                let pages = self
                    .session
                    .content
                    .species
                    .len()
                    .div_ceil(views::DEX_PER_PAGE)
                    .max(1);
                self.session
                    .content
                    .dex_order()
                    .into_iter()
                    .skip(self.journal_page.min(pages - 1) * views::DEX_PER_PAGE)
                    .take(views::DEX_PER_PAGE)
                    .map(|(id, _)| id.clone())
                    .collect()
            }
            _ => Vec::new(),
        };
        let companion = if page == Page::House {
            self.selected
                .and_then(|id| self.session.world.companion(id))
                .map(|p| p.species.clone())
                .and_then(|key| self.portrait(&key, true, pose))
        } else {
            None
        };
        let portraits: BTreeMap<String, Option<Portrait>> = species_keys
            .iter()
            .filter(|key| key.as_str() != eggs::MYSTERY)
            .map(|key| (key.clone(), self.card_portrait(key, page == Page::Adopt)))
            .collect();
        let world = &self.session.world;
        let content = &self.session.content;
        let settings = &self.session.settings;
        let offset = content.utc_offset;
        let theme = self.session.themes.get(&settings.theme);
        let pet = self.selected.and_then(|id| world.pet(id).ok());
        let notice = self.session.notice.clone();
        let pets = world.pets.len();
        let region = &theme.region;
        let journey = pet.and_then(|p| world.journey(p.id));
        let bag = pet.and_then(|p| p.bag.as_ref());
        let pack_label = if journey.is_some() {
            "途中来信"
        } else if bag.is_some() {
            "管理行囊"
        } else {
            "准备行囊"
        };
        let mut head = views::Head {
            portrait: pet_portrait.clone(),
            notice: notice.clone(),
            ..Default::default()
        };
        let (body, summary) = match page {
            Page::Adopt => {
                head.kicker = format!("{region} · 领养");
                if pets == 0 {
                    head.title = "选择第一位伙伴".into();
                    head.line = "从御三家里选一只，或让随机蛋给你惊喜。".into();
                } else {
                    head.title = "领养新朋友".into();
                    head.line = "给新朋友起个名字。确认后，它会在桌面出现。".into();
                }
                head.portrait = None;
                let choices = species_keys
                    .iter()
                    .map(|key| {
                        if key == eggs::MYSTERY {
                            return views::Choice {
                                name: "随机宝可梦蛋".into(),
                                portrait: None,
                                traits: [0; 3],
                                source: "确认后立即孵化".into(),
                            };
                        }
                        let s = &content.species[key];
                        views::Choice {
                            name: s.name.clone(),
                            portrait: portraits[key].clone(),
                            traits: [s.activity, s.sociability, s.appetite],
                            source: if content.hd.contains_key(key) {
                                "高清立绘 · 本地动画".into()
                            } else {
                                s.source.clone()
                            },
                        }
                    })
                    .collect();
                (views::Body::Adopt(choices), head.line.clone())
            }
            Page::Nursery => {
                head.kicker = format!("{region} · 小屋");
                head.title = "孵蛋屋".into();
                head.portrait = None;
                head.line = if world.nursery_full() {
                    "位置已满，暂时不会带回新蛋".into()
                } else {
                    format!(
                        "每趟 {}% · 最多再旅行 {} 趟就能捡到蛋",
                        eggs::CHANCE,
                        eggs::GUARANTEE - world.egg_misses
                    )
                };
                let nest = world.eggs.get(self.journal_page).map(|e| {
                    let finder = world.pet(e.finder).map_or("伙伴", |p| p.name.as_str());
                    (
                        format!("{}从{}带回", finder, e.origin.name()),
                        e.remaining(world.cursor),
                    )
                });
                (
                    views::Body::Nursery {
                        nest,
                        selected: self.journal_page,
                    },
                    head.line.clone(),
                )
            }
            Page::Status => match pet {
                Some(pet) => {
                    head.notice.clear();
                    if let Some((id, start)) = self.hatching {
                        let step = now.saturating_duration_since(start).as_millis() / 90;
                        if !settings.paused && id == pet.id && step < 22 {
                            head.hatching = Some(step as u8);
                        }
                    }
                    let action = if journey.is_some() {
                        "外出旅行中"
                    } else if let Some(frame) = self.play.frame(pet.id) {
                        frame.message
                    } else {
                        match self.effect.as_ref().filter(|effect| effect.id() == pet.id) {
                            Some(Effect::Feeding {
                                arrived: Some(_), ..
                            }) => "进食",
                            Some(Effect::Feeding {
                                placement: Some(_), ..
                            }) => "等你放下食物",
                            Some(Effect::Feeding { .. }) => "走向食物",
                            Some(Effect::Bath { .. }) => "洗澡",
                            None if matches!(pet.activity, Activity::Walk | Activity::Idle) => self
                                .animals
                                .get(&pet.id)
                                .filter(|a| a.visible)
                                .map_or(pet.activity.label(), |a| a.explorer.display().0),
                            None => pet.activity.label(),
                        }
                    };
                    let species = content.species.get(&pet.species);
                    let appearance = if imitating {
                        " · 正在模仿伊布"
                    } else if species.is_some_and(|s| s.sprite.starts_with("companion_")) {
                        " · 代用外观"
                    } else if species.is_none() || pet.species == EEVEE && !self.eevee_ready() {
                        " · 暂用露芽外观"
                    } else {
                        ""
                    };
                    let stats = &pet.stats;
                    head.kicker = species.map_or("宠物", |s| &s.name).to_string();
                    head.title = pet.name.clone();
                    let dish = &content.items[pet.favorite_food()].name;
                    let place = pet
                        .favorite_place()
                        .map_or(String::new(), |r| format!(" · 常去{}", r.name()));
                    head.line = format!("{action}{appearance} · 喜欢{dish}{place}");
                    let cracking = head.hatching.is_some_and(|step| step < 9);
                    if cracking {
                        head.kicker = "孵蛋屋".into();
                        head.line = "蛋壳动起来了……".into();
                    }
                    let status = views::StatusBody {
                        vitals: [stats.satiety, stats.energy, stats.cleanliness, stats.mood]
                            .map(|v| v.round() as i32),
                        history: format!(
                            "健康 {:.0}  ·  亲密 {}  ·  信任 {}  ·  成长 {}",
                            stats.health, pet.bond, pet.memory.trust, pet.experience
                        ),
                        traits: [
                            pet.active,
                            pet.attachment(),
                            pet.appetite,
                            pet.curiosity(),
                            pet.courage(),
                            pet.independence(),
                            pet.tidiness(),
                            pet.social,
                            pet.laziness(),
                            pet.sensitivity(),
                        ],
                        profile: self.show_traits.then(|| {
                            format!(
                                "偏爱{} · {}次旅行 · {}",
                                if pet.likes_bell() { "铃铛" } else { "皮球" },
                                pet.journeys,
                                pet.habits()
                            )
                        }),
                        mood: pet.mood().into(),
                        response: journey.map_or_else(
                            || {
                                if cracking {
                                    "咔嚓，咔嚓……".into()
                                } else if notice.is_empty() {
                                    pet.response.clone()
                                } else {
                                    notice.clone()
                                }
                            },
                            |t| t.public_note().into(),
                        ),
                        supplies: format!(
                            "树果 {}  ·  待清扫 {}  ·  行囊 {}",
                            world.quantity("berry"),
                            world.mess.len(),
                            if let Some(t) = journey {
                                format!("已带走 {} 份", t.meals)
                            } else if let Some(bag) = bag {
                                format!("{} 份", bag.portions)
                            } else {
                                "空".to_string()
                            }
                        ),
                    };
                    let summary = format!(
                        "{} · {}\r\n{}\r\n{}\r\n{}\r\n{}",
                        pet.name,
                        head.line,
                        stats.status_lines(),
                        status.history,
                        status.response,
                        status.supplies
                    );
                    (views::Body::Status(status), summary)
                }
                None => {
                    let message = "从「领养」开始，给第一只宠物起个名字。";
                    head.kicker = region.clone();
                    head.title = "等待领养".into();
                    head.notice.clear();
                    let text = if notice.is_empty() {
                        message.to_owned()
                    } else {
                        notice.clone()
                    };
                    (views::Body::Empty(text), message.into())
                }
            },
            Page::House => {
                let owner = pet.map_or("宠物", |p| p.name.as_str());
                let shelf: Vec<_> = content
                    .souvenirs()
                    .filter(|(key, _)| world.quantity(key) > 0)
                    .map(|(key, item)| {
                        let icon = icons::for_item(if item.icon.is_empty() {
                            key
                        } else {
                            &item.icon
                        });
                        (key, icon, item.name.clone(), world.quantity(key))
                    })
                    .collect();
                let featured = world
                    .display_case
                    .as_ref()
                    .and_then(|d| shelf.iter().position(|s| s.0 == d));
                let furniture = |key: &str| content.furniture.get(key).cloned().unwrap_or_default();
                head.kicker = format!("{region} · 小屋");
                head.title = format!("{owner}的小屋");
                head.notice.clear();
                head.line =
                    if let Some((name, affinity)) = pet.and_then(|p| world.closest_friend(p.id)) {
                        format!("好朋友 · {name}   友情 {affinity}/100")
                    } else {
                        format!("床 · 食盆 · 玩具 · 盆栽 · 展示柜 {} 件", shelf.len())
                    };
                head.portrait = None;
                let shown = featured.map_or("空".to_owned(), |i| shelf[i].2.clone());
                let summary = format!(
                    "{owner}的小屋\r\n\r\n{}\r\n{}\r\n{}\r\n展示柜 · {shown}",
                    furniture("bed"),
                    furniture("bowl"),
                    furniture("toy")
                );
                let note = if !notice.is_empty() {
                    notice.clone()
                } else if let Some(p) =
                    pet.filter(|p| !matches!(p.activity, Activity::Walk | Activity::Idle))
                {
                    p.response.clone()
                } else if let Some(i) = featured {
                    let shelf_note = furniture("shelf");
                    format!(
                        "展示柜里摆着{}。{}",
                        shelf[i].2,
                        shelf_note.split(" · ").nth(1).unwrap_or("")
                    )
                } else {
                    pet.map_or_else(|| furniture("bed"), |p| p.response.clone())
                };
                let house = views::HouseBody {
                    companion,
                    flipped: world.furniture_flipped,
                    watered: world.plant_day == Some(crate::clock::day(world.cursor, offset)),
                    raining: settings.weather && world.raining(),
                    wall: world.wall,
                    pet: pet_portrait.clone(),
                    sleeping: pet.is_some_and(|p| p.activity == Activity::Sleep),
                    away: pet.is_some_and(|p| world.away(p.id)),
                    shelf: shelf
                        .into_iter()
                        .map(|(_, icon, name, count)| (icon, name, count))
                        .collect(),
                    featured,
                    note,
                };
                (views::Body::House(house), summary)
            }
            Page::Bag => {
                let mut catalogue: Vec<_> = content.items.iter().collect();
                catalogue.sort_by_key(|(key, _)| {
                    (
                        match key.as_str() {
                            "berry" => 0,
                            "kibble" => 1,
                            _ if world.quantity(key) > 0 => 2,
                            _ => 3,
                        },
                        key.as_str(),
                    )
                });
                let pages = catalogue.len().div_ceil(views::BAG_PER_PAGE).max(1);
                let index = self.journal_page.min(pages - 1);
                let items: Vec<_> = catalogue
                    .into_iter()
                    .skip(index * views::BAG_PER_PAGE)
                    .take(views::BAG_PER_PAGE)
                    .map(|(key, item)| views::BagItem {
                        icon: icons::for_item(if item.icon.is_empty() {
                            key
                        } else {
                            &item.icon
                        }),
                        name: item.name.clone(),
                        count: (key != "kibble").then(|| world.quantity(key)),
                        note: item.note.clone(),
                        tag: if bag.is_some_and(|b| &b.food == key) {
                            "在行囊里".into()
                        } else if world.protected.contains(key) {
                            "已收藏".into()
                        } else if world.display_case.as_ref() == Some(key) {
                            "展示中".into()
                        } else {
                            String::new()
                        },
                    })
                    .collect();
                let souvenirs: u32 = content
                    .souvenirs()
                    .map(|(key, _)| world.quantity(key))
                    .sum();
                head.kicker = format!("{region} · 背包");
                head.title = "背包".into();
                head.line = format!(
                    "零钱 {} 枚 · 纪念品 {souvenirs} 件 · 第 {}/{} 页",
                    world.coins,
                    index + 1,
                    pages
                );
                let name = pet.map_or("伙伴", |p| p.name.as_str());
                let line = if journey.is_some() {
                    format!("{name}正在旅行，收到的消息可以在日记中查看。")
                } else if let Some(bag) = bag {
                    let food = content
                        .items
                        .get(&bag.food)
                        .map_or(bag.food.as_str(), |v| v.name.as_str());
                    let action = if bag.invited {
                        "正在整装".to_string()
                    } else if let Some(p) = pet.filter(|p| p.next_trip > world.cursor) {
                        format!(
                            "休息约 {} 分钟后再出发",
                            (p.next_trip - world.cursor + 59) / 60
                        )
                    } else {
                        "等待自主出发".to_string()
                    };
                    format!("{name}的行囊 · {food} ×{} · {action}", bag.portions)
                } else {
                    format!("给{name}备好 1～3 份食物，它会独自或结伴出发。")
                };
                let summary = items
                    .iter()
                    .map(|i| {
                        format!(
                            "{} {}",
                            i.name,
                            i.count.map_or("常备".into(), |c| c.to_string())
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\r\n");
                (views::Body::Bag { items, line }, summary)
            }
            Page::Journal if self.reading == Reading::Trips => {
                let trips: Vec<_> = self
                    .diary_of_selected()
                    .into_iter()
                    .filter(|e| e.kind == "trip")
                    .collect();
                let total = trips.len();
                let index = self.journal_page.min(total.saturating_sub(1));
                head.notice.clear();
                head.kicker = format!("{region} · 旅行手记");
                head.title = pet.map_or("旅行手记".into(), |p| format!("{}的旅行手记", p.name));
                if let Some(entry) = trips.get(index) {
                    head.line = format!(
                        "{} {} 归来 · 第 {} / {} 篇",
                        crate::clock::date(entry.at, offset),
                        crate::clock::time(entry.at, offset),
                        index + 1,
                        total
                    );
                    let text = entry
                        .receipt
                        .as_deref()
                        .or(entry.postcard.as_deref())
                        .unwrap_or(&entry.text);
                    (views::Body::Story(text.to_string()), text.to_string())
                } else {
                    head.line = "等第一趟旅程结束".into();
                    let msg = "在背包里准备行囊，等伙伴独自或结伴出门。回来时，这里会多一篇手记。"
                        .to_string();
                    (views::Body::Empty(msg.clone()), msg)
                }
            }
            Page::Journal if self.reading == Reading::Album => {
                let pages = self.page_count();
                let index = self.journal_page.min(pages - 1);
                let mut finds: Vec<_> = world.specimens.iter().collect();
                finds.sort_by_key(|(_, record)| std::cmp::Reverse(record.first));
                head.portrait = None;
                head.kicker = format!("{region} · 共同收藏");
                head.title = "探索收藏".into();
                head.line = format!(
                    "共发现 {} 种 · 记录最佳品质 · 第 {} / {} 页",
                    finds.len(),
                    index + 1,
                    pages
                );
                let cards = finds
                    .into_iter()
                    .skip(index * views::ALBUM_SIZE)
                    .take(views::ALBUM_SIZE)
                    .map(|(key, r)| {
                        let item = content.items.get(key);
                        views::Sample {
                            icon: icons::for_item(item.map_or(key.as_str(), |i| i.icon.as_str())),
                            name: item.map_or_else(|| key.clone(), |i| i.name.clone()),
                            grade: r.best,
                            total: r.total,
                            date: crate::clock::date(r.first, offset),
                        }
                    })
                    .collect::<Vec<_>>();
                let summary = cards
                    .iter()
                    .map(|s| format!("{} {} ×{}", s.name, crate::game::quality(s.grade), s.total))
                    .collect::<Vec<_>>()
                    .join("\r\n");
                (views::Body::Album(cards), summary)
            }
            Page::Journal => {
                let entries = self.diary_of_selected();
                let pages = views::journal_pages(
                    &entries
                        .iter()
                        .map(|e| e.postcard.is_some())
                        .collect::<Vec<_>>(),
                );
                let index = self.journal_page.min(pages.len() - 1);
                let notes: Vec<_> = entries[pages[index].clone()]
                    .iter()
                    .map(|e| views::Note {
                        date: crate::clock::date(e.at, offset),
                        time: crate::clock::time(e.at, offset),
                        place: e.place.clone(),
                        text: e.text.clone(),
                        count: e.count,
                        postcard: e.postcard.clone(),
                        important: e.important,
                    })
                    .collect();
                head.kicker = format!("{region} · 日记");
                head.title = pet.map_or("生活日记".into(), |p| format!("{}的日记", p.name));
                head.line = match journey {
                    Some(_) => "旅途手记 · 外出旅行中".into(),
                    None => format!(
                        "共 {} 条记录 · 第 {} / {} 页",
                        entries.len(),
                        index + 1,
                        pages.len()
                    ),
                };
                let summary = notes
                    .iter()
                    .map(|n| format!("{} {} · {}\r\n{}", n.date, n.time, n.place, n.text))
                    .collect::<Vec<_>>()
                    .join("\r\n\r\n");
                (
                    views::Body::Journal {
                        notes,
                        page: (index, pages.len()),
                    },
                    summary,
                )
            }
            Page::Dex => {
                let total = content.species.len();
                let found = content
                    .species
                    .keys()
                    .filter(|k| world.dex.contains_key(*k))
                    .count();
                let pages = total.div_ceil(views::DEX_PER_PAGE).max(1);
                let index = self.journal_page.min(pages - 1);
                let cards: Vec<_> = content
                    .dex_order()
                    .into_iter()
                    .skip(index * views::DEX_PER_PAGE)
                    .take(views::DEX_PER_PAGE)
                    .map(|(key, species)| {
                        let sighting = world.dex.get(key);
                        views::DexCard {
                            number: species.dex.map_or(0, usize::from),
                            name: if species.rare {
                                format!("★ {}", species.name)
                            } else {
                                species.name.clone()
                            },
                            found: match sighting {
                                Some(e) if e.evolved => views::Found::Evolved,
                                Some(e) if e.adopted => views::Found::Adopted,
                                Some(_) => views::Found::Seen,
                                None => views::Found::Unknown,
                            },
                            date: sighting.map_or_else(String::new, |e| {
                                crate::clock::date(e.first_seen, offset)
                            }),
                            place: sighting
                                .map_or("", |e| if e.place.is_empty() { "—" } else { &e.place })
                                .to_owned(),
                            portrait: portraits.get(key).cloned().flatten(),
                        }
                    })
                    .collect();
                head.kicker = format!("{region} · 图鉴");
                head.title = "图鉴".into();
                head.line = format!("已发现 {found} / {total} 种");
                let summary = cards
                    .iter()
                    .map(|c| format!("{} {}", c.name, c.date))
                    .collect::<Vec<_>>()
                    .join("\r\n");
                (
                    views::Body::Dex {
                        cards,
                        found,
                        total,
                    },
                    summary,
                )
            }
            Page::Settings => {
                let on = |b| if b { "开" } else { "关" };
                head.kicker = format!("{region} · 设置");
                head.title = "设置".into();
                head.line = format!("当前主题 · {}", theme.name);
                let apps = if settings.hidden_apps.is_empty() {
                    "无".into()
                } else {
                    settings.hidden_apps.join("、")
                };
                let range = settings.range_label();
                let mut summary = format!(
                    "画面尺寸 {}    活动范围 {}\r\n专注 {}    全屏免打扰 {}\r\n静音 {}    虚拟天气 {}\r\n桌面最多显示 {} 只    暂停动画 {}\r\n应用免打扰名单 · {}\r\n\r\n个人数据目录\r\n{}",
                    settings.size_label(), range, on(settings.focus), on(settings.hide_fullscreen), on(settings.silent),
                    on(settings.weather), settings.visible_pets, on(settings.paused), apps, self.session.store.root.display()
                );
                for line in &self.session.asset_notices {
                    summary.push_str("\r\n");
                    summary.push_str(line);
                }
                let body = views::Body::Settings {
                    apps,
                    dir: self.session.store.root.display().to_string(),
                    notices: self.session.asset_notices.clone(),
                };
                (body, summary)
            }
        };
        let w = self.panel.as_ref().unwrap().window.0;
        unsafe {
            match page {
                Page::Status => {
                    views::sync(
                        w,
                        PROFILE,
                        pets > 0,
                        Some(if self.show_traits {
                            "生活状态"
                        } else {
                            "个性档案"
                        }),
                    );
                    views::sync(w, CANCEL, self.effect.is_some(), None);
                    views::sync(w, NEXT, pets > 1, None);
                    views::sync(w, PACK, pets > 0, Some(pack_label));
                }
                Page::House => {
                    views::sync(w, NEXT, pets > 1, None);
                    let label = if world
                        .eggs
                        .iter()
                        .any(|egg| egg.remaining(world.cursor) == 0)
                    {
                        "孵蛋屋 · 可孵化".to_owned()
                    } else {
                        format!("孵蛋屋 {}/{}", world.eggs.len(), eggs::CAPACITY)
                    };
                    views::sync(w, NURSERY, true, Some(&label));
                }
                Page::Nursery => {
                    let selected = world.eggs.get(self.journal_page);
                    let ready = selected.is_some_and(|e| e.remaining(world.cursor) == 0);
                    for i in 0..eggs::CAPACITY {
                        let egg = world.eggs.get(i);
                        let label = egg.map_or_else(
                            || format!("蛋窝 {} · 空位", i + 1),
                            |egg| {
                                let left = egg.remaining(world.cursor);
                                let state = if left == 0 {
                                    "可以孵化".into()
                                } else {
                                    format!("{:02}:{:02}", left / 60, left % 60)
                                };
                                format!("{} · {state}", egg.origin.name())
                            },
                        );
                        views::sync(w, SLOT + i, egg.is_some(), Some(&label));
                    }
                    views::sync(w, views::NAME_INPUT as usize, selected.is_some(), None);
                    views::sync(
                        w,
                        HATCH,
                        ready,
                        Some(if ready {
                            "迎接新伙伴"
                        } else if selected.is_some() {
                            "正在孵化"
                        } else {
                            "等待旅行带回蛋"
                        }),
                    );
                }
                Page::Adopt if pets == 0 => {
                    let selected =
                        SendMessageW(GetDlgItem(w, views::ADOPT_LIST), CB_GETCURSEL, 0, 0);
                    views::sync(
                        w,
                        CONFIRM,
                        true,
                        Some(if selected == 3 {
                            "立即孵化"
                        } else {
                            "确认领养"
                        }),
                    );
                }
                Page::Bag => {
                    views::sync(w, PACK, pets > 0, Some(pack_label));
                    views::sync(w, NEWER, self.journal_page > 0, None);
                    views::sync(w, OLDER, self.journal_page + 1 < self.page_count(), None);
                }
                Page::Journal | Page::Dex => {
                    let (index, total) = match &body {
                        views::Body::Journal { page, .. } => *page,
                        _ if page == Page::Journal => (self.journal_page, self.page_count()),
                        _ => (
                            self.journal_page,
                            content.species.len().div_ceil(views::DEX_PER_PAGE).max(1),
                        ),
                    };
                    if page == Page::Journal {
                        views::sync(
                            w,
                            RECEIPTS,
                            true,
                            Some(if self.reading == Reading::Trips {
                                "生活日记"
                            } else {
                                "旅行手记"
                            }),
                        );
                        views::sync(
                            w,
                            ALBUM,
                            true,
                            Some(if self.reading == Reading::Album {
                                "生活日记"
                            } else {
                                "探索收藏"
                            }),
                        );
                    }
                    views::sync(w, NEWER, index > 0, None);
                    views::sync(w, OLDER, index + 1 < total, None);
                    views::sync(w, NEXT, pets > 1 && self.reading != Reading::Album, None);
                }
                Page::Settings => {
                    let on = |b: bool| if b { "开" } else { "关" };
                    for (id, label) in [
                        (THEME, format!("地区主题|{}", theme.name)),
                        (SCALE, format!("画面尺寸|{}", settings.size_label())),
                        (RANGE, format!("活动范围|{}", settings.range_label())),
                        (
                            VISIBLE,
                            format!("桌面最多显示|{} 只", settings.visible_pets),
                        ),
                        (FOCUS, format!("专注模式|{}", on(settings.focus))),
                        (
                            FULLSCREEN,
                            format!("全屏免打扰|{}", on(settings.hide_fullscreen)),
                        ),
                        (SILENT, format!("静音|{}", on(settings.silent))),
                        (WEATHER, format!("虚拟天气|{}", on(settings.weather))),
                        (TOPMOST, format!("桌宠置顶|{}", on(settings.topmost))),
                        (APPROACH, format!("靠近鼠标|{}", on(settings.approach))),
                        (BUBBLES, format!("表情气泡|{}", on(settings.bubbles))),
                        (PAUSE, format!("暂停动画|{}", on(settings.paused))),
                        (
                            SOAP,
                            format!(
                                "洗浴用品|{}",
                                if settings.herbal {
                                    "草本皂 · 舒缓"
                                } else {
                                    "泡泡皂 · 清洁"
                                }
                            ),
                        ),
                        (BACKUP, "导出备份|导出".to_owned()),
                    ] {
                        views::sync(w, id, true, Some(&label));
                    }
                }
                _ => {}
            }
        }
        let view = views::View {
            theme: theme.clone(),
            page,
            head,
            body,
        };
        self.panel.as_mut().unwrap().show(view, summary);
    }

    fn sync_animals(&mut self, now: Instant) -> io::Result<()> {
        let foot = self.first_foot();
        let settings = &self.session.settings;
        // Don't keep past evolutions resident.
        self.images.retain(|key, _| {
            key == EEVEE || self.session.world.pets.iter().any(|p| &p.species == key)
        });
        // Keep the selected hatchling on screen without increasing the display limit.
        let selected = self
            .selected
            .and_then(|id| self.session.world.pets.iter().position(|p| p.id == id));
        let slot = |i: usize| {
            if let Some(index) =
                selected.filter(|&n| n >= settings.visible_pets && settings.visible_pets > 0)
            {
                let last = settings.visible_pets - 1;
                if i == index {
                    return last;
                }
                if i == last {
                    return index;
                }
            }
            i
        };
        let hide_app = if settings.hidden_apps.is_empty() || self.smoke.is_some() {
            false
        } else {
            let window = unsafe { GetForegroundWindow() };
            if self.foreground.0 != window {
                self.foreground = (window, foreground_program(window));
            }
            self.foreground
                .1
                .as_ref()
                .is_some_and(|program| settings.hidden_apps.contains(program))
        };
        if !settings.hidden && !settings.focus {
            for (i, pet) in self
                .session
                .world
                .pets
                .iter()
                .enumerate()
                .filter(|(i, _)| slot(*i) < settings.visible_pets)
            {
                if let std::collections::btree_map::Entry::Vacant(entry) =
                    self.animals.entry(pet.id)
                {
                    let placed = constrain(
                        (foot.0 - (slot(i) as i32 * 110), foot.1),
                        work_area(foot).work,
                    );
                    entry.insert(Animal::new(
                        pet.id,
                        placed,
                        now,
                        self.session.world.away(pet.id),
                    )?);
                }
            }
        }
        let world = &self.session.world;
        for (i, pet) in world.pets.iter().enumerate() {
            let area = work_area(self.animals.get(&pet.id).map_or(foot, |a| a.foot));
            let hide = settings.hidden
                || settings.focus
                || slot(i) >= settings.visible_pets
                || self.smoke == Some(Smoke::Hidden)
                || hide_app
                || (self.smoke.is_none() && settings.hide_fullscreen && screen_fullscreen(area));
            let Some(animal) = self.animals.get_mut(&pet.id) else {
                continue;
            };
            let away = world.away(pet.id);
            if self.play.engaged(pet.id)
                && (hide
                    || away
                    || settings.paused
                    || !matches!(pet.activity, Activity::Idle | Activity::Walk)
                    || self.effect.as_ref().is_some_and(|e| e.id() == pet.id)
                    || self.drag.as_ref().is_some_and(|d| d.id == pet.id))
            {
                self.play.cancel(now);
            }
            if away != animal.away {
                animal.away = away;
                animal.journey_started = Some(now);
                animal.explorer.interrupt(now);
                animal.next_frame = now;
            }
            if hide
                || settings.paused
                || self.smoke.is_some()
                || self.drag.as_ref().is_some_and(|d| d.id == pet.id)
                || self.effect.as_ref().is_some_and(|e| e.id() == pet.id)
                || animal.journey_started.is_some_and(|start| {
                    now.saturating_duration_since(start) >= Duration::from_millis(1400)
                })
            {
                animal.journey_started = None;
            }
            if hide
                || (pet.activity == Activity::Home
                    && !away
                    && self.effect.as_ref().is_none_or(|e| e.id() != pet.id))
                || away && animal.journey_started.is_none()
            {
                if animal.visible {
                    animal.layer.show(false)?;
                    animal.visible = false;
                    animal.bubble = None;
                    animal.explorer.interrupt(now);
                }
                continue;
            }
            let appearance = if self.session.is_imitating(pet.id, now) {
                EEVEE
            } else {
                &pet.species
            };
            let assets = self
                .eevee
                .as_ref()
                .filter(|_| appearance == EEVEE)
                .unwrap_or_else(|| {
                    species_art(
                        &mut self.images,
                        appearance,
                        &self.session.content,
                        &self.session.store.root,
                        &mut self.session.asset_notices,
                        !settings.model_species.contains(appearance),
                    )
                });
            let effect = self.effect.as_ref().filter(|e| e.id() == pet.id);
            let mut pose = match (self.smoke, effect) {
                (Some(Smoke::Walk), _) => Pose::Walk,
                (Some(Smoke::Sleep), _) => Pose::Sleep,
                (Some(Smoke::Static), _) => Pose::Idle,
                (
                    _,
                    Some(Effect::Feeding {
                        arrived: Some(_), ..
                    }),
                ) => Pose::Eat,
                (
                    _,
                    Some(Effect::Feeding {
                        placement: Some(_), ..
                    }),
                ) => Pose::Idle,
                (_, Some(Effect::Feeding { .. })) => Pose::Walk,
                (_, Some(Effect::Bath { .. })) => Pose::Idle,
                (None, None) if matches!(pet.activity, Activity::Walk | Activity::Idle) => {
                    animal.explorer.display().1
                }
                _ => pet.activity.pose(),
            };
            let playing = self.play.frame(pet.id);
            if let Some(f) = playing {
                pose = f.pose;
            }
            let dragging = self.drag.as_ref().filter(|d| d.id == pet.id);
            if (dragging.is_some() && pet.activity != Activity::Sleep)
                || (self.shortcuts.as_ref().is_some_and(|h| h.pet == pet.id)
                    && matches!(pose, Pose::Walk | Pose::Hop))
            {
                pose = Pose::Idle;
            }
            let mut drawn_foot = animal.foot;
            if let Some(f) = playing {
                drawn_foot.1 += f.bob;
            }
            if pet.activity == Activity::Play
                && effect.is_none()
                && !settings.paused
                && dragging.is_none()
                && self.shortcuts.as_ref().is_none_or(|h| h.pet != pet.id)
            {
                drawn_foot.1 -= (8.
                    * (now.saturating_duration_since(self.started).as_secs_f64() * 6.)
                        .sin()
                        .abs()) as i32;
            }
            if let Some(start) = animal.journey_started {
                let t = (now.saturating_duration_since(start).as_secs_f32() / 1.4).clamp(0.0, 1.0);
                let side = if animal.foot.0 > area.work.right - 130 {
                    -1
                } else {
                    1
                };
                let progress = if away { t } else { 1.0 - t };
                drawn_foot.0 += side * (72.0 * progress) as i32;
                drawn_foot.1 -= (14.0 * (std::f32::consts::PI * t).sin()) as i32;
                animal.direction = if (side > 0) == away { 2 } else { 6 };
                pose = if (away && t < 0.4) || (!away && t > 0.6) {
                    Pose::Hop
                } else {
                    Pose::Walk
                };
            }
            if pose == Pose::Walk
                && animal.explorer.running()
                && assets.has(Pose::Run)
                && effect.is_none()
                && animal.journey_started.is_none()
            {
                pose = Pose::Run;
            }
            let hd = self.session.content.hd.contains_key(appearance);
            // Match the requested ~70px body on a standard 110px HD idle.
            // Apply the same ratio to both axes, the anchor and the care props.
            let pixel = hd && assets.pixel_art();
            let hd_percent = if pixel {
                match settings.scale {
                    2 => 75,
                    3 => 100,
                    _ => 135,
                }
            } else if hd {
                match settings.scale {
                    2 => 48,
                    3 => 60,
                    _ => 100,
                }
            } else {
                100
            };
            let scale = if hd {
                if settings.scale == 4 {
                    3
                } else {
                    2
                }
            } else if area.dpi >= 144 {
                (settings.scale + 1).min(4)
            } else {
                settings.scale
            };
            let bath_tick = match effect {
                Some(Effect::Bath {
                    manual: Some(scrub),
                    ..
                }) => Some(scrub.step(now, scale).0),
                Some(Effect::Bath { done, .. }) => {
                    Some(bath::tick(done.saturating_duration_since(now)))
                }
                _ => None,
            };
            let zoom = scale;
            let scale = if hd { 1 } else { zoom };
            let lit = bath_tick.map_or(u8::from(now < animal.feedback), |tick| 2 + tick);
            let direction = if bath_tick.is_some() {
                0
            } else {
                animal.direction
            };
            let appearance_changed = animal.appearance != appearance;
            if appearance_changed
                && !animal.appearance.is_empty()
                && appearance == pet.species
                && pet.species != DITTO
                && world.dex.get(appearance).is_some_and(|d| d.evolved)
            {
                animal.evolution_until = Some(now + Duration::from_millis(1800));
                animal.feedback = now + Duration::from_millis(1400);
            }
            let stride_frame = if hd
                && matches!(pose, Pose::Walk | Pose::Run)
                && !settings.paused
                && self.smoke.is_none()
            {
                Some(animal.gait.step(
                    drawn_foot,
                    if pixel {
                        hd_percent * 3 / 5
                    } else {
                        hd_percent
                    },
                    pose == Pose::Run,
                    assets.count(pose).0,
                ))
            } else {
                animal.gait = Gait::default();
                None
            };
            let change = animal.pose != pose
                || stride_frame.is_some_and(|i| animal.frame != i)
                || appearance_changed
                || animal.size != zoom
                || animal.hd_percent != hd_percent
                || animal.painted_direction != direction
                || animal.painted_feedback != lit
                || !animal.visible;
            let frame_due = now >= animal.next_frame
                && self.smoke != Some(Smoke::Static)
                && (!settings.paused || effect.is_some());
            let work = (
                area.work.left,
                area.work.top,
                area.work.right,
                area.work.bottom,
            );
            if change || frame_due {
                let (count, _) = assets.count(pose);
                if let Some(i) = stride_frame {
                    animal.frame = i;
                } else if animal.pose != pose || appearance_changed {
                    animal.frame = 0;
                } else if frame_due {
                    animal.frame = (animal.frame + 1) % count;
                }
                let source = assets.frame(pose, direction, animal.frame);
                animal.hd_percent = hd_percent;
                animal.scaled = (hd_percent != 100).then(|| {
                    if pixel {
                        source.resize_pixel(hd_percent)
                    } else {
                        source.resize_hd(hd_percent)
                    }
                });
                let frame = animal.scaled.as_ref().unwrap_or(source);
                let point = frame.position(drawn_foot, scale, work);
                let bathing = bath_tick.map(|tick| {
                    let mut result = bath::render(frame, tick, settings.herbal, zoom / scale);
                    if let Some(Effect::Bath {
                        manual: Some(scrub),
                        ..
                    }) = effect
                    {
                        scrub.decorate(&mut result, zoom, tick, zoom / scale);
                    }
                    result
                });
                let point = bath::window_origin(point, zoom, bathing.is_some());
                let drawn = bathing.as_ref().unwrap_or(frame);
                let pixels = drawn.draw(scale, lit == 1);
                animal.layer.submit(
                    drawn.width * scale,
                    drawn.height * scale,
                    &pixels,
                    Some(point),
                )?;
                self.draws += 1;
                animal.top_left = point;
                if frame_due || animal.pose != pose || appearance_changed || !animal.visible {
                    let speed = if pose == Pose::Walk && animal.explorer.running() {
                        2
                    } else {
                        1
                    };
                    let interval = if stride_frame.is_some() {
                        Duration::from_millis(300)
                    } else {
                        Duration::from_millis((u64::from(frame.millis) / speed).max(1))
                    };
                    animal.next_frame =
                        if animal.pose != pose || appearance_changed || !animal.visible {
                            now + interval
                        } else {
                            next_tick(animal.next_frame, now, interval)
                        };
                }
                animal.pose = pose;
                animal.size = zoom;
                animal.painted_direction = direction;
                if appearance_changed {
                    appearance.clone_into(&mut animal.appearance);
                }
                animal.painted_feedback = lit;
            } else {
                let frame = animal
                    .scaled
                    .as_ref()
                    .unwrap_or_else(|| assets.frame(pose, direction, animal.frame));
                let point = frame.position(drawn_foot, scale, work);
                let point = bath::window_origin(point, zoom, bath_tick.is_some());
                if point != animal.top_left {
                    animal.layer.relocate(point.0, point.1)?;
                    animal.top_left = point;
                }
            }
            let frame = animal
                .scaled
                .as_ref()
                .unwrap_or_else(|| assets.frame(pose, direction, animal.frame));
            let (left, top, right, bottom) = frame.visible_bounds;
            let base = bath::window_origin((0, 0), zoom, bath_tick.is_some());
            animal.body = paint::rect(
                animal.top_left.0 - base.0 + left * scale,
                animal.top_left.1 - base.1 + top * scale,
                (right - left) * scale,
                (bottom - top) * scale,
            );
            use icons::Icon;
            let reaction = match effect {
                Some(Effect::Bath {
                    manual: Some(scrub),
                    ..
                }) => Some((Icon::Bath, scrub.step(now, zoom).1)),
                Some(Effect::Feeding {
                    placement: Some(_), ..
                }) => Some((Icon::Bowl, "拖动食物")),
                Some(_) => None,
                None if !settings.bubbles
                    || settings.paused
                    || self.smoke.is_some()
                    || dragging.is_some()
                    || self.shortcuts.as_ref().is_some_and(|h| h.pet == pet.id) =>
                {
                    None
                }
                None if playing.is_some() => Some((Icon::Toy, playing.unwrap().message)),
                None if animal.journey_started.is_some() => {
                    Some((Icon::Pack, if away { "出发啦" } else { "回来啦" }))
                }
                None if animal.evolution_until.is_some_and(|until| now < until) => {
                    Some((Icon::Star, "进化啦"))
                }
                None if now < animal.feedback => Some((Icon::Heart, pet.mood())),
                None if animal.explorer.following() => Some((Icon::Heart, "来看看你")),
                None => match pet.activity {
                    Activity::Groom => Some((Icon::Star, "梳理毛发")),
                    Activity::Drink => Some((Icon::Bath, "喝口水")),
                    Activity::Play => Some((
                        Icon::Toy,
                        if pet.memory.partner.is_some() {
                            "接球！"
                        } else {
                            "玩一会儿"
                        },
                    )),
                    Activity::Rest => Some((Icon::Bed, "歇一歇")),
                    _ => None,
                },
            };
            animal.show_reaction(reaction, area, settings.topmost)?;
            animal.layer.set_topmost(settings.topmost)?;
            if !animal.visible {
                animal.layer.show(true)?;
                animal.visible = true;
            }
        }
        if self
            .shortcuts
            .as_ref()
            .is_some_and(|h| !self.can_hover(h.pet))
        {
            self.shortcuts = None;
        }
        if let Some(effect) = self.effect.as_ref() {
            if !self.animals.get(&effect.id()).is_some_and(|a| a.visible) {
                self.effect = None;
                self.session.notice = "宠物隐藏后，当前照顾已取消。".into();
            }
        }
        if let Some(Effect::Feeding { food, .. }) = &self.effect {
            food.set_topmost(settings.topmost)?;
        }
        let show_mess = self.smoke.is_none() && self.animals.values().any(|a| a.visible);
        self.mess
            .retain(|id, _| show_mess && self.session.world.mess.contains(id));
        if show_mess {
            let area = work_area(foot).work;
            for (index, id) in self.session.world.mess.iter().enumerate() {
                let (x, y) = constrain(
                    (
                        foot.0 - 120 - index as i32 * (props::SIZE + 4),
                        area.bottom - props::SIZE,
                    ),
                    area,
                );
                match self.mess.entry(*id) {
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        let mut mess = Layer::new((x, y))?;
                        mess.submit(
                            props::SIZE,
                            props::SIZE,
                            &props::pixels(Prop::Dropping, 0),
                            None,
                        )?;
                        mess.show(true)?;
                        entry.insert(mess);
                    }
                    std::collections::btree_map::Entry::Occupied(entry) => {
                        entry.get().relocate(x, y)?
                    }
                }
            }
        }
        for layer in self.mess.values() {
            layer.set_topmost(settings.topmost)?;
        }
        self.sync_balls(now)
    }

    fn motion(&mut self, now: Instant) -> io::Result<()> {
        if matches!(
            self.effect,
            Some(Effect::Feeding {
                placement: Some(_),
                ..
            })
        ) {
            self.position_food(
                now,
                cursor_position(),
                unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } < 0,
                unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE)) } < 0,
            )?;
        }
        if (self.moving || self.drag.is_some() || self.gesture.is_some())
            && unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE)) } < 0
        {
            if self.gesture.take().is_some() {
                unsafe {
                    ReleaseCapture();
                }
            }
            self.finish_drag(true)?;
        }
        if self.gesture.is_some() {
            if unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } < 0 {
                self.hold_to_drag(now);
            } else {
                self.gesture = None;
                unsafe {
                    ReleaseCapture();
                }
            }
        }
        if let Some(drag) = &self.drag {
            if unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } >= 0 {
                self.finish_drag(false)?;
            } else if let Some(animal) = self.animals.get_mut(&drag.id) {
                let (x, y) = cursor_position();
                let area = work_area((x, y)).work;
                animal.foot = constrain((x + drag.offset.0, y + drag.offset.1), area);
            }
        }
        if self.smoke.is_none()
            && !self.session.settings.paused
            && now >= self.refresh_edges
            && self.animals.iter().any(|(id, a)| {
                a.visible
                    && self
                        .session
                        .world
                        .pet(*id)
                        .is_ok_and(|p| matches!(p.activity, Activity::Walk | Activity::Idle))
            })
        {
            let edges = explore::visible_edges();
            if let Some(window) = explore::moving_window(&self.edges, &edges) {
                for a in self.animals.values_mut().filter(|a| a.visible) {
                    a.explorer.notice_window(window, now);
                }
            }
            self.edges = edges;
            self.refresh_edges = now + Duration::from_millis(300);
        }
        self.advance_play(now)?;
        self.move_companions();
        let owner = if self.session.settings.approach
            && !self.session.settings.paused
            && self.smoke.is_none()
            && self.animals.values().any(|a| a.visible)
        {
            Some(cursor_position())
        } else {
            None
        };
        for (id, animal) in &mut self.animals {
            if self.play.frame(*id).is_some()
                || self.shortcuts.as_ref().is_some_and(|h| h.pet == *id)
                || self.drag.as_ref().is_some_and(|d| d.id == *id)
                || self
                    .gesture
                    .as_ref()
                    .is_some_and(|g| g.id == *id && !g.sent)
                    && unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } < 0
            {
                continue;
            }
            let area = work_area(animal.foot).work;
            animal.foot = constrain(animal.foot, area);
            if animal.home < area.left || animal.home >= area.right {
                animal.home = animal.foot.0;
                animal.target = None;
            }
            if animal.away || animal.journey_started.is_some() {
                continue;
            }
            if !animal.visible && self.smoke != Some(Smoke::Walk) {
                continue;
            }
            let feed = self.effect.as_ref().filter(|e| e.id() == *id);
            if self.smoke.is_none() {
                if feed.is_some() {
                    animal.explorer.interrupt(now);
                } else {
                    if self.session.settings.paused {
                        continue;
                    }
                    let pet = self.session.world.pet(*id).map_err(io::Error::other)?;
                    if !matches!(pet.activity, Activity::Idle | Activity::Walk) {
                        animal.explorer.interrupt(now);
                        continue;
                    }
                    let before = animal.foot;
                    let was_exploring = animal.explorer.seeking();
                    let visiting = animal.explorer.following();
                    animal.explorer.favorite = pet.favorite_zone();
                    let energetic = pet.stats.energy > 55.
                        && pet.stats.health >= 50.
                        && pet.stats.satiety > 30.;
                    let outing = explore::Outing {
                        area,
                        home: animal.home,
                        range: self.session.settings.range,
                        curiosity: ((u16::from(pet.curiosity()) + u16::from(pet.courage())) / 2)
                            as u8,
                        walking: pet.activity == Activity::Walk,
                        edges: &self.edges,
                        owner,
                        sociability: pet.owner_interest(
                            self.session.world.cursor,
                            self.session.content.utc_offset,
                        ),
                        vigor: if energetic { pet.active } else { 0 },
                    };
                    animal.foot = animal.explorer.step(now, before, outing);
                    if was_exploring && animal.explorer.arrived() {
                        self.session.world.remember_stop(
                            *id,
                            explore::zone(animal.foot, area),
                            &self.session.content,
                        );
                    }
                    if visiting
                        && animal.explorer.arrived()
                        && owner.is_some_and(|p| {
                            (p.0 - before.0).abs() <= 88 && (p.1 - before.1).abs() <= 88
                        })
                    {
                        self.session.world.visit_owner(*id, &self.session.content);
                    }
                    if was_exploring
                        && animal.explorer.arrived()
                        && self.session.world.can_forage(&self.session.content)
                    {
                        self.session
                            .change(|w, c| w.forage(*id, c))
                            .map_err(io::Error::other)?;
                    }
                    let (dx, dy) = animal.explorer.heading_vector();
                    animal.direction = heading(dx, dy, animal.direction);
                    continue;
                }
            } else {
                animal.foot.1 = (animal.foot.1 + 12).min(area.bottom - 2);
            }
            let step = match feed {
                Some(Effect::Feeding {
                    target,
                    arrived: None,
                    placement: None,
                    ..
                }) => {
                    animal.foot.1 += (target.1 - animal.foot.1).clamp(-2, 2);
                    target.0 - animal.foot.0
                }
                Some(_) => 0,
                None if self.smoke == Some(Smoke::Walk) => {
                    let range = match self.session.settings.range {
                        0 => area.right - area.left,
                        range => range,
                    };
                    let left = constrain((animal.home - range, animal.foot.1), area).0;
                    let right = constrain((animal.home + range, animal.foot.1), area).0;
                    let x = animal.foot.0;
                    let target = match animal.target {
                        Some(goal) if (goal == left || goal == right) && x != goal => goal,
                        _ if x - left >= right - x => left,
                        _ => right,
                    };
                    animal.target = Some(target);
                    target - animal.foot.0
                }
                _ => 0,
            };
            if step != 0 {
                let direction = if step > 0 { 2 } else { 6 };
                animal.direction = direction;
                animal.foot.0 += step.clamp(-2, 2);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icons_match_windows_metrics() -> io::Result<()> {
        for dpi in [96, 144, 192] {
            for metric in [SM_CXSMICON, SM_CXICON] {
                let icon = app_icon(metric, dpi)?;
                unsafe {
                    let mut info: ICONINFO = std::mem::zeroed();
                    checked(GetIconInfo(icon, &mut info) != 0)?;
                    let mut bitmap: BITMAP = std::mem::zeroed();
                    let bytes = GetObjectW(
                        info.hbmColor,
                        std::mem::size_of::<BITMAP>() as i32,
                        (&mut bitmap as *mut BITMAP).cast(),
                    );
                    DeleteObject(info.hbmColor);
                    DeleteObject(info.hbmMask);
                    assert_ne!(bytes, 0);
                    let size = GetSystemMetricsForDpi(metric, dpi);
                    assert_eq!((bitmap.bmWidth, bitmap.bmHeight), (size, size));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn stride_matches_distance_on_both_axes() {
        let mut vertical = Gait::default();
        let mut horizontal = Gait::default();
        for i in 0..90 {
            let frame = vertical.step((90, 100 - i), 63, false, 32);
            assert_eq!(frame, horizontal.step((i, 45), 63, false, 32));
            assert_eq!(frame, vertical.step((90, 100 - i), 63, false, 32));
        }
        assert_eq!(vertical.step((90, 11), 63, true, 20), 0);
    }

    #[test]
    fn pacing_avoids_drift_and_rebases_after_stalls() {
        let start = Instant::now();
        let period = Duration::from_millis(34);
        assert_eq!(
            next_tick(start, start + Duration::from_millis(6), period),
            start + period
        );
        let late = start + Duration::from_secs(5);
        assert_eq!(next_tick(start, late, period), late + period);
    }

    #[test]
    fn tiny_cross_axis_steps_do_not_flip_the_view() {
        let mut facing = 2;
        for dy in [0, 1, 0, -1, 2, 1] {
            facing = heading(4, dy, facing);
            assert_eq!(facing, 2);
        }
        assert_eq!(heading(3, -3, facing), 3);
        assert_eq!(heading(0, 0, 3), 3);
        assert_eq!(heading(-4, 0, 3), 6);
    }

    fn windows_are_exploration_targets(app: &mut App, id: u64) -> io::Result<()> {
        let area = work_area(app.animals[&id].foot).work;
        let x = area.left + 80;
        let y = area.top + (area.bottom - area.top) / 3;
        let fixture = Window(unsafe {
            CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null(),
                WS_POPUP | WS_VISIBLE,
                x,
                y,
                400,
                200,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        });
        checked(!fixture.0.is_null())?;
        app.smoke = None;
        app.session.world.pets[0].activity = Activity::Walk;
        let start = Instant::now();
        let mut landed = None;
        // Keep this existing ledge-only scenario independent of random games.
        let previous_play = std::mem::replace(&mut app.session.settings.desktop_play, false);
        for tick in 0..6000 {
            let now = start + Duration::from_millis(tick * 33);
            app.motion(now)?;
            if app.animals[&id].explorer.display().0 == "坐在窗沿看风景" {
                app.sync_animals(now)?;
                let a = &app.animals[&id];
                assert!((a.foot.1 - y).abs() <= 2);
                assert!((x..x + 400).contains(&a.foot.0));
                let mut rect: RECT = unsafe { std::mem::zeroed() };
                checked(unsafe { GetWindowRect(a.layer.hwnd, &mut rect) } != 0)?;
                assert_eq!((rect.left, rect.top), a.top_left);
                landed = Some((now, a.foot));
                break;
            }
        }
        app.session.settings.desktop_play = previous_play;
        let (now, old) =
            landed.expect("a roaming pet must discover a real window and rest on its ledge");
        checked(unsafe { MoveWindow(fixture.0, x + 17, y + 29, 400, 200, 0) } != 0)?;
        let mut prev = old;
        for tick in 0..10 {
            app.motion(now + Duration::from_millis(400 + tick * 17))?;
            let next = app.animals[&id].foot;
            assert!(
                (next.1 - prev.1).abs() <= 11,
                "moving the window should not warp a pet"
            );
            prev = next;
        }
        assert_eq!(app.animals[&id].foot, (old.0 + 17, old.1 + 29));
        unsafe {
            ShowWindow(fixture.0, SW_HIDE);
        }
        app.motion(now + Duration::from_millis(800))?;
        app.motion(now + Duration::from_millis(833))?;
        assert!(
            app.animals[&id].foot.1 > old.1 + 29,
            "lose support when a window is hidden"
        );
        app.session.world.pets[0].stats.satiety = 20.0;
        app.seek_food().map_err(io::Error::other)?;
        assert!(
            matches!(app.effect,Some(Effect::Feeding{id:who,care:Care::Feed(Food::Kibble),..}) if who==id)
        );
        for tick in 0..200 {
            let time = now + Duration::from_secs(1) + Duration::from_millis(tick * 17);
            app.motion(time)?;
            app.advance_effect(time)?;
        }
        assert!(app.effect.is_none());
        assert!(app.session.world.pets[0].stats.satiety > 35.0);
        Ok(())
    }

    #[test]
    fn windows_adopt_care_hide_and_reopen() -> io::Result<()> {
        let temp = crate::regression::Temp::new();
        let _desktop = TestDesktop::enter()?;
        register()?;
        ACTIVE.set(true);
        let controller = control_window(TITLE, WS_OVERLAPPED, 1, 1)?;
        let session = Session::open(Store::open(&temp.0)?)?;
        let mut app = App::start(
            controller,
            session,
            Some(Smoke::Static),
            &temp.0.join("eevee"),
        )?;
        let panel = app.panel.as_ref().unwrap();
        unsafe {
            SetWindowTextW(panel.name, wide("测试伊布").as_ptr());
            SendMessageW(panel.window.0, WM_COMMAND, CONFIRM, 0);
        }
        app.inputs()?;
        let id = app.selected.unwrap();
        assert!(app.panel.is_none());
        assert_eq!(app.session.world.pets.len(), 1);
        app.sync_animals(Instant::now())?;
        // Start at the right endpoint and verify two complete turns under the real motion loop.
        app.smoke = Some(Smoke::Walk);
        let old_range = app.session.settings.range;
        app.session.settings.range = 80;
        let foot = app.animals[&id].foot;
        let area = work_area(foot).work;
        let left = constrain((foot.0 - 80, foot.1), area).0;
        let right = constrain((foot.0 + 80, foot.1), area).0;
        let animal = app.animals.get_mut(&id).unwrap();
        animal.foot.0 = right;
        animal.target = Some(right);
        let now = Instant::now();
        for endpoint in [left, right] {
            for _ in 0..(right - left + 1) / 2 {
                app.motion(now)?;
            }
            assert_eq!(
                app.animals[&id].foot.0, endpoint,
                "walk the full return leg"
            );
        }
        app.session.settings.range = old_range;
        windows_are_exploration_targets(&mut app, id)?;
        app.smoke = Some(Smoke::Static);
        let hwnd = app.animals[&id].layer.hwnd;
        assert_eq!(
            unsafe { SendMessageW(hwnd, WM_MOUSEACTIVATE, 0, 0) },
            MA_NOACTIVATE as LRESULT
        );
        unsafe {
            SendMessageW(hwnd, WM_LBUTTONDOWN, 0, 0);
        }
        app.inputs()?;
        assert!(app.animals[&id].feedback > Instant::now());
        // Complete the synthetic click so the gesture releases mouse capture.
        unsafe {
            SendMessageW(hwnd, WM_LBUTTONUP, 0, 0);
        }
        app.inputs()?;
        // Drain the WM_CAPTURECHANGED event raised by ReleaseCapture.
        app.inputs()?;
        // Opening the profile must also load the portrait of an off-screen pet.
        app.images.clear();
        app.command(STATUS)?;
        let panel = app.panel.as_ref().unwrap();
        assert!(matches!(panel.view.body, views::Body::Status(_)));
        assert_eq!(
            panel.view.head.title,
            app.session.world.pet(id).unwrap().name
        );
        assert!(panel.view.head.portrait.is_some());
        for button in views::buttons(Page::Status, true) {
            assert!(!unsafe { GetDlgItem(panel.window.0, button.id as i32) }.is_null());
        }
        for command in [STATUS, SETTINGS] {
            app.command(command)?;
            let window = app.panel.as_ref().unwrap().window.0;
            let mut before: RECT = unsafe { std::mem::zeroed() };
            unsafe {
                assert_ne!(GetWindowRect(window, &mut before), 0);
                SendMessageW(window, WM_SYSCOMMAND, SC_MINIMIZE as WPARAM, 0);
                assert_ne!(IsIconic(window), 0);
            }
            app.command(STATUS)?;
            let panel = app.panel.as_ref().unwrap();
            let mut after: RECT = unsafe { std::mem::zeroed() };
            assert_eq!(panel.page, Page::Status);
            unsafe {
                assert_ne!(IsWindowVisible(panel.window.0), 0);
                assert_eq!(IsIconic(panel.window.0), 0);
                assert_ne!(GetWindowRect(panel.window.0, &mut after), 0);
            }
            assert_eq!((after.left, after.top), (before.left, before.top));
        }
        every_page_paints_in_every_theme(&mut app)?;
        app.command(BAG)?;
        let mut seen = std::collections::BTreeSet::new();
        let pages = app.page_count();
        for _ in 0..pages {
            let panel = app.panel.as_ref().unwrap();
            let views::Body::Bag { items, .. } = &panel.view.body else {
                panic!("expected the bag")
            };
            seen.extend(items.iter().map(|i| i.name.clone()));
            app.command(OLDER)?;
        }
        assert_eq!(seen.len(), app.session.content.items.len());
        app.command(STATUS)?;
        app.command(FEED)?;
        assert_eq!(app.session.world.quantity("berry"), 3);
        app.command(CANCEL)?;
        assert_eq!(app.session.world.quantity("berry"), 3);
        app.command(FEED)?;
        let Some(Effect::Feeding { arrived, .. }) = &mut app.effect else {
            panic!("food was not placed");
        };
        let now = Instant::now();
        *arrived = Some(now);
        app.advance_effect(now + Duration::from_secs(2))?;
        assert_eq!(app.session.world.quantity("berry"), 2);
        let cleanliness = app.session.world.pet(id).unwrap().stats.cleanliness;
        app.command(BATH)?;
        let start = Instant::now();
        app.sync_animals(start)?;
        let first = app.animals[&id].painted_feedback;
        app.sync_animals(start + Duration::from_millis(500))?;
        assert!(app.animals[&id].painted_feedback > first);
        app.command(CANCEL)?;
        app.sync_animals(Instant::now())?;
        assert!(app.animals[&id].painted_feedback < 2);
        assert_eq!(
            app.session.world.pet(id).unwrap().stats.cleanliness,
            cleanliness
        );
        app.command(BATH)?;
        app.advance_effect(Instant::now() + Duration::from_secs(3))?;
        assert!(app.session.world.pet(id).unwrap().stats.cleanliness > 90.0);
        app.command(HIDE)?;
        let draws = app.draws;
        app.sync_animals(Instant::now())?;
        assert!(!app.animals[&id].visible);
        assert_eq!(app.draws, draws);
        drop(app);
        let reloaded = Session::open(Store::open(&temp.0)?)?;
        assert!(reloaded.settings.hidden);
        assert_eq!(reloaded.world.pet(id).unwrap().name, "测试伊布");
        assert_eq!(reloaded.world.quantity("berry"), 2);
        play::exercise()?;
        check_hatching()?;
        check_independent_bag_buttons()?;
        quick::exercise_shortcuts()?;
        leaving_and_returning_are_visible()?;
        neighbors_meet_on_the_desktop()?;
        ditto_play_flow()?;
        Ok(())
    }

    fn check_independent_bag_buttons() -> io::Result<()> {
        let temp = crate::regression::Temp::new();
        let mut session = Session::open(Store::open(&temp.0)?)?;
        let (a, b) = session
            .change(|w, c| {
                let a = w.adopt("一宝", "sprout", c)?;
                let b = w.adopt("二宝", "sprout", c)?;
                w.pack_meal(a, "berry", c)?;
                w.invite(a)?;
                Ok((a, b))
            })
            .map_err(io::Error::other)?;
        session.advance(session.world.cursor + 10, false, 1800, Some(b))?;
        let mut app = App::start(
            control_window(TITLE, WS_OVERLAPPED, 1, 1)?,
            session,
            Some(Smoke::Static),
            &temp.0,
        )?;
        let label = |app: &App| unsafe {
            let btn = GetDlgItem(app.panel.as_ref().unwrap().window.0, PACK as i32);
            let mut text = [0u16; 64];
            let len = GetWindowTextW(btn, text.as_mut_ptr(), 64);
            String::from_utf16_lossy(&text[..len as usize])
        };
        app.selected = Some(a);
        app.command(STATUS)?;
        assert_eq!(label(&app), "途中来信");
        app.command(PACK)?;
        assert_eq!(app.panel.as_ref().unwrap().page, Page::Journal);
        app.command(NEXT)?;
        assert_eq!(app.selected, Some(b));
        app.command(STATUS)?;
        assert_eq!(label(&app), "准备行囊");
        app.command(BAG)?;
        assert_eq!(label(&app), "准备行囊");
        app.meal_menu(true, |_, items| {
            items
                .iter()
                .find(|(_, s)| s.starts_with("制作并装入朴素便当 ·"))
                .unwrap()
                .0
        })
        .map_err(io::Error::other)?;
        app.update_panel(Instant::now());
        assert_eq!(label(&app), "管理行囊");
        app.meal_menu(true, |_, items| {
            items
                .iter()
                .find(|(_, s)| s.starts_with("送二宝出门"))
                .unwrap()
                .0
        })
        .map_err(io::Error::other)?;
        app.session
            .advance(app.session.world.cursor + 10, false, 1800, None)?;
        assert_eq!(app.session.world.trips.len(), 2);
        Ok(())
    }

    fn check_hatching() -> io::Result<()> {
        let temp = crate::regression::Temp::new();
        let session = Session::open(Store::open(&temp.0)?)?;
        let controller = control_window(TITLE, WS_OVERLAPPED, 1, 1)?;
        let mut app = App::start(controller, session, Some(Smoke::Static), &temp.0)?;
        for index in 0..4 {
            app.command(PICK + index)?;
            let panel = app.panel.as_ref().unwrap();
            assert_eq!(panel.adoption().unwrap().1, panel.species[index]);
        }
        unsafe {
            SetWindowTextW(app.panel.as_ref().unwrap().name, wide("小星").as_ptr());
        }
        app.command(CONFIRM)?;
        assert_eq!(app.panel.as_ref().unwrap().page, Page::Status);
        let at = app.hatching.unwrap().1;
        for tick in [0, 5, 10, 20, 23] {
            app.update_panel(at + Duration::from_millis(tick * 90));
            let panel = app.panel.as_ref().unwrap();
            assert_eq!(panel.view.head.hatching.is_some(), tick < 22);
            assert!(unsafe { views::capture(panel.window.0) }.is_some());
        }
        assert_eq!(app.session.world.pets.len(), 1);
        assert_eq!(app.session.world.diary[0].kind, "hatch");
        let id = app.selected.unwrap();
        app.session.world.egg_misses = 5;
        app.session
            .change(|w, c| {
                w.pack_meal(id, "berry", c)?;
                w.invite(id)
            })
            .map_err(io::Error::other)?;
        let start = app.session.world.cursor;
        app.session.advance(start + 60, false, 30, None)?;
        let due = app.session.world.journey(id).unwrap().returns;
        app.session.advance(due, false, 30, None)?;
        app.command(NURSERY)?;
        assert!(app.issue(HATCH).is_err());
        app.session
            .advance(due + eggs::INCUBATION, true, 30, None)?;
        app.update_panel(Instant::now());
        let panel = app.panel.as_ref().unwrap();
        unsafe {
            assert_ne!(
                windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(GetDlgItem(
                    panel.window.0,
                    HATCH as i32
                )),
                0
            );
            SetWindowTextW(panel.name, wide("小月").as_ptr());
        }
        app.command(HATCH)?;
        app.session.settings.visible_pets = 1;
        app.sync_animals(Instant::now())?;
        assert_eq!(app.session.world.pets.len(), 2);
        assert!(app.animals[&app.selected.unwrap()].visible);
        assert!(app.session.world.eggs.is_empty());
        assert_eq!(app.panel.as_ref().unwrap().page, Page::Status);
        Ok(())
    }

    fn every_page_paints_in_every_theme(app: &mut App) -> io::Result<()> {
        let at = unsafe {
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(app.panel.as_ref().unwrap().window.0, &mut r);
            (r.left, r.top)
        };
        for _ in 0..app.session.themes.list.len() {
            for command in [HOUSE, NURSERY, BAG, JOURNAL, DEX, SETTINGS, ADOPT, STATUS] {
                app.command(command)?;
                let panel = app.panel.as_ref().unwrap();
                unsafe {
                    RedrawWindow(
                        panel.window.0,
                        null(),
                        null_mut(),
                        RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN,
                    );
                    let mut r: RECT = std::mem::zeroed();
                    GetWindowRect(panel.window.0, &mut r);
                    assert_eq!(
                        (r.left, r.top),
                        at,
                        "switching tabs keeps the window in place"
                    );
                }
                app.command(OLDER)?;
                app.command(NEWER)?;
            }
            app.command(THEME)?;
        }
        assert_eq!(app.session.settings.theme, crate::theme::DEFAULT);
        app.command(DISPLAY)?;
        assert!(app.session.notice.contains("纪念品"));
        Ok(())
    }

    fn adopt_from_panel(app: &mut App, species: &str, name: &str) -> io::Result<u64> {
        app.command(ADOPT)?;
        let panel = app.panel.as_ref().unwrap();
        let index = panel.species.iter().position(|id| id == species).unwrap();
        unsafe {
            SetWindowTextW(panel.name, wide(name).as_ptr());
            SendMessageW(panel.dropdown, CB_SETCURSEL, index, 0);
            SendMessageW(panel.window.0, WM_COMMAND, CONFIRM, 0);
        }
        app.inputs()?;
        assert!(app.panel.is_none());
        Ok(app.selected.unwrap())
    }

    fn leaving_and_returning_are_visible() -> io::Result<()> {
        let temp = crate::regression::Temp::new();
        let mut session = Session::open(Store::open(&temp.0)?)?;
        let id = session
            .change(|w, c| w.adopt("阿叶", "sprout", c))
            .map_err(io::Error::other)?;
        let mut app = App::start(
            control_window(TITLE, WS_OVERLAPPED, 1, 1)?,
            session,
            Some(Smoke::Static),
            &temp.0,
        )?;
        app.smoke = None;
        app.session.settings.hide_fullscreen = false;
        let t = Instant::now();
        app.sync_animals(t)?;
        app.command(TOPMOST)?;
        app.sync_animals(t)?;
        let style = unsafe { GetWindowLongPtrW(app.animals[&id].layer.hwnd, GWL_EXSTYLE) };
        assert_eq!(style as u32 & WS_EX_TOPMOST, 0);
        app.command(TOPMOST)?;
        app.command(HOME)?;
        app.sync_animals(t)?;
        assert!(!app.animals[&id].visible);
        app.command(HOME)?;
        app.sync_animals(t)?;
        assert!(app.animals[&id].visible);
        app.command(STATUS)?;
        app.command(PROFILE)?;
        assert!(app.show_traits);
        app.command(PROFILE)?;
        let foot = app.animals[&id].foot;
        app.session.settings.range = 80;
        app.care_for(id, Care::Feed(Food::Berry), CareOrigin::Place)
            .unwrap();
        let Some(Effect::Feeding { food, .. }) = &app.effect else {
            panic!("food")
        };
        app.input_pet(food.hwnd, WM_LBUTTONDOWN, 0)?;
        app.position_food(t, (foot.0 - 120, foot.1 - 90), false, false)?;
        assert!(app.effect.is_none());
        assert_eq!(app.session.world.quantity("berry"), 3);
        app.session.settings.range = 0;
        app.care_for(id, Care::Feed(Food::Berry), CareOrigin::Place)
            .unwrap();
        let Some(Effect::Feeding { food, .. }) = &app.effect else {
            panic!("food")
        };
        app.input_pet(food.hwnd, WM_LBUTTONDOWN, 0)?;
        let foot = app.animals[&id].foot;
        app.position_food(t, (foot.0 + 25, foot.1 - 110), true, false)?;
        app.advance_effect(t)?;
        assert!(matches!(
            app.effect,
            Some(Effect::Feeding {
                arrived: None,
                placement: Some(_),
                ..
            })
        ));
        app.position_food(t, (foot.0 + 25, foot.1 - 110), false, false)?;
        for _ in 0..60 {
            app.motion(t)?;
            app.advance_effect(t)?;
        }
        assert!(matches!(
            app.effect,
            Some(Effect::Feeding {
                arrived: Some(_),
                ..
            })
        ));
        app.command(CANCEL)?;
        assert_eq!(app.session.world.quantity("berry"), 3);
        app.command(SCRUB)?;
        let before = app.session.world.pet(id).unwrap().stats.cleanliness;
        app.sync_animals(t)?;
        assert!(app.animals[&id].bubble.is_some());
        app.advance_effect(t + Duration::from_secs(65))?;
        assert!(app.effect.is_none());
        assert_eq!(app.session.world.pet(id).unwrap().stats.cleanliness, before);
        app.command(SOAP)?;
        app.command(SCRUB)?;
        assert!(app.issue(SOAP).is_err());
        let scale = app.animals[&id].size;
        let Some(Effect::Bath {
            manual: Some(scrub),
            ..
        }) = &mut app.effect
        else {
            panic!("manual bath")
        };
        for i in 0..12 {
            scrub.touch(Some(((i % 2) * scale * 16, 0)), scale * 8, scale, t);
        }
        assert!(!scrub.complete(scale));
        let dry = t + Duration::from_secs(2);
        for i in 0..6 {
            scrub.touch(Some(((i % 2) * scale * 16, 0)), scale * 8, scale, dry);
        }
        app.advance_effect(dry)?;
        assert!(app.effect.is_none());
        assert!(app.session.world.pet(id).unwrap().stats.cleanliness > before);
        assert!(app.session.world.pet(id).unwrap().response.contains("草木"));
        app.session.world.inventory.clear();
        app.meal_menu(true, |_, items| {
            assert!(items.iter().all(|(_, s)| !s.contains("指定路线")));
            items
                .iter()
                .find(|(id, s)| *id > 0 && s.starts_with("制作并装入朴素便当"))
                .unwrap()
                .0
        })
        .map_err(io::Error::other)?;
        assert_eq!(
            app.session
                .world
                .pet(id)
                .unwrap()
                .bag
                .as_ref()
                .unwrap()
                .food,
            "bento"
        );
        app.meal_menu(true, |_, items| {
            items
                .iter()
                .find(|(id, s)| *id > 0 && s.starts_with("制作并装入朴素便当 ×3"))
                .unwrap()
                .0
        })
        .map_err(io::Error::other)?;
        assert_eq!(
            app.session
                .world
                .pet(id)
                .unwrap()
                .bag
                .as_ref()
                .unwrap()
                .portions,
            3
        );
        assert_eq!(app.session.world.quantity("bento"), 1);
        app.meal_menu(true, |_, items| {
            items
                .iter()
                .find(|(_, label)| label.starts_with("送阿叶出门"))
                .unwrap()
                .0
        })
        .map_err(io::Error::other)?;
        let start = app.session.world.cursor;
        for at in start + 1..start + 100 {
            app.session.advance(at, false, 30, None)?;
            if app.session.world.away(id) {
                break;
            }
        }
        let back = app.session.world.journey(id).unwrap().returns;
        app.sync_animals(t)?;
        let a = &app.animals[&id];
        assert!(a.visible && a.pose == Pose::Hop);
        app.sync_animals(t + Duration::from_secs(2))?;
        assert!(!app.animals[&id].visible);
        app.session.advance(back, true, 30, None)?;
        app.sync_animals(t + Duration::from_secs(3))?;
        assert!(app.animals[&id].visible);
        app.command(JOURNAL)?;
        app.command(RECEIPTS)?;
        assert!(
            matches!(&app.panel.as_ref().unwrap().view.body,views::Body::Story(text) if text.contains("朴素便当 ×3"))
        );
        app.command(ALBUM)?;
        assert!(
            matches!(&app.panel.as_ref().unwrap().view.body,views::Body::Album(cards) if cards.len()==app.session.world.specimens.len())
        );
        app.command(ALBUM)?;
        assert!(matches!(
            &app.panel.as_ref().unwrap().view.body,
            views::Body::Journal { .. }
        ));
        app.command(BAG)?;
        app.session.world.inventory.insert("shell".into(), 2);
        for labels in [
            ["卖潮线扇贝", "取消"],
            ["卖潮线扇贝", "确认售出潮线扇贝 ×2"],
            ["买草地种子", "确认买入草地种子 ×1"],
        ] {
            let mut labels = labels.into_iter();
            app.market_menu(|_, rows| {
                let label = labels.next().unwrap();
                if label == "取消" {
                    return 0;
                }
                rows.iter()
                    .find(|(id, text)| *id > 0 && text.starts_with(label))
                    .unwrap()
                    .0
            })
            .map_err(io::Error::other)?;
        }
        assert_eq!(app.session.world.coins, 11);
        let mut labels = ["草地种子", "保留一件作收藏"].into_iter();
        app.item_menu(|_, rows| {
            let label = labels.next().unwrap();
            rows.iter()
                .find(|(id, s)| *id > 0 && s.starts_with(label))
                .unwrap()
                .0
        })
        .map_err(io::Error::other)?;
        assert!(app.session.world.protected.contains("seed"));
        let arrived = app.animals[&id].top_left;
        app.sync_animals(t + Duration::from_millis(4150))?;
        assert_ne!(app.animals[&id].top_left, arrived);
        assert_eq!(app.animals[&id].pose, Pose::Hop);
        Ok(())
    }

    fn neighbors_meet_on_the_desktop() -> io::Result<()> {
        let temp = crate::regression::Temp::new();
        let mut session = Session::open(Store::open(&temp.0)?)?;
        let a = session
            .change(|w, c| w.adopt("阿叶", "sprout", c))
            .map_err(io::Error::other)?;
        let b = session
            .change(|w, c| w.adopt("团团", "sprout", c))
            .map_err(io::Error::other)?;
        let mut app = App::start(
            control_window(TITLE, WS_OVERLAPPED, 1, 1)?,
            session,
            Some(Smoke::Static),
            &temp.0,
        )?;
        let now = Instant::now();
        app.sync_animals(now)?;
        app.smoke = None;
        let foot = app.animals[&a].foot;
        app.animals.get_mut(&b).unwrap().foot = (foot.0 + 40, foot.1 - 160);
        app.greet_neighbors(now).map_err(io::Error::other)?;
        assert!(app.session.world.closest_friend(a).is_none());
        app.animals.get_mut(&b).unwrap().foot = (foot.0 + 40, foot.1);
        app.greet_neighbors(now).map_err(io::Error::other)?;
        assert_eq!(app.session.world.closest_friend(a), Some(("团团", 1)));
        assert!(app
            .session
            .world
            .diary
            .iter()
            .any(|e| e.pet == a && e.text.contains("团团")));
        app.greet_neighbors(now).map_err(io::Error::other)?;
        assert_eq!(app.session.world.closest_friend(b), Some(("阿叶", 1)));
        app.session.settings.hide_fullscreen = false;
        app.session
            .world
            .together(a, b, Together::Play, &app.session.content)
            .map_err(io::Error::other)?;
        app.animals.get_mut(&b).unwrap().foot = (foot.0 - 360, foot.1 - 120);
        for _ in 0..50 {
            app.motion(now)?;
        }
        app.sync_animals(now)?;
        assert_eq!(app.animals[&a].foot.1, app.animals[&b].foot.1);
        assert_eq!(app.balls.len(), 1);
        let style = unsafe { GetWindowLongPtrW(app.balls[&a].hwnd, GWL_EXSTYLE) };
        assert_ne!(style as u32 & WS_EX_TRANSPARENT, 0);
        app.session.settings.focus = true;
        app.sync_animals(now)?;
        assert!(app.balls.is_empty());
        drop(app);
        let replay = Session::open(Store::open(&temp.0)?)?;
        assert!(!replay.world.ready_to_greet(a));
        assert_eq!(replay.world.closest_friend(a), Some(("团团", 1)));
        Ok(())
    }

    fn ditto_play_flow() -> io::Result<()> {
        use crate::regression::{install_ditto_fixture, write_animation_fixture, Temp};

        let temp = Temp::new();
        let eevee_dir = temp.0.join(EEVEE);
        write_animation_fixture(&eevee_dir, true)?;
        install_ditto_fixture(&temp.0)?;
        let controller = control_window(TITLE, WS_OVERLAPPED, 1, 1)?;
        let session = Session::open(Store::open(&temp.0)?)?;
        let mut app = App::start(controller, session, Some(Smoke::Static), &eevee_dir)?;
        let eevee = app
            .session
            .change(|w, c| w.adopt("毛毛", EEVEE, c))
            .map_err(io::Error::other)?;
        app.selected = Some(eevee);
        let ditto = adopt_from_panel(&mut app, DITTO, "小百")?;
        assert_eq!(app.session.world.quantity("berry"), 3);
        app.smoke = None;
        app.session.setting(|s| s.hide_fullscreen = false)?;
        let now = Instant::now();
        app.sync_animals(now)?;
        let initial = &app.animals[&ditto];
        let (foot, start_x, scale) = (initial.foot, initial.top_left.0, initial.size);
        assert_eq!(initial.appearance, DITTO);
        assert_eq!(app.pet_menu_items(ditto, now)[1].0, IMITATE_EEVEE);
        assert!(!app
            .pet_menu_items(eevee, now)
            .iter()
            .any(|i| i.0 == IMITATE_EEVEE));

        app.command(STATUS)?;
        app.command(FEED)?;
        let started = Instant::now();
        let Some(Effect::Feeding { arrived, .. }) = &mut app.effect else {
            panic!("food was not placed");
        };
        *arrived = Some(started);
        app.sync_animals(started)?;
        assert_eq!(app.animals[&ditto].pose, Pose::Eat);
        app.command(IMITATE_EEVEE)?;
        app.sync_animals(Instant::now())?;
        let transformed = &app.animals[&ditto];
        assert_eq!(transformed.appearance, EEVEE);
        assert_eq!(transformed.pose, Pose::Eat);
        assert_eq!(transformed.foot, foot);
        assert_eq!(transformed.top_left.0, start_x - scale);
        assert!(app.panel.as_ref().unwrap().text.contains("正在模仿伊布"));
        assert_eq!(app.pet_menu_items(ditto, Instant::now())[1].0, RESTORE_FORM);
        app.advance_effect(started + Duration::from_secs(2))?;
        assert_eq!(app.session.world.quantity("berry"), 2);
        app.command(RESTORE_FORM)?;
        app.sync_animals(Instant::now())?;
        assert_eq!(app.animals[&ditto].appearance, DITTO);
        assert_eq!(app.animals[&ditto].top_left.0, start_x);

        app.command(SLEEP)?;
        app.command(IMITATE_EEVEE)?;
        app.sync_animals(Instant::now())?;
        assert_eq!(app.animals[&ditto].pose, Pose::Sleep);
        assert_eq!(app.animals[&ditto].appearance, EEVEE);
        let due = app.session.next_appearance_change().unwrap();
        assert!(app.session.expire_imitations(due));
        app.sync_animals(due)?;
        assert_eq!(app.animals[&ditto].appearance, DITTO);
        assert_eq!(app.animals[&ditto].pose, Pose::Sleep);
        app.command(IMITATE_EEVEE)?;
        drop(app);

        // A partial target must leave the saved Ditto drawable in its own form.
        std::fs::remove_file(eevee_dir.join("sleep.plf"))?;
        let controller = control_window(TITLE, WS_OVERLAPPED, 1, 1)?;
        let session = Session::open(Store::open(&temp.0)?)?;
        let mut app = App::start(controller, session, Some(Smoke::Static), &eevee_dir)?;
        app.sync_animals(Instant::now())?;
        assert_eq!(app.animals[&ditto].appearance, DITTO);
        assert_eq!(app.session.world.pet(ditto).unwrap().name, "小百");
        assert_eq!(app.session.world.quantity("berry"), 2);
        let menu = app.pet_menu_items(ditto, Instant::now());
        assert!(menu
            .iter()
            .any(|(cmd, label)| *cmd == 0 && label.contains("缺少")));
        assert!(menu.iter().any(|(cmd, _)| *cmd == WAKE));
        app.command(SETTINGS)?;
        app.session.notice = "一条新的操作提示。".into();
        app.update_panel(Instant::now());
        assert!(app.panel.as_ref().unwrap().text.contains("sleep.plf"));
        Ok(())
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.tray = None;
    }
}

// Schedule from the previous deadline so a slightly late wakeup does not
// slow down every subsequent frame. Rebase after a stall instead of bursting.
fn next_tick(previous: Instant, now: Instant, interval: Duration) -> Instant {
    let next = previous + interval;
    if next <= now {
        now + interval
    } else {
        next
    }
}

fn heading(dx: i32, dy: i32, previous: usize) -> usize {
    if dx == 0 && dy == 0 {
        return previous;
    }
    let (x, y) = (dx.abs(), dy.abs());
    // Rounding small diagonal steps can yield alternating (4,0) and (4,1).
    // Leave a dead band on either side of a diagonal so the view stays stable.
    if y * 5 <= x * if matches!(previous, 2 | 6) { 3 } else { 1 } {
        return if dx > 0 { 2 } else { 6 };
    }
    if x * 5 <= y * if matches!(previous, 0 | 4) { 3 } else { 1 } {
        return if dy > 0 { 0 } else { 4 };
    }
    match (dx > 0, dy > 0) {
        (true, true) => 1,
        (true, false) => 3,
        (false, false) => 5,
        (false, true) => 7,
    }
}

pub(crate) fn run(root: &Path, smoke: Option<(Smoke, u64)>) -> io::Result<()> {
    let store = match Store::open(root) {
        Ok(store) => store,
        Err(e) if e.kind() == io::ErrorKind::WouldBlock && smoke.is_none() => {
            let controller =
                unsafe { FindWindowW(wide(CONTROL_CLASS).as_ptr(), wide(TITLE).as_ptr()) };
            if !controller.is_null() {
                unsafe {
                    PostMessageW(controller, FIND, 0, 0);
                }
                return Ok(());
            }
            return Err(e);
        }
        Err(e) => return Err(e),
    };
    let mut session = Session::open(store)?;
    let eevee_dir = asset_root()?.join(EEVEE);
    if smoke.is_some() {
        // Bench mode keeps a synthetic pet in its own directory and desktop.
        session.world = World::new(storage::now());
        let species =
            if session.content.hd.contains_key(EEVEE) || AnimationSet::load(&eevee_dir).is_ok() {
                EEVEE
            } else {
                "sprout"
            };
        session
            .world
            .adopt("Benchmark", species, &session.content)
            .map_err(io::Error::other)?;
    } else {
        session.advance(storage::now(), true, TRAVEL_SECONDS, None)?;
    }
    let _desktop = if smoke.is_some() {
        Some(TestDesktop::enter()?)
    } else {
        None
    };
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            SetProcessDpiAwareness(PROCESS_PER_MONITOR_DPI_AWARE);
        }
    }
    register()?;
    ACTIVE.set(true);
    TASKBAR.set(unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) });
    let controller = control_window(TITLE, WS_OVERLAPPED, 1, 1)?;
    let mut app = App::start(controller, session, smoke.map(|s| s.0), &eevee_dir)?;
    let start = Instant::now();
    let end = smoke.map(|(_, seconds)| start + Duration::from_secs(seconds));
    let mut next_life = start + Duration::from_secs(1);
    let mut next_motion = start;
    let mut next_window = start;
    let mut next_save = start + Duration::from_secs(75);
    let mut clock = (start, storage::now());
    let timer = FrameTimer::new();
    let mut last_pointer_active = false;
    while !app.quit {
        if end.is_some_and(|end| Instant::now() >= end) {
            break;
        }
        let resumed = app.inputs()?;
        let now = Instant::now();
        let wall = storage::now();
        let logical = clock.1 + now.duration_since(clock.0).as_secs() as i64;
        if resumed || wall > logical + 30 || wall < logical - 30 {
            clock = (now, wall);
            if smoke.is_none() {
                app.session.advance(
                    wall,
                    true,
                    TRAVEL_SECONDS,
                    app.effect
                        .as_ref()
                        .map(Effect::id)
                        .or_else(|| app.play.actor()),
                )?;
            }
            next_window = now;
        }
        if app.quit {
            break;
        }
        if now >= next_life {
            if smoke.is_none() {
                let tick = clock.1 + now.duration_since(clock.0).as_secs() as i64;
                app.session.advance(
                    tick,
                    false,
                    TRAVEL_SECONDS,
                    app.effect
                        .as_ref()
                        .map(Effect::id)
                        .or_else(|| app.play.actor()),
                )?;
            }
            if let Err(reason) = app.greet_neighbors(now) {
                app.session.notice = reason;
            }
            if let Err(reason) = app.seek_food() {
                app.session.notice = reason;
            }
            app.update_panel(now);
            next_life = now + Duration::from_secs(1);
        }
        if app.session.expire_imitations(now) {
            app.update_panel(now);
            next_window = now;
        }
        app.tick_hover(now)?;
        let animated_movement = smoke.is_some_and(|s| s.0 == Smoke::Walk)
            || smoke.is_none()
                && !app.session.settings.paused
                && app.animals.iter().any(|(id, sprite)| {
                    sprite.visible
                        && (sprite.journey_started.is_some()
                            || app.session.world.pet(*id).is_ok_and(|p| {
                                matches!(p.activity, Activity::Play | Activity::Rest)
                            }))
                        || sprite.visible
                            && !app.hovering(*id)
                            && sprite.explorer.animating()
                            && app.session.world.pet(*id).is_ok_and(|p| {
                                matches!(p.activity, Activity::Walk | Activity::Idle)
                            })
                });
        let pointer_active = app.play.active()
            || app.gesture.is_some()
            || app.drag.is_some()
            || app.moving
            || app.effect.is_some()
            || animated_movement;
        if pointer_active && !last_pointer_active {
            next_motion = now;
        }
        last_pointer_active = pointer_active;
        let moved = now >= next_motion && (pointer_active || now >= next_window);
        if moved {
            app.motion(now)?;
            next_motion = next_tick(next_motion, now, Duration::from_micros(16_667));
        }
        app.advance_effect(now)?;
        let needs_frame = app.animals.values().any(|a| {
            a.visible
                && (matches!(a.painted_feedback, 1) && a.feedback <= now
                    || a.next_frame <= now
                        && smoke.is_none_or(|s| s.0 != Smoke::Static)
                        && (!app.session.settings.paused || app.effect.is_some()))
        });
        if moved || now >= next_window || needs_frame {
            app.sync_animals(now)?;
            // Frequent idle frames must not postpone the next exploration check.
            if moved || now >= next_window {
                next_window = now + Duration::from_millis(300);
            }
        }
        if now >= next_save && smoke.is_none() {
            app.session.store.save(&app.session.world)?;
            next_save = now + Duration::from_secs(75);
        }
        let mut deadline = next_window.min(next_life);
        if let Some((id, start)) = app.hatching {
            let elapsed = now.saturating_duration_since(start).as_millis();
            if elapsed >= 1980
                || app.selected != Some(id)
                || app.session.settings.paused
                || app.panel.as_ref().is_none_or(|p| p.page != Page::Status)
            {
                app.hatching = None;
                app.update_panel(now);
            } else {
                let frame = (elapsed / 90) as u8;
                if app.panel.as_ref().and_then(|p| p.view.head.hatching) != Some(frame) {
                    app.update_panel(now);
                }
                deadline = deadline.min(start + Duration::from_millis((u64::from(frame) + 1) * 90));
            }
        }
        if smoke.is_none() {
            deadline = deadline.min(next_save);
        }
        // sync_animals sets the NEXT frame deadline. Reading it before painting
        // can send an idle or sleeping animal to sleep until the 300 ms poll.
        let frame = app
            .animals
            .values()
            .filter(|a| a.visible)
            .flat_map(|a| [a.next_frame, a.feedback])
            .filter(|d| *d > now)
            .min();
        if let Some(frame) = frame {
            deadline = deadline.min(frame);
        }
        if let Some(appearance) = app.session.next_appearance_change() {
            deadline = deadline.min(appearance);
        }
        if pointer_active {
            deadline = deadline.min(next_motion);
        }
        if let Some(hover) = &app.shortcuts {
            deadline = deadline.min(hover.next_tick(now));
        }
        if let Some(end) = end {
            deadline = deadline.min(end);
        }
        if !timer.pump_until(deadline)? {
            break;
        }
    }
    if let Some((scenario, _)) = smoke {
        println!(
            "frames_presented={} elapsed_ms={}",
            app.draws,
            start.elapsed().as_millis()
        );
        if scenario == Smoke::Static && app.draws != 1
            || scenario == Smoke::Hidden && app.draws != 0
            || matches!(scenario, Smoke::Walk | Smoke::Sleep) && app.draws < 2
        {
            return Err(io::Error::other("unexpected benchmark frame count"));
        }
    } else {
        app.session.store.save(&app.session.world)?;
    }
    Ok(())
}

fn constrain(foot: (i32, i32), area: RECT) -> (i32, i32) {
    let margin = 45.min((area.right - area.left) / 4).max(0);
    let headroom = 90.min((area.bottom - area.top) / 2).max(0);
    (
        foot.0.clamp(area.left + margin, area.right - margin),
        foot.1.clamp(area.top + headroom, area.bottom - 2),
    )
}

/// Renders every panel page in every theme to `out/<theme>-<page>.bmp` using a demo save in a
/// throwaway data directory. Runs on a private desktop so nothing appears on screen.
pub(crate) fn preview(out: &Path) -> io::Result<()> {
    std::fs::create_dir_all(out)?;
    let data = std::env::temp_dir().join(format!("pokelife-preview-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data)?;
    let result = (|| -> io::Result<()> {
        let _desktop = TestDesktop::enter()?;
        unsafe {
            if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
                SetProcessDpiAwareness(PROCESS_PER_MONITOR_DPI_AWARE);
            }
        }
        register()?;
        ACTIVE.set(true);
        let eevee_dir = asset_root()?.join(EEVEE);
        let mut session = Session::open(Store::open(&data)?)?;
        let start = storage::now() - 6 * 3600;
        session.world = World::new(start);
        {
            let controller = control_window(TITLE, WS_OVERLAPPED, 1, 1)?;
            let mut first_run = App::start(controller, session, Some(Smoke::Static), &eevee_dir)?;
            for (index, name) in ["starter", "fire", "water", "egg"].iter().enumerate() {
                first_run.command(PICK + index)?;
                let panel = first_run.panel.as_ref().unwrap();
                if let Some((w, h, pixels)) = unsafe { views::capture(panel.window.0) } {
                    std::fs::write(
                        out.join(format!("first-{name}.bmp")),
                        views::bmp(w, h, &pixels),
                    )?;
                }
            }
        }
        let mut session = Session::open(Store::open(&data)?)?;
        session.world = World::new(start);
        let first =
            if session.content.hd.contains_key(EEVEE) || AnimationSet::load(&eevee_dir).is_ok() {
                EEVEE
            } else {
                "sprout"
            };
        let (content, world) = (&session.content, &mut session.world);
        let pet = world
            .adopt("毛毛", first, content)
            .map_err(io::Error::other)?;
        world
            .adopt("露露", "sprout", content)
            .map_err(io::Error::other)?;
        let _ = world.care(pet, Care::Feed(Food::Berry), content);
        let _ = world.care(pet, Care::Bath, content);
        world.egg_misses = eggs::GUARANTEE - 1;
        for _ in 0..2 {
            world
                .pack_meal(pet, "berry", content)
                .map_err(io::Error::other)?;
            let mut at = world.cursor;
            while world.trips.is_empty() && at < start + 12 * 3600 {
                at += 60;
                world.advance(at, content, true, false, TRAVEL_SECONDS, None);
            }
            if let Some(trip) = world.trips.first() {
                let back = trip.returns + 60;
                world.advance(back, content, true, false, TRAVEL_SECONDS, None);
            }
            for p in &mut world.pets {
                p.next_trip = world.cursor;
            }
        }
        *world.inventory.entry("pebble".into()).or_default() += 1;
        let _ = world.hang_gift(0, Some(WallGift::PressedFlowers));
        let _ = world.cycle_display(Some(pet), content);
        let _ = world.care(pet, Care::Pet, content);
        let controller = control_window(TITLE, WS_OVERLAPPED, 1, 1)?;
        let mut app = App::start(controller, session, Some(Smoke::Static), &eevee_dir)?;
        let pages = [
            (STATUS, "1-status"),
            (PROFILE, "1-profile"),
            (HOUSE, "2-house"),
            (NURSERY, "2-nursery"),
            (BAG, "3-bag"),
            (JOURNAL, "4-journal"),
            (RECEIPTS, "4-trips"),
            (ALBUM, "4-album"),
            (DEX, "5-dex"),
            (SETTINGS, "6-settings"),
            (ADOPT, "7-adopt"),
        ];
        for _ in 0..app.session.themes.list.len() {
            let theme = app.session.settings.theme.clone();
            for (command, name) in pages {
                app.command(command)?;
                app.session.notice.clear();
                app.update_panel(Instant::now());
                let panel = app.panel.as_ref().unwrap();
                if let Some((w, h, pixels)) = unsafe { views::capture(panel.window.0) } {
                    std::fs::write(
                        out.join(format!("{theme}-{name}.bmp")),
                        views::bmp(w, h, &pixels),
                    )?;
                }
            }
            app.command(THEME)?;
        }
        println!("{}", out.display());
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&data);
    result
}
