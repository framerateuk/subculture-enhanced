//! What the menu holds, and what its options do.

use crate::crt_menu::Crt;
use crate::overlay::{Item, Menu, Row, Tab, Value};
use crate::pad;
use crate::settings::Settings;
use crate::{get, put};

const LINES: &[i32] = &[0, 480, 720, 1080, 1440, 2160];
const SAMPLES: &[i32] = &[1, 2, 4, 8];
const FAR: &[i32] = &[10, 15, 20];

/// On the game's Graphics page: 1 or 0. The last one only from the main menu (things are made differently).
const FLARE: usize = 0x8c58bc;
const WATER: usize = 0x8c58c0;
const QUALITY: usize = 0x8c4cb8;
/// What the game steers with, besides our controller: 0 joystick, 1 joypad (both the old kind), 3 keyboard, 4 mouse.
const DEVICE: usize = 0x4da084;
/// The game's own options: volumes (0 to 1), and whether left and right are swapped.
const MUSIC: usize = 0x4eb538;
const SWAP: usize = 0x4eb53c;
pub const EFFECTS: usize = 0x8c58b8;

/// Something to do once the menu is closed.
#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    MainMenu,
    /// The game's own Controls page (keyboard, mouse, joystick).
    Controls,
    Quit,
}

fn item(id: &str, label: &str, value: Value, hint: &str) -> Row {
    Row::Item { item: Item { id: id.into(), label: label.into(), value, hint: hint.into(), inactive: false }, depth: 0 }
}
fn choice(id: &str, label: &str, options: &[&str], index: i32, hint: &str) -> Row {
    item(id, label, Value::Choice { options: options.iter().map(|s| s.to_string()).collect(), index: (index.max(0) as usize).min(options.len() - 1) }, hint)
}
fn action(id: &str, label: &str, text: &str, hint: &str) -> Row {
    item(id, label, Value::Action(text.into()), hint)
}
fn percent(id: &str, label: &str, value: i32, (min, max, step): (i32, i32, i32), hint: &str) -> Row {
    item(id, label, Value::Number { value, min, max, step, suffix: "%".into() }, hint)
}
fn section(t: &str) -> Row {
    Row::Section(t.into())
}
fn at(list: &[i32], v: i32) -> i32 {
    list.iter().position(|l| *l == v).unwrap_or(list.len() - 1) as i32
}

/// What is behind our menu.
#[derive(Clone, Copy, PartialEq)]
pub enum Behind {
    Flying,
    MainMenu,
    Other,
}

