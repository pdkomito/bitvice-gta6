//! The keys the player saved in the game, and the button presses of a menu.
//!
//! The game keeps a table of actions; the one of each menu action is right below. Everything is read only.

use crate::controls::PHONE;
use crate::typing::is_text;
use crate::bridge::{Outside, Bridge};
use bitvice_core::figures::{has_key, Hint};
use bitvice_core::painting::Hints;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Key {
    Accept,
    Back,
    Alt,
    Extra,
    TabLeft,
    TabRight,
    Up,
    Down,
    Left,
    Right,
}
pub const COUNT: usize = 10;

struct Action {
    name: &'static str,
    /// The game actions that do the same.
    actions: &'static [u32],
    default_key: u8,
    /// The pad button in XInput and its drawing.
    button: u16,
    hint: Hint,
}

const fn action(name: &'static str, actions: &'static [u32], default_key: u8, button: u16, hint: Hint) -> Action {
    Action { name, actions, default_key, button, hint }
}

const ACTIONS: [Action; COUNT] = [
    action("accept", &[0x43DB_F61F], 0x0D, 0x1000, Hint::Pad("A")),
    action("back", &[0x3085_88E6], 0x08, 0x2000, Hint::Pad("B")),
    action("alt", &[0xFBD7_B3E6], 0x20, 0x4000, Hint::Pad("X")),
    action("extra", &[0xD596_CFB0], 0x46, 0x8000, Hint::Pad("Y")),
    action("previous tab", &[0xCBD5_B26E], 0x51, 0x0100, Hint::Pad("LB")),
    action("next tab", &[0x110A_D1D2], 0x45, 0x0200, Hint::Pad("RB")),
    // The arrows of the keyboard have the same drawing as the D-pad.
    action("up", &[0x911C_B09E, 0x9CA9_7399], 0x26, 0x0001, Hint::Key(0x26)),
    action("down", &[0x4403_F97F, 0x6389_8D36], 0x28, 0x0002, Hint::Key(0x28)),
    action("left", &[0xAD7F_CC5B], 0x25, 0x0004, Hint::Key(0x25)),
    action("right", &[0x65F9_EC5B], 0x27, 0x0008, Hint::Key(0x27)),
];

/// The game actions behind the buttons of the menu.
pub fn menu_actions() -> impl Iterator<Item = u32> {
    ACTIONS.iter().flat_map(|a| a.actions.iter().copied())
}

const THIS_VERSION_ONLY: (u64, &[u8]) = (0x0677_FB61, b"OceanWaveSim");
const TABLE: u64 = 0x0AB7_7B90;

struct Reader(Outside);

impl Reader {
    fn read_from<const N: usize>(&self, pos: u64) -> Option<[u8; N]> {
        let mut d = [0; N];
        (self.0.memory)(pos, &mut d).then_some(d)
    }
    fn u32(&self, pos: u64) -> Option<u32> {
        self.read_from(pos).map(u32::from_le_bytes)
    }
    fn u64(&self, pos: u64) -> Option<u64> {
        self.read_from(pos).map(u64::from_le_bytes)
    }

    /// The number of an action. The table has groups of 16, with one flag byte per place; 0x80 is an empty place.
    fn number(&self, action: u32, groups: u64, how_many: u32) -> Option<u16> {
        let mut group = action / 128 % how_many;
        for _ in 0..how_many {
            let d: [u8; 0x90] = self.read_from(groups + group as u64 * 0x90)?;
            for i in 0..16 {
                let o = 0x10 + 8 * i;
                if d[i] as u32 == action % 128 && d[o..o + 4] == action.to_le_bytes() {
                    return Some(u16::from_le_bytes([d[o + 4], d[o + 5]]));
                }
            }
            if d[..16].contains(&0x80) {
                return None;
            }
            group = (group + 1) % how_many;
        }
        None
    }

