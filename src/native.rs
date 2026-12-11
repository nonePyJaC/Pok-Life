mod status;
use crate::game::Route;
use crate::sprite::props::{self, Prop};

pub(crate) unsafe fn status_tab(msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN || msg.wParam != 9 { return false; }
    let root = GetAncestor(msg.hwnd, GA_ROOT);
    !GetDlgItem(root, status::CARD).is_null() && IsDialogMessageW(root, msg) != 0
}

use crate::{
    desktop::{checked, pump, Layer, TestDesktop},
    game::{Activity, Care, World},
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
        WM_DRAWITEM if l != 0 && status::draw(&*(l as *const windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT)) => 1,
        WM_ERASEBKGND if !GetDlgItem(window, status::CARD).is_null() => {
            status::background(window, w as HDC);
            1
        }
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if w != 0 {
                post_input(window, message, l);
            }
            0
        }
        WM_DPICHANGED => {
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
                if !GetDlgItem(window, status::CARD).is_null() {
                    status::layout(window, (w & 0xffff) as u32);
                }
            }
            0
        }
        WM_COMMAND => {
            if (w >> 16) as u16 == 0 {
                post_input(window, message, w as u16 as LPARAM);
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

fn register() -> io::Result<()> {
    unsafe {
        let class = wide(CONTROL_CLASS);
        let data = WNDCLASSW {
            lpfnWndProc: Some(control),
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
        icon.hIcon = unsafe { LoadIconW(null_mut(), IDI_APPLICATION) };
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

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Status,
    Settings,
    Journal,
    House,
    Dex,
    Adopt,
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

struct Panel {
    window: Window,
    page: Page,
    body: HWND,
    // The header reads the boxed snapshot while Windows paints. Drop the window first.
    card: Option<Box<status::Card>>,
    name: HWND,
    dropdown: HWND,
    species: Vec<String>,
    text: String,
}

impl Panel {
    fn new(page: Page, session: &Session, eevee_ready: bool) -> io::Result<Self> {
        let title = match page {
            Page::Status => "宠物状态",
            Page::Settings => "设置",
            Page::Journal => "日记和明信片",
            Page::House => "小屋",
            Page::Dex => "图鉴",
            Page::Adopt => "领养宠物",
        };
        let window = control_window(
            &format!("{TITLE} · {title}"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
            522,
            475,
        )?;
        let mut card = (page == Page::Status).then(Box::<status::Card>::default);
        let body = if card.is_some() {
            child(
                window.0, "STATIC", "", status::CARD as usize,
                WS_VISIBLE | windows_sys::Win32::System::SystemServices::SS_OWNERDRAW,
                [0, 0, 1, 1],
            )?
        } else {
            child(
                window.0, "EDIT", "", 0,
                WS_VISIBLE | WS_VSCROLL | ES_MULTILINE as u32 | ES_READONLY as u32 | ES_AUTOVSCROLL as u32,
                [16, 14, 473, 230],
            )?
        };
        let mut name = null_mut();
        let mut dropdown = null_mut();
        let mut species = Vec::new();
        if page == Page::Adopt {
            child(window.0, "STATIC", "名字", 0, WS_VISIBLE, [16, 259, 50, 26])?;
            name = child(
                window.0,
                "EDIT",
                "",
                0,
                WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
                [72, 256, 240, 26],
            )?;
            child(window.0, "STATIC", "物种", 0, WS_VISIBLE, [16, 294, 50, 26])?;
            dropdown = child(
                window.0,
                "COMBOBOX",
                "",
                0,
                WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                [72, 290, 240, 150],
            )?;
            species = session.adoptable_species(eevee_ready);
            for id in &species {
                let label = &session.content.species[id].name;
                unsafe {
                    SendMessageW(dropdown, CB_ADDSTRING, 0, wide(label).as_ptr() as LPARAM);
                }
            }
            unsafe {
                SendMessageW(dropdown, CB_SETCURSEL, 0, 0);
            }
        } else if page == Page::Settings {
            name = child(
                window.0,
                "EDIT",
                "",
                0,
                WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
                [16, 224, 473, 24],
            )?;
            unsafe {
                SendMessageW(
                    name,
                    EM_SETCUEBANNER_LOCAL,
                    0,
                    wide("应用文件名，例如 game.exe").as_ptr() as LPARAM,
                );
            }
        }
        let actions: &[(usize, &str)] = match page {
            Page::Adopt => &[(CONFIRM, "确认领养")],
            Page::Status => status::ACTIONS,
            Page::Settings => &[
                (SCALE, "切换尺寸"),
                (RANGE, "活动范围"),
                (FOCUS, "切换专注"),
                (FULLSCREEN, "全屏免打扰"),
                (SILENT, "切换静音"),
                (WEATHER, "虚拟天气"),
                (VISIBLE, "可见数量"),
                (BACKUP, "导出备份"),
                (STATUS, "返回状态"),
                (PAUSE, "暂停 / 恢复动画"),
                (HIDE_APP, "添加 / 移除应用"),
            ],
            Page::Journal => &[
                (STATUS, "返回状态"),
                (NEXT, "下一只宠物"),
                (OLDER, "更早"),
                (NEWER, "更新"),
            ],
            Page::House => &[
                (SLEEP, "用床睡觉"),
                (TOY, "玩玩具"),
                (KIBBLE, "使用食盆"),
                (DISPLAY, "摆放纪念品"),
                (STATUS, "返回状态"),
            ],
            Page::Dex => &[(ADOPT, "领养"), (STATUS, "返回状态")],
        };
        for (i, (id, label)) in actions.iter().enumerate() {
            let pos = if page == Page::Adopt {
                [16, 339, 144, 31]
            } else {
                [
                    16 + (i % 3) as i32 * 160,
                    256 + (i / 3) as i32 * 39,
                    148,
                    31,
                ]
            };
            let style = if page == Page::Status { BS_OWNERDRAW as u32 } else { 0 };
            child(window.0, "BUTTON", label, *id, WS_VISIBLE | WS_TABSTOP | style, pos)?;
        }
        unsafe {
            if let Some(model) = card.as_deref_mut() {
                SetWindowLongPtrW(body, GWLP_USERDATA, model as *mut status::Card as isize);
                status::layout(window.0, GetDpiForWindow(window.0));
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
            body,
            card,
            name,
            dropdown,
            species,
            text: String::new(),
        })
    }

    fn show_card(&mut self, next: status::Card) {
        if let Some(previous) = self.card.as_deref_mut() {
            if *previous != next {
                *previous = next;
                unsafe { InvalidateRect(self.body, null(), 0); }
            }
        }
    }

    fn put(&mut self, text: String) {
        if self.text != text {
            unsafe {
                SetWindowTextW(self.body, wide(&text).as_ptr());
            }
            self.text = text;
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

fn menu(owner: HWND, items: &[(usize, &str)]) -> usize {
    unsafe {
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

fn asset_root() -> io::Result<PathBuf> {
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
    painted_feedback: u8,
}

impl Animal {
    fn new(foot: (i32, i32), now: Instant) -> io::Result<Self> {
        Ok(Self {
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
            painted_feedback: 0,
        })
    }
}

struct Gesture {
    id: u64,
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

enum Effect {
    Feeding {
        id: u64,
        care: Care,
        target: i32,
        food: Layer,
        bite: u8,
        arrived: Option<Instant>,
    },
    Bath {
        id: u64,
        done: Instant,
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
) -> &'a AnimationSet {
    if !cache.contains_key(id) {
        let art = match (id, content.species.get(id)) {
            ("bloom", _) => AnimationSet::original(true),
            ("sprout" | EEVEE, _) | (_, None) => AnimationSet::original(false),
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
    eevee: Option<AnimationSet>,
    mess: BTreeMap<u64, Layer>,
    selected: Option<u64>,
    moving: bool,
    drag: Option<Drag>,
    gesture: Option<Gesture>,
    effect: Option<Effect>,
    quit: bool,
    draws: u64,
    smoke: Option<Smoke>,
    journal_page: usize,
    foreground: (HWND, Option<String>),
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
        let eevee = match AnimationSet::load(eevee_dir) {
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
            eevee,
            mess: BTreeMap::new(),
            moving: false,
            drag: None,
            gesture: None,
            effect: None,
            quit: false,
            draws: 0,
            journal_page: 0,
            foreground: (null_mut(), None),
        };
        if app.session.world.pets.is_empty() {
            app.page(Page::Adopt)?;
        }
        Ok(app)
    }

    fn page(&mut self, page: Page) -> io::Result<()> {
        self.panel = Some(Panel::new(page, &self.session, self.eevee.is_some())?);
        self.update_panel(Instant::now());
        Ok(())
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
                            (SETTINGS, "设置"),
                            (JOURNAL, "日记"),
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
        if let Err(reason) = result {
            self.session.notice = reason;
            if self.panel.is_none() {
                self.page(Page::Status)?;
            }
        }
        Ok(())
    }

    fn issue(&mut self, command: usize) -> Result<(), String> {
        let sys = |e: io::Error| e.to_string();
        match command {
            0 => {}
            STATUS => self.page(Page::Status).map_err(sys)?,
            SETTINGS => self.page(Page::Settings).map_err(sys)?,
            JOURNAL => self.page(Page::Journal).map_err(sys)?,
            HOUSE => self.page(Page::House).map_err(sys)?,
            DEX => self.page(Page::Dex).map_err(sys)?,
            ADOPT => self.page(Page::Adopt).map_err(sys)?,
            CONFIRM => {
                let Some(panel) = self.panel.as_ref().filter(|p| p.page == Page::Adopt) else {
                    return Ok(());
                };
                let (name, species) = panel.adoption().ok_or("请选择一种宠物。")?;
                self.selected = Some(
                    self.session
                        .change(|world, content| world.adopt(&name, &species, content))?,
                );
                self.panel = None;
                self.session.notice.clear();
            }
            IMITATE_EEVEE => {
                let id = self.selection()?;
                let now = Instant::now();
                self.session.imitate_eevee(id, self.eevee.is_some(), now)?;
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
            FEED => self.start_care(Care::FeedBerry)?,
            KIBBLE => self.start_care(Care::FeedKibble)?,
            BATH => self.start_care(Care::Bath)?,
            SLEEP => self.start_care(Care::Sleep)?,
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
                if let Some(trip) = self.session.world.trip.as_ref() {
                    if !self.selected.is_some_and(|id| trip.party.contains(&id)) {
                        self.selected = trip.party.first().copied();
                    }
                    self.journal_page = 0;
                    self.page(Page::Journal).map_err(sys)?;
                } else if self.session.world.packed.is_some() {
                    self.session.notice = self.session.change(World::toggle_pack)?;
                } else {
                    let owner = self.panel.as_ref().map_or(self.controller.0, |p| p.window.0);
                    let route = match menu(owner, &[(1, "草地小径 · 30 分钟 · 种子或圆石"), (2, "林间浅溪 · 40 分钟 · 溪水玻璃石")]) {
                        1 => Route::Meadow, 2 => Route::Creek, _ => return Ok(()),
                    };
                    self.session.notice = self.session.change(|w,c| {
                        w.toggle_pack(c)?;
                        w.planned_route = route;
                        Ok(format!("已为{}装好一枚树果，宠物会在状态合适时出发。", route.name()))
                    })?;
                }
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
                if self.session.world.pets.is_empty() {
                    self.page(Page::Adopt).map_err(sys)?;
                }
            }
            DISPLAY => self.session.change(|world, _| {
                let available: Vec<_> = ["pebble","seed","river_glass"].into_iter()
                    .filter(|item| world.quantity(item)>0).collect();
                if available.is_empty() {
                    return Err("旅行带回纪念物后，就能摆在小屋里。".into());
                }
                let next = world.display_case.as_ref().and_then(|key|
                    available.iter().position(|&item| item == key)).map_or(0, |i| i+1);
                world.display_case = available.get(next).map(|item| item.to_string());
                Ok(())
            })?,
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
                        _ => 80,
                    }
                })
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
                let entries = self
                    .session
                    .world
                    .diary
                    .iter()
                    .filter(|e| self.selected.is_none_or(|id| e.pet == id))
                    .count();
                if (self.journal_page + 1) * 12 < entries {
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
                let animal = self.animals.get_mut(&id).unwrap();
                animal.feedback = Instant::now() + Duration::from_millis(400);
                if self.moving {
                    let (x, y) = cursor_position();
                    self.drag = Some(Drag {
                        id,
                        before: animal.foot,
                        offset: (animal.foot.0 - x, animal.foot.1 - y),
                    });
                    self.gesture = None;
                    unsafe {
                        SetCapture(window);
                    }
                } else {
                    self.gesture = Some(Gesture {
                        id,
                        last: detail as i16 as i32,
                        direction: 0,
                        turns: 0,
                        sent: false,
                    });
                }
            }
            WM_MOUSEMOVE => {
                if let Some(g) = self.gesture.as_mut().filter(|g| g.id == id && !g.sent) {
                    if unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } >= 0 {
                        self.gesture = None;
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
                self.gesture = None;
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
            }
            animal.home = animal.foot.0;
            animal.target = None;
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

    fn start_care(&mut self, care: Care) -> Result<(), String> {
        let id = self.selection()?;
        if self.effect.is_some() {
            return Err("正在照顾宠物。可以先取消当前操作。".into());
        }
        self.session
            .world
            .arrival(id, care, &self.session.content)?;
        let now = Instant::now();
        match care {
            Care::FeedKibble | Care::FeedBerry
                if self.panel.as_ref().is_none_or(|p| p.page != Page::House) =>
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
                let mut food = Layer::new((x - props::SIZE / 2, y - props::SIZE)).map_err(|e| e.to_string())?;
                let prop = if matches!(care, Care::FeedBerry) { Prop::Berry } else { Prop::Bowl };
                food.submit(props::SIZE, props::SIZE, &props::pixels(prop, 0), None)
                    .map_err(|e| e.to_string())?;
                food.show(true).map_err(|e| e.to_string())?;
                self.effect = Some(Effect::Feeding {
                    id,
                    care,
                    target: x,
                    food,
                    bite: 0,
                    arrived: None,
                });
                self.session.notice = if matches!(care, Care::FeedBerry) { "树果放好了，等它走过来。" } else { "口粮盛好了，等它到食盆旁。" }.into();
            }
            Care::Bath => {
                self.effect = Some(Effect::Bath {
                    id,
                    done: now + bath::DURATION,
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

    fn advance_effect(&mut self, now: Instant) -> io::Result<()> {
        let done = match &mut self.effect {
            Some(Effect::Bath { id, done }) if now >= *done => Some((*id, Care::Bath)),
            Some(Effect::Feeding {
                id,
                care,
                target,
                arrived,
                food, bite,
            }) => {
                if let Some(time) = *arrived {
                    let elapsed = now.saturating_duration_since(time);
                    let next_bite = (elapsed.as_millis() / 400).min(2) as u8;
                    if next_bite != *bite && elapsed < Duration::from_millis(1200) {
                        let prop = if matches!(care, Care::FeedBerry) { Prop::Berry } else { Prop::Bowl };
                        food.submit(props::SIZE, props::SIZE, &props::pixels(prop, next_bite), None)?;
                        *bite = next_bite;
                    }
                    if elapsed >= Duration::from_millis(1200) {
                        Some((*id, *care))
                    } else {
                        None
                    }
                } else {
                    if self
                        .animals
                        .get(id)
                        .is_some_and(|a| (a.foot.0 - *target).abs() <= 12)
                    {
                        *arrived = Some(now);
                    }
                    None
                }
            }
            _ => None,
        };
        if let Some((id, care)) = done {
            self.effect = None;
            self.session.notice = self
                .session
                .change(|world, content| world.care(id, care, content))
                .err()
                .unwrap_or_default();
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
            (BATH, "洗澡"),
            (CANCEL, "取消照顾"),
            (CLEAN, "打扫"),
            (HIDE, "隐藏"),
        ];
        if self
            .session
            .world
            .pet(id)
            .is_ok_and(|pet| pet.species == DITTO)
        {
            let appearance = if self.session.is_imitating(id, now) {
                (RESTORE_FORM, "恢复原形")
            } else if self.eevee.is_some() {
                (IMITATE_EEVEE, "变成伊布")
            } else {
                (0, "变成伊布（缺少可用的伊布动画）")
            };
            items.insert(1, appearance);
        }
        items
    }

    fn update_panel(&mut self, now: Instant) {
        let world = &self.session.world;
        let pet = self.selected.and_then(|id| world.pet(id).ok());
        let settings = &self.session.settings;
        if let Some(tray) = self.tray.as_mut() {
            let status = if let Some(trip) = &world.trip {
                trip.stage_name(world.cursor)
            } else if settings.hidden || settings.focus || settings.visible_pets == 0 {
                "已隐藏"
            } else if let Some(pet) = pet {
                pet.activity.label()
            } else {
                "等待领养"
            };
            tray.tip(&format!("{TITLE} · {status}"));
        }
        let Some(panel) = self.panel.as_mut() else {
            return;
        };
        let page = match panel.page {
            Page::Adopt => "给新朋友起个名字。确认后，它会在桌面出现。".to_owned(),
            Page::Status => match pet {
                Some(pet) => {
                    let journey = world.trip.as_ref().filter(|trip| trip.party.contains(&pet.id));
                    let action = if let Some(trip) = journey { trip.stage_name(world.cursor) } else {
                        match self.effect.as_ref().filter(|effect| effect.id() == pet.id) {
                            Some(Effect::Feeding { arrived: Some(_), .. }) => "进食",
                            Some(Effect::Feeding { .. }) => "走向食物",
                            Some(Effect::Bath { .. }) => "洗澡",
                            None => pet.activity.label(),
                        }
                    };
                    let imitating = self.session.is_imitating(pet.id, now);
                    let species = self.session.content.species.get(&pet.species);
                    let appearance = if imitating { " · 正在模仿伊布" }
                        else if species.is_none() || pet.species == EEVEE && self.eevee.is_none() { " · 暂用露芽外观" }
                        else { "" };
                    let key = if imitating { EEVEE } else { &pet.species };
                    let assets = self.eevee.as_ref().filter(|_| key == EEVEE).unwrap_or_else(||
                        species_art(&mut self.images, key, &self.session.content,
                            &self.session.store.root, &mut self.session.asset_notices));
                    let stats = &pet.stats;
                    let card = status::Card {
                        name: pet.name.clone(),
                        species: species.map_or("宠物", |s| &s.name).to_string(),
                        action: journey.map_or_else(||format!("{action}{appearance}"), |t|
                            format!("{} · {} · 约 {} 分钟回家", t.destination.name(), action, (t.returns-world.cursor+59)/60)),
                        journey: journey.map(|t| (t.destination,t.rainy,((world.cursor-t.departed)*100/(t.returns-t.departed)).clamp(0,100) as i32)),
                        history: format!("健康 {:.0}     亲密 {}     成长 {}", stats.health, pet.bond, pet.experience),
                        vitals: [stats.satiety, stats.energy, stats.cleanliness, stats.mood].map(|v| v.round() as i32),
                        response: journey.map_or_else(|| if self.session.notice.is_empty() { &pet.response } else { &self.session.notice }.clone(), |t| t.latest_note(world.cursor, &pet.name, &self.session.content)),
                        supplies: format!("树果 {}    ·    待清扫 {}    ·    行囊 {}", world.quantity("berry"), world.mess.len(),
                            if world.packed.is_some() { "已准备" } else { "空" }),
                        portrait: Some(assets.frame(Pose::Idle, 0, 0).into()),
                    };
                    let summary = format!("{} · {}\r\n{}\r\n{}\r\n{}\r\n{}",card.name,card.action,
                        stats.status_lines(),card.history,card.response,card.supplies);
                    status::actions(panel.window.0, world.packed.is_some(), world.trip.is_some(), self.effect.is_some(), world.pets.len());
                    panel.show_card(card);
                    summary
                }
                None => {
                    status::actions(panel.window.0, false, false, false, 0);
                    let message = "从「领养」开始，给第一只宠物起个名字。";
                    panel.show_card(status::Card { name: "等待领养".into(), response: message.into(), ..Default::default() });
                    message.into()
                }
            },
            Page::Settings => {
                let on = |b| if b { "开" } else { "关" };
                format!("画面尺寸 {} 倍    活动范围 {} px\r\n专注 {}    全屏免打扰 {}\r\n静音 {}    虚拟天气 {}\r\n桌面最多显示 {} 只    暂停动画 {}\r\n应用免打扰名单 · {}\r\n\r\n个人数据目录\r\n{}",
                    settings.scale, settings.range, on(settings.focus), on(settings.hide_fullscreen), on(settings.silent),
                    on(settings.weather), settings.visible_pets, on(settings.paused), settings.hidden_apps.join("、"), self.session.store.root.display())
            }
            Page::Journal => {
                let mut text = world.diary.iter().rev().filter(|e| self.selected.is_none_or(|id| id == e.pet))
                    .skip(self.journal_page * 12).take(12).map(|entry| {
                        let date = format!("{} {:02}:{:02}", date_utc(entry.at), entry.at / 3600 % 24, entry.at / 60 % 60);
                        let count = if entry.count > 1 { format!(" ×{}", entry.count) } else { String::new() };
                        let card = entry.postcard.as_ref().map_or_else(String::new, |s| format!("\r\n  明信片 · {s}"));
                        format!("{date} · {}\r\n{}{count}{card}", entry.place, entry.text)
                    }).collect::<Vec<_>>().join("\r\n\r\n");
                if self.journal_page == 0 {
                    if let Some(t) = world.trip.as_ref().filter(|t| self.selected.is_some_and(|id| t.party.contains(&id))) {
                        text = format!("旅途手记 · {}  /  {}\r\n{} · 距回家约 {} 分钟\r\n\r\n{text}", t.destination.name(),
                            if t.rainy { "阵雨" } else { "晴" }, t.stage_name(world.cursor), (t.returns-world.cursor+59)/60);
                    }
                }
                if text.is_empty() { text = "还没有日记。".into(); }
                text
            }
            Page::House => format!("{}的小屋\r\n\r\n{}\r\n{}\r\n展示柜 · {}",
                pet.map_or("宠物", |p| p.name.as_str()),
                self.session.content.furniture["bed"], self.session.content.furniture["bowl"],
                world.display_case.as_ref().and_then(|key| self.session.content.items.get(key)).map_or("空", |item| item.name.as_str())),
            Page::Dex => self.session.content.species.iter().map(|(id, species)| {
                let sighting = world.dex.get(id);
                let status = match sighting {
                    Some(e) if e.evolved => "已进化",
                    Some(e) if e.adopted => "已领养",
                    Some(_) => "见过",
                    None => "未发现",
                };
                format!("{}  ·  {}{}\r\n{}\r\n", species.name, status,
                    sighting.map_or_else(String::new, |e| format!("  {}", date_utc(e.first_seen))), species.source)
            }).collect::<Vec<_>>().join("\r\n"),
        };
        let mut display = if self.session.notice.is_empty() {
            page
        } else {
            format!("{}\r\n\r\n{page}", self.session.notice)
        };
        if panel.page == Page::Settings && !self.session.asset_notices.is_empty() {
            display.push_str("\r\n\r\n");
            display.push_str(&self.session.asset_notices.join("\r\n"));
        }
        panel.put(display);
    }

    fn sync_animals(&mut self, now: Instant) -> io::Result<()> {
        let foot = self.first_foot();
        let settings = &self.session.settings;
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
                .filter(|(i, _)| *i < settings.visible_pets)
            {
                if let std::collections::btree_map::Entry::Vacant(entry) =
                    self.animals.entry(pet.id)
                {
                    let placed =
                        constrain((foot.0 - (i as i32 * 110), foot.1), work_area(foot).work);
                    entry.insert(Animal::new(placed, now)?);
                }
            }
        }
        let world = &self.session.world;
        for (i, pet) in world.pets.iter().enumerate() {
            let area = work_area(self.animals.get(&pet.id).map_or(foot, |a| a.foot));
            let hide = settings.hidden
                || settings.focus
                || i >= settings.visible_pets
                || world.away(pet.id)
                || self.smoke == Some(Smoke::Hidden)
                || hide_app
                || (self.smoke.is_none() && settings.hide_fullscreen && screen_fullscreen(area));
            let Some(animal) = self.animals.get_mut(&pet.id) else {
                continue;
            };
            if hide {
                if animal.visible {
                    animal.layer.show(false)?;
                    animal.visible = false;
                }
                continue;
            }
            let appearance = if self.session.is_imitating(pet.id, now) {
                EEVEE
            } else {
                &pet.species
            };
            let assets = self.eevee.as_ref().filter(|_| appearance == EEVEE).unwrap_or_else(||
                species_art(&mut self.images, appearance, &self.session.content,
                    &self.session.store.root, &mut self.session.asset_notices));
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
                (_, Some(Effect::Feeding { .. })) => Pose::Walk,
                (_, Some(Effect::Bath { .. })) => Pose::Idle,
                _ => pet.activity.pose(),
            };
            let dragging = self.drag.as_ref().filter(|d| d.id == pet.id);
            if dragging.is_some() {
                pose = Pose::Idle;
            }
            let scale = if area.dpi >= 144 {
                (settings.scale + 1).min(4)
            } else {
                settings.scale
            };
            let bath_tick = match effect {
                Some(Effect::Bath { done, .. }) => Some(bath::tick(done.saturating_duration_since(now))),
                _ => None,
            };
            let lit = bath_tick.map_or(u8::from(now < animal.feedback), |tick| 2 + tick);
            let direction = if bath_tick.is_some() { 0 } else { animal.direction };
            let appearance_changed = animal.appearance != appearance;
            let change = animal.pose != pose
                || appearance_changed
                || animal.size != scale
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
                if animal.pose != pose || appearance_changed {
                    animal.frame = 0;
                } else if frame_due {
                    animal.frame = (animal.frame + 1) % count;
                }
                let frame = assets.frame(pose, direction, animal.frame);
                let point = frame.position(animal.foot, scale, work);
                let bathing = bath_tick.map(|tick| bath::render(frame, tick));
                let point = bath::window_origin(point, scale, bathing.is_some());
                let drawn = bathing.as_ref().unwrap_or(frame);
                let pixels = drawn.draw(scale, lit == 1);
                animal.layer.submit(drawn.width * scale, drawn.height * scale, &pixels, Some(point))?;
                self.draws += 1;
                animal.top_left = point;
                if frame_due || animal.pose != pose || appearance_changed || !animal.visible {
                    animal.next_frame = now + Duration::from_millis(u64::from(frame.millis));
                }
                animal.pose = pose;
                animal.size = scale;
                if appearance_changed {
                    appearance.clone_into(&mut animal.appearance);
                }
                animal.painted_feedback = lit;
            } else {
                let frame = assets.frame(pose, direction, animal.frame);
                let point = frame.position(animal.foot, scale, work);
                let point = bath::window_origin(point, scale, bath_tick.is_some());
                if point != animal.top_left {
                    animal.layer.relocate(point.0, point.1)?;
                    animal.top_left = point;
                }
            }
            if !animal.visible {
                animal.layer.show(true)?;
                animal.visible = true;
            }
        }
        if let Some(effect) = self.effect.as_ref() {
            if !self.animals.get(&effect.id()).is_some_and(|a| a.visible) {
                self.effect = None;
                self.session.notice = "宠物隐藏后，当前照顾已取消。".into();
            }
        }
        let show_mess = self.smoke.is_none() && self.animals.values().any(|a| a.visible);
        self.mess
            .retain(|id, _| show_mess && self.session.world.mess.contains(id));
        if show_mess {
            let area = work_area(foot).work;
            for (index, id) in self.session.world.mess.iter().enumerate() {
                let (x, y) = constrain((foot.0 - 120 - index as i32 * (props::SIZE + 4), area.bottom - props::SIZE), area);
                match self.mess.entry(*id) {
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        let mut mess = Layer::new((x, y))?;
                        mess.submit(props::SIZE, props::SIZE, &props::pixels(Prop::Dropping, 0), None)?;
                        mess.show(true)?;
                        entry.insert(mess);
                    }
                    std::collections::btree_map::Entry::Occupied(entry) => {
                        entry.get().relocate(x, y)?
                    }
                }
            }
        }
        Ok(())
    }

    fn motion(&mut self, now: Instant) -> io::Result<()> {
        if self.moving && unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE)) } < 0 {
            self.finish_drag(true)?;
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
        for (id, animal) in &mut self.animals {
            if self.drag.as_ref().is_some_and(|d| d.id == *id)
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
            if !animal.visible && self.smoke != Some(Smoke::Walk) {
                continue;
            }
            animal.foot.1 = (animal.foot.1 + 12).min(area.bottom - 2);
            let feed = self.effect.as_ref().filter(|e| e.id() == *id);
            let step = match feed {
                Some(Effect::Feeding {
                    target,
                    arrived: None,
                    ..
                }) => *target - animal.foot.0,
                Some(_) => 0,
                None if self.smoke == Some(Smoke::Walk)
                    || self.smoke.is_none()
                        && !self.session.settings.paused
                        && self
                            .session
                            .world
                            .pet(*id)
                            .is_ok_and(|p| p.activity == Activity::Walk) =>
                {
                    let range = self.session.settings.range;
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
                if animal.direction != direction {
                    animal.direction = direction;
                    animal.next_frame = now;
                }
                animal.foot.0 += step.clamp(-4, 4);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            for _ in 0..(right - left + 3) / 4 {
                app.motion(now)?;
            }
            assert_eq!(app.animals[&id].foot.0, endpoint, "walk the full return leg");
        }
        app.session.settings.range = old_range;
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
        // Opening the profile must also load the portrait of an off-screen pet.
        app.images.clear();
        app.command(STATUS)?;
        let panel = app.panel.as_ref().unwrap();
        let card = panel.card.as_deref().unwrap();
        assert_eq!(card.name, app.session.world.pet(id).unwrap().name);
        assert!(card.portrait.is_some());
        for &(command, _) in status::ACTIONS {
            assert!(!unsafe { GetDlgItem(panel.window.0, command as i32) }.is_null());
        }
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
        assert_eq!(app.session.world.pet(id).unwrap().stats.cleanliness, cleanliness);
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
        ditto_play_flow()?;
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

    fn ditto_play_flow() -> io::Result<()> {
        use crate::regression::{install_ditto_fixture, write_animation_fixture, Temp};

        let temp = Temp::new();
        let eevee_dir = temp.0.join(EEVEE);
        write_animation_fixture(&eevee_dir, true)?;
        install_ditto_fixture(&temp.0)?;
        let controller = control_window(TITLE, WS_OVERLAPPED, 1, 1)?;
        let session = Session::open(Store::open(&temp.0)?)?;
        let mut app = App::start(controller, session, Some(Smoke::Static), &eevee_dir)?;
        let eevee = adopt_from_panel(&mut app, EEVEE, "毛毛")?;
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
        assert_eq!(app.pet_menu_items(ditto, Instant::now())[1].0, 0);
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

fn date_utc(timestamp: i64) -> String {
    use windows_sys::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::FileTimeToSystemTime,
    };
    let ticks = (timestamp.max(0) as u64 + 11_644_473_600) * 10_000_000;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut date: SYSTEMTIME = unsafe { std::mem::zeroed() };
    if unsafe { FileTimeToSystemTime(&file, &mut date) } != 0 {
        format!("{:04}-{:02}-{:02} UTC", date.wYear, date.wMonth, date.wDay)
    } else {
        timestamp.to_string()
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
        let species = if AnimationSet::load(&eevee_dir).is_ok() {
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
                    app.effect.as_ref().map(Effect::id),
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
                    app.effect.as_ref().map(Effect::id),
                )?;
            }
            app.update_panel(now);
            next_life = now + Duration::from_secs(1);
        }
        if app.session.expire_imitations(now) {
            app.update_panel(now);
            next_window = now;
        }
        let animated_movement = smoke.is_some_and(|s| s.0 == Smoke::Walk)
            || smoke.is_none()
                && !app.session.settings.paused
                && app.animals.iter().any(|(id, sprite)| {
                    sprite.visible
                        && app
                            .session
                            .world
                            .pet(*id)
                            .is_ok_and(|p| p.activity == Activity::Walk)
                });
        let pointer_active =
            app.drag.is_some() || app.moving || app.effect.is_some() || animated_movement;
        if pointer_active && !last_pointer_active {
            next_motion = now;
        }
        last_pointer_active = pointer_active;
        let moved = now >= next_motion && (pointer_active || now >= next_window);
        if moved {
            app.motion(now)?;
            next_motion = now + Duration::from_millis(33);
        }
        app.advance_effect(now)?;
        let frame = app
            .animals
            .values()
            .filter(|a| a.visible)
            .flat_map(|a| [a.next_frame, a.feedback])
            .filter(|d| *d > now)
            .min();
        let needs_frame = app.animals.values().any(|a| {
            a.visible
                && (matches!(a.painted_feedback, 1) && a.feedback <= now
                    || a.next_frame <= now
                        && smoke.is_none_or(|s| s.0 != Smoke::Static)
                        && (!app.session.settings.paused || app.effect.is_some()))
        });
        if moved || now >= next_window || needs_frame {
            app.sync_animals(now)?;
            next_window = now + Duration::from_millis(300);
        }
        if now >= next_save && smoke.is_none() {
            app.session.store.save(&app.session.world)?;
            next_save = now + Duration::from_secs(75);
        }
        let mut deadline = next_window.min(next_life);
        if smoke.is_none() {
            deadline = deadline.min(next_save);
        }
        if let Some(frame) = frame {
            deadline = deadline.min(frame);
        }
        if let Some(appearance) = app.session.next_appearance_change() {
            deadline = deadline.min(appearance);
        }
        if pointer_active {
            deadline = deadline.min(next_motion);
        }
        if let Some(end) = end {
            deadline = deadline.min(end);
        }
        if !pump(
            deadline
                .saturating_duration_since(Instant::now())
                .as_millis()
                .clamp(1, 1000) as u32,
        )? {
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