/// `ask`: the action whose button is waited for.
pub fn build(s: &Settings, crt: &mut Crt, display: u32, behind: Behind, ask: Option<usize>) -> Menu {
    let flag = |at: usize| unsafe { (get::<i32>(at) != 0) as i32 };
    const ON_OFF: &[&str] = &["Off", "On"];
    let lines: Vec<String> = LINES.iter().map(|l| if *l == 0 { format!("Display ({display} lines)") } else { format!("{l} lines") }).collect();
    let lines: Vec<&str> = lines.iter().enumerate().filter(|(i, _)| LINES[*i] < display as i32).map(|(_, l)| l.as_str()).collect();
    let volume = |at: usize| unsafe { (get::<f32>(at) * 100.0).round() as i32 };

    let mut game = vec![section("Game"), action("resume", "Back to the game", "Resume", "The game waits while this menu is open.")];
    if behind == Behind::Flying {
        game.push(action("main", "The game's main menu", "Open", "Load a game, the game's own options. Continue there brings you back. Start does the same."));
    }
    game.push(section("Leave"));
    game.push(action("quit", "Quit Sub Culture", "Quit", "What happened since you last saved is lost."));

    let layout = s.layout();
    let mut names: Vec<&str> = pad::SCHEMES.iter().map(|p| p.0).collect();
    names.push("Your own");
    let about = pad::SCHEMES.get(s.scheme as usize).map_or("Your own buttons, as set below.", |p| p.2);
    let mut controls = vec![
        section("Controller"),
        choice("scheme", "Control scheme", &names, s.scheme, about),
        choice("right", "Steer with", &["Left stick", "Right stick"], layout.right as i32, ""),
        choice("other", "Other stick", &["Nothing", "Forward and reverse", "Engines up and down"], layout.other, ""),
        section("Buttons"),
    ];
    for (i, name) in pad::ACTIONS.iter().enumerate() {
        let text = if ask == Some(i) { "Press a button...".into() } else { pad::names(layout.buttons[i]) };
        controls.push(action(&format!("button:{i}"), name, &text, if ask == Some(i) { "Select or Esc: leave it as it was." } else { "Enter / A, then press the new button. What it did before gets the old one." }));
    }
    controls.extend([
        section("Stick"),
        percent("dead_zone", "Dead zone", s.dead_zone, (0, 60, 2), "How far the stick has to move before anything happens."),
        percent("speed", "Sensitivity", s.speed, (30, 200, 10), "How strongly the stick steers."),
        choice("invert", "Steering up and down", &["Normal", "Inverted"], s.invert, ""),
        section("Analogue"),
        choice("triggers", "Triggers", ON_OFF, s.triggers, "On: half a pull is half speed. Off: the engine is on or off, as in 1997."),
        choice("lift", "Other stick", ON_OFF, s.lift, "On: a small push moves you gently. Off: all or nothing, as in 1997."),
        section("Questions"),
        choice("names", "Yes and no are called", &["As last used", "A and B", "Y and N"], s.names, "In the game's messages. As last used: A / B with the controller, Y / N with the keyboard. All four always work."),
    ]);
    controls.push(section("Without a controller"));
    let device = unsafe { get::<i32>(DEVICE) };
    if [3, 4].contains(&device) {
        controls.push(choice("device", "Steer with", &["Keyboard", "Mouse"], device - 3, "The controller works with either."));
    }
    if behind != Behind::Other {
        controls.push(action("controls", "Keys and old joysticks", "Open", "The game's own page, where you choose the keys."));
    }
    let mut quality = choice("quality", "Quality rendering", ON_OFF, flag(QUALITY), if behind == Behind::MainMenu { "The game's own option." } else { "Can be changed when this menu is opened from the game's main menu." });
    if let Row::Item { item, .. } = &mut quality {
        item.inactive = behind != Behind::MainMenu;
    }

    let mut m = Menu::new(vec![
        Tab { title: "Game".into(), page: 0, rows: game },
        Tab {
            title: "Graphics".into(),
            page: 0,
            rows: vec![
                section("Picture"),
                choice("modern", "Renderer", &["Original (3dfx)", "Modern Renderer"], s.modern, "Original: 640 x 480, 4:3, as on the card of 1997."),
                choice("lines", "Resolution", &lines, at(LINES, s.lines), "Modern Renderer: how finely it is drawn; then scaled to the display."),
                choice("samples", "Anti-aliasing", &["Off", "2x", "4x", "8x"], at(SAMPLES, s.samples), "Modern Renderer: smooth edges."),
                choice("smooth", "Textures", &["Sharp", "Smooth"], s.smooth, ""),
                section("View"),
                choice("far", "Draw distance", &["Original", "1.5 times", "2 times"], at(FAR, s.far), "How far you can see through the water."),
                choice("wide", "Picture shape", &["Original (4:3)", "Whole screen"], s.wide, "Modern Renderer: whole screen shows more of the world at the sides, nothing is stretched."),
                choice("round", "Proportions", &["Original (wide)", "Corrected"], s.round, "Modern Renderer: the original showed the world a third too wide."),
                section("Effects"),
                choice("flare", "Lens flare", ON_OFF, flag(FLARE), ""),
                choice("water", "Water surface", ON_OFF, flag(WATER), ""),
                quality,
                section("Frame rate"),
                choice("show_fps", "Show frame rate", ON_OFF, s.show_fps, "Pictures a second, in the bottom-left corner."),
            ],
        },
        crt.tab(),
        Tab {
            title: "Audio".into(),
            page: 0,
            rows: vec![
                section("Volume"),
                percent("music", "Music", volume(MUSIC), (0, 100, 5), ""),
                percent("effects", "Sound effects", volume(EFFECTS), (0, 100, 5), "Heard once the game goes on."),
                section("Left and right"),
                choice("stereo", "Separation", &["Original (strong)", "Softer"], s.stereo, "Original: a sound a little to one side is almost silent on the other."),
                choice("swap", "Swap left and right", ON_OFF, unsafe { (get::<i32>(SWAP) != 0) as i32 }, ""),
            ],
        },
        Tab { title: "Controls".into(), page: 0, rows: controls },
    ]);
    m.heading = "SUB CULTURE ENHANCED".into();
    m.open = true;
    m
}

