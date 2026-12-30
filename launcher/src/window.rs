//! The window of the first start: asks for the CD image, then shows how far the installation is.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, channel};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::install;

const TITLE: PCWSTR = w!("Sub Culture Enhanced");
/// At 96 dots an inch.
const SIZE: (i32, i32) = (640, 400);
const BUTTON: [i32; 4] = [200, 250, 440, 300];
const BAR: [i32; 4] = [60, 265, 580, 285];

enum Now {
    Ask,
    Work(Receiver<Result<(), String>>),
}

struct State {
    now: Now,
    note: Option<String>,
    game: PathBuf,
    done: bool,
}

pub fn error(text: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), TITLE, MB_OK | MB_ICONERROR) };
}

fn work(s: &mut State, image: PathBuf) {
    let (tell, result) = channel();
    let game = s.game.clone();
    s.note = None;
    s.now = Now::Work(result);
    std::thread::spawn(move || {
        let _ = tell.send(install::install(&image, &game));
    });
}

/// `image`: found already, no need to ask. True: the game is installed.
pub fn run(game: PathBuf, image: Option<PathBuf>, note: Option<String>) -> bool {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let me: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: me,
            hIcon: LoadIconW(Some(me), PCWSTR(1 as *const u16)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: TITLE,
            ..Default::default()
        };
        RegisterClassW(&class);
        let mut s = Box::new(State { now: Now::Ask, note, game, done: false });
        if let Some(image) = image {
            work(&mut s, image);
        }
        let dpi = GetDpiForSystem().max(96) as i32;
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut r = RECT { left: 0, top: 0, right: SIZE.0 * dpi / 96, bottom: SIZE.1 * dpi / 96 };
        let _ = AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE(0), dpi as u32);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let (x, y) = ((GetSystemMetrics(SM_CXSCREEN) - w) / 2, (GetSystemMetrics(SM_CYSCREEN) - h) / 2);
        let Ok(hwnd) = CreateWindowExW(WINDOW_EX_STYLE(0), TITLE, TITLE, style, x, y, w, h, None, None, Some(me), None) else { return false };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &raw mut *s as isize);
        DragAcceptFiles(hwnd, true);
        SetTimer(Some(hwnd), 1, 100, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        s.done
    }
}

fn ask(hwnd: HWND) -> Option<PathBuf> {
    let mut name = [0u16; 1024];
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: w!("CD image (*.cue, *.ccd, *.mds, *.iso)\0*.cue;*.ccd;*.mds;*.iso\0"),
        lpstrTitle: w!("The CD image of Sub Culture"),
        lpstrFile: PWSTR(name.as_mut_ptr()),
        nMaxFile: name.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    unsafe { GetOpenFileNameW(&mut o) }.as_bool().then(|| path(&name))
}

fn path(name: &[u16]) -> PathBuf {
    PathBuf::from(String::from_utf16_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(name.len())]))
}

fn chosen(s: &mut State, image: &Path) {
    match install::check(image) {
        Ok(_) => work(s, image.into()),
        Err(e) => s.note = Some(e),
    }
}

