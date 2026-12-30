//! `subculture.ini` beside the game: `name = number` lines. (The volumes are the game's own, in `control.cfg`.)

const FILE: &str = "subculture.ini";

macro_rules! settings {
    ($($(#[$doc:meta])* $name:ident = $default:expr;)*) => {
        #[derive(Clone, PartialEq)]
        pub struct Settings { $($(#[$doc])* pub $name: i32),* }
        impl Settings {
            pub fn load() -> Settings {
                let mut s = Settings { $($name: $default),* };
                for line in std::fs::read_to_string(FILE).unwrap_or_default().lines() {
                    let Some((k, v)) = line.split_once('=') else { continue };
                    let Ok(v) = v.trim().parse() else { continue };
                    match k.trim() { $(stringify!($name) => s.$name = v,)* _ => {} }
                }
                s
            }
            pub fn save(&self) -> bool {
                let mut t = String::new();
                $(t += &format!("{} = {}\r\n", stringify!($name), self.$name);)*
                std::fs::write(FILE, t).is_ok()
            }
            /// The menu's options have these names.
            pub fn set(&mut self, name: &str, v: i32) -> bool {
                match name { $(stringify!($name) => self.$name = v,)* _ => return false }
                true
            }
        }
    };
}

settings! {
    /// 1: the Modern Renderer, 0: as on the 3dfx card.
    modern = 1;
    /// Lines drawn (0: as many as the display has).
    lines = 0;
    /// Samples per pixel: 1, 2, 4, 8.
    samples = 8;
    /// The world over the whole width.
    wide = 1;
    /// Round things are round.
    round = 1;
    /// Draw distance in tenths of the original's.
    far = 20;
    smooth = 1;
    show_fps = 0;
    /// Left and right softer than the game had them.
    stereo = 1;
    /// Which of `pad::SCHEMES`; one more: the player's own (below).
    scheme = 0;
    /// The right stick steers. What the other one does: nothing, forward and back, engines up and down.
    right = 0;
    other = 0;
    /// The player's own buttons for the ten actions (0 all: never made).
    own0 = 0;
    own1 = 0;
    own2 = 0;
    own3 = 0;
    own4 = 0;
    own5 = 0;
    own6 = 0;
    own7 = 0;
    own8 = 0;
    own9 = 0;
    /// Percent.
    dead_zone = 18;
    speed = 100;
    /// Up on the stick is down.
    invert = 0;
    /// Engine and lift by degrees: with the triggers, with the other stick.
    triggers = 1;
    lift = 1;
    /// What messages call yes and no: as last used, A and B, Y and N.
    names = 0;
}

impl Settings {
    fn own(&mut self) -> [&mut i32; 10] {
        [&mut self.own0, &mut self.own1, &mut self.own2, &mut self.own3, &mut self.own4, &mut self.own5, &mut self.own6, &mut self.own7, &mut self.own8, &mut self.own9]
    }
    pub fn layout(&self) -> crate::pad::Layout {
        let presets = &crate::pad::SCHEMES;
        let mut s = self.clone();
        let own = s.own().map(|v| *v as u16);
        match presets.get(self.scheme as usize) {
            Some(p) => p.1,
            None if own == [0; 10] => presets[0].1,
            None => crate::pad::Layout { buttons: own, right: self.right != 0, other: self.other },
        }
    }
    /// This layout becomes the player's own.
    pub fn set_layout(&mut self, l: crate::pad::Layout) {
        for (to, b) in self.own().into_iter().zip(l.buttons) {
            *to = b as i32;
        }
        (self.right, self.other) = (l.right as i32, l.other);
        self.scheme = crate::pad::SCHEMES.len() as i32;
    }
}
