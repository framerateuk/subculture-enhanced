//! `glide2x.dll` for Sub Culture (Criterion, 1997): the 3dfx picture drawn with Direct3D 11, at any size and shape.
//! F10 or Select: our menu. Ctrl+F6: as on the 3dfx card (640x480, 4:3) / the Modern Renderer; Ctrl+F7: proportions;
//! Ctrl+F8: this picture as a file. (The game itself uses every F key but F10.)
#![allow(unsafe_op_in_unsafe_fn, static_mut_refs, non_snake_case, clippy::missing_safety_doc, clippy::too_many_arguments)]

mod glide;
mod crt_menu;
mod gpu;
mod menu;
mod mines;
mod sprites;
mod music;
mod overlay;
mod pad;
mod pixel_font;
mod settings;
mod still;
mod water;

use gpu::{Draw, Gpu, Look, Over, Vertex};
use std::ffi::c_void;
use std::io::Write;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::timeBeginPeriod;
use windows::Win32::System::Diagnostics::Debug::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn log(text: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("subculture.log") {
        let _ = writeln!(f, "{text}");
    }
}
unsafe fn get<T: Copy>(at: usize) -> T {
    (at as *const T).read_unaligned()
}
unsafe fn put<T>(at: usize, v: T) {
    (at as *mut T).write_unaligned(v)
}

/// The pointer's place and the mouse buttons.
const POINTER: usize = 0x4d93b8;
const BUTTONS: usize = 0x8c4b84;

/// A test run (`SC_TEST`): `300:shot:a.bmp`, `310:click:320:200` (a point of the 640x480 screen), `320:key:1c:4` (scancode, frames), `400:modern:0`, `500:end`.
struct Step {
    frame: u32,
    what: String,
    arg: [String; 2],
}

pub struct State {
    hwnd: HWND,
    gpu: Option<Gpu>,
    draw: Draw,
    gamma: f32,
    modern: bool,
    /// The world is being drawn: its 640 columns are the whole window's width.
    wide: bool,
    /// Each buffer: the world was drawn over its whole width.
    wide_buffer: [bool; 2],
    back: usize,
    window: (u32, u32),
    hand: Vec<u16>,
    /// Rows of it that may hold something: first, end.
    hand_rows: (usize, usize),
    frame: u32,
    next: Instant,
    refresh: u32,
    /// Hand-written pictures, pictures read, clears, textures loaded, depth reads and writes; since the last log line.
    count: [u32; 6],
    second: (Instant, u32),
    steps: Vec<Step>,
    /// Test: this frame's triangles go to the log.
    dump: bool,
    /// Round things are round (F7), else as wide as the game drew them on a 4:3 screen.
    round: bool,
    /// Draw distance against the original's.
    far: f32,
    saved: u32,
    set: settings::Settings,
    menu: overlay::Menu,
    crt: crt_menu::Crt,
    behind: menu::Behind,
    /// The mouse in the menu, once it was moved.
    mouse: Option<(i32, i32)>,
    /// The action whose new button is waited for.
    ask: Option<usize>,
    /// Pictures since when, and as many a second.
    fps: (Instant, u32, u32),
    /// What the picture was last made with (`use_settings`).
    used: (bool, ((u32, u32), u32), f32, f32, bool, i32),
    /// The widest the water's grid had to be since the last log line.
    water: f32,
}
static mut STATE: Option<State> = None;
pub fn state() -> &'static mut State {
    unsafe { STATE.as_mut().unwrap() }
}

unsafe fn client(hwnd: HWND) -> (u32, u32) {
    let mut r = RECT::default();
    let _ = GetClientRect(hwnd, &mut r);
    (r.right.max(1) as u32, r.bottom.max(1) as u32)
}

