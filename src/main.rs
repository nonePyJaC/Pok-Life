use std::ptr::{null, null_mut};
use std::{
    env, fs, io,
    path::Path,
    process,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, SIZE},
    Graphics::Gdi::*,
    System::StationsAndDesktops::*,
    UI::WindowsAndMessaging::*,
};

const FRAME_MS: u64 = 250;
const TEST_TIME: Duration = Duration::from_secs(10);

struct Frames {
    width: i32,
    height: i32,
    bytes: Vec<u8>,
}
impl Frames {
    fn parse(data: &[u8]) -> io::Result<Self> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid PLF1 sprite");
        if data.len() < 16 || &data[..4] != b"PLF1" {
            return Err(invalid());
        }
        let field = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
        let (w, h, n) = (field(4), field(8), field(12));
        if !(1..=512).contains(&w) || !(1..=512).contains(&h) || !(1..=32).contains(&n) {
            return Err(invalid());
        }
        if data.len() != 16 + (w * h * 4 * n) as usize {
            return Err(invalid());
        }
        Ok(Self {
            width: w as i32,
            height: h as i32,
            bytes: data[16..].to_vec(),
        })
    }
    fn frame_bytes(&self) -> usize {
        (self.width * self.height * 4) as usize
    }
}

fn checked(ok: bool) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

// The test desktop is bound to this thread. It is never switched onto the user's display.
struct TestDesktop {
    old: HDESK,
    new: HDESK,
}
impl TestDesktop {
    fn enter() -> io::Result<Self> {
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
struct Layer {
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
}
impl Layer {
    fn new(frames: &Frames) -> io::Result<Self> {
        let mut layer = Layer::default();
        // The built-in STATIC class needs no registered callback. The window is non-activating.
        unsafe {
            let class: Vec<_> = "STATIC\0".encode_utf16().collect();
            layer.hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                class.as_ptr(),
                null(),
                WS_POPUP,
                120,
                120,
                frames.width,
                frames.height,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            checked(!layer.hwnd.is_null())?;
            layer.dc = CreateCompatibleDC(null_mut());
            checked(!layer.dc.is_null())?;
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = frames.width;
            info.bmiHeader.biHeight = -frames.height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bits = null_mut();
            layer.bitmap =
                CreateDIBSection(layer.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            checked(!layer.bitmap.is_null())?;
            layer.previous = SelectObject(layer.dc, layer.bitmap);
            checked(!layer.previous.is_null())?;
            layer.bits = bits.cast();
        }
        Ok(layer)
    }
    fn paint(&self, frames: &Frames, i: usize) -> io::Result<()> {
        let n = frames.frame_bytes();
        let frame = frames
            .bytes
            .chunks_exact(n)
            .nth(i)
            .expect("valid frame index");
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let size = SIZE {
            cx: frames.width,
            cy: frames.height,
        };
        let origin = POINT { x: 0, y: 0 };
        // frames and the DIB use identical checked dimensions and premultiplied BGRA.
        unsafe {
            std::ptr::copy_nonoverlapping(frame.as_ptr(), self.bits, n);
            checked(
                UpdateLayeredWindow(
                    self.hwnd,
                    null_mut(),
                    null(),
                    &size,
                    self.dc,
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
        // Restore the original selected object before deleting the temporary bitmap and DC.
        unsafe {
            if !self.previous.is_null() {
                SelectObject(self.dc, self.previous);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            if !self.hwnd.is_null() && IsWindow(self.hwnd) != 0 {
                DestroyWindow(self.hwnd);
            }
        }
    }
}
fn run() -> io::Result<()> {
    let mode = env::args()
        .nth(1)
        .unwrap_or_else(|| "--isolated".to_owned());
    if !["--isolated", "--static", "--preview"].contains(&mode.as_str()) {
        return Err(io::Error::other("use --isolated, --static, or --preview"));
    }
    let frames = Frames::parse(&fs::read(Path::new("private_assets/idle.bgra"))?)?;
    let _desktop = if mode == "--preview" {
        None
    } else {
        Some(TestDesktop::enter()?)
    };
    let layer = Layer::new(&frames)?;
    layer.paint(&frames, 0)?;
    // In isolated modes the window is visible on the test desktop only.
    unsafe {
        ShowWindow(layer.hwnd, SW_SHOWNOACTIVATE);
    }
    let start = Instant::now();
    let mut draws = 1;
    let mut index = 0;
    let mut next = start + Duration::from_millis(FRAME_MS);
    let end = start + TEST_TIME;
    loop {
        let now = Instant::now();
        if now >= end {
            break;
        }
        if mode != "--static" && now >= next {
            index = (index + 1) % (frames.bytes.len() / frames.frame_bytes());
            layer.paint(&frames, index)?;
            draws += 1;
            next = now + Duration::from_millis(FRAME_MS);
        }
        let deadline = if mode == "--static" {
            end
        } else {
            next.min(end)
        };
        let millis = deadline
            .saturating_duration_since(Instant::now())
            .as_millis() as u32;
        // Wake only for input or a frame deadline. No spinning while the frame stays still.
        unsafe {
            let wait = MsgWaitForMultipleObjectsEx(
                0,
                null(),
                millis.max(1),
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
            if wait == windows_sys::Win32::Foundation::WAIT_FAILED {
                return Err(io::Error::last_os_error());
            }
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if IsWindow(layer.hwnd) == 0 {
                break;
            }
        }
    }
    println!(
        "mode={mode} frames_presented={draws} elapsed_ms={}",
        start.elapsed().as_millis()
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("PokeLife probe: {e}");
        process::exit(1);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Vec<u8> {
        let mut b = b"PLF1".to_vec();
        for v in [1u32, 2, 2] {
            b.extend(v.to_le_bytes());
        }
        b.extend([0u8; 16]);
        b
    }
    #[test]
    fn decodes_exact_frames() {
        let f = Frames::parse(&sample()).unwrap();
        assert_eq!(f.bytes.len() / f.frame_bytes(), 2);
    }
    #[test]
    fn rejects_truncation() {
        let mut b = sample();
        b.pop();
        assert!(Frames::parse(&b).is_err());
    }
    #[test]
    fn rejects_unbounded_dimensions() {
        let mut b = sample();
        b[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Frames::parse(&b).is_err());
    }
}
