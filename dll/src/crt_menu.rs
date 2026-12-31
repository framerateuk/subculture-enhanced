//! The CRT tab of the menu, taken from the RAC Rally recomp: ShaderGlass's options for the game (see the crate `crt`), and
//! the file they are kept in.
//!
//! * Shader: on / off ("Active"), the library (ShaderGlass's browser: the CRT shaders,
//!   personal and community favourites, recent ones, search results; the package's pack
//!   holds RetroArch's crt category alone, a pack with more lists its categories too), the
//!   preset (Left / Right: previous / next, ShaderGlass's
//!   "Next"), search, favourite, random.
//! * Picture: pixel size (the shader's input), aspect ratio correction (presets and a
//!   custom ratio), output scale, flip, orientation; and in a group the hold-to-compare key,
//!   snapshots and profiles.
//! * Parameters: every parameter of the preset with its range and step (Enter / A: back
//!   to its default), saved per preset, paged when the panel cannot show them all.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crt::config::{ASPECT_RATIOS, CUSTOM_ASPECT, HOLD_KEYS, OUTPUT_SCALES, PIXEL_SIZES};
use crt::pack::UserParam;

use crate::overlay::{self, Item, Menu, Row, Tab, Value};

const TAB_TITLE: &str = "CRT";
/// Beside the game, as the snapshots and the profiles.
const FILE: &str = "subculturecrt.ini";

/// Libraries before the categories.
const ALL: usize = 0;
const FAVORITES: usize = 1;
const COMMUNITY: usize = 2;
const RECENT: usize = 3;
const SEARCH: usize = 4;
const FIRST_CATEGORY: usize = 5;
const RECENT_MAX: usize = 10;
const PROFILES: usize = 8;

/// The tab's state that is not a setting.
#[derive(Default)]
struct Ui {
    library: usize,
    search: String,
    /// The presets listed by the Shader item (pack indexes).
    list: Vec<usize>,
    /// The chosen preset's parameters.
    params: Vec<UserParam>,
    profile: usize,
    rng: u64,
}

/// What is kept in the file.
#[derive(Clone, Default, PartialEq)]
struct Settings {
    crt: crt::CrtSettings,
    favorites: Vec<String>,
    recent: Vec<String>,
    /// Parameters changed from their defaults, per preset.
    params: BTreeMap<String, Vec<(String, f32)>>,
}

impl Settings {
    /// `name = value` lines; `all`: with what is no part of a profile.
    fn text(&self, all: bool) -> String {
        let c = &self.crt;
        let mut t = String::new();
        let mut line = |k: &str, v: String| t += &format!("{k} = {v}\r\n");
        line("active", (c.active as i32).to_string());
        line("shader", c.preset.clone());
        line("pixel_size", PIXEL_SIZES[c.pixel_size].2.into());
        line("aspect_ratio", ASPECT_RATIOS[c.aspect].2.into());
        line("custom_aspect_ratio", c.custom_aspect.to_string());
        line("scale", OUTPUT_SCALES[c.scale].2.into());
        line("flip_h", (c.flip_h as i32).to_string());
        line("flip_v", (c.flip_v as i32).to_string());
        line("vertical", (c.vertical as i32).to_string());
        line("hold_key", c.hold_key.to_string());
        if all {
            self.favorites.iter().for_each(|k| line("favorite", k.clone()));
            self.recent.iter().for_each(|k| line("recent", k.clone()));
        }
        for (preset, list) in self.params.iter().filter(|p| all || *p.0 == c.preset) {
            for (name, v) in list {
                line("parameter", format!("{v} {name} | {preset}"));
            }
        }
        t
    }

    fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        let c = &mut s.crt;
        let of = |table: &[(f32, &str, &str)], v: &str| table.iter().position(|p| p.2 == v).unwrap_or(0);
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "active" => c.active = v == "1",
                "shader" => c.preset = v.into(),
                "pixel_size" => c.pixel_size = PIXEL_SIZES.iter().position(|p| p.2 == v).unwrap_or(0),
                "aspect_ratio" => c.aspect = of(ASPECT_RATIOS, v),
                "custom_aspect_ratio" => c.custom_aspect = v.parse().ok().filter(|v| (0.1..=10.0).contains(v)).unwrap_or(1.0),
                "scale" => c.scale = of(OUTPUT_SCALES, v),
                "flip_h" => c.flip_h = v == "1",
                "flip_v" => c.flip_v = v == "1",
                "vertical" => c.vertical = v == "1",
                "hold_key" => c.hold_key = v.parse().ok().filter(|v| *v < HOLD_KEYS.len()).unwrap_or(1),
                "favorite" => s.favorites.push(v.into()),
                "recent" => s.recent.push(v.into()),
                "parameter" => {
                    let Some((value, (name, preset))) = v.split_once(' ').and_then(|(a, b)| Some((a, b.split_once(" | ")?))) else { continue };
                    if let Some(value) = value.parse().ok().filter(|v: &f32| v.is_finite()) {
                        s.params.entry(preset.into()).or_default().push((name.into(), value));
                    }
                }
                _ => {}
            }
        }
        s
    }

    /// For the renderer: the chosen preset's parameters filled in.
    fn live(&self) -> crt::CrtSettings {
        let mut c = self.crt.clone();
        c.params = self.params.get(&c.preset).cloned().unwrap_or_default();
        c
    }
}

/// The filters: what is set, what the renderer sees of it, and the tab's state.
pub struct Crt {
    set: Settings,
    pub live: crt::SharedCrt,
    ui: Ui,
}

impl Crt {
    pub fn load() -> Crt {
        let path = crt::pack::default_path();
        let pack = match crt::Pack::open(&path) {
            Ok(p) => Some(std::sync::Arc::new(p)),
            Err(e) => {
                crate::log(&format!("no CRT shaders: {e}"));
                None
            }
        };
        let set = Settings::parse(&std::fs::read_to_string(FILE).unwrap_or_default());
        Crt { live: crt::CrtLive::new(set.live(), pack), set, ui: Ui::default() }
    }

    /// The key that shows the picture without the filter: what Windows calls it.
    pub fn hold_key(&self) -> Option<u32> {
        Some(self.set.crt.hold_scancode() as u32).filter(|k| *k != 0 && self.set.crt.active)
    }

    /// The size a picture is drawn at for the filter; None: no filter.
    pub fn lines(&self, picture: (u32, u32)) -> Option<(u32, u32)> {
        (self.set.crt.active && self.live.pack.is_some()).then(|| crt::config::input_size(self.set.crt.pixel_size(), picture))
    }

    /// For test runs: this shader (empty: off).
    pub fn test(&mut self, preset: &str) {
        self.set.crt.active = !preset.is_empty();
        self.set.crt.preset = preset.into();
        self.publish();
    }

    fn save(&self) -> bool {
        std::fs::write(FILE, self.set.text(true)).is_ok()
    }

    /// Tell the renderer about the settings.
    fn publish(&self) {
        let live = self.set.live();
        self.live.update(|c| *c = live);
    }

