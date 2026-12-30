//! The controller (XInput), read by a thread of its own: the game has loops in which nothing of ours is called.
//! Flying: 410446 -> `fly`. Menus: 424bf6, 4844b0 (and the map, 4632e9) -> `pointer`; 424cbc, 48456f -> `dispatch`.
use crate::{get, log, put};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{s, w};

const UP: u16 = 1;
const DOWN: u16 = 2;
const LEFT: u16 = 4;
const RIGHT: u16 = 8;
const START: u16 = 0x10;
const BACK: u16 = 0x20;
const LB: u16 = 0x100;
const RB: u16 = 0x200;
const A: u16 = 0x1000;
const B: u16 = 0x2000;
const X: u16 = 0x4000;
const Y: u16 = 0x8000;
// Not buttons of XInput's: the triggers.
const LT: u16 = 0x400;
const RT: u16 = 0x800;
const L3: u16 = 0x40;
const R3: u16 = 0x80;

/// The game's ten actions, in its order (the first four and the two last named as on its own page).
pub const ACTIONS: [&str; 10] = ["Forward", "Reverse", "Engines up", "Engines down", "Next weapon", "Fire weapon", "Next tool", "Use tool", "Change view", "Map"];

/// Which buttons do what.
#[derive(Clone, Copy, PartialEq)]
pub struct Layout {
    pub buttons: [u16; 10],
    /// The right stick steers.
    pub right: bool,
    /// The other stick: 0 nothing, 1 forward and reverse, 2 engines up and down.
    pub other: i32,
}
pub const SCHEMES: [(&str, Layout, &str); 4] = [
    ("Standard", Layout { buttons: [RT, LT, UP, DOWN, LB | RIGHT, A, LEFT, RB, Y, X], right: false, other: 2 }, "Left stick steers, right stick goes up and down, RT and LT are the engine, A fires."),
    ("Twin stick", Layout { buttons: [A, B, UP, DOWN, RB | RIGHT, RT, LB | LEFT, LT, Y, X], right: true, other: 1 }, "Left stick is the engine, right stick steers, RT fires, LT uses the tool."),
    ("Trigger fire", Layout { buttons: [A, B, UP, DOWN, RB | RIGHT, RT, LB | LEFT, LT, Y, X], right: false, other: 2 }, "Left stick steers, A and B are the engine, RT fires, LT uses the tool."),
    ("Original joypad", Layout { buttons: [A, DOWN, X, Y, LB, B, LEFT, RB, UP, RIGHT], right: false, other: 0 }, "As the game had it in 1997: A forward, B fires. The D-pad has what it had no button for."),
];

const NAMES: [(u16, &str); 14] =
    [(A, "A"), (B, "B"), (X, "X"), (Y, "Y"), (LB, "LB"), (RB, "RB"), (LT, "LT"), (RT, "RT"), (UP, "D-pad up"), (DOWN, "D-pad down"), (LEFT, "D-pad left"), (RIGHT, "D-pad right"), (L3, "Left stick press"), (R3, "Right stick press")];
pub fn names(buttons: u16) -> String {
    let all: Vec<&str> = NAMES.iter().filter(|n| buttons & n.0 != 0).map(|n| n.1).collect();
    if all.is_empty() { "None".into() } else { all.join(", ") }
}
/// `button` now does `action`; what it did before gets the old buttons, if it has no other.
pub fn assign(l: &mut Layout, action: usize, button: u16) {
    let old = l.buttons[action] & !button;
    l.buttons[action] = button;
    for (i, b) in l.buttons.iter_mut().enumerate() {
        if i != action && *b & button != 0 {
            *b &= !button;
            if *b == 0 {
                *b = old;
            }
        }
    }
}

/// What the player chose.
#[derive(Clone, Copy)]
pub struct Setup {
    pub layout: Layout,
    /// Part of the stick's way that counts as rest; strength; up is down; `Settings::names`.
    pub dead: f32,
    pub speed: f32,
    pub invert: bool,
    pub names: i32,
    /// Engine and lift by how far a trigger is pulled; by how far the other stick is pushed.
    pub triggers: bool,
    pub lift: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Other,
    Fly,
    Menu,
}