impl State {
    unsafe fn open(&mut self, hwnd: HWND) -> i32 {
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let _ = GetMonitorInfoW(monitor, &mut mi);
        let mut r = mi.rcMonitor;
        // (tests: another screen's size)
        if let Some((w, h)) = std::env::var("SC_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse::<i32>().ok()?, h.parse::<i32>().ok()?)))) {
            (r.right, r.bottom) = (r.left + w, r.top + h);
        }
        pad::start(hwnd);
        if GAME_PROC == 0 {
            GAME_PROC = SetWindowLongA(hwnd, GWL_WNDPROC, window_proc as *const () as i32);
        }
        SetWindowLongW(hwnd, GWL_STYLE, (WS_POPUP | WS_VISIBLE).0 as i32);
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED | SWP_SHOWWINDOW);
        let mut dm = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        let _ = EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut dm);
        self.refresh = dm.dmDisplayFrequency;
        (self.hwnd, self.window) = (hwnd, client(hwnd));
        timeBeginPeriod(1);
        if self.gpu.is_none() {
            let (size, samples) = self.size();
            match Gpu::new(hwnd, self.window, size, samples, self.crt.live.clone()) {
                Ok(g) => self.gpu = Some(g),
                Err(e) => {
                    log(&format!("Direct3D 11: {e}"));
                    return 0;
                }
            }
        }
        log(&format!("window {}x{}, {} Hz", self.window.0, self.window.1, self.refresh));
        1
    }
    fn size(&self) -> ((u32, u32), u32) {
        if !self.modern {
            return ((640, 480), 1);
        }
        let (w, h) = self.window;
        let lines = if self.set.lines == 0 { h } else { (self.set.lines as u32).min(h) };
        // (a CRT filter's lines)
        let lines = self.crt.lines((w, h)).map_or(lines, |s| s.1);
        let width = if self.set.wide != 0 { (w * lines).div_ceil(h) } else { lines * 4 / 3 };
        ((width.max(1), lines), self.set.samples as u32)
    }
    /// How much wider than 4:3 the picture is.
    fn extra(&self) -> f32 {
        if self.modern && self.set.wide != 0 { (self.window.0 as f32 / self.window.1 as f32 * 0.75).max(1.0) } else { 1.0 }
    }
    /// The world's width against the original's.
    fn narrow(&self) -> f32 {
        if self.modern && self.round { 0.75 } else { 1.0 }
    }
    /// A point of the game's 640x480 screen; from -1 to 1, y upwards.
    fn place(&self, x: f32, y: f32) -> [f32; 2] {
        let (nx, ny) = (x / 320.0 - 1.0, 1.0 - y / 240.0);
        [if self.wide { nx } else { nx / self.extra() }, ny]
    }
    /// One dot of that screen.
    fn dot(&self) -> [f32; 2] {
        [1.0 / 320.0 / self.extra(), -1.0 / 240.0]
    }
    fn triangles(&mut self, v: &[Vertex]) {
        if self.dump {
            let mut calls = String::new();
            let here = 0usize;
            for i in 0..700 {
                let a = unsafe { get::<usize>(&here as *const usize as usize + i * 4) };
                if (0x401005..0x4d3000).contains(&a) && calls.len() < 90 && unsafe { get::<u8>(a - 5) == 0xe8 || get::<u8>(a - 2) == 0xff || get::<u8>(a - 6) == 0xff || get::<u8>(a - 3) == 0xff } {
                    calls += &format!(" {a:x}");
                }
            }
            let p: Vec<String> = v.iter().take(3).map(|v| format!("({:.3} {:.3} z{:.4} w{:.1} uv {:.3} {:.3})", v.pos[0] / v.pos[3], v.pos[1] / v.pos[3], v.pos[2] / v.pos[3], v.pos[3], v.uv[0], v.uv[1])).collect();
            let s = &self.draw.shade;
            log(&format!("tri wide {} depth {}{} test {:?} colour {:?} alpha {:?} tex {} {}{calls}", self.wide as u8, self.draw.depth_func, self.draw.depth_mask as u8, s.more, s.colour_mode, s.alpha_mode, self.draw.texture, p.join(" ")));
        }
        if self.wide {
            self.wide_buffer[self.back] = true;
        }
        if let Some(g) = &mut self.gpu {
            if self.set.smooth != 0 {
                g.add(&self.draw, v);
            } else {
                let mut d = self.draw;
                d.shade.size[3] = 1.0;
                g.add(&d, v);
            }
        }
    }

    unsafe fn lock(&mut self, write: bool, buffer: u32, _mode: u32) -> Option<*mut u16> {
        if buffer > 1 {
            // (depth: noted, not made)
            self.count[4 + write as usize] += 1;
            self.hand.fill(0);
            self.hand_rows = (0, 480);
        } else if write {
            self.count[0] += 1;
            // (only what was written last: this comes many times a frame)
            self.hand[self.hand_rows.0 * 640..self.hand_rows.1 * 640].fill(0);
            self.hand_rows = (0, 480);
        } else {
            self.count[1] += 1;
            self.hand_rows = (0, 480);
            let e = 0.5 / self.extra();
            if let Some(g) = &mut self.gpu {
                if let Err(e) = g.read(buffer, &mut self.hand, [0.5 - e, 0.0, 0.5 + e, 1.0]) {
                    log(&format!("reading the picture: {e}"));
                }
            }
        }
        Some(self.hand.as_mut_ptr())
    }
    unsafe fn unlock(&mut self, write: bool, buffer: u32) {
        if !write || buffer > 1 {
            return;
        }
        let used = |y: &usize| self.hand[y * 640..(y + 1) * 640].iter().fold(0, |a, p| a | p) != 0;
        let Some(first) = (0..480).find(used) else {
            self.hand_rows = (0, 0);
            return;
        };
        let end = (0..480).rev().find(used).unwrap() + 1;
        self.hand_rows = (first, end);
        let (mut left, mut right) = (640, 0);
        for row in self.hand[first * 640..end * 640].chunks_exact(640) {
            left = row[..left].iter().position(|p| *p != 0).unwrap_or(left);
            right += row[right..].iter().rposition(|p| *p != 0).map_or(0, |i| i + 1);
        }
        // a picture over the whole screen: nothing of an older one stays beside it
        if (first, end) == (0, 480) && self.hand.iter().all(|p| p & 0x8000 != 0) {
            self.wide_buffer[self.back] = false;
        }
        let mut d = Draw { depth_func: 7, ..Draw::default() };
        d.shade.colour_mode = [3, 8, 1, 1];
        d.shade.alpha_mode = [3, 8, 1, 1];
        d.shade.more = [4, 0, 0, 0];
        d.shade.size = [640.0, 480.0, 1.0, 0.0];
        let wide = std::mem::replace(&mut self.wide, false);
        let corners = [self.place(left as f32, first as f32), self.place(right as f32, end as f32)];
        self.wide = wide;
        if let Some(g) = &mut self.gpu {
            g.picture(&self.hand, (left, right), (first, end), d, corners);
        }
    }

    /// Ends at once. Asked to close, the game goes to its main menu first, for seconds, and has hung there.
    unsafe fn leave(&self) -> ! {
        // (all it writes on that way; before the first flight it may not have read them yet)
        if pad::pad().flying() {
            menu::save_game_options();
        }
        let _ = TerminateProcess(GetCurrentProcess(), 0);
        std::process::abort()
    }

    unsafe fn swap(&mut self, _every: i32) {
        self.frame += 1;
        self.dump = false;
        let mut shot = self.test();
        for key in std::mem::take(&mut KEYS) {
            match VIRTUAL_KEY(key) {
                VK_F6 => {
                    self.set.modern = !self.modern as i32;
                    self.use_settings();
                }
                VK_F7 => {
                    self.set.round = !self.round as i32;
                    self.use_settings();
                }
                VK_F8 => {
                    self.saved += 1;
                    shot = Some(format!("picture{:02}.bmp", self.saved));
                }
                _ => {}
            }
        }
        let window = client(self.hwnd);
        if window != self.window {
            self.window = window;
            let (size, samples) = self.size();
            if let Some(g) = &mut self.gpu {
                g.resize(size, samples);
            }
        }
        // On a faster screen the game is held at 60 pictures a second.
        let every = Duration::from_micros(16_667);
        let fast = !(50..=61).contains(&self.refresh);
        if fast {
            let now = Instant::now();
            if self.next > now {
                let left = self.next - now;
                if left > Duration::from_millis(2) {
                    std::thread::sleep(left - Duration::from_millis(2));
                }
                while Instant::now() < self.next {
                    std::hint::spin_loop();
                }
            }
            self.next = (self.next + every).max(Instant::now());
        }
        let (w, h) = (self.window.0 as f32, self.window.1 as f32);
        // the 4:3 middle, unless the world fills the width
        let (mw, mh) = (w.min(h * 4.0 / 3.0).round(), h.min(w * 0.75).round());
        let middle = [((w - mw) / 2.0).floor(), ((h - mh) / 2.0).floor(), mw, mh];
        let (part, at) = if !self.modern || self.set.wide == 0 {
            ([0.0, 0.0, 1.0, 1.0], middle)
        } else if self.wide_buffer[self.back] {
            ([0.0, 0.0, 1.0, 1.0], [0.0, 0.0, w, h])
        } else {
            // whole pixels, and only those wholly inside: beside them may be an older picture
            let l = ((w - w / self.extra()) / 2.0).ceil();
            ([l / w, 0.0, 1.0 - l / w, 1.0], [l, 0.0, w - 2.0 * l, h])
        };
        let near = !self.modern;
        let look = Look { window: self.window, part, at, near, gamma: self.gamma };
        self.fps.1 += 1;
        let t = self.fps.0.elapsed().as_secs_f32();
        if t >= 0.5 && !self.menu.open {
            self.fps = (Instant::now(), 0, (self.fps.1 as f32 / t).round() as u32);
        }
        let over = self.over();
        if let Some(g) = &mut self.gpu {
            if let Err(e) = g.show(&look, &over, !fast, shot.as_deref()) {
                log(&format!("showing the picture: {e}"));
            }
        }
        still::effects_volume();
        self.our_menu(&look);
        self.back = 1 - self.back;
        // (without the world in it the next picture is 4:3: a film would leave the old world at its sides)
        self.wide_buffer[self.back] = false;
        self.second.1 += 1;
        let t = self.second.0.elapsed().as_secs_f32();
        if t >= 5.0 {
            let n = self.second.1 as f32;
            let draws = self.gpu.as_mut().map_or(0, |g| std::mem::take(&mut g.draws));
            let ms = |m: &mut [f32; 3]| {
                let [sum, most, n] = std::mem::take(m);
                format!("{:.1} (longest {most:.1})", sum / n.max(1.0))
            };
            let time = self.gpu.as_mut().map_or(String::new(), |g| format!("ms: processor {}, card {}", ms(&mut g.clock.cpu), ms(&mut g.clock.card)));
            let c = std::mem::take(&mut self.count).map(|c| c as f32 / n);
            log(&format!("frame {}: {:.1} a second; {time}; a frame: {:.0} draws, {:.2} written, {:.2} read, {:.2} clears, {:.2} textures, depth {:.2} read {:.2} written; water {:.0}, pieces left out {}", self.frame, n / t, draws as f32 / n, c[0], c[1], c[2], c[3], c[4], c[5], std::mem::take(&mut self.water), LEFT_OUT.swap(0, std::sync::atomic::Ordering::Relaxed)));
            self.second = (Instant::now(), 0);
        }
    }
    /// What of ours lies over the picture.
    fn over(&self) -> Vec<Over> {
        let (w, h) = self.window;
        // (and with this key down no CRT filter does)
        if let Some(key) = self.crt.hold_key() {
            let held = unsafe { GetForegroundWindow() == self.hwnd && GetAsyncKeyState(MapVirtualKeyW(key, MAPVK_VSC_TO_VK_EX) as i32) < 0 };
            self.crt.live.hold.store(held, std::sync::atomic::Ordering::Relaxed);
        }
        let mut all = Vec::new();
        let mut lay = |c: overlay::Canvas, scale: u32, corner: bool| {
            let (cw, ch) = (c.w as u32 * scale, c.h as u32 * scale);
            let at = if corner { [6 * scale, h.saturating_sub(ch + 6 * scale)] } else { [w.saturating_sub(cw) / 2, h.saturating_sub(ch) / 2] };
            all.push(Over { size: (c.w as u32, c.h as u32), pixels: c.px, at: [at[0] as f32, at[1] as f32, cw as f32, ch as f32] });
        };
        if self.set.show_fps != 0 {
            lay(overlay::label(&format!("{} FPS", self.fps.2)), overlay::ui_scale(h), true);
        }
        if self.menu.open {
            let (c, scale) = overlay::paint(&self.menu, w, h);
            lay(c, scale, false);
            // (the game behind it darker)
            all.insert(0, Over { size: (1, 1), pixels: vec![[0, 0, 0, 115]], at: [0.0, 0.0, w as f32, h as f32] });
            if let Some((x, y)) = self.mouse {
                let c = overlay::pointer();
                all.push(Over { size: (c.w as u32, c.h as u32), at: [x as f32, y as f32, (c.w as u32 * scale) as f32, (c.h as u32 * scale) as f32], pixels: c.px });
            }
        }
        all
    }

    /// The settings take effect. True: the game has to draw its picture anew.
    fn use_settings(&mut self) -> bool {
        let s = &self.set;
        let modern = s.modern != 0;
        (self.far, self.round) = (s.far.clamp(10, 20) as f32 / 10.0, s.round != 0);
        pad::pad().setup = pad::Setup { layout: s.layout(), dead: s.dead_zone.clamp(0, 90) as f32 / 100.0, speed: s.speed as f32 / 100.0, invert: s.invert != 0, names: s.names, triggers: s.triggers != 0, lift: s.lift != 0 };
        unsafe { still::separation(s.stereo != 0) };
        self.modern = modern;
        let new = (self.modern, self.size(), self.extra(), self.far, self.round, self.set.smooth);
        let was = std::mem::replace(&mut self.used, new);
        if (new.0, new.1, new.2) != (was.0, was.1, was.2) {
            self.set_modern(modern);
        }
        new != was
    }

    /// Our menu, on F10 or Select. While it is open the game stays in here; only to have a new picture drawn it goes on
    /// for one frame.
    unsafe fn our_menu(&mut self, look: &Look) {
        if !self.menu.open {
            let keys = std::mem::take(&mut MENU_KEYS);
            let mut p = pad::pad();
            let tab = pad::WANT_TAB.take();
            if !(std::mem::take(&mut p.open) || keys.contains(&0x44) || tab.is_some()) || !p.may_open() {
                return;
            }
            self.behind = if p.flying() { menu::Behind::Flying } else if pad::main_menu() { menu::Behind::MainMenu } else { menu::Behind::Other };
            p.set_menu(true);
            drop(p);
            self.ask = None;
            self.menu = menu::build(&self.set, &mut self.crt, self.window.1, self.behind, None);
            self.menu.show_tab(tab.unwrap_or(0));
            // The mouse starts where the game's pointer is.
            let (w, h) = (self.window.0 as f32, self.window.1 as f32);
            let half = w.min(h * 4.0 / 3.0) / 2.0;
            let mut at = POINT { x: (w / 2.0 + get::<f32>(POINTER) * half) as i32, y: (h / 2.0 + get::<f32>(POINTER + 4) * half * 0.75) as i32 };
            (self.mouse, MOUSE) = (None, vec![]);
            MOUSE_FROM = (at.x, at.y);
            let _ = ClientToScreen(self.hwnd, &mut at);
            if GetForegroundWindow() == self.hwnd {
                let _ = SetCursorPos(at.x, at.y);
            }
            MENU_OPEN = true;
            still::stop_sounds();
        }
        still::stop_clock();
        let mut quit = false;
        let mut act = None;
        while self.menu.open && !quit {
            let mut m = MSG::default();
            while PeekMessageA(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    PostQuitMessage(m.wParam.0 as i32);
                    quit = true;
                    break;
                }
                let _ = DispatchMessageA(&m);
            }
            let mut codes = std::mem::take(&mut MENU_KEYS);
            for (at, button) in std::mem::take(&mut MOUSE) {
                let far = (at.0 - MOUSE_FROM.0).abs() + (at.1 - MOUSE_FROM.1).abs();
                if self.mouse.is_some() || far > 3 || button != 0 {
                    self.mouse = Some(at);
                    match button {
                        // (a click while a button is asked for: never mind)
                        1 | 2 if self.ask.is_some() => codes.push(1),
                        0 => self.menu.point(self.window, at),
                        b => self.menu.click(self.window, at, b == 2),
                    }
                }
            }
            if let Some(i) = self.ask {
                let cancel = codes.iter().any(|c| *c == 1 || *c == 0x44);
                let b = if cancel { Some(0) } else { pad::pad().asked_button() };
                if let Some(b) = b {
                    if b != 0 {
                        let mut l = self.set.layout();
                        pad::assign(&mut l, i, b);
                        self.set.set_layout(l);
                        self.menu.status = if self.set.save() { "Saved".into() } else { "Could not be saved".into() };
                    }
                    self.ask = None;
                    self.use_settings();
                    self.rebuild();
                }
            } else {
                let b = pad::pad().for_menu();
                codes.extend(PAD_KEYS.iter().filter(|k| b & k.0 != 0).map(|k| k.1));
                for c in codes {
                    if c & 0x100 != 0 {
                        self.menu.key(0xe0);
                    }
                    self.menu.key(c as u8);
                }
                let old = self.set.clone();
                let sized = self.size();
                let chosen = menu::apply(&mut self.menu, &mut self.set, &mut self.crt);
                act = chosen.act;
                if let Some(told) = self.crt.live.status.lock().unwrap().take() {
                    self.menu.status = told;
                }
                // (a filter with other lines: the game draws anew, the menu stays as it is)
                if self.size() != sized && self.use_settings() && self.menu.open {
                    still::start_clock();
                    return;
                }
                self.ask = chosen.ask;
                if self.set != old || self.ask.is_some() || chosen.draw {
                    let draw = self.use_settings() || chosen.draw;
                    if self.menu.open {
                        self.rebuild();
                        if draw {
                            still::start_clock();
                            return;
                        }
                    }
                }
            }
            self.frame += 1;
            let shot = self.test();
            let over = self.over();
            if let Some(g) = &mut self.gpu {
                if let Err(e) = g.again(look, &over, true, shot.as_deref()) {
                    log(&format!("showing the menu: {e}"));
                    std::thread::sleep(Duration::from_millis(16));
                }
            }
        }
        self.menu.open = false;
        self.crt.closed();
        MENU_OPEN = false;
        // (where the game wants it: it counts from there)
        if GetForegroundWindow() == self.hwnd {
            let _ = SetCursorPos(get(0x8c5b2c), get(0x8c5b30));
        }
        pad::pad().set_menu(false);
        still::start_clock();
        still::start_sounds();
        self.next = Instant::now();
        (self.second, self.fps) = ((Instant::now(), 0), (Instant::now(), 0, self.fps.2));
        match act {
            Some(menu::Act::MainMenu) => pad::key(self.hwnd.0 as isize, pad::ESC),
            Some(menu::Act::Controls) => {
                pad::OWN_PAGE = true;
                if self.behind == menu::Behind::Flying {
                    pad::key(self.hwnd.0 as isize, pad::ESC);
                }
            }
            Some(menu::Act::Quit) => {
                log("quit from the menu");
                self.leave();
            }
            None => {}
        }
    }
    /// The menu's texts anew, at the same place.
    fn rebuild(&mut self) {
        let mut m = menu::build(&self.set, &mut self.crt, self.window.1, self.behind, self.ask);
        (m.tab, m.row, m.status) = (self.menu.tab, self.menu.row, std::mem::take(&mut self.menu.status));
        self.menu = m;
    }

    fn set_modern(&mut self, on: bool) {
        self.modern = on;
        self.wide_buffer = [false; 2];
        let (size, samples) = self.size();
        if let Some(g) = &mut self.gpu {
            g.resize(size, samples);
        }
    }

    unsafe fn test(&mut self) -> Option<String> {
        let mut shot = None;
        let now: Vec<Step> = self.steps.extract_if(.., |s| s.frame <= self.frame).collect();
        for s in now {
            let [a, b] = &s.arg;
            log(&format!("frame {}: {} {a} {b}", self.frame, s.what));
            match s.what.as_str() {
                "shot" => shot = Some(a.clone()),
                "dump" => self.dump = true,
                "crt" => {
                    self.crt.test(a);
                    self.use_settings();
                }
                "quit" => {
                    let _ = PostMessageA(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                "tex" => {
                    if let Some(g) = &mut self.gpu {
                        g.save_texture(a.parse().unwrap_or(0), b);
                    }
                }
                // the controller: buttons (hexadecimal; 400 and 800 = triggers), then x;y of the left stick, or of both; "pad:none" lets go
                "pad" => {
                    let v: Vec<f32> = b.split(';').filter_map(|v| v.parse().ok()).collect();
                    let stick = std::array::from_fn(|i| v.get(i).copied().unwrap_or(0.0));
                    pad::PAD.lock().unwrap().test = u16::from_str_radix(a, 16).ok().map(|h| {
                        // (left and right trigger, else as far as the buttons say)
                        let pulled = |i: usize, bit: u16| v.get(i).copied().unwrap_or((h & bit != 0) as u32 as f32);
                        (h, stick, [pulled(4, 0x400), pulled(5, 0x800)])
                    });
                }
                "music" => music::test(a.parse().unwrap_or(2), b.parse().unwrap_or(0)),
                "sound" => log(&music::about()),
                "widgets" => pad::SHOW = true,
                // how fast the submarine turns (to the side, up and down) and goes
                "turn" => {
                    let own = get::<usize>(get::<usize>(0x8c57e0) + 0x20);
                    let place = std::mem::transmute::<usize, unsafe extern "C" fn(usize) -> usize>(0x491021)(get(get::<usize>(0x8c57e0) + 0xc)) + 0x24;
                    let at = [0, 4, 8].map(|i| get::<f32>(place + i));
                    log(&format!("turn {:.5} {:.4} speed {:.6} of {:.6} lift {:.6} at {at:.3?} {a}", get::<f32>(own + 0x34), get::<f32>(own + 0x38), get::<f32>(own + 0x30), get::<f32>(own + 0x50), get::<f32>(own + 0x28)));
                }
                // the submarine to "go:x;y;z" or, looking at a second place, "go:x;y;z;x;y;z"; "trace:N": all triangles of N frames to a file
                "go" => {
                    let v: Vec<f32> = a.split(';').filter_map(|v| v.parse().ok()).collect();
                    let body = get::<usize>(get::<usize>(0x8c57e0) + 0xc);
                    let place = std::mem::transmute::<usize, unsafe extern "C" fn(usize) -> usize>(0x491021)(body) + 0x24;
                    for i in 0..3 {
                        put(place + i * 4, v[i]);
                        put(body + 0x74 + i * 4, v[i]);
                    }
                    if v.len() == 6 {
                        // (looks at the second place, level)
                        let (x, z) = (v[3] - v[0], v[5] - v[2]);
                        let l = (x * x + z * z).sqrt();
                        let (x, z) = (x / l, z / l);
                        let m = place - 0x24;
                        let flip = if b == "1" { -1.0 } else { 1.0 };
                        for (i, n) in [z * flip, 0.0, -x * flip, 0.0, 1.0, 0.0, x * flip, 0.0, z * flip].into_iter().enumerate() {
                            put::<f32>(m + i * 4, n);
                            put::<f32>(body + 0x50 + i * 4, n);
                        }
                    }
                    std::mem::transmute::<usize, unsafe extern "C" fn(usize)>(0x490ffe)(body);
                }
                // the real mouse, moved this far from where the game keeps it
                "steer" => {
                    let _ = SetCursorPos(get::<i32>(0x8c5b2c) + a.parse().unwrap_or(0), get::<i32>(0x8c5b30) + b.parse().unwrap_or(0));
                }
                // the mouse, in thousandths of the window: "mouse:x;y:0" (0 moved, 1 left, 2 right button)
                "mouse" => {
                    let v: Vec<i32> = a.split(';').filter_map(|v| v.parse().ok()).collect();
                    if v.len() == 2 {
                        MOUSE.push(((v[0] * self.window.0 as i32 / 1000, v[1] * self.window.1 as i32 / 1000), b.parse().unwrap_or(0)));
                    }
                }
                "far" => self.far = a.parse().unwrap_or(1.0),
                // a number in the game: address, value (hexadecimal)
                "poke" => put(usize::from_str_radix(a, 16).unwrap_or(0), u32::from_str_radix(b, 16).unwrap_or(0)),
                "round" => self.round = a == "1",
                "modern" => self.set_modern(a == "1"),
                "point" | "click" => {
                    put(POINTER, a.parse::<f32>().unwrap_or(320.0) / 320.0 - 1.0);
                    put(POINTER + 4, b.parse::<f32>().unwrap_or(240.0) / 240.0 - 1.0);
                    if s.what == "click" {
                        self.steps.push(Step { frame: self.frame + 6, what: "buttons".into(), arg: ["1".into(), String::new()] });
                        self.steps.push(Step { frame: self.frame + 12, what: "buttons".into(), arg: ["0".into(), String::new()] });
                    }
                }
                "buttons" => put(BUTTONS, a.parse::<u32>().unwrap_or(0)),
                "key" | "up" => {
                    let scan = isize::from_str_radix(a, 16).unwrap_or(0);
                    let l = (scan & 0xff) << 16 | (scan >> 8 & 1) << 24;
                    let vk = MapVirtualKeyW(scan as u32 & 0xff, MAPVK_VSC_TO_VK) as usize;
                    let _ = PostMessageA(Some(self.hwnd), if s.what == "key" { WM_KEYDOWN } else { WM_KEYUP }, WPARAM(vk), LPARAM(l | 1));
                    if s.what == "key" {
                        self.steps.push(Step { frame: self.frame + b.parse().unwrap_or(4), what: "up".into(), arg: [a.clone(), String::new()] });
                    }
                }
                "end" => {
                    log("test: end");
                    let _ = TerminateProcess(GetCurrentProcess(), 0);
                }
                _ => {}
            }
        }
        shot
    }
}

type Cam = unsafe extern "C" fn(usize) -> i32;

/// RwBeginCameraUpdate for the world (45c8c0): the camera sees more to the sides while it draws.
unsafe extern "C" fn world_begin(cam: usize) -> i32 {
    let s = state();
    let old: Cam = std::mem::transmute(0x4a204eusize);
    // (the game's view is as wide as it is high: on a 4:3 screen everything is a third too wide)
    let k = s.extra() / s.narrow();
    // How far it sees, and where the haze begins (made once by the game: 10 and 6; 4a2f09 also works out its slope).
    if get::<f32>(cam + 0x60) != 10.0 * s.far {
        put(cam + 0x60, 10.0 * s.far);
        std::mem::transmute::<usize, unsafe extern "C" fn(usize, f32, i32) -> i32>(0x4a2f09)(cam, 6.0 * s.far, 1);
    }
    let was = get::<f32>(cam + 0x54);
    put(cam + 0x54, was / k);
    if old(cam) == 0 {
        put(cam + 0x54, was);
        return 0;
    }
    s.wide = true;
    KEPT = was;
    1
}
static mut KEPT: f32 = 1.0;
/// RwEndCameraUpdate for the world (45c923)
unsafe extern "C" fn world_end(cam: usize) -> i32 {
    let r = std::mem::transmute::<usize, Cam>(0x4a2273)(cam);
    put(cam + 0x54, KEPT);
    state().wide = false;
    r
}
/// The green frame round what is aimed at (41ee0c): its middle stays on it. `r`: x, y, width, height.
unsafe extern "C" fn target_frame(raster: usize, r: *mut i32, flags: u32) -> i32 {
    let half = *r.add(2) / 2;
    *r = 320 + ((*r + half - 320) as f32 * state().narrow()).round() as i32 - half;
    get::<unsafe extern "C" fn(usize, *mut i32, u32) -> i32>(0x8caacc)(raster, r, flags)
}

/// What of the water's plane the camera sees (4456b0): x, z, x, z in squares. Never more than the grid holds.
unsafe extern "C" fn water_seen(cam: usize, height: f32, to: *mut [f32; 4]) -> i32 {
    let r = std::mem::transmute::<usize, unsafe extern "C" fn(usize, f32, *mut [f32; 4]) -> i32>(0x4456b0)(cam, height, to);
    if r != 0 {
        let at = std::mem::transmute::<usize, unsafe extern "C" fn(usize) -> usize>(0x491021)(get(cam + 8));
        let half = water::SQUARES / 2.0 - 2.0;
        let b = &mut *to;
        let s = state();
        s.water = s.water.max(b[2] - b[0]).max(b[3] - b[1]);
        for (i, v) in b.iter_mut().enumerate() {
            let c = get::<f32>(at + if i % 2 == 0 { 0x24 } else { 0x2c });
            *v = v.clamp(c - half, c + half);
        }
    }
    r
}

static mut GAME_PROC: i32 = 0;
static mut KEYS: Vec<u16> = Vec::new();
static mut CTRL: bool = false;
static mut MENU_OPEN: bool = false;
/// The mouse for our menu: place in the window, 0 moved, 1 left, 2 right button pressed; where it was when it opened.
static mut MOUSE: Vec<((i32, i32), u8)> = Vec::new();
static mut MOUSE_FROM: (i32, i32) = (0, 0);
/// Scancodes for our menu (100h: extended).
static mut MENU_KEYS: Vec<u16> = Vec::new();
const PAD_KEYS: [(u16, u16); 9] = [(1, 0x148), (2, 0x150), (4, 0x14b), (8, 0x14d), (0x1000, 0x1c), (0x2000, 1), (0x20, 1), (0x100, 0x149), (0x200, 0x151)];
/// The window's messages, before the game's own (41b020): takes our keys out.
unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // WM_ACTIVATEAPP
    if msg == 0x1c {
        music::FRONT.store(w.0 != 0, std::sync::atomic::Ordering::Relaxed);
    }
    // Alt+F4 and the like
    if msg == WM_CLOSE {
        log("closed");
        state().leave();
    }
    let key = VIRTUAL_KEY(w.0 as u16);
    let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    if msg == WM_KILLFOCUS {
        CTRL = false;
    } else if down || msg == WM_KEYUP || msg == WM_SYSKEYUP {
        if key == VK_CONTROL {
            CTRL = down;
        }
        let first = l.0 & 1 << 30 == 0;
        if key == VK_F10 || MENU_OPEN && down && key != VK_F4 {
            let code = (l.0 >> 16 & 0xff) as u16 | (l.0 >> 24 & 1) as u16 * 0x100;
            // (held: only the arrows repeat)
            if down && (first || [0x148, 0x150, 0x14b, 0x14d].contains(&code)) {
                MENU_KEYS.push(code);
            }
            return LRESULT(0);
        }
        if CTRL && [VK_F6, VK_F7, VK_F8].contains(&key) {
            if down && first {
                KEYS.push(key.0);
            }
            return LRESULT(0);
        }
    }
    // The mouse is the game's, not the menu's (buttons let go: the game has to know).
    if MENU_OPEN && [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MBUTTONDOWN].contains(&msg) {
        let at = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        MOUSE.push((at, if msg == WM_LBUTTONDOWN { 1 } else if msg == WM_RBUTTONDOWN { 2 } else { 0 }));
        return LRESULT(0);
    }
    CallWindowProcA(std::mem::transmute::<i32, WNDPROC>(GAME_PROC), hwnd, msg, w, l)
}