    /// The CRT tab for these settings.
    pub fn tab(&mut self) -> Tab {
        let s = &self.set;
        let Some(pack) = self.live.pack.clone() else {
            return Tab {
                title: TAB_TITLE.into(),
                page: 0,
                rows: vec![
                    Row::Section("Shader library not found".into()),
                    top(Item {
                        id: "crt_active".into(),
                        label: "CRT emulation".into(),
                        value: Value::Choice { options: vec!["Not available".into()], index: 0 },
                        hint: "crt-shaders.pak is missing beside the game.".into(),
                        inactive: true,
                    }),
                ],
            };
        };
        let cur = current(&pack, s);
        let (library, search, profile) = (self.ui.library, self.ui.search.clone(), self.ui.profile);
        let mut list = library_list(&pack, s, library, &search);
        if let Some(c) = cur {
            if !list.contains(&c) {
                list.insert(0, c);
            }
        }
        let params = cur.and_then(|i| pack.load(i, false).ok()).map(|d| d.user_params()).unwrap_or_default();
        let cols = overlay::value_columns("Shader", 0);
        let shader_names: Vec<String> = list.iter().map(|&i| shown_name(&pack, i, library, cols)).collect();
        let shader_index = cur.and_then(|c| list.iter().position(|&i| i == c)).unwrap_or(0);
        let key = cur.map(|c| pack.index.key(c)).unwrap_or_default();
        let favorite = s.favorites.contains(&key);
        let c = &s.crt;
        let mut rows = vec![
            Row::Section("Shader".into()),
            top(choice(
                "crt_active",
                "CRT emulation",
                vec!["Off".into(), "On".into()],
                c.active as usize,
                "A port of ShaderGlass: RetroArch's CRT shaders on the game's own 480 lines. Works with both renderers.",
            )),
            top(choice("crt_library", "Library", library_names(&pack, s, &search), library, "Which shaders the Shader option steps through: all CRT shaders, favourites, recent or search results.")),
            top(choice(
                "crt_shader",
                "Shader",
                shader_names,
                shader_index,
                &overlay::printable(&format!("{key}. Left / Right: previous / next in the library (ShaderGlass's Next).")),
            )),
            top(Item { id: "crt_search".into(), label: "Search".into(), value: Value::Text(search.clone()), hint: "Type part of a name: the matches become the library's search results.".into(), inactive: false }),
            top(choice("crt_favorite", "Favorite", vec!["No".into(), "Yes".into()], favorite as usize, "Adds the shader to (or removes it from) your personal favourites.")),
            top(action("crt_random", "Random shader", "ENTER", "Picks a shader at random from the library shown.")),
            Row::Section("Picture".into()),
            top(choice(
                "crt_pixel",
                "Pixel size",
                names(PIXEL_SIZES),
                c.pixel_size,
                "The picture the shader gets: the game draws at it. 480 lines is the game's own; xN: the screen divided by N.",
            )),
            top(choice("crt_aspect", "Aspect correction", names(ASPECT_RATIOS), c.aspect, "Pixels taller (1.2: a 4:3 screen, as in 1997) or wider than square; Stretch fills the window.")),
            sub(Item {
                id: "crt_custom".into(),
                label: "Custom ratio".into(),
                value: Value::Float { value: c.custom_aspect, min: 0.25, max: 4.0, step: 0.01, default: 1.0 },
                hint: "The height of a pixel relative to its width, for Aspect correction: Custom.".into(),
                inactive: c.aspect != CUSTOM_ASPECT,
            }),
            top(choice("crt_scale", "Scale", names(OUTPUT_SCALES), c.scale, "Free: the largest picture that fits. A percentage: of the game's picture height, centred.")),
            top(choice(
                "crt_flip",
                "Flip",
                vec!["None".into(), "Horizontal".into(), "Vertical".into(), "Both".into()],
                c.flip_h as usize + 2 * c.flip_v as usize,
                "Mirrors the picture before the shader.",
            )),
            top(choice("crt_orient", "Orientation", vec!["Horizontal".into(), "Vertical".into()], c.vertical as usize, "Vertical: the shader works on the picture turned a quarter (scanlines run down).")),
            Row::Group { title: "Keys, snapshot & profiles".into(), hint: "The hold-to-compare key, snapshots of the shader's picture, saved CRT setups.".into(), depth: 0, expanded: false },
            sub(choice(
                "crt_hold",
                "Hold to compare",
                HOLD_KEYS.iter().map(|k| k.1.to_string()).collect(),
                c.hold_key,
                "While this key is held the game is shown without the shader (ShaderGlass: hold Tab).",
            )),
            sub(action("crt_snapshot", "Take snapshot", "ENTER", "Saves the shader's picture as PNG in the snapshots folder beside the game.")),
            sub(choice("crt_profile", "Profile", (1..=PROFILES).map(|n| n.to_string()).collect(), profile, &profile_hint(profile))),
            sub(action("crt_save", "Save profile", "ENTER", "Stores this CRT setup (shader, picture options, parameters) in the profile above.")),
            sub(action("crt_load", "Load profile", "ENTER", "Brings back the CRT setup stored in the profile above.")),
            Row::Pager { label: "Parameters".into(), hint: format!("{} parameters of this shader. Left / Right: pages.", params.len()) },
        ];
        rows.extend(param_rows(s, &params));
        (self.ui.list, self.ui.params) = (list, params);
        Tab { title: TAB_TITLE.into(), rows, page: 0 }
    }