/// What was chosen besides the settings.
#[derive(Default)]
pub struct Chosen {
    pub act: Option<Act>,
    /// The action whose button is to be asked for.
    pub ask: Option<usize>,
    /// One of the game's own effects: a new picture is needed.
    pub draw: bool,
}

/// Do what was changed.
pub fn apply(m: &mut Menu, s: &mut Settings, crt: &mut Crt) -> Chosen {
    const SURE: &str = "Sure? Again";
    let mut out = Chosen::default();
    let (mut game, old) = (false, s.clone());
    for id in std::mem::take(&mut m.changed) {
        if id.starts_with("crt_") {
            if let Some(told) = crt.apply(m, &id) {
                m.status = told;
            }
            continue;
        }
        let Some(item) = m.item_mut(&id) else { continue };
        let mut layout = s.layout();
        match (&mut item.value, id.as_str()) {
            (Value::Action(_), "resume") => m.open = false,
            (Value::Action(_), "controls") => out.act = Some(Act::Controls),
            (Value::Action(_), "main") => out.act = Some(Act::MainMenu),
            // (asked once more)
            (Value::Action(t), "quit") if t != SURE => *t = SURE.into(),
            (Value::Action(_), "quit") => out.act = Some(Act::Quit),
            (Value::Action(_), l) => out.ask = l.strip_prefix("button:").and_then(|n| n.parse().ok()),
            (Value::Choice { index, .. }, "lines") => s.lines = LINES[*index],
            (Value::Choice { index, .. }, "samples") => s.samples = SAMPLES[*index],
            (Value::Choice { index, .. }, "far") => s.far = FAR[*index],
            (Value::Choice { index, .. }, "right") => {
                layout.right = *index == 1;
                s.set_layout(layout);
            }
            (Value::Choice { index, .. }, "other") => {
                layout.other = *index as i32;
                s.set_layout(layout);
            }
            (Value::Choice { index, .. }, "swap") => {
                unsafe { put(SWAP, *index as i32) };
                game = true;
            }
            (Value::Choice { index, .. }, name @ ("flare" | "water")) => {
                unsafe { put(if name == "flare" { FLARE } else { WATER }, *index as i32) };
                (game, out.draw) = (true, true);
            }
            (Value::Choice { index, .. }, "device") => {
                // (as the game's page does: 43166c, 4316be)
                let device = *index as i32 + 3;
                unsafe {
                    put(DEVICE, device);
                    std::mem::transmute::<usize, unsafe extern "C" fn(i32)>(0x462350)(device);
                }
                game = true;
            }
            (Value::Choice { index, .. }, "quality") => {
                if !item.inactive {
                    // (as the game does after reading its options: 48529c)
                    unsafe {
                        put(QUALITY, *index as i32);
                        std::mem::transmute::<usize, unsafe extern "C" fn(i32)>(0x484610)(*index as i32);
                    }
                    game = true;
                }
                out.draw = true;
            }
            (Value::Choice { index, .. }, name) => drop(s.set(name, *index as i32)),
            (Value::Number { value, .. }, "music") => {
                unsafe { put(MUSIC, *value as f32 / 100.0) };
                crate::music::set(*value as f32 / 100.0);
                game = true;
            }
            (Value::Number { value, .. }, "effects") => {
                unsafe { put(EFFECTS, *value as f32 / 100.0) };
                game = true;
            }
            (Value::Number { value, .. }, name) => drop(s.set(name, *value)),
            _ => {}
        }
    }
    if *s != old || game {
        let ok = (*s == old || s.save()) && (!game || save_game_options());
        m.status = if ok { "Saved".into() } else { "Could not be saved".into() };
    }
    if out.act.is_some() {
        m.open = false;
    }
    out
}

/// `control.cfg` as the game writes it when its options are left (485541): these pieces of its memory, one after the other.
pub fn save_game_options() -> bool {
    const PIECES: [(usize, usize); 13] = [(0x4da084, 4), (0x8c4a30, 10), (0x8c4860, 192), (0x8c4a10, 12), (0x4e7368, 4), (MUSIC, 4), (SWAP, 4), (EFFECTS, 4), (0x8c58bc, 4), (0x8c58c0, 4), (0x8c4cb8, 4), (0x8c58c4, 4), (0x8c5748, 4)];
    let all: Vec<u8> = PIECES.iter().flat_map(|(at, n)| unsafe { std::slice::from_raw_parts(*at as *const u8, *n) }.to_vec()).collect();
    std::fs::write("control.cfg", all).is_ok()
}