pub struct Pad {
    hwnd: isize,
    held: u16,
    /// Pressed since last asked.
    pressed: u16,
    /// Left x, y, right x, y.
    stick: [f32; 4],
    /// How far they are pulled, rest taken out: left, right.
    trigger: [f32; 2],
    pub setup: Setup,
    /// Our menu is open: nothing is for the game. It takes the buttons with `for_menu`.
    pub menu: bool,
    /// Select was pressed.
    pub open: bool,
    /// Buttons held since before the mode changed: not seen until let go.
    block: u16,
    mode: Mode,
    /// When the game last asked for flying or pointer.
    asked: Option<Instant>,
    /// Steers with the pad (else mouse or keys).
    used: bool,
    /// The game last asked a yes or no question.
    asks: Option<Instant>,
    /// Of A and B: held for an answer, not for flying.
    answer: u16,
    repeat: Option<Instant>,
    /// Direction to jump to in the menu.
    jump: u16,
    pub test: Option<(u16, [f32; 4], [f32; 2])>,
}
pub static PAD: Mutex<Pad> = Mutex::new(Pad { hwnd: 0, held: 0, pressed: 0, stick: [0.0; 4], trigger: [0.0; 2], setup: Setup { layout: SCHEMES[0].1, dead: 0.18, speed: 1.0, invert: false, names: 0, triggers: true, lift: true }, menu: false, open: false, block: 0, mode: Mode::Other, asked: None, used: false, asks: None, answer: 0, repeat: None, jump: 0, test: None });

pub fn pad() -> std::sync::MutexGuard<'static, Pad> {
    PAD.lock().unwrap_or_else(|e| e.into_inner())
}

impl Pad {
    fn enter(&mut self, mode: Mode) {
        if self.mode != mode {
            self.mode = mode;
            self.block = self.held;
            self.pressed = 0;
            self.jump = 0;
        }
        self.asked = Some(Instant::now());
    }
    fn held(&self) -> u16 {
        self.held & !self.block
    }
    fn take(&mut self) -> u16 {
        std::mem::take(&mut self.pressed) & !self.block
    }
    /// The game asked for the pad a moment ago: it is flying or in a menu (no film, no loading).
    fn in_use(&self) -> bool {
        self.asked.is_some_and(|t| t.elapsed() < Duration::from_millis(400))
    }
    pub fn may_open(&self) -> bool {
        self.in_use() && self.mode != Mode::Other
    }
    pub fn flying(&self) -> bool {
        self.mode == Mode::Fly
    }
    pub fn set_menu(&mut self, open: bool) {
        (self.menu, self.open) = (open, false);
        (self.block, self.pressed, self.jump) = (self.held, 0, 0);
        self.asked = Some(Instant::now());
    }
    /// Buttons for our menu: pressed, or a direction (the sticks too) held for a while.
    pub fn for_menu(&mut self) -> u16 {
        let pressed = self.take();
        let far = |v: f32| v.abs() > 0.5;
        let s = self.stick;
        let (x, y) = (if far(s[0]) { s[0] } else { s[2] }, if far(s[1]) { s[1] } else { s[3] });
        let mut way = self.held() & (UP | DOWN | LEFT | RIGHT);
        if way == 0 {
            way = if far(y) { if y > 0.0 { UP } else { DOWN } } else if far(x) { if x > 0.0 { RIGHT } else { LEFT } } else { 0 };
        }
        let now = Instant::now();
        if way != self.jump {
            self.jump = way;
            self.repeat = Some(now + Duration::from_millis(400));
            return pressed | way;
        }
        if way != 0 && self.repeat.is_some_and(|t| now > t) {
            self.repeat = Some(now + Duration::from_millis(90));
            return pressed | way;
        }
        pressed
    }
    /// For assigning: the button just pressed. Some(0): never mind.
    pub fn asked_button(&mut self) -> Option<u16> {
        let pressed = self.take();
        if pressed & (START | BACK) != 0 { Some(0) } else { NAMES.iter().map(|n| n.0).find(|b| pressed & b != 0) }
    }
    /// The steering stick (dead zone out, finer near the middle), and the other one.
    fn sticks(&self) -> ([f32; 2], [f32; 2]) {
        let s = &self.setup;
        let l = shaped([self.stick[0], self.stick[1]], s.dead);
        let r = shaped([self.stick[2], self.stick[3]], s.dead);
        let (a, b) = if s.layout.right { (r, l) } else { (l, r) };
        ([a[0] * s.speed, a[1] * s.speed * if s.invert { -1.0 } else { 1.0 }], b)
    }
}