    /// Rebuild the tab in place, keeping the selected option, the open groups and the page.
    fn rebuild(&mut self, menu: &mut Menu) {
        let Some(t) = menu.tabs.iter().position(|t| t.title == TAB_TITLE) else { return };
        let selected = match menu.tabs[t].rows.get(menu.row) {
            Some(Row::Item { item, .. }) if menu.tab == t => Some(item.id.clone()),
            _ => None,
        };
        let expanded: Vec<String> = menu.tabs[t].rows.iter().filter_map(|r| if let Row::Group { title, expanded: true, .. } = r { Some(title.clone()) } else { None }).collect();
        let page = menu.tabs[t].page;
        let mut new = self.tab();
        for r in &mut new.rows {
            if let Row::Group { title, expanded: e, .. } = r {
                *e = expanded.contains(title);
            }
        }
        new.page = page;
        menu.tabs[t] = new;
        if menu.tab == t {
            if let Some(id) = selected {
                if let Some(i) = menu.tabs[t].rows.iter().position(|r| matches!(r, Row::Item { item, .. } if item.id == id)) {
                    menu.row = i;
                } else if id.starts_with("crt_param:") {
                    // the parameter is gone (another shader): the pager
                    menu.row = menu.tabs[t].pager().unwrap_or(0);
                }
            }
        }
    }

    /// The menu was closed: the shader in use goes to the top of Recent.
    pub fn closed(&mut self) {
        let Some(pack) = self.live.pack.clone().filter(|_| self.set.crt.active) else { return };
        let Some(key) = current(&pack, &self.set).map(|c| pack.index.key(c)) else { return };
        if self.set.recent.first() != Some(&key) {
            push_recent(&mut self.set, &key);
            self.save();
        }
    }

