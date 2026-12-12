use crate::sprite::{highlight, AnimationSet, Frames, Pose};
use std::ptr::{null, null_mut};
use std::{
    env, fs, io,
    path::Path,
    process,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM},
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, StationsAndDesktops::*},
    UI::HiDpi::{SetProcessDpiAwareness, PROCESS_PER_MONITOR_DPI_AWARE},
    UI::WindowsAndMessaging::*,
};

const FRAME_MS: u64 = 250;
const TEST_TIME: Duration = Duration::from_secs(10);
const INTERACTION_TIME: Duration = Duration::from_secs(90);
const FEEDBACK_TIME: Duration = Duration::from_millis(400);

pub(crate) fn checked(ok: bool) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

// The test desktop is bound to this thread. It is never switched onto the user's display.
pub(crate) struct TestDesktop {
    old: HDESK,
    new: HDESK,
}
impl TestDesktop {
    pub fn enter() -> io::Result<Self> {
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        let name: Vec<_> = format!("PokeLifeProbe-{}\0", process::id())
            .encode_utf16()
            .collect();
        unsafe {
            let old = GetThreadDesktop(GetCurrentThreadId());
            checked(!old.is_null())?;
            let new = CreateDesktopW(
                name.as_ptr(),
                null(),
                null(),
                0,
                DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS,
                null(),
            );
            checked(!new.is_null())?;
            if let Err(e) = checked(SetThreadDesktop(new) != 0) {
                CloseDesktop(new);
                return Err(e);
            }
            Ok(Self { old, new })
        }
    }
}
impl Drop for TestDesktop {
    fn drop(&mut self) {
        unsafe {
            SetThreadDesktop(self.old);
            CloseDesktop(self.new);
        }
    }
}

#[derive(Default)]
pub(crate) struct Layer {
    pub hwnd: HWND,
    bitmap: Option<Bitmap>,
}