    /// Up to 0xFE it is the Windows number, for the mouse too; from there on it is a pad button. F13 to F24 is
    /// TrueKeys pressing in the place of another. A use that is on wins over one that is off.
    fn of_action(&self, action: u64) -> Option<u8> {
        let mut spare = None;
        for i in 0..self.u32(action + 4)?.min(16) as u64 {
            let usage = self.u64(self.u64(action + 8)? + 8 * i)?;
            let cluster = self.u64(usage + 0x10)?;
            for j in 0..self.u32(cluster + 4)?.min(8) as u64 {
                let t = self.u32(self.u64(cluster + 8)? + 12 * j)?;
                if (1..=0xFE).contains(&t) && !(0x7C..=0x87).contains(&t) {
                    if self.read_from::<1>(usage + 0x41)?[0] != 0 {
                        return Some(t as u8);
                    }
                    spare = spare.or(Some(t as u8));
                }
            }
        }
        spare
    }

    /// The keys of the menu actions and the one of the phone.
    fn saved_keys(&self, base: u64) -> Option<([Vec<u8>; COUNT], Vec<u8>)> {
        let badge: [u8; 12] = self.read_from(base + THIS_VERSION_ONLY.0)?;
        if badge != THIS_VERSION_ONLY.1 {
            return None;
        }
        let table = base + TABLE;
        let how_many = self.u32(table + 0x30).filter(|n| (1..=1024).contains(n))?;
        let (groups, actions) = (self.u64(table + 0x38)?, self.u64(table + 0x48)?);
        let of = |list: &[u32]| {
            list.iter().filter_map(|a| self.of_action(actions + self.number(*a, groups, how_many)? as u64 * 0x160)).collect()
        };
        Some((std::array::from_fn(|i| of(ACTIONS[i].actions)), of(&[PHONE])))
    }
}

pub struct Keys {
    shows: [u8; COUNT],
    bound: [Vec<u8>; COUNT],
    /// The key that opens the phone; empty while it is not known.
    phone: Vec<u8>,
    read_at: f64,
    /// The pad is what is in hand.
    pub pad: bool,
    key_at: f64,
    /// Since when it is pressed and when it repeats.
    pressed: [Option<(f64, f64)>; COUNT],
    /// Waits for everything to be released before it counts: the press that opened the menu is not the menu's.
    release: bool,
    next_pad: f64,
    /// The page of the name is open, and whether the player is typing: the text keys stop being buttons.
    pub typing: Option<bool>,
}

impl Default for Keys {
    fn default() -> Self {
        Keys {
            shows: std::array::from_fn(|i| ACTIONS[i].default_key),
            bound: std::array::from_fn(|i| vec![ACTIONS[i].default_key]),
            phone: vec![],
            read_at: f64::NEG_INFINITY,
            pad: false,
            key_at: f64::NEG_INFINITY,
            pressed: [None; COUNT],
            release: true,
            next_pad: 0.0,
            typing: None,
        }
    }
}

impl Keys {
    /// Reads the saved keys; the player may have changed one, so it is done again at every open menu.
    pub fn verify(&mut self, p: &Bridge, now: f64) {
        if now - self.read_at < 30.0 {
            return;
        }
        self.read_at = now;
        let Some((saved_keys, phone)) = Reader(p.outside).saved_keys(p.game_base()) else {
            p.log_once(1, "could not read the player's keys: using the game's defaults");
            return;
        };
        self.phone = phone;
        let before = self.shows;
        let lady = |t: u8| saved_keys.iter().position(|s| s.contains(&t));
        for i in 0..COUNT {
            let default_key = ACTIONS[i].default_key;
            self.bound[i] = saved_keys[i].clone();
            // The default one works too, unless the player uses it for something else in the menu.
            if lady(default_key).is_none_or(|d| d == i) && !self.bound[i].contains(&default_key) {
                self.bound[i].push(default_key);
            }
            self.shows[i] = saved_keys[i].iter().copied().find(|t| has_key(*t)).unwrap_or(default_key);
        }
        if self.shows != before || p.first_time(2) {
            let t: Vec<String> = (0..COUNT).map(|i| format!("{}={:02X}", ACTIONS[i].name, self.shows[i])).collect();
            p.log_line(&format!("player's keys: {} phone={:02X?}", t.join(" "), self.phone));
        }
    }