fn shaped([x, y]: [f32; 2], dead: f32) -> [f32; 2] {
    let far = x.hypot(y);
    // From 0 at the edge of the rest zone to 1.
    let k = if far > dead.max(0.01) { ((far.min(1.0) - dead) / (1.0 - dead)).powf(1.4) / far } else { 0.0 };
    [x * k, y * k]
}

/// A key for the game, by its place on the keyboard.
pub fn key(hwnd: isize, scan: isize) {
    unsafe {
        let h = Some(HWND(hwnd as *mut _));
        let _ = PostMessageA(h, WM_KEYDOWN, WPARAM(0), LPARAM(scan << 16 | 1));
        let _ = PostMessageA(h, WM_KEYUP, WPARAM(0), LPARAM(scan << 16 | 1));
    }
}
pub const ESC: isize = 1;
const KEY_Y: isize = 0x15;
const KEY_N: isize = 0x31;

type GetState = unsafe extern "system" fn(u32, *mut [u8; 16]) -> u32;

pub fn start(hwnd: HWND) {
    let first = {
        let mut p = pad();
        std::mem::replace(&mut p.hwnd, hwnd.0 as isize) == 0
    };
    if first {
        std::thread::spawn(|| unsafe { run() });
    }
}

unsafe fn run() {
    let module = LoadLibraryW(w!("xinput1_4.dll")).or_else(|_| LoadLibraryW(w!("xinput9_1_0.dll")));
    let state: Option<GetState> = module.ok().and_then(|m| GetProcAddress(m, s!("XInputGetState"))).map(|f| std::mem::transmute(f));
    let mut slot = None;
    let mut look = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(4));
        let mut b = [0u8; 16];
        if let Some(f) = state {
            if slot.is_some_and(|i| f(i, &mut b) != 0) {
                slot = None;
                b = [0; 16];
            }
            // Empty places are slow to ask.
            if slot.is_none() && Instant::now() >= look {
                look = Instant::now() + Duration::from_secs(1);
                slot = (0..4).find(|i| f(*i, &mut b) == 0);
                if let Some(i) = slot {
                    log(&format!("pad {i}"));
                }
            }
        }
        let axis = |i: usize| i16::from_le_bytes([b[i], b[i + 1]]) as f32 / 32767.0;
        let mut held = u16::from_le_bytes([b[4], b[5]]) & !(LT | RT);
        held |= if b[6] > 60 { LT } else { 0 } | if b[7] > 60 { RT } else { 0 };
        let mut stick = [axis(8), axis(10), axis(12), axis(14)];
        let mut trigger = [b[6], b[7]].map(|v| ((v as f32 - 20.0) / 225.0).clamp(0.0, 1.0));
        let mut p = pad();
        if GetForegroundWindow().0 as isize != p.hwnd {
            (held, stick, trigger) = (0, [0.0; 4], [0.0; 2]);
        }
        if let Some(t) = p.test {
            (held, stick, trigger) = t;
        }
        p.pressed |= held & !p.held;
        p.held = held;
        p.block &= held;
        (p.stick, p.trigger) = (stick, trigger);
        p.used |= held != 0 || p.sticks() != ([0.0; 2], [0.0; 2]);
        if p.menu {
            continue;
        }
        // Films and the like: nobody asks for the pad.
        if !p.in_use() {
            p.enter_other();
            if p.take() & (A | B | X | START | BACK) != 0 {
                key(p.hwnd, ESC);
            }
        }
    }
}