const POOL: u32 = 16 << 20;
static LEFT_OUT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// No memory for a piece of the picture (the answer 0: it is left out).
unsafe extern "C" fn left_out() -> usize {
    LEFT_OUT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    0
}

unsafe fn install() {
    let base = GetModuleHandleW(None).map_or(0, |m| m.0 as usize);
    let expect: [(usize, &[u8], usize); 3] = [
        (0x45c8c0, &[0xe8, 0x89, 0x57, 0x04, 0], world_begin as *const () as usize),
        (0x45c923, &[0xe8, 0x4b, 0x59, 0x04, 0], world_end as *const () as usize),
        (0x41ee0c, &[0xff, 0x15, 0xcc, 0xaa, 0x8c, 0], target_frame as *const () as usize),
    ];
    if base != 0x400000 || expect.iter().any(|(at, b, _)| std::slice::from_raw_parts(*at as *const u8, b.len()) != *b) {
        log("not the sc3dfx.exe this is made for: 4:3 only");
        return;
    }
    let mut was = PAGE_PROTECTION_FLAGS(0);
    let _ = VirtualProtect(0x401000 as *const c_void, 0xd2000, PAGE_EXECUTE_READWRITE, &mut was);
    for (at, b, to) in expect {
        put(at, 0xe8u8);
        put(at + 1, to.wrapping_sub(at + 5));
        if b.len() == 6 {
            put(at + 5, 0x90u8);
        }
    }
    if water::PLACES.iter().all(|(at, old, _)| std::slice::from_raw_parts(*at as *const u8, old.len()) == *old) {
        for (at, _, new) in water::PLACES {
            std::ptr::copy_nonoverlapping(new.as_ptr(), *at as *mut u8, new.len());
        }
        for at in [0x445889usize, 0x4458b4, 0x4458ee] {
            put(at + 1, (water_seen as *const () as usize).wrapping_sub(at + 5));
        }
    } else {
        log("water: other code there, left alone");
    }
    // The controller: calls of the game's own input functions.
    let calls: [(usize, usize, usize); 10] = [
        (0x484ac7, 0x484660, pad::graphics as *const () as usize),
        (0x484adb, 0x48ff20, pad::audio as *const () as usize),
        (0x484ad1, 0x431a10, pad::controls as *const () as usize),
        (0x410446, 0x462520, pad::fly as *const () as usize),
        (0x424bf6, 0x4276d0, pad::pointer as *const () as usize),
        (0x4844b0, 0x4276d0, pad::pointer as *const () as usize),
        (0x4632e9, 0x4276d0, pad::pointer as *const () as usize),
        (0x424cbc, 0x449c90, pad::dispatch as *const () as usize),
        (0x48456f, 0x449c90, pad::dispatch as *const () as usize),
        (0x434704, 0x41ee20, pad::message as *const () as usize),
    ];
    if calls.iter().all(|(at, old, _)| get::<u8>(*at) == 0xe8 && get::<usize>(at + 1) == old.wrapping_sub(at + 5)) {
        for (at, _, to) in calls {
            put(at + 1, to.wrapping_sub(at + 5));
        }
        let asks: [(usize, &[u8], usize); 3] = [
            (0x41b90f, &[0xa1, 0x70, 0x58, 0x8c, 0], pad::yes as *const () as usize),
            (0x4820ce, &[0xa1, 0x70, 0x58, 0x8c, 0], pad::yes as *const () as usize),
            (0x458dae, &[0x8b, 0x0d, 0x70, 0x58, 0x8c, 0], pad::yes_ecx as *const () as usize),
        ];
        for (at, old, to) in asks {
            if std::slice::from_raw_parts(at as *const u8, old.len()) != old {
                log(&format!("question {at:x}: other code there"));
                continue;
            }
            put(at, 0xe8u8);
            put(at + 1, to.wrapping_sub(at + 5));
            if old.len() == 6 {
                put(at + 5, 0x90u8);
            }
        }
    } else {
        log("controller: other code there, left alone");
    }
    music::install();
    still::install();
    // Memory for the frame's prepared pieces (45be04: 750,000 bytes, enough for the original's view only). When it is
    // full a piece is silently left out (4b3a24): count those.
    if get::<[u8; 5]>(0x45be04) == [0x68, 0xb0, 0x71, 0x0b, 0] && get::<[u8; 7]>(0x4b3a24) == [0x33, 0xc0, 0xe9, 0, 0, 0, 0] {
        put(0x45be05, std::env::var("SC_POOL").ok().and_then(|v| v.parse().ok()).unwrap_or(POOL));
        put(0x4b3a24, 0xe8u8);
        put(0x4b3a25, (left_out as *const () as usize).wrapping_sub(0x4b3a29));
        put(0x4b3a29, 0x9090u16);
    } else {
        log("pieces: other code there, left alone");
    }
    // The driver cut the corners' places to 1/16 dot for the card (and eax, fffff000h): keep all of them.
    let mut n = 0;
    for at in 0x4ba000..0x4c0000 {
        if get::<[u8; 5]>(at) == [0x25, 0, 0xf0, 0xff, 0xff] {
            put(at, [0x25u8, 0xff, 0xff, 0xff, 0xff]);
            n += 1;
        }
    }
    log(&format!("corners kept exact in {n} places"));
    mines::install();
    sprites::install();
    pad::proportional();
    pad::by_degrees();
}