    pub fn hints(&self) -> Hints {
        let d = |t: Key| if self.pad { ACTIONS[t as usize].hint } else { Hint::Key(self.shows[t as usize]) };
        Hints {
            accept: d(Key::Accept),
            back: d(Key::Back),
            tab_left: d(Key::TabLeft),
            tab_right: d(Key::TabRight),
            turn_left: d(Key::Alt),
            turn_right: d(Key::Extra),
            up: d(Key::Up),
            down: d(Key::Down),
            left: d(Key::Left),
            right: d(Key::Right),
        }
    }

    /// The key the player saved, or the default one.
    pub fn of_player(&self, t: Key) -> u8 {
        self.shows[t as usize]
    }

    /// Pressed in this frame, and not the repeat of someone holding it.
    pub fn just_pressed(&self, t: Key, now: f64) -> bool {
        self.pressed[t as usize].is_some_and(|(since, _)| since == now)
    }

    /// A menu has just opened.
    pub fn restart(&mut self) {
        self.release = true;
        self.pressed = [None; COUNT];
    }

    /// Is any menu key still pressed?
    pub fn any_down(&self) -> bool {
        self.release || self.pressed.iter().any(Option::is_some)
    }

    /// The keys and buttons that are down now.
    pub fn down(&mut self, p: &Bridge, now: f64) -> [bool; COUNT] {
        let front = (p.outside.in_front)();
        let button = |t: u8| self.typing.is_none_or(|is_typing| !is_text(t, is_typing));
        let keyboard: [bool; COUNT] = std::array::from_fn(|i| front && self.bound[i].iter().any(|t| button(*t) && (p.outside.key)(*t)));
        let (buttons, sticks) = self.pad_buttons(p, now, front);
        let buttons = buttons | sticks;
        std::array::from_fn(|i| keyboard[i] || buttons & ACTIONS[i].button != 0)
    }

    /// The button that opens the phone is down now. On the pad it is the D-pad only: the stick makes the player walk.
    pub fn phone_down(&mut self, p: &Bridge, now: f64) -> bool {
        const D_PAD_UP: u16 = 0x0001;
        let front = (p.outside.in_front)();
        front && self.phone.iter().any(|t| (p.outside.key)(*t)) || self.pad_buttons(p, now, front).0 & D_PAD_UP != 0
    }

    /// The pad buttons that are down, and the ones the left stick stands for.
    fn pad_buttons(&mut self, p: &Bridge, now: f64, front: bool) -> (u16, u16) {
        let (mut buttons, mut sticks) = (0, 0);
        if front && now >= self.next_pad {
            match (p.outside.pad)() {
                Some((b, x, y)) => {
                    const FAR: i16 = 19_000;
                    buttons = b;
                    for (yes, bit) in [(y > FAR, 1), (y < -FAR, 2), (x < -FAR, 4), (x > FAR, 8)] {
                        sticks |= if yes { bit } else { 0 };
                    }
                }
                // Asking for a pad that does not exist is slow.
                None => self.next_pad = now + 2.0,
            }
        }
        // The game gets the keyboard as if it were a pad: a button only counts without any key together, or right
        // before.
        if front && (1..=0xFEu8).any(|t| (p.outside.key)(t)) {
            self.key_at = now;
            self.pad = false;
        }
        if now - self.key_at <= 0.3 {
            return (0, 0);
        }
        self.pad |= buttons | sticks != 0;
        (buttons, sticks)
    }

    /// The presses of this frame, with repeat for whoever holds a key.
    pub fn update(&mut self, p: &Bridge, now: f64) -> [bool; COUNT] {
        let mut output = [false; COUNT];
        let pressed_now = self.down(p, now);
        if self.release {
            self.release = pressed_now.contains(&true);
            return output;
        }
        for i in 0..COUNT {
            self.pressed[i] = match (pressed_now[i], self.pressed[i]) {
                (false, _) => None,
                (true, None) => {
                    output[i] = true;
                    Some((now, now + 0.38))
                }
                (true, Some((since, next_at))) if now >= next_at && i != Key::Accept as usize && i != Key::Back as usize => {
                    output[i] = true;
                    Some((since, now + if now - since > 1.6 { 0.045 } else { 0.085 }))
                }
                (true, same) => same,
            };
        }
        output
    }
}