impl Pad {
    fn enter_other(&mut self) {
        let asked = self.asked;
        self.enter(Mode::Other);
        self.asked = asked;
    }
}

type Pointer = unsafe extern "C" fn(*mut f32, *mut f32, *mut u32);

/// The mouse was moved or a flying key is down: these steer again.
unsafe fn other_input() -> bool {
    let key = |at: usize| get::<u8>(0x8c0860 + get::<u8>(at) as usize) & 3 != 0;
    get::<i32>(0x8c4bc8) != 0 || get::<i32>(0x8c4bcc) != 0 || (0..4).any(|i| key(0x8c4a34 + i))
}

/// The kind of steering the game works out the turn with: 0 joystick, 1 and 3 keys (only more or less than half way, then
/// faster and faster), 2 and 4 in proportion. Its own setting, but a joystick while the pad steers.
static mut KIND: u32 = 3;
const SETTING: usize = 0x8c57a0;

/// The submarine (411181) and what is steered from afar (459718) look there.
pub unsafe fn proportional() {
    let at = [0x411183, 0x459719];
    if get::<[u8; 2]>(0x411181) != [0x8b, 0x0d] || get::<u8>(0x459718) != 0xa1 || at.iter().any(|a| get::<usize>(*a) != SETTING) {
        log("steering: other code there, left alone");
        return;
    }
    for a in at {
        put(a, &raw const KIND as usize);
    }
}

/// How far forward, reverse, engines up and down are asked for (1: as by a key).
static mut FAR: [f32; 4] = [1.0; 4];

/// The game says itself where the submarine goes (docking).
unsafe fn led() -> bool {
    get::<u32>(0x8c5810) != 0
}

/// 410fab-411046, the speed: grows by a fixed step up to the most (or to the most backwards), else fades. Here the most is as
/// far as asked for. `own`: the submarine's data; +30h speed, +50h its most.
unsafe extern "C" fn engine(own: usize) {
    const STEP: f32 = 0.00015;
    const BACK: f32 = -0.001;
    let (forward, back) = (get::<u32>(0x8c4a40) != 0, get::<u32>(0x8c4a58) != 0);
    let far = if led() { [1.0; 2] } else { [FAR[0], FAR[1]] };
    let speed = get::<f32>(own + 0x30);
    let faded = speed * get::<f32>(0x520038 + 8 * 4);
    let new = if forward && !back {
        let to = get::<f32>(own + 0x50) * far[0];
        // (faster than its most, by a push: the game leaves it so)
        if speed < to { (speed + STEP).min(to) } else if far[0] < 1.0 { faded.max(to) } else { speed }
    } else if back && !forward {
        let to = BACK * far[1];
        if speed > to { (speed - STEP).max(to) } else if far[1] < 1.0 { faded.min(to) } else { speed }
    } else {
        faded
    };
    put(own + 0x30, new);
}

/// 41112d: up and down, the push of the two engines at the sides (+28h, +2Ch).
unsafe extern "C" fn lift(own: usize) {
    let far = if led() { 1.0 } else if get::<u32>(0x8c4a88) != 0 { FAR[3] } else { FAR[2] };
    let push = f32::from_bits(0x3b1a0275) * far;
    put(own + 0x28, push);
    put(own + 0x2c, push);
}

pub unsafe fn by_degrees() {
    let old: [(usize, &[u8]); 2] = [(0x410fab, &[0xa1, 0x40, 0x4a, 0x8c, 0, 0x85, 0xc0, 0x74, 0x42]), (0x41112d, &[0xc7, 0x47, 0x28, 0x75, 0x02, 0x1a, 0x3b, 0xc7, 0x47, 0x2c, 0x75, 0x02, 0x1a, 0x3b])];
    if old.iter().any(|(at, b)| std::slice::from_raw_parts(*at as *const u8, b.len()) != *b) {
        log("engines: other code there, left alone");
        return;
    }
    // push edi; call; pop ecx; and on (jmp, or nothing)
    for (at, to, end) in [(0x410fab, engine as *const () as usize, 0x411046), (0x41112d, lift as *const () as usize, 0x41113b)] {
        put(at, [0x57u8, 0xe8]);
        put(at + 2, to.wrapping_sub(at + 6));
        put(at + 6, [0x59u8, 0xe9]);
        put(at + 8, usize::wrapping_sub(end, at + 12));
    }
}