    /// Apply a change of the CRT tab's item `id`. Returns a note for the status line.
    pub fn apply(&mut self, menu: &mut Menu, id: &str) -> Option<String> {
        let pack = self.live.pack.clone()?;
        let (s, u) = (&mut self.set, &mut self.ui);
        let old = s.clone();
        let mut note = None;
        let mut again = false;
        match id {
            "crt_active" => s.crt.active = index(menu, id) == 1,
            "crt_library" => {
                u.library = index(menu, id);
                again = true;
            }
            "crt_shader" => {
                let i = index(menu, id);
                if let Some(&p) = u.list.get(i) {
                    choose(&pack, s, p);
                }
                again = true;
            }
            "crt_search" => {
                let text = match menu.item(id).map(|i| &i.value) {
                    Some(Value::Text(t)) => t.clone(),
                    _ => String::new(),
                };
                u.search = text;
                u.library = SEARCH;
                again = true;
            }
            "crt_favorite" => {
                if let Some(cur) = current(&pack, s) {
                    let key = pack.index.key(cur);
                    s.favorites.retain(|k| *k != key);
                    if index(menu, id) == 1 {
                        s.favorites.insert(0, key);
                    }
                }
                again = true;
            }
            "crt_random" => {
                let list = u.list.clone();
                let cur = current(&pack, s);
                let pick = {
                    if u.rng == 0 {
                        u.rng = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0x9e37_79b9, |d| d.as_nanos() as u64) | 1;
                    }
                    u.rng ^= u.rng << 13;
                    u.rng ^= u.rng >> 7;
                    u.rng ^= u.rng << 17;
                    u.rng
                };
                let pool: Vec<usize> = if list.len() > 1 { list.into_iter().filter(|&i| Some(i) != cur).collect() } else { (0..pack.index.presets.len()).collect() };
                if !pool.is_empty() {
                    choose(&pack, s, pool[(pick % pool.len() as u64) as usize]);
                }
                again = true;
            }
            "crt_pixel" => s.crt.pixel_size = index(menu, id).min(PIXEL_SIZES.len() - 1),
            "crt_aspect" => {
                s.crt.aspect = index(menu, id).min(ASPECT_RATIOS.len() - 1);
                if let Some(i) = menu.item_mut("crt_custom") {
                    i.inactive = s.crt.aspect != CUSTOM_ASPECT;
                }
            }
            "crt_custom" => {
                if let Some(Value::Float { value, .. }) = menu.item(id).map(|i| &i.value) {
                    s.crt.custom_aspect = *value;
                }
            }
            "crt_scale" => s.crt.scale = index(menu, id).min(OUTPUT_SCALES.len() - 1),
            "crt_flip" => {
                let f = index(menu, id);
                s.crt.flip_h = f & 1 != 0;
                s.crt.flip_v = f & 2 != 0;
            }
            "crt_orient" => s.crt.vertical = index(menu, id) == 1,
            "crt_hold" => s.crt.hold_key = index(menu, id).min(HOLD_KEYS.len() - 1),
            "crt_snapshot" => {
                if s.crt.active {
                    *self.live.snapshot.lock().unwrap() = Some("snapshots".into());
                    note = Some("Snapshot: taking it".to_string());
                } else {
                    note = Some("Snapshot: CRT emulation is off".to_string());
                }
            }
            "crt_profile" => {
                let slot = index(menu, id);
                u.profile = slot;
                if let Some(i) = menu.item_mut(id) {
                    i.hint = profile_hint(slot);
                }
            }
            "crt_save" => {
                let slot = u.profile;
                let path = profile_path(slot);
                let r = std::fs::create_dir_all(PROFILE_DIR).and_then(|_| std::fs::write(&path, s.text(false)));
                note = Some(match r {
                    Ok(()) => format!("Saved profile {}", slot + 1),
                    Err(e) => format!("Profile not saved: {e}"),
                });
                again = true;
            }
            "crt_load" => {
                let slot = u.profile;
                match std::fs::read_to_string(profile_path(slot)) {
                    Ok(t) => {
                        let p = Settings::parse(&t);
                        s.crt = p.crt.clone();
                        let params = p.params.get(&p.crt.preset).cloned().unwrap_or_default();
                        if params.is_empty() {
                            s.params.remove(&p.crt.preset);
                        } else {
                            s.params.insert(p.crt.preset.clone(), params);
                        }
                        note = Some(format!("Loaded profile {}", slot + 1));
                    }
                    Err(_) => note = Some(format!("Profile {} is empty", slot + 1)),
                }
                again = true;
            }
            "crt_reset" => {
                s.params.remove(&s.crt.preset.clone());
                again = true;
            }
            _ => {
                if let Some(name) = id.strip_prefix("crt_param:") {
                    let value = match menu.item(id).map(|i| &i.value) {
                        Some(Value::Float { value, .. }) => Some(*value),
                        _ => None,
                    };
                    let default = u.params.iter().find(|p| p.name == name).map(|p| p.default);
                    if let (Some(v), Some(d)) = (value, default) {
                        let preset = s.crt.preset.clone();
                        let preset = if preset.is_empty() { current(&pack, s).map(|c| pack.index.key(c)).unwrap_or_default() } else { preset };
                        s.crt.preset = preset.clone();
                        let list = s.params.entry(preset.clone()).or_default();
                        list.retain(|(n, _)| n != name);
                        if (v - d).abs() > f32::EPSILON * 4.0 * d.abs().max(1.0) {
                            list.push((name.to_string(), v));
                        }
                        if list.is_empty() {
                            s.params.remove(&preset);
                        }
                    }
                }
            }
        }
        if *s != old {
            self.publish();
            let saved = self.save();
            note = note.or(Some(if saved { "Saved" } else { "Could not be saved" }.into()));
        }
        if again {
            self.rebuild(menu);
        }
        note
    }
}