/// A crash leaves its place in the log.
unsafe extern "system" fn crashed(info: *const EXCEPTION_POINTERS) -> i32 {
    let (r, c) = (&*(*info).ExceptionRecord, &*(*info).ContextRecord);
    let mut calls = String::new();
    for i in 0..400usize {
        let v = get::<usize>(c.Esp as usize + i * 4);
        if (0x401000..0x4d3000).contains(&v) && calls.len() < 200 {
            calls += &format!(" {v:x}");
        }
    }
    log(&format!("crash {:x} at {:x} (our DLL at {:x}), address {:x}; eax {:x} ebx {:x} ecx {:x} edx {:x} esi {:x} edi {:x}; stack{calls}", r.ExceptionCode.0, r.ExceptionAddress as usize, SELF, r.ExceptionInformation[1], c.Eax, c.Ebx, c.Ecx, c.Edx, c.Esi, c.Edi));
    0
}
static mut SELF: usize = 0;

unsafe fn start() {
    SetUnhandledExceptionFilter(Some(crashed));
    let _ = std::fs::remove_file("subculture.log");
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let test = std::env::var("SC_TEST").unwrap_or_default();
    let steps = test.split(',').filter_map(|s| {
        let p: Vec<&str> = s.split(':').collect();
        let arg = |i: usize| p.get(i).unwrap_or(&"").to_string();
        Some(Step { frame: p[0].parse().ok()?, what: arg(1), arg: [arg(2), arg(3)] })
    });
    STATE = Some(State {
        hwnd: HWND::default(),
        gpu: None,
        draw: Draw::default(),
        gamma: 1.0,
        modern: true,
        wide: false,
        wide_buffer: [false; 2],
        back: 0,
        window: (640, 480),
        hand: vec![0; 640 * 480],
        hand_rows: (0, 0),
        set: settings::Settings::load(),
        crt: crt_menu::Crt::load(),
        menu: Default::default(),
        behind: menu::Behind::Other,
        mouse: None,
        ask: None,
        fps: (Instant::now(), 0, 0),
        used: Default::default(),
        frame: 0,
        next: Instant::now(),
        refresh: 60,
        count: [0; 6],
        second: (Instant::now(), 0),
        steps: steps.collect(),
        dump: false,
        round: true,
        far: 2.0,
        saved: 0,
        water: 0.0,
    });
    install();
    state().use_settings();
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllMain(me: HINSTANCE, why: u32, _: *mut c_void) -> i32 {
    if why == 1 {
        SELF = me.0 as usize;
        start();
    }
    1
}