/// 462520: buttons, x, y (-1 to 1) and the ten actions (18h bytes each; +10h = pressed from outside).
pub unsafe extern "C" fn fly(buttons: *mut u32, x: *mut f32, y: *mut f32) {
    let (stick, used) = {
        let mut p = pad();
        p.enter(Mode::Fly);
        if other_input() && p.sticks() == ([0.0; 2], [0.0; 2]) && p.held == 0 {
            p.used = false;
        }
        let (steer, other) = if p.menu { ([0.0; 2], [0.0; 2]) } else { p.sticks() };
        let held = if p.menu { 0 } else { p.held() };
        let table = if get::<u32>(0x8c5804) != 0 { 0x8c4920 } else { 0x8c4a40 };
        // While the game asks something A and B are the answer only, until they are let go.
        let asks = p.asks.is_some_and(|t| t.elapsed() < Duration::from_millis(150));
        if asks {
            p.answer |= A | B;
        } else {
            p.answer &= held;
        }
        let act = held & !p.answer;
        let layout = p.setup.layout;
        // How far the other stick asks for this one.
        let by_stick = |i: usize| match layout.other {
            1 | 2 if i == layout.other as usize * 2 - 2 => other[1].max(0.0),
            1 | 2 if i == layout.other as usize * 2 - 1 => (-other[1]).max(0.0),
            _ => 0.0,
        };
        let setup = p.setup;
        for (i, b) in layout.buttons.into_iter().enumerate() {
            let mut far = 0f32;
            if i < 4 && setup.triggers {
                for (t, pulled) in [LT, RT].into_iter().zip(p.trigger) {
                    if b & t != 0 && p.block & t == 0 && !p.menu {
                        far = far.max(pulled);
                    }
                }
                far = if act & b & !(LT | RT) != 0 { 1.0 } else { far };
            } else if act & b != 0 {
                far = 1.0;
            }
            let s = by_stick(i);
            far = far.max(if !setup.lift { (s > 0.3) as u32 as f32 } else if s > 0.03 { s } else { 0.0 });
            // (its key works as ever)
            let key = get::<u8>(0x8c0860 + get::<u8>(table + i * 0x18 + 0x14) as usize) & 3 != 0;
            if i < 4 {
                FAR[i] = if key || far == 0.0 { 1.0 } else { far };
            }
            if far > 0.0 {
                put(table + i * 0x18 + 0x10, 1u32);
            }
        }
        let pressed = if p.menu { 0 } else { p.take() };
        p.open |= pressed & BACK != 0;
        for (b, k) in [(A, KEY_Y), (B, KEY_N), (START, ESC)] {
            if pressed & b != 0 && (asks || b & (A | B) == 0) {
                key(p.hwnd, k);
            }
        }
        (steer, p.used)
    };
    std::mem::transmute::<usize, unsafe extern "C" fn(*mut u32, *mut f32, *mut f32)>(0x462520)(buttons, x, y);
    KIND = if used { 0 } else { get(SETTING) };
    if used {
        *x = stick[0];
        *y = -stick[1];
    }
}

/// "Yes" was pressed ([8c5870])? The game looks only while it asks (41b90f, 4820ce; 458dae wants it in ecx).
pub unsafe extern "C" fn yes() -> u32 {
    pad().asks = Some(Instant::now());
    get(0x8c5870)
}
#[unsafe(naked)]
pub unsafe extern "C" fn yes_ecx() -> u32 {
    std::arch::naked_asm!("call {}", "mov ecx, eax", "ret", sym yes)
}