unsafe extern "system" fn proc(hwnd: HWND, what: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
        if p.is_null() {
            return DefWindowProcW(hwnd, what, wp, lp);
        }
        let asking = matches!((*p).now, Now::Ask);
        let mut press = false;
        match what {
            WM_LBUTTONUP => {
                let dpi = GetDpiForWindow(hwnd).max(96) as i32;
                let (x, y) = ((lp.0 as i16) as i32 * 96 / dpi, (lp.0 >> 16) as i16 as i32 * 96 / dpi);
                press = x >= BUTTON[0] && x < BUTTON[2] && y >= BUTTON[1] && y < BUTTON[3];
            }
            WM_KEYDOWN if wp.0 == VK_RETURN.0 as usize || wp.0 == VK_SPACE.0 as usize => press = true,
            WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize && asking => drop(DestroyWindow(hwnd)),
            WM_DROPFILES => {
                let drop = HDROP(wp.0 as *mut _);
                let mut name = [0u16; 1024];
                DragQueryFileW(drop, 0, Some(&mut name));
                DragFinish(drop);
                if asking {
                    chosen(&mut *p, &path(&name));
                }
            }
            WM_TIMER => {
                let result = if let Now::Work(r) = &(*p).now { r.try_recv().ok() } else { return LRESULT(0) };
                match result {
                    Some(Ok(())) => {
                        (*p).done = true;
                        let _ = DestroyWindow(hwnd);
                    }
                    Some(Err(e)) => {
                        (*p).now = Now::Ask;
                        (*p).note = Some(e);
                    }
                    None => {}
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => paint(hwnd, &*p),
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, what, wp, lp),
        }
        if press && asking {
            // (the dialog has messages of its own: nothing of the state is held)
            if let Some(image) = ask(hwnd) {
                chosen(&mut *p, &image);
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        LRESULT(0)
    }
}

fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    COLORREF(r | g << 8 | b << 16)
}

unsafe fn paint(hwnd: HWND, s: &State) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let window = BeginPaint(hwnd, &mut ps);
        let mut all = RECT::default();
        let _ = GetClientRect(hwnd, &mut all);
        let dc = CreateCompatibleDC(Some(window));
        let picture = CreateCompatibleBitmap(window, all.right, all.bottom);
        let old = SelectObject(dc, picture.into());
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let at = |r: [i32; 4]| RECT { left: r[0] * dpi / 96, top: r[1] * dpi / 96, right: r[2] * dpi / 96, bottom: r[3] * dpi / 96 };
        let fill = |r: RECT, c: COLORREF| {
            let b = CreateSolidBrush(c);
            FillRect(dc, &r, b);
            let _ = DeleteObject(b.into());
        };
        let text = |r: [i32; 4], size: i32, weight: i32, c: COLORREF, t: &str, how: DRAW_TEXT_FORMAT| {
            let f = CreateFontW(-size * dpi / 96, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            let old = SelectObject(dc, f.into());
            SetTextColor(dc, c);
            let mut t: Vec<u16> = t.encode_utf16().collect();
            DrawTextW(dc, &mut t, &mut at(r), how | DT_NOPREFIX);
            SelectObject(dc, old);
            let _ = DeleteObject(f.into());
        };
        SetBkMode(dc, TRANSPARENT);
        let (white, grey, accent, red) = (rgb(240, 244, 248), rgb(156, 172, 182), rgb(245, 166, 35), rgb(255, 140, 120));
        fill(all, rgb(10, 32, 42));
        fill(at([0, 0, SIZE.0, 6]), accent);
        text([40, 40, 600, 100], 40, 700, accent, "Sub Culture Enhanced", DT_CENTER | DT_SINGLELINE);
        let middle = DT_CENTER | DT_WORDBREAK;
        match &s.now {
            Now::Ask => {
                text([50, 112, 590, 170], 17, 400, white, "To play, you need a CD image of Sub Culture (1997). The game is installed from it once.", middle);
                match &s.note {
                    Some(n) => text([50, 172, 590, 244], 15, 400, red, n, middle),
                    None => text([50, 172, 590, 244], 15, 400, grey, "A .cue with its .bin has the music as well; an .iso does not.", middle),
                }
                fill(at(BUTTON), accent);
                text(BUTTON, 18, 600, rgb(30, 18, 0), "Choose the CD image...", DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                text([50, 330, 590, 380], 14, 400, grey, "Next time, put the image beside this program and it is found by itself.", middle);
            }
            Now::Work(_) => {
                text([50, 130, 590, 190], 18, 400, white, "Installing the game from your CD image. This is done only once.", middle);
                text([50, 225, 590, 255], 15, 400, grey, &install::DOING.lock().unwrap(), DT_CENTER | DT_SINGLELINE);
                fill(at(BAR), rgb(28, 62, 76));
                let mut done = at(BAR);
                done.right = done.left + (done.right - done.left) * install::DONE.load(Relaxed).min(1000) as i32 / 1000;
                fill(done, accent);
            }
        }
        let _ = BitBlt(window, 0, 0, all.right, all.bottom, Some(dc), 0, 0, SRCCOPY);
        SelectObject(dc, old);
        let _ = DeleteObject(picture.into());
        let _ = DeleteDC(dc);
        let _ = EndPaint(hwnd, &ps);
    }
}