/// The RetroArch categories' first part ("crt", "ntsc", ...), sorted.
fn top_categories(pack: &crt::Pack) -> Vec<String> {
    let mut v: Vec<String> = pack.index.categories.iter().map(|c| c.split('/').next().unwrap_or(c).to_string()).collect();
    v.sort();
    v.dedup();
    v
}

/// The presets of library `lib`.
fn library_list(pack: &crt::Pack, s: &Settings, lib: usize, search: &str) -> Vec<usize> {
    let ix = &pack.index;
    let keys = |list: &[String]| list.iter().filter_map(|k| ix.find(k)).collect::<Vec<_>>();
    match lib {
        ALL => (0..ix.presets.len()).collect(),
        FAVORITES => keys(&s.favorites),
        COMMUNITY => ix.community.iter().map(|&i| i as usize).collect(),
        RECENT => keys(&s.recent),
        SEARCH => {
            let q = search.trim().to_lowercase();
            if q.is_empty() {
                return Vec::new();
            }
            (0..ix.presets.len()).filter(|&i| ix.key(i).to_lowercase().contains(&q)).collect()
        }
        _ => {
            let cats = top_categories(pack);
            let Some(top) = cats.get(lib - FIRST_CATEGORY) else { return Vec::new() };
            (0..ix.presets.len()).filter(|&i| ix.category(i).split('/').next() == Some(top.as_str())).collect()
        }
    }
}

fn library_names(pack: &crt::Pack, s: &Settings, search: &str) -> Vec<String> {
    let mut v = vec![
        format!("CRT shaders ({})", pack.index.presets.len()),
        format!("Personal favorites ({})", library_list(pack, s, FAVORITES, search).len()),
        format!("Community favorites ({})", pack.index.community.len()),
        format!("Recent ({})", library_list(pack, s, RECENT, search).len()),
        format!("Search results ({})", library_list(pack, s, SEARCH, search).len()),
    ];
    // the package's library is the CRT category alone: no category entries repeating it
    let cats = top_categories(pack);
    if cats.len() > 1 {
        for (k, c) in cats.iter().enumerate() {
            v.push(format!("{c} ({})", library_list(pack, s, FIRST_CATEGORY + k, search).len()));
        }
    }
    v
}

/// A preset's name as the Shader item shows it in library `lib`: the path below the
/// category, or the whole key; cut at the front to fit.
fn shown_name(pack: &crt::Pack, i: usize, lib: usize, cols: usize) -> String {
    let key = pack.index.key(i);
    let name = if lib >= FIRST_CATEGORY { key.split_once('/').map_or(key.clone(), |(_, r)| r.to_string()) } else { key };
    let name = overlay::printable(&name);
    let n = name.chars().count();
    if n <= cols { name } else { format!("\u{2026}{}", name.chars().skip(n - cols + 1).collect::<String>()) }
}

/// The chosen preset (its pack index): the setting's, or ShaderGlass's default.
fn current(pack: &crt::Pack, s: &Settings) -> Option<usize> {
    pack.index.find(&s.crt.preset).or(pack.index.default_preset.map(|d| d as usize)).or((!pack.index.presets.is_empty()).then_some(0))
}