/// 41ee20: a message is broken into lines. "(Y/N)" names the pad's buttons if that is in use.
pub unsafe extern "C" fn message(to: *mut u8, text: *const i8, width: *mut i32) -> i32 {
    let mut t = std::ffi::CStr::from_ptr(text).to_bytes_with_nul().to_vec();
    let p = pad();
    if p.setup.names == 1 || p.setup.names == 0 && p.used {
        for i in 4..t.len() {
            if t[i - 4] == b'(' && t[i - 2] == b'/' && t[i] == b')' {
                (t[i - 3], t[i - 1]) = (b'A', b'B');
            }
        }
    }
    drop(p);
    std::mem::transmute::<usize, unsafe extern "C" fn(*mut u8, *const u8, *mut i32) -> i32>(0x41ee20)(to, t.as_ptr(), width)
}

static mut LAST: Option<Instant> = None;
const PLACE: usize = 0x4d93b8;

/// 4276d0 in the menus: the pointer (-1 to 1) and its buttons.
pub unsafe extern "C" fn pointer(x: *mut f32, y: *mut f32, buttons: *mut u32) {
    let mut p = pad();
    p.enter(Mode::Menu);
    let now = Instant::now();
    let dt = LAST.replace(now).map_or(0.0, |t| (now - t).as_secs_f32().min(0.05));
    let (held, pressed) = if p.menu { (0, 0) } else { (p.held(), p.take()) };
    if !p.menu {
        // (either stick)
        let dead = p.setup.dead;
        let (l, r) = (shaped([p.stick[0], p.stick[1]], dead), shaped([p.stick[2], p.stick[3]], dead));
        put(PLACE, get::<f32>(PLACE) + (l[0] + r[0]) * dt * 1.5);
        put(PLACE + 4, get::<f32>(PLACE + 4) - (l[1] + r[1]) * dt * 2.0);
    }
    p.open |= pressed & BACK != 0;
    let way = |b: u16| [UP, DOWN, LEFT, RIGHT].into_iter().find(|w| b & w != 0).unwrap_or(0);
    if way(pressed) != 0 {
        p.jump = way(pressed);
        p.repeat = Some(now + Duration::from_millis(400));
    } else if way(held) != 0 && p.repeat.is_some_and(|t| now > t) {
        p.jump = way(held);
        p.repeat = Some(now + Duration::from_millis(150));
    }
    if pressed & (B | START) != 0 {
        key(p.hwnd, ESC);
    }
    drop(p);
    std::mem::transmute::<usize, Pointer>(0x4276d0)(x, y, buttons);
    *buttons |= (held & A != 0) as u32 | ((held & X != 0) as u32) << 1;
}

/// The widget at a place, as 449c90 looks for it.
unsafe fn widget(root: usize, x: i32, y: i32) -> usize {
    let hit = std::mem::transmute::<usize, unsafe extern "C" fn(usize, *mut [i32; 3], usize) -> usize>(0x449340);
    let mut at = [x, y, 0];
    let mut found = 0;
    for part in [0x20, 0x1c] {
        let w = get::<usize>(root + part);
        if w != 0 {
            found = hit(w, &mut at, found);
        }
    }
    found
}

/// Handlers of panels: text, the lists for sale and in the hold, the submarine, the missions' list and picture.
const PANELS: [usize; 6] = [0x464580, 0x476380, 0x476450, 0x477090, 0x41d530, 0x42d950];

/// All widgets of the menu, found by asking for every place: middle and half size.
unsafe fn widgets(root: usize, off: [i32; 2]) -> Vec<(usize, [f32; 2], [f32; 2])> {
    const STEP: usize = 5;
    let mut found: HashMap<usize, Vec<[i32; 2]>> = HashMap::new();
    for y in (2..480).step_by(STEP) {
        for x in (2..640).step_by(STEP) {
            let w = widget(root, x - off[0], y - off[1]);
            if w != 0 {
                found.entry(w).or_default().push([x, y]);
            }
        }
    }
    let mut list = Vec::new();
    for (w, at) in found {
        // Backgrounds and panels are no buttons.
        if PANELS.contains(&unsafe { get::<usize>(get(w + 0x24)) }) || at.len() * STEP * STEP > 640 * 480 / 5 {
            continue;
        }
        let side = |i: usize| (at.iter().map(|p| p[i]).min().unwrap_or(0) as f32, at.iter().map(|p| p[i]).max().unwrap_or(0) as f32);
        let ((l, r), (t, b)) = (side(0), side(1));
        // The main menu has a hidden one of 5x10 dots in the corner.
        if r - l + b - t < 20.0 {
            continue;
        }
        let mid = [(l + r) / 2.0, (t + b) / 2.0];
        // A place that is surely the widget's.
        let far = |p: &[i32; 2]| (p[0] as f32 - mid[0]).hypot(p[1] as f32 - mid[1]);
        let to = at.iter().min_by(|p, q| far(p).total_cmp(&far(q))).unwrap_or(&at[0]);
        list.push((w, [to[0] as f32, to[1] as f32], [(r - l) / 2.0, (b - t) / 2.0]));
    }
    list.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]).then(a.1[0].total_cmp(&b.1[0])));
    list
}