unsafe extern "system" fn pet_window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_LBUTTONDOWN => {
            // Only hit pixels reach this window. Store a count, never a Rust pointer.
            let clicks = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, clicks.wrapping_add(1));
            crate::native::post_input(hwnd, msg, l);
            0
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSEMOVE | WM_CAPTURECHANGED | WM_CANCELMODE => {
            crate::native::post_input(hwnd, msg, l);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

impl Layer {
    pub fn new(position: (i32, i32)) -> io::Result<Self> {
        let mut layer = Layer::default();
        unsafe {
            let class: Vec<_> = "PokeLifePet\0".encode_utf16().collect();
            let instance = GetModuleHandleW(null());
            checked(!instance.is_null())?;
            let wc = WNDCLASSW {
                lpfnWndProc: Some(pet_window),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                ..std::mem::zeroed()
            };
            if RegisterClassW(&wc) == 0
                && windows_sys::Win32::Foundation::GetLastError()
                    != windows_sys::Win32::Foundation::ERROR_CLASS_ALREADY_EXISTS
            {
                return Err(io::Error::last_os_error());
            }
            layer.hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                class.as_ptr(),
                null(),
                WS_POPUP,
                position.0,
                position.1,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            checked(!layer.hwnd.is_null())?;
        }
        Ok(layer)
    }

    pub fn set_topmost(&self, enabled: bool) -> io::Result<()> {
        unsafe {
            let current = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
            if current != enabled {
                let z = if enabled {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                };
                checked(
                    SetWindowPos(
                        self.hwnd,
                        z,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                    ) != 0,
                )?;
            }
        }
        Ok(())
    }

    pub fn show(&self, visible: bool) -> io::Result<()> {
        unsafe {
            checked(
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOZORDER
                        | SWP_NOACTIVATE
                        | SWP_NOMOVE
                        | SWP_NOSIZE
                        | if visible {
                            SWP_SHOWWINDOW
                        } else {
                            SWP_HIDEWINDOW
                        },
                ) != 0,
            )
        }
    }

    pub fn relocate(&self, x: i32, y: i32) -> io::Result<()> {
        unsafe {
            checked(
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    x,
                    y,
                    0,
                    0,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE,
                ) != 0,
            )
        }
    }

    fn paint(&mut self, frames: &Frames, i: usize, feedback: bool) -> io::Result<()> {
        let n = frames.frame_bytes();
        let frame = frames
            .bytes
            .chunks_exact(n)
            .nth(i)
            .expect("valid frame index");
        if feedback {
            let mut copy = frame.to_vec();
            highlight(&mut copy);
            self.submit(frames.width, frames.height, &copy, None)
        } else {
            self.submit(frames.width, frames.height, frame, None)
        }
    }

    // GDI writes RGB only. Reserve black for transparent, click-through space.
    pub fn draw_overlay(
        &mut self,
        size: (i32, i32),
        position: (i32, i32),
        draw: impl FnOnce(HDC),
    ) -> io::Result<()> {
        let (width, height) = size;
        let bitmap = self.surface(width, height)?;
        unsafe {
            checked(PatBlt(bitmap.dc, 0, 0, width, height, BLACKNESS) != 0)?;
            draw(bitmap.dc);
            GdiFlush();
            let pixels = std::slice::from_raw_parts_mut(bitmap.bits, (width * height * 4) as usize);
            for pixel in pixels.chunks_exact_mut(4) {
                pixel[3] = if pixel[..3] == [0, 0, 0] { 0 } else { 255 };
            }
        }
        self.present(Some(position))
    }

    fn surface(&mut self, width: i32, height: i32) -> io::Result<&mut Bitmap> {
        if self
            .bitmap
            .as_ref()
            .is_none_or(|b| b.size != (width, height))
        {
            self.bitmap = Some(Bitmap::new(width, height)?);
        }
        Ok(self.bitmap.as_mut().unwrap())
    }

    pub fn submit(
        &mut self,
        width: i32,
        height: i32,
        frame: &[u8],
        position: Option<(i32, i32)>,
    ) -> io::Result<()> {
        assert_eq!(frame.len(), (width * height * 4) as usize);
        let bitmap = self.surface(width, height)?;
        unsafe {
            std::ptr::copy_nonoverlapping(frame.as_ptr(), bitmap.bits, frame.len());
        }
        self.present(position)
    }

    fn present(&self, position: Option<(i32, i32)>) -> io::Result<()> {
        let bitmap = self.bitmap.as_ref().unwrap();
        let (width, height) = bitmap.size;
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let size = SIZE {
            cx: width,
            cy: height,
        };
        let origin = POINT { x: 0, y: 0 };
        let position = position.map(|(x, y)| POINT { x, y });
        unsafe {
            checked(
                UpdateLayeredWindow(
                    self.hwnd,
                    null_mut(),
                    position.as_ref().map_or(null(), std::ptr::from_ref),
                    &size,
                    bitmap.dc,
                    &origin,
                    0,
                    &blend,
                    ULW_ALPHA,
                ) != 0,
            )
        }
    }
}
impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_null() && IsWindow(self.hwnd) != 0 {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

#[derive(Default)]
struct Bitmap {
    size: (i32, i32),
    dc: HDC,
    handle: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
}

impl Bitmap {
    fn new(width: i32, height: i32) -> io::Result<Self> {
        let mut bitmap = Self {
            size: (width, height),
            ..Self::default()
        };
        unsafe {
            bitmap.dc = CreateCompatibleDC(null_mut());
            checked(!bitmap.dc.is_null())?;
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bits = null_mut();
            bitmap.handle =
                CreateDIBSection(bitmap.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            checked(!bitmap.handle.is_null() && !bits.is_null())?;
            bitmap.previous = SelectObject(bitmap.dc, bitmap.handle);
            checked(!bitmap.previous.is_null())?;
            bitmap.bits = bits.cast();
        }
        Ok(bitmap)
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            if !self.previous.is_null() {
                SelectObject(self.dc, self.previous);
            }
            if !self.handle.is_null() {
                DeleteObject(self.handle);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
        }
    }
}
pub(crate) fn run() -> io::Result<()> {
    let mut args = env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "--isolated".to_owned());
    let usage = || {
        io::Error::other(
            "use --isolated, --static, --preview, --interact [X Y] or --actions [2|3|4]",
        )
    };
    if mode == "--actions" {
        let scale = args
            .next()
            .map_or(Ok(3), |value| value.parse::<i32>())
            .map_err(|_| usage())?;
        if !(2..=4).contains(&scale) || args.next().is_some() {
            return Err(usage());
        }
        return show_actions(scale);
    }
    let position = match (mode.as_str(), args.next(), args.next(), args.next()) {
        ("--interact", Some(x), Some(y), None) => (
            x.parse().map_err(|_| usage())?,
            y.parse().map_err(|_| usage())?,
        ),
        ("--interact" | "--preview" | "--static" | "--isolated", None, None, None) => (120, 120),
        _ => return Err(usage()),
    };
    let frames = Frames::parse(&fs::read(Path::new("private_assets/idle.bgra"))?)?;
    let visible = mode == "--preview" || mode == "--interact";
    let _desktop = if visible {
        // Desktop coordinates (including negative ones) map to physical pixels.
        let result = unsafe { SetProcessDpiAwareness(PROCESS_PER_MONITOR_DPI_AWARE) };
        if result < 0 && result != windows_sys::Win32::Foundation::E_ACCESSDENIED {
            return Err(io::Error::other(format!(
                "set DPI awareness: HRESULT {result:#x}"
            )));
        }
        None
    } else {
        Some(TestDesktop::enter()?)
    };
    let mut layer = Layer::new(position)?;
    layer.paint(&frames, 0, false)?;
    // Show the pet without activating even if the launcher hides the console.
    layer.show(true)?;
    let start = Instant::now();
    let mut draws = 1;
    let mut index = 0;
    let mut next = start + Duration::from_millis(FRAME_MS);
    let end = start
        + if mode == "--interact" {
            INTERACTION_TIME
        } else {
            TEST_TIME
        };
    let mut clicks = 0;
    let mut feedback_until = start;
    let mut was_lit = false;
    loop {
        let now = Instant::now();
        if now >= end {
            break;
        }
        if visible {
            let received = unsafe { GetWindowLongPtrW(layer.hwnd, GWLP_USERDATA) };
            if received != clicks {
                clicks = received;
                feedback_until = now + FEEDBACK_TIME;
            }
        }
        let lit = now < feedback_until;
        let advance = mode != "--static" && now >= next;
        if advance {
            index = (index + 1) % (frames.bytes.len() / frames.frame_bytes());
            next = now + Duration::from_millis(FRAME_MS);
        }
        if advance || lit != was_lit {
            layer.paint(&frames, index, lit)?;
            was_lit = lit;
            draws += 1;
        }
        let mut deadline = if mode == "--static" {
            end
        } else {
            next.min(end)
        };
        if lit {
            deadline = deadline.min(feedback_until);
        }
        let millis = deadline
            .saturating_duration_since(Instant::now())
            .as_millis() as u32;
        // Wake only for input or a frame deadline. No spinning while the frame stays still.
        if !pump(millis)? || unsafe { IsWindow(layer.hwnd) } == 0 {
            break;
        }
    }
    println!(
        "mode={mode} frames_presented={draws} elapsed_ms={} body_clicks={clicks}",
        start.elapsed().as_millis()
    );
    Ok(())
}

pub(crate) fn pump(millis: u32) -> io::Result<bool> {
    unsafe {
        let wait = MsgWaitForMultipleObjectsEx(0, null(), millis, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        if wait == windows_sys::Win32::Foundation::WAIT_FAILED {
            return Err(io::Error::last_os_error());
        }
        let mut msg: MSG = std::mem::zeroed();
        for _ in 0..128 {
            if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                break;
            }
            if msg.message == WM_QUIT {
                return Ok(false);
            }
            if crate::native::status_tab(&msg) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(true)
}

fn show_actions(scale: i32) -> io::Result<()> {
    unsafe {
        SetProcessDpiAwareness(PROCESS_PER_MONITOR_DPI_AWARE);
    }
    let assets = AnimationSet::load(Path::new("private_assets/eevee"))?;
    let anchor = (400, 340);
    let mut layer = Layer::new(anchor)?;
    let start = Instant::now();
    let poses = [Pose::Idle, Pose::Walk, Pose::Sleep, Pose::Eat, Pose::Wake];
    let mut previous = None;
    let mut index = 0;
    let mut deadline = start;
    while start.elapsed().as_secs() < 30 && unsafe { IsWindow(layer.hwnd) } != 0 {
        let pose = poses[(start.elapsed().as_secs() as usize / 3) % poses.len()];
        if previous != Some(pose) || Instant::now() >= deadline {
            index = if previous == Some(pose) { index + 1 } else { 0 };
            let frame = assets.frame(pose, 6, index);
            let position = (
                anchor.0 - frame.anchor.0 * scale,
                anchor.1 - frame.anchor.1 * scale,
            );
            layer.submit(
                frame.width * scale,
                frame.height * scale,
                &frame.draw(scale, false),
                Some(position),
            )?;
            if previous.is_none() {
                layer.show(true)?;
            }
            previous = Some(pose);
            deadline = Instant::now() + Duration::from_millis(u64::from(frame.millis));
        }
        if !pump(15)? {
            break;
        }
    }
    Ok(())
}