fn choice(id: &str, label: &str, options: Vec<String>, index: usize, hint: &str) -> Item {
    let cols = overlay::value_columns(label, 0);
    let options = options.into_iter().map(|o| overlay::fit(&overlay::printable(&o), cols)).collect();
    Item { id: id.into(), label: label.into(), value: Value::Choice { options, index }, hint: hint.into(), inactive: false }
}

fn names(table: &[(impl Copy, &str, &str)]) -> Vec<String> {
    table.iter().map(|t| t.1.to_string()).collect()
}

fn action(id: &str, label: &str, text: &str, hint: &str) -> Item {
    Item { id: id.into(), label: label.into(), value: Value::Action(text.into()), hint: hint.into(), inactive: false }
}

fn top(item: Item) -> Row {
    Row::Item { item, depth: 0 }
}

fn sub(item: Item) -> Row {
    Row::Item { item, depth: 1 }
}

/// The parameter rows of the paged list.
fn param_rows(s: &Settings, params: &[UserParam]) -> Vec<Row> {
    let changed = s.params.get(&s.crt.preset);
    let mut rows = vec![top(action("crt_reset", "Reset all to defaults", "ENTER", "Every parameter of this shader back to the preset's value (ShaderGlass's Reset)."))];
    for p in params {
        let value = changed.and_then(|l| l.iter().find(|(n, _)| *n == p.name)).map_or(p.default, |v| v.1);
        let v = Value::Float { value: value.clamp(p.min.min(p.max), p.max.max(p.min)), min: p.min, max: p.max, step: p.step, default: p.default };
        let widest = match &v {
            Value::Float { min, max, step, default, .. } => [*min, *max, *default, -max.abs().max(min.abs())].iter().map(|x| overlay::float_text(*x, *step).chars().count()).max().unwrap_or(4),
            _ => 4,
        };
        let label_cols = 56usize.saturating_sub(2 + 1 + widest + 4);
        let desc = if p.description.trim().is_empty() { p.name.clone() } else { p.description.trim().to_string() };
        let label = overlay::fit(&overlay::printable(&desc), label_cols);
        let hint = overlay::printable(&format!(
            "{}: {} to {}, step {}, default {}. {}",
            p.name,
            overlay::float_text(p.min, p.step),
            overlay::float_text(p.max, p.step),
            if p.step > 0.0 { overlay::float_text(p.step, p.step) } else { "1/10".into() },
            overlay::float_text(p.default, p.step),
            if desc.chars().count() > label_cols { desc.as_str() } else { "Enter / A: default." }
        ));
        rows.push(top(Item { id: format!("crt_param:{}", p.name), label, value: v, hint: overlay::fit(&hint, 112), inactive: false }));
    }
    rows
}

const PROFILE_DIR: &str = "crt-profiles";

fn profile_path(slot: usize) -> PathBuf {
    PathBuf::from(PROFILE_DIR).join(format!("profile{}.ini", slot + 1))
}

/// What a profile holds, for the hint.
fn profile_hint(slot: usize) -> String {
    let what = std::fs::read_to_string(profile_path(slot)).ok().map(|t| {
        let p = Settings::parse(&t);
        if p.crt.preset.is_empty() { "ShaderGlass's default".to_string() } else { p.crt.preset }
    });
    match what {
        Some(w) => overlay::fit(&overlay::printable(&format!("Profile {}: {w}.", slot + 1)), 112),
        None => format!("Profile {} is empty.", slot + 1),
    }
}

fn index(menu: &Menu, id: &str) -> usize {
    match menu.item(id).map(|i| &i.value) {
        Some(Value::Choice { index, .. }) => *index,
        _ => 0,
    }
}

fn push_recent(s: &mut Settings, key: &str) {
    if key.is_empty() {
        return;
    }
    s.recent.retain(|k| k != key);
    s.recent.insert(0, key.to_string());
    s.recent.truncate(RECENT_MAX);
}

/// Choose preset `i`: the setting, the parameters' rows follow.
fn choose(pack: &crt::Pack, s: &mut Settings, i: usize) {
    s.crt.preset = pack.index.key(i);
}