pub static mut SHOW: bool = false;

/// The tab of our menu that a button of the game's main menu asks for.
pub static mut WANT_TAB: Option<usize> = None;
/// The game's own Controls page is to be opened, once its main menu is there.
pub static mut OWN_PAGE: bool = false;
/// The main menu was last seen.
static mut MAIN: Option<Instant> = None;
pub unsafe fn main_menu() -> bool {
    MAIN.is_some_and(|t| t.elapsed() < Duration::from_millis(100))
}
/// In place of the pages behind "Graphics", "Audio" and "Controls" (484ac7, 484adb, 484ad1).
pub unsafe extern "C" fn graphics() {
    WANT_TAB = Some(1);
}
pub unsafe extern "C" fn audio() {
    WANT_TAB = Some(2);
}
pub unsafe extern "C" fn controls() {
    WANT_TAB = Some(3);
}

/// 449c90: the menu's widgets get the pointer. The D-pad moves it from one to the next, seen in the next frame.
pub unsafe extern "C" fn dispatch(root: usize, x: i32, y: i32, buttons: u32) -> usize {
    if root == get::<usize>(0x8bf1c0) {
        if std::mem::take(&mut OWN_PAGE) {
            // (as its button did, 484ad1; the page leaves only 4 bytes in control.cfg)
            std::mem::transmute::<usize, unsafe extern "C" fn()>(0x431a10)();
            crate::menu::save_game_options();
        }
        MAIN = Some(Instant::now());
    }
    let jump = std::mem::take(&mut pad().jump);
    let held_by_one = get::<usize>(0x4e3aac) != 0;
    if (jump != 0 || SHOW) && !held_by_one {
        let at = [get::<f32>(PLACE) * 320.0 + 320.0, get::<f32>(PLACE + 4) * 240.0 + 240.0];
        let list = widgets(root, [at[0] as i32 - x, at[1] as i32 - y]);
        let on = widget(root, x, y);
        if std::mem::take(&mut SHOW) {
            for (w, p, s) in &list {
                log(&format!("widget {w:x} at {p:?} half {s:?} handler {:x}", get::<usize>(get(w + 0x24))));
            }
        }
        let (axis, sign) = match jump {
            UP => (1, -1.0),
            DOWN => (1, 1.0),
            LEFT => (0, -1.0),
            _ => (0, 1.0),
        };
        let cost = |p: &[f32; 2], s: &[f32; 2]| {
            let ahead = (p[axis] - at[axis]) * sign;
            let beside = ((p[1 - axis] - at[1 - axis]).abs() - s[1 - axis]).max(0.0);
            (ahead > 3.0).then_some(ahead + beside * 2.5)
        };
        let next = list.iter().filter(|w| w.0 != on).filter_map(|(_, p, s)| Some((cost(p, s)?, p)));
        if let (true, Some((_, p))) = (jump != 0, next.min_by(|a, b| a.0.total_cmp(&b.0))) {
            put(PLACE, (p[0] + 0.5 - 320.0) / 320.0);
            put(PLACE + 4, (p[1] + 0.5 - 240.0) / 240.0);
        }
    }
    std::mem::transmute::<usize, unsafe extern "C" fn(usize, i32, i32, u32) -> usize>(0x449c90)(root, x, y, buttons)
}
