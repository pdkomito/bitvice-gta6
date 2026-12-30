//! The whole mod in a fake game, which imitates what is hard in the real one: objects that appear later without saying
//! which they are, money that arrives a few frames later, a save that changes midway, and a dead handle that would
//! bring everything down.

use bitvice::game::Mod;
use bitvice::props::{CARDS, SERVER};
use bitvice::bridge::*;
use bitvice::keys::{menu_actions, Pad};
use bitvice::glass::Route;
use bitvice_core::economy::*;
use bitvice_core::menu::{Balances, Screen, SHOPS};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::{c_void, CStr};
use std::sync::Mutex;

#[derive(Clone, Debug)]
struct Object {
    id: u64,
    model: u64,
    pos: V3,
    heading: f32,
    /// Lying down, in radians: zero for what stands.
    tilt: f32,
    frozen: bool,
    interior: i32,
    /// Deleted, it can still be found for a few frames.
    vanishes_at: i32,
    /// In the player's hand: it goes where the player goes.
    held: bool,
}

#[derive(Clone, Debug)]
struct PromptDot {
    id: i32,
    pos: V3,
    text: String,
    complete: bool,
}

/// A map icon: only the script that placed it removes it.
#[derive(Clone, Debug, PartialEq)]
struct Icon {
    id: i32,
    style: u32,
    pos: V3,
    name: u32,
    script: i32,
}
const MAP_FIGURE: u32 = 0x4D53_5052;
const MAP_STYLE: u32 = 0x4D53_5400;
const ICON_NAME: u32 = 0x7E57_0001;

/// The default order of the game's drawings, and the mod's, above everything on the screen.
const DEFAULT_ORDER: i32 = 4;
const SCREEN_ORDER: i32 = 5;
/// The screen the game makes for the phone and repaints every frame, and the number of the one it gives to the mod.
const GAME_SCREEN: i32 = 35;
const MOD_SCREEN: i32 = 32767;

/// The phone in the player's hand.
#[derive(Clone, Debug)]
struct Phone {
    id: u64,
    pos: V3,
    /// The screen it shows.
    screen: i32,
    vanishes_at: i32,
}

/// The screen the mod asked the game for.
#[derive(Clone, Debug, Default)]
struct Panel {
    /// Frames drawn on it, and the images it shows.
    draws: u32,
    shows: Vec<u64>,
    /// The last frame in which the mod drew on it, and in which it was on a phone.
    painted_at: i32,
    seen_at: i32,
}

/// How the game behaves with the phone: what the mod does not know before running in it.
#[derive(Clone, Debug)]
struct Style {
    /// The phone does not exist as an object.
    no_object: bool,
    /// Which phone it is.
    model: u64,
    /// Which way of putting it away works, from 1 to 4; 0 is none.
    lowers: u8,
    /// Back reaches the phone despite the lock.
    lock_leaks: bool,
    /// Which question gives the phone, from 0 to 3.
    lookup: usize,
    /// The other questions give something else the player is holding.
    other_thing: bool,
    /// Frames until the phone reaches the hand.
    arrives: i32,
    /// The number of the screen the game gives to the mod.
    screen: i32,
    /// vise-vfs is on: the game has the graphics cards as objects.
    in_3d: bool,
    /// The phone moves its highlight even with the arrows of the menu disabled.
    arrows_leak: bool,
    /// Which of the game's families of actions answer to a pad: 1 its menus, 2 its scripts, 4 its front end.
    families: u8,
    /// VISE hears that the old home screen is gone only 2.5 s after the phone closes, and takes it for the open one.
    late_notice: bool,
}

/// An interior: number, name, center and meters to the wall.
type Room = (i32, u64, V3, f32);

struct Game {
    frame: i32,
    manner: Style,
    hand: Option<Phone>,
    /// Since when the phone is open, and until when no question finds it.
    opened_since: Option<i32>,
    /// When the phone closed, and whether VISE lost the one that opened later.
    closed_at: Option<i32>,
    is_lost: bool,
    hidden_until: i32,
    /// Until this frame, the phone in hand has no screen of the game yet.
    screenless_until: i32,
    rooms: Vec<Room>,
    /// Each of the calls that can be heavy, with its frame; zero is a memory read.
    heavy_calls: Vec<(i32, u64)>,
    /// The frames that waited for an answer about a pad that does not exist.
    no_pad: Vec<i32>,
    /// A function that takes this many milliseconds.
    sluggish: Option<(u64, u64)>,
    order: i32,
    /// Straight drawings, in this frame and in the one before: zero, what is seen in the image, and the place.
    draws: Vec<(i32, u64, [f32; 4])>,
    draws_before: Vec<(i32, u64, [f32; 4])>,
    /// Where the drawings go, the mod's screen and what was drawn on it in this frame.
    target: i32,
    panel: Option<Panel>,
    in_panel: Vec<(u64, [f32; 4])>,
    /// How many times the mod put its screen on a phone.
    placed: usize,
    deliveries: usize,
    worst_deliveries: usize,
    all_deliveries: usize,
    /// Images of other mods, which count toward the limit of 64.
    other_images: usize,
    back_on_pad: i32,
    taps: Vec<(u8, bool)>,
    /// The key the game takes as Back, and when the phone handles each press: a few frames after the mod sees it.
    back_key: u8,
    before: [bool; 2],
    back_at: Vec<i32>,
    open_at: Vec<i32>,
    in_front: bool,
    texts: HashMap<u32, String>,
    overridden: HashMap<u32, String>,
    held_back: HashMap<u32, u32>,
    /// VISE no longer lets us call the game.
    leaving: bool,
    player: Option<V3>,
    heading: f32,
    interior: i32,
    minutes: i64,
    objects: Vec<Object>,
    /// Frame in which it appears, model and place.
    incoming: Vec<(i32, u64, V3)>,
    next: u64,
    erased_count: Vec<u64>,
    wallet: i64,
    bank: i64,
    /// BuckMe debits the game has not posted yet, and the inventory that does not answer.
    debits: Vec<(i32, i64)>,
    no_buckme: bool,
    bills: Vec<(i32, i64)>,
    refuse_bill: bool,
    refuse_objects: bool,
    /// Frames between the request and the object appearing.
    lag: i32,
    dots: Vec<PromptDot>,
    icons: Vec<Icon>,
    /// Figures and styles given to the map, and how many deliveries it still refuses.
    on_map: [usize; 2],
    map_refuses: usize,
    /// Size and the last frame in which it was drawn.
    images: HashMap<u64, (usize, usize, i32)>,
    /// A number made from the pixels of each image: the same place gets another one, and what counts is what is seen.
    contents: HashMap<u64, u64>,
    worst_loose: usize,
    saves: HashMap<String, Vec<u8>>,
    /// Each time the mod asked for a name, with its frame, and how long the first question about a name takes in each load:
    /// VISE reads the file of the save again.
    save_reads: Vec<(i32, String)>,
    save_takes: u64,
    read_in: HashSet<(String, u64)>,
    /// A name whose reading failed at this load: the game says nothing about it.
    failed_name: &'static str,
    generation: u64,
    present: i32,
    phone: bool,
    launched: bool,
    app: u32,
    /// The icon the phone highlights, which one VISE thinks it is (0 when it forgot), and whether Accept works on it.
    highlight: u32,
    known: u32,
    /// VISE says one frame later where the highlight went, and what it said in the frame before.
    says_late: bool,
    /// How many times the mod asked where the icons are: it may be slow.
    grids: usize,
    /// How many apps the story put before the others, on the home screen.
    unlocked: i32,
    known_before: u32,
    selectable: bool,
    /// How many times the phone filled its home screen, and the game's apps opened from it.
    fills: u64,
    others_opened: usize,
    /// Actions disabled in this frame, and the arrows of the frame before.
    off: Vec<u32>,
    /// Actions that keep their keys to themselves in this frame.
    kept: Vec<u32>,
    /// The interaction prompts take no key press in this frame.
    blocked: bool,
    arrows: [bool; 4],
    point: bool,
    about: i32,
    locks: HashMap<u32, i32>,
    events: Vec<(String, String)>,
    log_text: Vec<String>,
    disabled: usize,
    errors: Vec<String>,
    /// The sets of animations the mod asked for, with the frame of the request, and the clips it played on the player.
    anims: HashMap<u32, i32>,
    anim_requests: u32,
    /// The game never loads an animation.
    no_anims: bool,
    played: Vec<(i32, u32, u32)>,
}

thread_local! {
    static GAME: Cell<*mut Game> = const { Cell::new(std::ptr::null_mut()) };
    static KEYS: RefCell<[bool; 256]> = const { RefCell::new([false; 256]) };
    static BUTTONS: Cell<Option<u16>> = const { Cell::new(None) };
    /// The buttons of a pad that only the game reads, such as a DualSense: XInput knows nothing about it.
    static GAME_PAD: Cell<u16> = const { Cell::new(0) };
    static MEMORY: RefCell<HashMap<u64, Vec<u8>>> = RefCell::new(HashMap::new());
}

const BASE: u64 = 0x7FF6_0000_0000;

/// What a thread that is not the game's sees: the memory, whether there is a pad, and whether it has to wait. Only one test
/// at a time uses it.
static APART: Mutex<Option<HashMap<u64, Vec<u8>>>> = Mutex::new(None);
static PAD_APART: AtomicBool = AtomicBool::new(false);
static WAIT_APART: AtomicBool = AtomicBool::new(false);
static ONE_APART: Mutex<()> = Mutex::new(());

fn on_game_thread() -> bool {
    !GAME.get().is_null()
}
fn wait_apart() {
    while WAIT_APART.load(SeqCst) {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
fn find(m: &HashMap<u64, Vec<u8>>, pos: u64, to: &mut [u8]) -> bool {
    m.iter().any(|(o, d)| {
        let fits = pos >= *o && pos + to.len() as u64 <= o + d.len() as u64;
        if fits {
            to.copy_from_slice(&d[(pos - o) as usize..][..to.len()]);
        }
        fits
    })
}

fn v3(a: u64, b: u64) -> V3 {
    [f32::from_bits(a as u32), f32::from_bits((a >> 32) as u32), f32::from_bits(b as u32)]
}
fn pack_v3(v: V3) -> (u64, u64) {
    (v[0].to_bits() as u64 | (v[1].to_bits() as u64) << 32, v[2].to_bits() as u64)
}
fn distance(a: V3, b: V3) -> f32 {
    bitvice::prompts::distance(a, b)
}
fn text(p: *const i8) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_str().unwrap_or("NOT UTF-8").to_string() }
}
const PLAYER: u64 = 1;
/// What the player is holding that is not the phone.
const CUP: u64 = 4242;
const FLOOR: u64 = 0x9CE6_1954_D5D6_3565;
const EXISTS: u64 = 0xF848_F103_C6D3_7271;
const FIND: u64 = 0xB6C9_BC96_1EBC_05DD;
const CREATE: u64 = 0x5649_5345_4352_4F31;
const REQUEST_ANIMS: u64 = 0xCDE0_6B4B_579D_5D52;
const HAS_ANIMS: u64 = 0xFF64_BF35_D800_9017;
const REMOVE_ANIMS: u64 = 0xAC5C_C2B9_B89C_EBAF;
const INTERIOR_AT: u64 = 0xA3B9_6F8F_322C_9361;
const PHONE_MODEL: u64 = 0x27FF_07A6_69B1_98F4;
const OPEN: u32 = 0xE15D_E0A1;
const LEAVE: u32 = 0xDE4D_21CB;
const REMINDERS: u32 = 0x42AB_4B87;
/// BitVice's icon on the phone's home screen, and the one above it: an app the game does not let open.
const APP: u32 = 77;
const PHONE: u32 = 0x4CF8_71D0;
const FADED: u32 = 0x5E18_DE2B;
/// The home screen: BitVice is the third icon of the last row, and the others are any apps of the game.
const ICONS: i32 = 16;
const OTHER: u32 = 0x1000;
/// An app that the story unlocks.
const NEW: u32 = 0x2000;
fn icon_at(slot: i32) -> u32 {
    match slot { 14 => APP, 10 => FADED, _ => OTHER + slot as u32 }
}
fn slot_of(icon: u32) -> i32 {
    match icon { APP => 14, FADED => 10, _ => (icon - OTHER) as i32 }
}
/// Two of the texts that tell which language the game is in.
const SHOWER: u32 = 0x5181_EBCA;
const GAME_WORD: u32 = 0xA08A_BCF1;
const ELECTRONICS: &str = "Electronics store. Sells headphones, earphones, and phone cases.";

/// Each button of the pad in the three families of the game's actions: menus, scripts and front end.
const PAD_ACTIONS: [(u16, [u32; 3]); 10] = [
    (0x1000, [0x43DB_F61F, 0x3793_3367, 0xC7B5_340A]),
    (0x2000, [0x3085_88E6, 0x22A3_B800, 0x156F_7119]),
    (0x4000, [0xFBD7_B3E6, 0xA4DB_0458, 0x6DB8_C62F]),
    (0x8000, [0xD596_CFB0, 0x771D_6E13, 0x7C01_62C0]),
    (0x0100, [0xCBD5_B26E, 0xE624_C062, 0xE885_EF16]),
    (0x0200, [0x110A_D1D2, 0x91E9_231C, 0x17BE_C168]),
    (0x0001, [0x911C_B09E, 0x0DC1_5ADD, 0x6319_DB71]),
    (0x0002, [0x4403_F97F, 0xB1DA_5574, 0x05CA_7C52]),
    (0x0004, [0xAD7F_CC5B, 0x1AF8_1D9E, 0xA65E_BAB4]),
    (0x0008, [0x65F9_EC5B, 0x82A9_B758, 0xDEB3_4313]),
];

impl Game {
    fn object(&mut self, id: u64, usage: &str) -> Option<&mut Object> {
        if self.erased_count.contains(&id) {
            self.errors.push(format!("{usage} with a deleted object: the game would crash"));
        }
        self.objects.iter_mut().find(|o| o.id == id)
    }

    fn phone(&mut self, id: u64, usage: &str) -> Option<&mut Phone> {
        if self.hand.as_ref().is_none_or(|m| m.id != id) {
            self.errors.push(format!("{usage} with a phone that does not exist: the game would crash"));
        }
        self.hand.as_mut()
    }

    /// What each of the game's four questions gives: what the player is holding.
    fn in_hand(&self, lookup: usize) -> u64 {
        match &self.hand {
            Some(m) if lookup == self.manner.lookup && self.frame >= self.hidden_until => m.id,
            _ => if self.manner.other_thing { CUP } else { 0 },
        }
    }

    /// The interior of a place: the one of the room that covers it, or the player's, if the player is there.
    fn interior_at(&self, v: V3) -> i32 {
        let covers = |c: &&Room| (v[0] - c.2[0]).hypot(v[1] - c.2[1]) < c.3 && (v[2] - c.2[2]).abs() < 3.0;
        let from_here = self.player.is_some_and(|p| distance(p, v) < 11.0);
        match self.rooms.iter().find(covers) {
            // The garage, once loaded again, has another number.
            Some((555, ..)) if self.interior == 556 => 556,
            Some(c) => c.0,
            None if from_here && !self.rooms.iter().any(|c| c.0 == self.interior) => self.interior,
            None => 0,
        }
    }

    /// The icon in a place of the home screen, and the place of an icon.
    fn icon_in(&self, slot: i32) -> u32 {
        if slot < self.unlocked { NEW + slot as u32 } else { icon_at(slot - self.unlocked) }
    }
    fn place_of(&self, icon: u32) -> i32 {
        if (NEW..NEW + 64).contains(&icon) { (icon - NEW) as i32 } else { slot_of(icon) + self.unlocked }
    }
    fn how_many_icons(&self) -> i32 {
        ICONS + self.unlocked
    }

    fn lock(&self, keypress: u32) -> bool {
        self.locks.get(&keypress).is_some_and(|n| *n > 0) && !self.manner.lock_leaks
    }

    /// The home screen opens with the highlight on an icon.
    fn open_phone(&mut self, icon: u32) {
        self.phone = true;
        self.fills += 1;
        self.move_to(icon);
    }
    /// The player opens it: the highlight is on the first icon, and VISE only knows it from the first arrow on.
    fn open_phone_anew(&mut self) {
        self.open_phone(self.icon_in(0));
        self.known = 0;
    }
    /// The highlight goes to another icon, and VISE hears about it.
    fn move_to(&mut self, icon: u32) {
        (self.highlight, self.known, self.selectable) = (icon, icon, icon != FADED);
    }
    /// The game's actions that are down now, by the pad and by the keyboard, which reaches the game as if it were one: for it
    /// Q is RB, E is the right of the D-pad and Esc is B.
    fn controls_down(&self) -> Vec<u32> {
        let mut bits = GAME_PAD.get() | BUTTONS.get().unwrap_or(0);
        for (key, bit) in [(0x51, 0x0200), (0x45, 0x0008), (0x1B, 0x2000), (ENTER, 0x1000), (self.back_key, 0x2000)] {
            bits |= if KEYS.with_borrow(|k| k[key as usize]) { bit } else { 0 };
        }
        let mut v = Vec::new();
        for (bit, actions) in PAD_ACTIONS {
            for (i, action) in actions.into_iter().enumerate() {
                if bits & bit != 0 && self.manner.families & 1 << i != 0 {
                    v.push(action);
                }
            }
        }
        if bits & 1 != 0 {
            v.push(PHONE);
        }
        v
    }

    /// Accept on the home screen: the lock takes it first; then VISE, if it knows the icon; what is left is the game's.
    fn phone_accept(&mut self) {
        if !self.phone || !self.selectable {
            return;
        }
        if self.lock(OPEN) {
            *self.held_back.entry(OPEN).or_default() += 1;
        } else if self.known == APP && !self.is_lost {
            self.launched = true;
        } else if self.highlight != APP {
            self.others_opened += 1;
        }
    }

    /// Back reached the phone's home screen.
    fn phone_back(&mut self) {
        if !self.phone {
            return;
        }
        if self.lock(LEAVE) {
            *self.held_back.entry(LEAVE).or_default() += 1;
        } else {
            self.phone = false;
        }
    }

    /// The player's phone button reached the game: it only counts with the phone closed and half a second after that.
    fn phone_button(&mut self) {
        if !self.phone && self.closed_at.is_none_or(|t| self.frame - t >= 15) {
            self.open_phone(FADED);
        }
    }

    fn native(&mut self, h: u64, c: &mut NativeCall) -> i32 {
        if self.leaving {
            self.errors.push(format!("called {h:016X} with VISE leaving"));
            return 7;
        }
        let a = c.args;
        let n = c.how_many;
        if [FLOOR, EXISTS, CREATE, INTERIOR_AT].contains(&h) || h == FIND && a[5] == 1 {
            self.heavy_calls.push((self.frame, h));
        }
        if let Some((_, ms)) = self.sluggish.filter(|l| l.0 == h) {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
        let mut pending = |count_of: u32| {
            if n != count_of {
                self.errors.push(format!("{h:016X} with {n} cells, and it takes {count_of}"));
            }
        };
        let r = &mut c.ret_vals;
        match h {
            0x030E_FF3E_8820_56A7 => r[0] = self.frame as u32 as u64,
            0x6471_F11F_F69D_8A77 => r[0] = if self.player.is_some() { PLAYER } else { 0 },
            0x6C66_0BB2_5792_A0F9 => {
                pending(3);
                let v = if a[0] == PLAYER || a[0] == CUP { self.player.unwrap_or_default() } else if self.hand.as_ref().is_some_and(|m| m.id == a[0]) { self.hand.as_ref().unwrap().pos } else { self.object(a[0], "position").map(|o| o.pos).unwrap_or_default() };
                (r[0], r[1]) = pack_v3(v);
            }
            0x91D0_AAF8_3DCF_226A => r[0] = self.heading.to_bits() as u64,
            0xBA3B_9AE4_30D4_63F9 => {
                pending(3);
                if a[0] == PLAYER {
                    self.heading = f32::from_bits(a[2] as u32);
                } else if let Some(o) = self.object(a[0], "rotation") {
                    (o.heading, o.tilt) = (f32::from_bits(a[2] as u32), 0.0);
                }
            }
            0x0121_BBE1_6337_CEB2 => {
                pending(6);
                if a[4] != 2 {
                    self.errors.push(format!("rotation in order {}", a[4]));
                }
                if let Some(o) = self.object(a[0], "rotation") {
                    [o.tilt, _, o.heading] = v3(a[2], a[3]);
                }
            }
            0x53E2_5C7A_DC65_CCAE => {
                pending(8);
                if let Some(o) = self.object(a[0], "move") {
                    o.pos = v3(a[2], a[3]);
                }
            }
            0x294E_68AB_8261_0485 => {
                pending(3);
                if let Some(o) = self.object(a[0], "freeze") {
                    o.frozen = a[2] == 1;
                }
            }
            0xA89B_909E_4BE8_9767 => {
                pending(2);
                r[0] = if a[0] == PLAYER { self.interior } else { self.object(a[0], "interior").map_or(0, |o| o.interior) } as u32 as u64;
            }
            0x58EB_2497_FA5F_EFF1 | 0x4B9A_8E71_9260_63E3 | 0x562E_4C2A_72A2_0A2F | 0xECDA_45FE_2912_BC38 => {
                let lookup = [0x58EB_2497_FA5F_EFF1, 0x4B9A_8E71_9260_63E3, 0x562E_4C2A_72A2_0A2F, 0xECDA_45FE_2912_BC38].iter().position(|x| *x == h).unwrap();
                pending(if lookup == 0 { 3 } else { 2 });
                if a[0] != PLAYER || lookup == 0 && a[2] != 0 {
                    self.errors.push("what is in someone else's hand".into());
                }
                r[0] = self.in_hand(lookup);
            }
            0x6DEF_2C9A_2589_560C => {
                pending(2);
                let model = self.manner.model;
                r[0] = if a[0] == CUP { 0xC0B0 } else { self.phone(a[0], "model").map_or(0, |_| model) };
            }
            INTERIOR_AT => {
                pending(2);
                r[0] = self.interior_at(v3(a[0], a[1])) as u32 as u64;
            }
            0xC3D4_FD79_7BAE_1782 => {
                pending(3);
                if a[1] % 16 != 0 || a[2] % 8 != 0 {
                    self.errors.push("misaligned pointer to the interior's record".into());
                }
                let which = if a[0] == 556 { 555 } else { a[0] as i32 };
                if let Some((_, name, [x, y, z], _)) = self.rooms.iter().find(|c| c.0 == which) {
                    unsafe {
                        *(a[1] as *mut [f32; 4]) = [*x, *y, *z, 0.0];
                        *(a[2] as *mut u64) = *name;
                    }
                }
            }
            0xB368_96BA_43D6_5676 => {
                pending(3);
                if let Some(o) = self.object(a[0], "put in the interior") {
                    o.interior = a[2] as i32;
                }
            }
            0x3D4E_6E66_37D3_0DF7 => r[0] = (self.minutes.rem_euclid(1440) / 60) as u64,
            0x47DC_2440_B1E9_DDCE => r[0] = (self.minutes.rem_euclid(60)) as u64,
            0x9CE6_1954_D5D6_3565 => {
                pending(4);
                if a[2] % 16 != 0 || a[3] % 16 != 0 {
                    self.errors.push("pointer not aligned to 16".into());
                }
                unsafe { *(a[2] as *mut f32) = v3(a[0], a[1])[2] - 1.02 };
                r[0] = 1;
            }
            0xB7AE_79EB_148B_BA50 => unsafe {
                *(a[0] as *mut i32) = 1920;
                *(a[1] as *mut i32) = 1080;
            },
            0x5649_5345_4742_4153 => r[0] = BASE,
            EXISTS => r[0] = (self.manner.in_3d || !CARDS.iter().any(|m| mm3_64(m) == a[0])) as u64,
            0x5649_5345_4352_4F31 => {
                pending(4);
                if a[3] != 0 {
                    self.errors.push("object requested with physics".into());
                }
                // VISE refuses it outside the map.
                if !self.refuse_objects && v3(a[1], a[2]).iter().all(|n| n.abs() < 32768.0) {
                    self.incoming.push((self.frame + self.lag, a[0], v3(a[1], a[2])));
                    r[0] = 1;
                }
            }
            0xB6C9_BC96_1EBC_05DD => {
                pending(6);
                let (pos, radius) = (v3(a[0], a[1]), f32::from_bits(a[2] as u32));
                let near = self.objects.iter().filter(|o| o.model == a[3] && distance(o.pos, pos) <= radius)
                    .min_by(|x, y| distance(x.pos, pos).total_cmp(&distance(y.pos, pos)));
                if let (Some(o), 1) = (near, a[5]) {
                    r[0] = o.id;
                }
            }
            REQUEST_ANIMS | HAS_ANIMS | REMOVE_ANIMS => {
                pending(1);
                let (which, now) = (a[0] as u32, self.frame);
                match h {
                    REQUEST_ANIMS => {
                        // Asked again and again, the real one never finished loading it.
                        self.anim_requests += 1;
                        self.anims.insert(which, now);
                    }
                    REMOVE_ANIMS => {
                        self.anims.remove(&which);
                    }
                    _ => r[0] = (!self.no_anims && self.anims.get(&which).is_some_and(|t| now - t > 30)) as u64,
                }
            }
            0xB818_030E_885E_113A => {
                pending(3);
                let of = |k: u64| unsafe { *((a[2] + k) as *const u32) };
                let (set, clip) = (of(0x08), of(0x0C));
                if a[0] != PLAYER || !self.anims.contains_key(&set) || self.no_anims {
                    self.errors.push("played what is not loaded".into());
                }
                // Speed and weight of one, the whole clip, and the blend-in of the clip itself.
                if [0x14, 0x18, 0x28, 0x50].map(of) != [1.0f32.to_bits(), 1.0f32.to_bits(), u32::MAX, (-1.0f32).to_bits()] {
                    self.errors.push("a clip that would not play".into());
                }
                self.played.push((self.frame, set, clip));
            }
            0x41A5_51CE_C0BD_72F7 => {
                pending(3);
                r[0] = if a[2] as u32 == joaat("PH_R_Hand") { 71 } else { u32::MAX as u64 };
            }
            0x54F8_6920_9464_42C7 => {
                pending(14);
                if a[2] != PLAYER || a[4] != 71 || a[13] != 2 {
                    self.errors.push(format!("attached to {} at bone {}, in order {}", a[2], a[4], a[13]));
                }
                if self.object(a[0], "attach").is_some_and(|o| o.frozen) {
                    self.errors.push("attached while frozen in place".into());
                }
                if let Some(o) = self.object(a[0], "attach") {
                    o.held = true;
                }
            }
            0x4071_352C_9B32_1629 => {
                pending(4);
                if let Some(o) = self.object(a[0], "detach") {
                    o.held = false;
                }
            }
            0x78DD_3D9C_6CE6_EBD9 => {
                let id = unsafe { *(a[0] as *const u64) };
                if self.object(id, "erase").is_none() {
                    self.errors.push("deleted what does not exist".into());
                }
                let q = self.frame;
                self.objects.iter_mut().filter(|o| o.id == id).for_each(|o| o.vanishes_at = q + 4);
                self.erased_count.push(id);
            }
            0x8035_4D9F_D1E3_C19F => {
                pending(11);
                self.next += 1;
                let id = self.next as i32;
                self.dots.push(PromptDot { id, pos: v3(a[1], a[2]), text: String::new(), complete: false });
                r[0] = id as u64;
            }
            0x5649_5345_4950_5431 => match self.dots.iter_mut().find(|b| b.id == a[0] as i32) {
                Some(b) => b.text = text(a[1] as *const i8),
                None => self.errors.push("text on a prompt that does not exist".into()),
            },
            0x1E21_83CF_A847_6A5B => {}
            0xBBCA_C00C_33D6_CC3C => r[0] = self.dots.iter().any(|b| b.id == a[0] as i32 && b.complete) as u64,
            0xBF30_72E0_CFFA_E89E => r[0] = self.dots.iter().any(|b| b.id == a[0] as i32) as u64,
            0x00F6_E261_8E1D_85F7 => {
                if !self.dots.iter().any(|b| b.id == a[0] as i32) {
                    self.errors.push("removed a prompt that does not exist".into());
                }
                self.dots.retain(|b| b.id != a[0] as i32);
            }
            0x0969_2FFD_AAB2_62AC => {
                pending(3);
                if self.on_map[1] == 0 || a[0] as u32 != MAP_STYLE {
                    self.errors.push(format!("icon with style {:08X}, which is not the mod's", a[0]));
                }
                self.next += 1;
                let id = self.next as i32;
                self.icons.push(Icon { id, style: a[0] as u32, pos: v3(a[1], a[2]), name: 0, script: self.frame % 2 });
                r[0] = id as u64;
            }
            0xDDBB_343E_2839_E45E => {
                pending(2);
                match self.icons.iter_mut().find(|i| i.id == a[0] as i32) {
                    Some(i) => i.name = a[1] as u32,
                    None => self.errors.push("name on an icon that does not exist".into()),
                }
            }
            0x6842_59FC_DFE3_CE68 => {
                pending(1);
                (r[0], r[1]) = pack_v3(self.icons.iter().find(|i| i.id == a[0] as i32).map_or([0.0; 3], |i| i.pos));
            }
            0xB855_5AB5_0D3C_3625 => {
                pending(1);
                let id = a[0] as *mut i32;
                match self.icons.iter().position(|i| i.id == unsafe { *id }) {
                    Some(n) if self.icons[n].style != MAP_STYLE => self.errors.push("removed someone else's icon".into()),
                    Some(n) if self.icons[n].script == self.frame % 2 => {
                        self.icons.remove(n);
                        unsafe { *id = 0 };
                    }
                    Some(_) => {}
                    None => self.errors.push("removed an icon that does not exist".into()),
                }
            }
            0x5649_5345_4341_5331 => {
                pending(2);
                let checksum = a[1] as i64;
                if a[0] as u32 == BUCKME {
                    if checksum != 0 {
                        self.errors.push("added straight to BuckMe's bucket: the game would start refusing it".into());
                    }
                    r[0] = if self.no_buckme { -1i64 as u64 } else { self.bank as u64 };
                    return 0;
                }
                if a[0] as u32 != WALLET {
                    self.errors.push("another bucket".into());
                }
                if checksum != 0 {
                    if !self.bills.is_empty() {
                        self.errors.push("touched the money before the game did the previous math".into());
                    }
                    if self.wallet + checksum < 0 {
                        self.errors.push("charged more than there was".into());
                    }
                    if !self.refuse_bill {
                        self.bills.push((self.frame + 3, checksum));
                    }
                }
                r[0] = (self.wallet + checksum) as u64;
            }
            0x5649_5345_424B_4442 => {
                let v = a[0] as i64;
                r[0] = if self.no_buckme || !self.debits.is_empty() {
                    -1
                } else if self.bank >= v {
                    self.debits.push((self.frame + 3, v));
                    v
                } else {
                    0
                } as u64;
            }
            0xF863_0943_0166_4992 => {
                pending(3);
                self.disabled += 1;
                self.off.push(a[1] as u32);
            }
            0x6A8D_A5B5_0C5D_E432 => {
                pending(2);
                let action = a[1] as u32;
                r[0] = (a[0] == 0 && !self.off.contains(&action) && self.controls_down().contains(&action)) as u64;
            }
            0x11D6_124E_121B_891A => {
                pending(2);
                self.kept.push(a[1] as u32);
            }
            0xBB8C_F526_75D3_F118 => {
                pending(1);
                self.blocked = a[0] as u32 == 0x8646_6347;
            }
            0xE374_C7EB_3033_87C6 => self.order = a[0] as i32,
            0x045C_4FA1_175D_A798 if a[1] as u32 == PHONE => {
                pending(3);
                self.phone_button();
            }
            0x045C_4FA1_175D_A798 => {
                pending(3);
                if (a[0], a[1] as u32, f32::from_bits(a[2] as u32)) != (0, 0x3085_88E6, 1.0) {
                    self.errors.push("another control".into());
                }
                self.back_on_pad += 1;
                if self.back_on_pad == 2 && self.manner.lowers == 1 {
                    self.phone_back();
                }
            }
            0xC9C4_698B_3094_82AE => {
                pending(2);
                r[0] = if self.phone { self.manner.model } else { 0 };
            }
            0xC0E4_642E_6547_8112 => {
                pending(3);
                if a[0] != PLAYER || a[2] as i32 != -1 {
                    self.errors.push("phone state".into());
                }
                self.phone &= self.manner.lowers != 3;
            }
            0x90BB_F180_2913_0F9D => {
                pending(4);
                if (a[0], a[2], a[3]) != (PLAYER, 0, 0) {
                    self.errors.push("delete the phone".into());
                }
                self.phone &= self.manner.lowers != 4;
            }
            0x1C97_BB4B_5767_1734 => {
                pending(4);
                // With the flag on, or the size of the phone's, the game hands over the phone's own screen.
                if (a[2], a[3]) != (0x1C, 0) || (a[0], a[1]) == (512, 512) {
                    self.errors.push(format!("screen requested another way: {:?}", &a[..4]));
                }
                if self.panel.is_some() {
                    self.errors.push("asked for the second screen without releasing the first".into());
                }
                r[0] = self.manner.screen as u32 as u64;
                self.panel = (self.manner.screen == MOD_SCREEN).then(Panel::default);
            }
            0xB349_B422_3936_5CDF => {
                pending(1);
                let q = self.frame;
                match self.panel.take() {
                    Some(k) if a[0] as i32 == MOD_SCREEN => {
                        if self.hand.as_ref().is_some_and(|m| m.screen == MOD_SCREEN) {
                            self.errors.push("released the screen the phone is showing: the glass would go blank".into());
                        }
                        if q - k.painted_at.max(k.seen_at) < 10 {
                            self.errors.push(format!("released a screen used {} frames ago: the game would crash", q - k.painted_at.max(k.seen_at)));
                        }
                    }
                    _ => self.errors.push(format!("released screen {}, which is not its own", a[0] as i32)),
                }
            }
            0x05DB_53CE_80F9_4EE6 => {
                pending(3);
                self.phone(a[0], "phone screen");
                // As in the game: it always answers the screen it made, even with another one attached.
                r[0] = if a[2] == 0 && self.frame >= self.screenless_until { GAME_SCREEN as u64 } else { u32::MAX as u64 };
            }
            0x8322_B519_6D98_C143 => {
                pending(4);
                let (screen, draws) = (a[3] as i32, self.panel.as_ref().map(|k| k.draws));
                match (screen, draws) {
                    (GAME_SCREEN, _) => {}
                    (MOD_SCREEN, Some(3..)) => self.placed += 1,
                    _ => self.errors.push(format!("attached screen {screen} to the phone, with {draws:?} frames drawn: it would show garbage")),
                }
                if let Some(m) = self.phone(a[0], "attach the screen") {
                    m.screen = screen;
                }
            }
            0xD72A_98A8_1AAF_321E => {
                pending(1);
                self.target = a[0] as i32;
                if self.target != 0 && (self.target != MOD_SCREEN || self.panel.is_none()) {
                    self.errors.push(format!("went to draw on screen {}, which is not its own", self.target));
                }
            }
            0x5649_5345_5458_4C47 => {
                pending(3);
                // Like VISE 0.9.8: the size without the final zero, and 0 without the text or if it does not fit.
                let t = self.overridden.get(&(a[0] as u32)).or(self.texts.get(&(a[0] as u32))).cloned().unwrap_or_default();
                let fits = t.len() < a[2] as usize;
                unsafe {
                    let to = a[1] as *mut u8;
                    std::ptr::copy_nonoverlapping(t.as_ptr(), to, if fits { t.len() } else { 0 });
                    *to.add(if fits { t.len() } else { 0 }) = 0;
                }
                r[0] = if fits { t.len() as u64 } else { 0 };
            }
            0x9F47_B86C_D5A2_8148 => {
                pending(15);
                let f = |i: usize| f32::from_bits(a[i] as u32);
                let (x, y, w, h) = (f(2), f(3), f(4), f(5));
                if a[7..11] != [255; 4] {
                    self.errors.push("image with another color".into());
                }
                // A screen of an object only gets the drawings of the default order.
                if self.order != if self.target == 0 { SCREEN_ORDER } else { DEFAULT_ORDER } {
                    self.errors.push(format!("drawing at order {} with target {}", self.order, self.target));
                }
                if [f(6), f(11), f(12), f(13), f(14)] != [0.0, 0.0, 0.0, 1.0, 1.0] {
                    self.errors.push("image rotated or in pieces".into());
                }
                let image = self.contents.get(&a[0]).copied().unwrap_or(0);
                let Some((iw, ih, last_seen)) = self.images.get_mut(&a[0]) else {
                    self.errors.push("drew an image that does not exist".into());
                    return 0;
                };
                *last_seen = self.frame;
                let of_phone = matches!((*iw, *ih), (576, 512 | 516));
                if x - w / 2.0 < -0.001 || y - h / 2.0 < -0.001 || x + w / 2.0 > 1.001 || y + h / 2.0 > 1.001 {
                    self.errors.push(format!("drawing outside the screen: {x} {y} {w} {h}"));
                }
                if self.target != 0 {
                    if !of_phone {
                        self.errors.push(format!("image of {iw}x{ih} on the phone"));
                    }
                    self.in_panel.push((image, [x - w / 2.0, y - h / 2.0, w, h]));
                    return 0;
                }
                // One pixel of the image is one pixel of the screen, or the letters blur. The shop's dark veil (192 x
                // 108) and the halves of the glass are made to stretch.
                let stretches = of_phone || (*iw, *ih) == (192, 108);
                if !stretches && ((w * 1920.0 - *iw as f32).abs() > 0.1 || (h * 1080.0 - *ih as f32).abs() > 0.1) {
                    self.errors.push(format!("image of {iw}x{ih} stretched to {}x{}", w * 1920.0, h * 1080.0));
                }
                self.draws.push((0, image, [x - w / 2.0, y - h / 2.0, w, h]));
            }
            0x397C_A033_246E_825A => pending(0),
            _ => {
                self.errors.push(format!("unknown function {h:016X}"));
                return 6;
            }
        }
        0
    }

    fn next_frame(&mut self) {
        self.worst_loose = self.worst_loose.max(self.draws.len());
        self.turn_panel();
        self.worst_deliveries = self.worst_deliveries.max(std::mem::take(&mut self.deliveries));
        self.draws_before = std::mem::take(&mut self.draws);
        if self.target != 0 {
            self.errors.push(format!("the frame ended with the drawings going to screen {}", self.target));
        }
        if ![0, DEFAULT_ORDER].contains(&self.order) {
            self.errors.push(format!("the frame ended with the drawing at order {}", self.order));
        }
        self.frame += 1;
        let q = self.frame;
        self.turn_phone(q);
        self.known_before = self.known;
        let touched = self.taps.last().is_some_and(|t| t.1);
        let pad = GAME_PAD.get() | BUTTONS.get().unwrap_or(0);
        let now = KEYS.with_borrow(|t| [t[self.back_key as usize] || pad & 0x2000 != 0, t[ENTER as usize] || pad & 0x1000 != 0]);
        if now[0] && !self.before[0] && (!touched || self.manner.lowers == 2) {
            self.back_at.push(q + 2);
        }
        if now[1] && !self.before[1] {
            self.open_at.push(q + 2);
        }
        self.before = now;
        if self.back_at.iter().any(|t| *t == q) {
            self.phone_back();
        }
        if self.open_at.contains(&q) {
            self.phone_accept();
        }
        // Four icons in a row: up and down go four, left and right one, and nothing goes around.
        let arrows = KEYS.with_borrow(|t| std::array::from_fn(|i| t[[TOP, BOTTOM, LEFT, RIGHT][i] as usize] || pad & 1 << i != 0));
        let off = std::mem::take(&mut self.off);
        self.kept.clear();
        self.blocked = false;
        for (i, action, step) in [(0, 0x911C_B09E, -4), (1, 0x4403_F97F, 4), (2, 0xAD7F_CC5B, -1), (3, 0x65F9_EC5B, 1)] {
            let works = self.manner.arrows_leak || !off.contains(&action);
            let to = self.place_of(self.highlight) + step;
            if self.phone && works && arrows[i] && !self.arrows[i] && (0..self.how_many_icons()).contains(&to) {
                self.move_to(self.icon_in(to));
            }
        }
        self.arrows = arrows;
        self.back_at.retain(|t| *t > q);
        self.open_at.retain(|t| *t > q);
        for (_, model, pos) in self.incoming.iter().filter(|v| v.0 <= q) {
            self.next += 1;
            self.objects.push(Object { id: self.next + 1000, model: *model, pos: [pos[0] + 0.03, pos[1], pos[2] - 0.05], heading: 0.0, tilt: 0.0, frozen: false, interior: 0, vanishes_at: i32::MAX, held: false });
        }
        self.incoming.retain(|v| v.0 > q);
        self.objects.retain(|o| o.vanishes_at > q);
        if let Some(p) = self.player {
            self.objects.iter_mut().filter(|o| o.held).for_each(|o| o.pos = [p[0] + 0.3, p[1], p[2] + 0.2]);
        }
        self.wallet += self.bills.iter().filter(|c| c.0 <= q).map(|c| c.1).sum::<i64>();
        self.bills.retain(|c| c.0 > q);
        self.bank -= self.debits.iter().filter(|c| c.0 <= q).map(|c| c.1).sum::<i64>();
        self.debits.retain(|c| c.0 > q);
    }
}

impl Game {
    /// The phone object comes with the open screen and goes away a little after it closes.
    fn turn_phone(&mut self, q: i32) {
        if !self.phone {
            self.back_on_pad = 0;
            self.is_lost = false;
            if self.opened_since.take().is_some() {
                self.closed_at = Some(q);
            }
        } else if self.opened_since.is_none() {
            self.opened_since = Some(q);
        }
        if self.closed_at.take_if(|t| q - *t >= 75).is_some() {
            self.is_lost = self.phone && self.manner.late_notice;
        }
        let arrived = self.opened_since.is_some_and(|d| q - d >= self.manner.arrives);
        if arrived && self.player.is_some() && !self.manner.no_object && self.hand.as_ref().is_none_or(|m| m.vanishes_at <= q) {
            self.next += 1;
            self.hand = Some(Phone { id: self.next + 5000, pos: [0.0; 3], screen: GAME_SCREEN, vanishes_at: i32::MAX });
        }
        let (opened, no_object) = (self.phone, self.manner.no_object);
        if let Some(m) = &mut self.hand {
            if let Some([x, y, z]) = self.player {
                m.pos = [x + 0.2, y + 0.3, z + 0.3];
            }
            // Without the player there is no hand to hold it.
            if opened && !no_object && self.player.is_some() {
                m.vanishes_at = i32::MAX;
            } else if m.vanishes_at == i32::MAX {
                m.vanishes_at = q + 12;
            }
        }
        self.hand.take_if(|m| m.vanishes_at <= q);
    }

    /// What the mod drew on its screen in this frame becomes what it shows. Without a drawing, it stays as it was.
    fn turn_panel(&mut self) {
        let strips = std::mem::take(&mut self.in_panel);
        let on_phone = self.hand.as_ref().is_some_and(|m| m.screen == MOD_SCREEN);
        let Some(k) = &mut self.panel else { return };
        if on_phone {
            k.seen_at = self.frame;
        }
        if strips.is_empty() {
            return;
        }
        // The strips cover the glass from top to bottom: a hole would show what was in memory.
        let covered = strips.iter().fold(0.0f32, |until, (_, [x, y, w, h])| if *x <= 0.0 && *w >= 1.0 && *y <= until + 1e-5 { until.max(y + h) } else { until });
        if covered < 0.9999 {
            self.errors.push(format!("the glass was only covered down to {covered}: {strips:?}"));
        }
        (k.draws, k.painted_at) = (k.draws + 1, self.frame);
        k.shows = strips.iter().map(|d| d.0).collect();
    }

    /// In the last whole frame: how many images on the screen, outside the phone.
    fn loose(&self) -> usize {
        self.draws_before.len()
    }
    /// And what the phone glass shows of the mod, layer by layer; empty with the game's screen on it.
    fn seen(&self) -> Vec<u64> {
        let of_mod = self.hand.as_ref().is_some_and(|m| m.screen == MOD_SCREEN);
        self.panel.as_ref().filter(|_| of_mod).map_or(vec![], |k| k.shows.clone())
    }
    fn on_glass(&self) -> usize {
        self.seen().len()
    }

    fn held(&self) -> [i32; 3] {
        [OPEN, LEAVE, REMINDERS].map(|t| self.locks.get(&t).copied().unwrap_or(0))
    }

    /// With the app closed and its icon highlighted on the phone, Accept is the mod's: that lock, and no other.
    fn waits_on_icon(&self) -> bool {
        self.phone && self.highlight == APP && self.held() == [1, 0, 0]
    }
    /// What was left stuck with the phone still open on BitVice's icon.
    fn leftovers_on_icon(&self) -> Vec<String> {
        assert!(self.waits_on_icon(), "{:?}", self.held());
        self.leftovers().into_iter().filter(|s| !s.starts_with("lock E15DE0A1")).collect()
    }
    /// Nothing of the mod was left stuck in the game.
    fn leftovers(&self) -> Vec<String> {
        let mut v = Vec::new();
        v.extend(self.locks.iter().filter(|t| *t.1 != 0).map(|t| format!("lock {:08X}: {}", t.0, t.1)));
        v.extend((self.about != 0).then(|| "the app still owns the phone screen".to_string()));
        let held = self.hand.as_ref().is_some_and(|m| m.screen != GAME_SCREEN);
        v.extend(held.then(|| "the phone still shows the mod's screen".to_string()));
        let pressed = self.taps.iter().map(|t| if t.1 { 1 } else { -1 }).sum::<i32>();
        v.extend((pressed != 0).then(|| format!("stuck key: {:?}", self.taps)));
        v
    }
}

fn j(ctx: *mut c_void) -> &'static mut Game {
    unsafe { &mut *(ctx as *mut Game) }
}

extern "C" fn log(ctx: *mut c_void, _: i32, v: View) {
    let t = unsafe { std::slice::from_raw_parts(v.datum, v.size) };
    j(ctx).log_text.push(String::from_utf8(t.to_vec()).unwrap_or_else(|_| "NOT UTF-8".into()));
}
extern "C" fn reg(_: *mut c_void, _: Tick, _: *mut c_void, _: *mut Handle) -> i32 { 0 }
extern "C" fn without(_: *mut c_void, _: Handle) -> i32 { 0 }
extern "C" fn cap(_: *mut c_void, _: View, _: *mut i32) -> i32 { 0 }
extern "C" fn native(ctx: *mut c_void, h: u64, c: *mut NativeCall) -> i32 {
    let c = unsafe { &mut *c };
    if c.size as usize != std::mem::size_of::<NativeCall>() || c.flags != 0 || c.how_many > 32 {
        return 1;
    }
    j(ctx).native(h, c)
}
extern "C" fn event(ctx: *mut c_void, _: i32, t: *const i8, c: *const i8, _: u64, _: f32, _: *const *const i8, _: u32, _: *mut u32) -> i32 {
    j(ctx).events.push((text(t), text(c)));
    0
}
extern "C" fn app_add(ctx: *mut c_void, _: *const i8, _: *const i8, icon: u64, who: *mut u32) -> i32 {
    if !j(ctx).images.contains_key(&icon) {
        j(ctx).errors.push("app without an icon".into());
    }
    j(ctx).app = APP;
    unsafe { *who = APP };
    7
}
extern "C" fn home_screen(ctx: *mut c_void, s: *mut HomeScreen) -> i32 {
    let (s, game) = (unsafe { &mut *s }, j(ctx));
    if s.size != 128 {
        game.errors.push(format!("home screen of {} bytes", s.size));
        return 1;
    }
    (s.is_open, s.fills) = ((game.phone && !game.is_lost) as u32, game.fills);
    let known = if game.says_late { game.known_before } else { game.known };
    (s.tile, s.slot) = if game.phone && known != 0 { (known, game.place_of(known)) } else { (0, -1) };
    0
}
extern "C" fn icons_of_home(ctx: *mut c_void, g: *mut PhoneGrid) -> i32 {
    let (g, game) = (unsafe { &mut *g }, j(ctx));
    if g.size != 1560 {
        game.errors.push(format!("grid of {} bytes", g.size));
        return 1;
    }
    game.grids += 1;
    if !game.phone || game.is_lost {
        return 7;
    }
    g.count = game.how_many_icons() as u32;
    for (i, t) in g.tiles[..g.count as usize].iter_mut().enumerate() {
        t.app = game.icon_in(i as i32);
    }
    0
}
extern "C" fn opened(ctx: *mut c_void, n: *mut i32) -> i32 { unsafe { *n = (j(ctx).phone && !j(ctx).is_lost) as i32 }; 0 }
extern "C" fn glass(_: *mut c_void, x: *mut f32, y: *mut f32, w: *mut f32, h: *mut f32) -> i32 {
    unsafe { (*x, *y, *w, *h) = (0.775, 0.445, 0.175, 0.485) };
    0
}
extern "C" fn app_poll(ctx: *mut c_void, who: u32, did_open: *mut u32) -> i32 {
    let l = std::mem::take(&mut j(ctx).launched);
    unsafe { *did_open = if l { who } else { 0 } };
    0
}
extern "C" fn save_get(ctx: *mut c_void, name: *const i8, g: *mut u64, to: *mut u8, fits: u32, size: *mut u32, has: *mut i32) -> i32 {
    let game = j(ctx);
    game.save_reads.push((game.frame, text(name)));
    if game.read_in.insert((text(name), game.generation)) {
        std::thread::sleep(std::time::Duration::from_millis(game.save_takes));
    }
    let blank = Vec::new();
    let d = game.saves.get(&text(name)).unwrap_or(&blank);
    if d.len() > fits as usize {
        return 5;
    }
    unsafe {
        *g = game.generation;
        std::ptr::copy_nonoverlapping(d.as_ptr(), to, d.len());
        *size = d.len() as u32;
        *has = if game.present < 0 || text(name) == game.failed_name { -1 } else { !d.is_empty() as i32 };
    }
    0
}
extern "C" fn save_set(ctx: *mut c_void, name: *const i8, g: u64, from: *const u8, size: u32) -> i32 {
    let game = j(ctx);
    if g != game.generation || game.present < 0 {
        game.errors.push("wrote to a save that is not the current one".into());
        return 6;
    }
    if size > 4096 {
        game.errors.push("save too large".into());
        return 1;
    }
    game.saves.insert(text(name), unsafe { std::slice::from_raw_parts(from, size as usize) }.to_vec());
    0
}
fn content(px: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    px.hash(&mut h);
    h.finish()
}
extern "C" fn image(ctx: *mut c_void, name: *const i8, w: u32, h: u32, px: *const u8, n: usize, k: *mut u64) -> i32 {
    if n != (w * h * 4) as usize || px.is_null() {
        j(ctx).errors.push("image size".into());
        return 1;
    }
    let c = mm3_64(&text(name));
    let game = j(ctx);
    game.deliveries += 1;
    game.all_deliveries += 1;
    let (full, q) = (game.images.len() + game.other_images >= 64, game.frame);
    match game.images.get(&c) {
        None if full => return 5,
        Some((.., last_seen)) if *last_seen > 0 && q - *last_seen <= 2 => game.errors.push(format!("swapped image {} that was on the screen in frame {last_seen}, now it is {q}", text(name))),
        _ => {}
    }
    game.images.insert(c, (w as usize, h as usize, 0));
    game.contents.insert(c, content(unsafe { std::slice::from_raw_parts(px, n) }));
    unsafe { *k = c };
    0
}
extern "C" fn map_figure(ctx: *mut c_void, f: *const MapFigure, which: *mut u32) -> i32 {
    let (f, game) = (unsafe { &*f }, j(ctx));
    if game.map_refuses > 0 {
        game.map_refuses -= 1;
        return 7;
    }
    let valid = (f.size, f.signs, f.w, f.h, f.shape, f.fitting) == (104, 0, 128, 128, 0, 0) && f.file.is_null() && !f.px.is_null()
        && f.mask.iter().all(|m| m.is_null()) && (f.mask_sides, f.old, f.version.is_null()) == ([0; 2], [0; 2], true);
    if !valid || text(f.name).is_empty() {
        game.errors.push("map figure VISE refuses".into());
        return 1;
    }
    game.on_map[0] += 1;
    unsafe { *which = MAP_FIGURE };
    0
}
extern "C" fn map_style(ctx: *mut c_void, e: *const MapStyle, which: *mut u32) -> i32 {
    let (e, game) = (unsafe { &*e }, j(ctx));
    if (e.size, e.signs, e.parent_style, e.figure) != (40, 0, bitvice::icons::INDOOR, MAP_FIGURE) || text(e.name).is_empty() {
        game.errors.push(format!("map style: {:08X} with figure {:08X}", e.parent_style, e.figure));
        return 1;
    }
    game.on_map[1] += 1;
    unsafe { *which = MAP_STYLE };
    0
}
extern "C" fn text_key(ctx: *mut c_void, t: *const i8, which: *mut u32) -> i32 {
    j(ctx).texts.insert(ICON_NAME, text(t));
    unsafe { *which = ICON_NAME };
    0
}
extern "C" fn overrides_text(ctx: *mut c_void, key_hash: u32, t: *const i8) -> i32 {
    let t = text(t);
    if t.is_empty() || t.len() > 255 || t.chars().any(char::is_control) {
        j(ctx).errors.push(format!("text VISE refuses: {t:?}"));
        return 1;
    }
    j(ctx).overridden.insert(key_hash, t);
    0
}
extern "C" fn restores_text(ctx: *mut c_void, key_hash: u32) -> i32 {
    if j(ctx).overridden.remove(&key_hash).is_some() { 0 } else { 6 }
}
extern "C" fn about(ctx: *mut c_void, _: u32, yes: i32, _: *const i8) -> i32 {
    if yes != 0 && !j(ctx).phone {
        return 7;
    }
    j(ctx).about = yes;
    0
}
extern "C" fn lock(ctx: *mut c_void, which: u32, yes: i32) -> i32 {
    let n = j(ctx).locks.entry(which).or_default();
    if yes == 0 && *n == 0 {
        return 6;
    }
    *n += if yes != 0 { 1 } else { -1 };
    0
}
extern "C" fn held_back(ctx: *mut c_void, which: u32, n: *mut u32) -> i32 {
    if j(ctx).locks.get(&which).is_none_or(|n| *n == 0) {
        return 6;
    }
    unsafe { *n = j(ctx).held_back.remove(&which).unwrap_or(0) };
    0
}
extern "C" fn point(ctx: *mut c_void, _: u32, yes: i32) -> i32 { j(ctx).point = yes != 0; 0 }

fn ui_table(t: &mut UiTable) -> bool {
    use bitvice::bridge::screen::*;
    t.size = std::mem::size_of::<UiTable>() as u32;
    t.ctx = GAME.get() as *mut c_void;
    for (i, f) in [
        (NOTICE_SHOW, event as *const () as usize), (PHONE_APP_ADD, app_add as *const () as usize), (PHONE_IS_OPEN, opened as *const () as usize),
        (PHONE_SCREEN_RECT, glass as *const () as usize), (PHONE_APP_POLL, app_poll as *const () as usize), (SAVE_DATA_GET, save_get as *const () as usize),
        (SAVE_DATA_SET, save_set as *const () as usize), (TEXT_OVERRIDE, overrides_text as *const () as usize), (TEXT_CLEAR, restores_text as *const () as usize),
        (PHONE_SELECT_POLL, held_back as *const () as usize), (PICTURE_RGBA, image as *const () as usize), (PHONE_OVERLAY_SET, about as *const () as usize),
        (PHONE_SCREEN_STATE, home_screen as *const () as usize), (PHONE_GRID_SNAPSHOT, icons_of_home as *const () as usize),
        (PHONE_SELECT_WATCH, lock as *const () as usize), (PHONE_APP_DOT, point as *const () as usize),
        (MAP_SPRITE_ADD, map_figure as *const () as usize), (MAP_STYLE_ADD, map_style as *const () as usize), (TEXT_KEY, text_key as *const () as usize),
    ] {
        t.f[i] = f;
    }
    true
}
fn memory(pos: u64, to: &mut [u8]) -> bool {
    if !on_game_thread() {
        wait_apart();
        return APART.lock().unwrap().as_ref().is_some_and(|m| find(m, pos, to));
    }
    let game = j(GAME.get() as *mut c_void);
    game.heavy_calls.push((game.frame, 0));
    MEMORY.with_borrow(|m| find(m, pos, to))
}
fn pad() -> Option<PadState> {
    let plugged = |buttons| PadState { buttons, stick: [0; 2], real: true };
    if !on_game_thread() {
        wait_apart();
        return PAD_APART.load(SeqCst).then(|| plugged(0));
    }
    let answer = BUTTONS.get().map(plugged);
    if answer.is_none() {
        let game = j(GAME.get() as *mut c_void);
        game.no_pad.push(game.frame);
    }
    answer
}

/// The game and the mod together, with what a player would do.
struct Session {
    game: Box<Game>,
    m: Mod,
    _h: Box<Host>,
    /// Frames in a row with a phone press locked and the app closed, and with a target of the mod without the app.
    stuck: usize,
}

const ENTER: u8 = 0x0D;
const BACK: u8 = 0x08;
const BOTTOM: u8 = 0x28;
const TOP: u8 = 0x26;
const TAB: u8 = 0x45;
const RIGHT: u8 = 0x27;
const LEFT: u8 = 0x25;
const EXTRA: u8 = 0x46;
const STREET: V3 = [0.0, 0.0, 30.0];
/// In front of the computer shelf of Electric Boulevard and of ACPC.
const SHOP: V3 = [-385.07, 1562.2, 3.108];
const ACPC: V3 = [1775.77, 905.47, 4.21];
const GARAGE: V3 = [-6628.0, 3660.0, 5.0];
/// A room of the 9th Ave House, about 10 m from its point, and a place where the rig fit in the game.
const HOUSE: V3 = [-778.7, 1480.7, 4.0];
const FORBIDDEN: V3 = [-469.54, 1244.19, 7.09];
const APARTMENT: V3 = [-475.0, 1232.1, 11.1];

impl Session {
    fn new() -> Self {
        let mut game = Box::new(Game {
            frame: 0, player: None, heading: 0.4, interior: 0, minutes: 600, objects: vec![], incoming: vec![], next: 100, erased_count: vec![],
            wallet: 200_000, bank: 0, debits: vec![], no_buckme: false, bills: vec![], refuse_bill: false, refuse_objects: false, lag: 7, dots: vec![], icons: vec![], on_map: [0; 2], map_refuses: 0, images: HashMap::new(), contents: HashMap::new(),
            worst_loose: 0, saves: HashMap::new(), save_reads: vec![], save_takes: 0, read_in: HashSet::new(), failed_name: "", generation: 1, present: 0, phone: false, launched: false, app: 0,
            highlight: APP, known: APP, says_late: false, grids: 0, unlocked: 0, known_before: APP, selectable: true, fills: 0, others_opened: 0, off: vec![], kept: vec![], blocked: false, arrows: [false; 4],
            point: false, about: 0, locks: HashMap::new(), events: vec![], log_text: vec![], disabled: 0, errors: vec![], anims: HashMap::new(), anim_requests: 0, no_anims: false, played: vec![],
            manner: Style { no_object: false, model: PHONE_MODEL, lowers: 1, lock_leaks: false, lookup: 0, other_thing: false, arrives: 0, screen: MOD_SCREEN, in_3d: false, arrows_leak: false, families: 7, late_notice: false },
            opened_since: None, closed_at: None, is_lost: false, hidden_until: 0, screenless_until: 0, heavy_calls: vec![], no_pad: vec![], sluggish: None,
            rooms: vec![(555, 0x6F88_FAD2_9161_0126, GARAGE, 11.0), (77, 0x7777, SHOP, 9.0), (88, 0x8888, ACPC, 9.0), (666, 0x6666, HOUSE, 8.0), (321, 0x3210, FORBIDDEN, 8.0)],
            hand: None, order: 0, draws: vec![], draws_before: vec![], target: 0, panel: None, in_panel: vec![], placed: 0, deliveries: 0,
            worst_deliveries: 0, all_deliveries: 0, other_images: 0, back_on_pad: 0, taps: vec![], in_front: true,
            texts: [(SHOWER, "Shower".to_string())].into(), overridden: HashMap::new(), held_back: HashMap::new(), leaving: false, back_key: BACK,
            before: [false; 2], back_at: vec![], open_at: vec![],
        });
        GAME.set(&mut *game);
        KEYS.with_borrow_mut(|t| *t = [false; 256]);
        BUTTONS.set(None);
        GAME_PAD.set(0);
        MEMORY.with_borrow_mut(|m| m.clear());
        let h = Box::new(Host {
            size: std::mem::size_of::<Host>() as u32, largest: 1, smallest: 10, ctx: &mut *game as *mut Game as *mut c_void,
            log, register_tick: reg, unregister_tick: without, query_capability: cap, register_ui: 0, unregister_ui: 0, invoke_native: native,
        });
        let outside = Outside {
            key: |t| KEYS.with_borrow(|k| k[t as usize]),
            pad,
            letter: |t, shift, _| {
                // Like the Brazilian keyboard: the tilde and the acute accent wait for the vowel.
                let c = match t {
                    0x30..=0x39 | 0x41..=0x5A => t as char,
                    0xBA => 'Ç',
                    0xDE => return Some((if shift { '^' } else { '~' }, true)),
                    0xDB => return Some((if shift { '`' } else { '´' }, true)),
                    0xBD => '-',
                    _ => return None,
                };
                Some((if shift { c } else { c.to_lowercase().next().unwrap() }, false))
            },
            in_front: || j(GAME.get() as *mut c_void).in_front,
            ui_table,
            memory,
            tap: |t, down| {
                KEYS.with_borrow_mut(|k| k[t as usize] = down);
                j(GAME.get() as *mut c_void).taps.push((t, down));
            },
        };
        let mut m = Mod::new(unsafe { Bridge::new(&*h, outside) });
        // Power outages and burning cards are drawn from the PC clock: only in the tests that deal with them.
        m.bad_luck = 0.0;
        Session { game, m, _h: h, stuck: 0 }
    }
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.game.next_frame();
            self.m.update(1.0 / 30.0);
            // The same frame again, as VISE does with several scripts: it must not count twice.
            self.m.update(0.0);
            let is_free = self.game.held() == [0; 3] || self.game.waits_on_icon() || self.m.screen().is_some_and(Screen::on_phone);
            self.stuck = if is_free { 0 } else { self.stuck + 1 };
        }
    }
    fn seconds(&mut self, s: f32) {
        self.frames((s * 30.0) as usize);
    }
    /// Waits for the painting, which runs on another thread.
    fn paint(&mut self) {
        for q in 0..400 {
            self.frames(1);
            if !self.m.is_painting() {
                return self.frames(2);
            }
            // On a busy PC the painting takes long on the clock: the wait grows, the frames do not.
            std::thread::sleep(std::time::Duration::from_millis(if q < 100 { 1 } else { 20 }));
        }
        self.frames(2);
    }
    fn key(&mut self, t: u8) {
        KEYS.with_borrow_mut(|k| k[t as usize] = true);
        self.frames(2);
        KEYS.with_borrow_mut(|k| k[t as usize] = false);
        self.frames(2);
    }
    /// A button of a pad that XInput does not know.
    fn button(&mut self, b: u16) {
        GAME_PAD.set(b);
        self.frames(3);
        GAME_PAD.set(0);
        self.frames(3);
    }
    fn go(&mut self, pos: V3, interior: i32) {
        self.game.player = Some(pos);
        self.game.interior = interior;
        self.seconds(1.0);
    }
    fn press_prompt(&mut self, text: &str) {
        let player = self.game.player.unwrap();
        let b = self.game.dots.iter_mut().filter(|b| b.text.contains(text)).min_by(|a, b| distance(a.pos, player).total_cmp(&distance(b.pos, player)));
        let b = b.unwrap_or_else(|| panic!("there is no prompt {text}"));
        b.complete = true;
        let id = b.id;
        // The game key that pressed the prompt is the same as accept: it must not choose anything on the screen that
        // opens.
        KEYS.with_borrow_mut(|k| k[ENTER as usize] = true);
        self.frames(3);
        KEYS.with_borrow_mut(|k| k[ENTER as usize] = false);
        self.frames(2);
        self.game.dots.iter_mut().filter(|b| b.id == id).for_each(|b| b.complete = false);
    }
    fn open_on_phone(&mut self) {
        self.tap_app();
        self.wait_for_symbol();
    }
    fn wait_for_symbol(&mut self) {
        // The phone has 1.5 s to reach the hand, and the symbol stays about 0.6 s more.
        for _ in 0..100 {
            if !self.m.is_opening() {
                return self.frames(2);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            self.frames(1);
        }
        panic!("the symbol does not leave the glass");
    }
    fn tap_app(&mut self) {
        self.game.open_phone(APP);
        self.frames(5);
        self.game.launched = true;
        self.frames(3);
        assert_eq!(self.m.screen(), Some(Screen::Phone));
        self.frames(2);
    }
    /// Opens a row of the list. In the app: 0 sell, 1 rigs, 2 power.
    fn page(&mut self, n: usize, wanted: Screen) {
        (0..n).for_each(|_| self.key(BOTTOM));
        self.key(ENTER);
        assert_eq!(self.m.screen(), Some(wanted));
    }
    fn place_here(&mut self) {
        self.open_on_phone();
        self.page(1, Screen::PhoneRigs);
        self.key(ENTER);
    }
    /// How many times a sentence shows up in the log.
    fn log_text(&self, sentence: &str) -> usize {
        self.game.log_text.iter().filter(|r| r.contains(sentence)).count()
    }
    /// The phone notices in the name of the app.
    fn of_bitvice(&self) -> Vec<&str> {
        self.game.events.iter().filter(|a| a.0 == "BitVice").map(|a| a.1.as_str()).collect()
    }
    fn see_the_rigs(&mut self) {
        self.press_prompt("CARDS");
        self.page(1, Screen::ShopRigs);
    }
    fn put_phone_away(&mut self) {
        self.game.phone = false;
        self.frames(3);
        assert_eq!(self.m.screen(), None);
    }
    fn pass_hours(&mut self, h: i64) {
        for _ in 0..h * 4 {
            self.game.minutes += 15;
            self.seconds(0.6);
        }
    }
    fn e(&self) -> &State {
        self.m.state().expect("no state")
    }
    fn correct(&mut self) {
        assert!(self.game.errors.is_empty(), "{:#?}", self.game.errors);
        assert!(self.game.worst_loose <= 12, "{} images in one frame", self.game.worst_loose);
        assert!(self.game.worst_deliveries <= 1, "{} images delivered in one frame", self.game.worst_deliveries);
        assert!(!self.game.log_text.iter().any(|r| r.contains("IT IS NOT") || r.contains("answered")), "{:#?}", self.game.log_text);
    }
    /// Buys the rig and some cards at the downtown shop, and places it in the garage. In front of the shelf: opens the
    /// shop and the strip of cards.
    fn see_the_cards(&mut self) {
        self.press_prompt("CARDS");
        assert!(matches!(self.m.screen(), Some(Screen::Shop(_))));
        self.page(0, Screen::ShopCards);
        assert_eq!(self.e().stored.len(), 0, "opening buys nothing");
    }
    fn build_up(&mut self) {
        self.go(SHOP, 77);
        self.see_the_cards();
        for _ in 0..4 {
            self.key(ENTER);
            self.seconds(0.5);
        }
        self.key(BACK);
        assert_eq!(self.m.screen(), Some(Screen::Shop(0)));
        self.page(1, Screen::ShopRigs);
        self.key(ENTER);
        self.seconds(0.5);
        assert_eq!((self.e().stored.len(), self.e().rigs.len()), (4, 1));
        self.key(BACK);
        self.key(BACK);
        assert_eq!(self.m.screen(), None);
        self.go(GARAGE, 555);
        self.place_here();
        self.seconds(0.5);
        assert!(self.m.is_moving() && !self.game.phone, "the phone goes away and the rig goes to the hand");
        self.key(TOP);
        self.seconds(1.0);
        self.key(ENTER);
        assert!(!self.m.is_moving());
        self.seconds(2.0);
    }
}

#[test]
fn from_the_shop_to_selling_bitcoin() {
    let mut p = Session::new();
    p.seconds(1.0);
    assert!(p.m.state().is_some() && p.game.dots.is_empty());
    p.go(STREET, 0);
    p.build_up();
    // $600 each card, $5,000 the rig.
    assert_eq!(p.game.wallet, 200_000 - 4 * 600 - 5_000);
    let l = p.e().rigs[0].spot.unwrap();
    assert!((l.z - (GARAGE[2] - 1.02)).abs() < 0.001, "on the floor");
    assert!((distance([l.x, l.y, GARAGE[2]], GARAGE) - 1.35).abs() < 0.01, "one step in front of the player");
    assert_eq!(p.m.props_ready(), 1);
    let o = &p.game.objects[0];
    assert!(distance(o.pos, [l.x, l.y, l.z]) < 0.001 && o.frozen && o.interior == 555 && (o.heading - 0.4).abs() < 0.01, "{o:?}");
    assert_eq!(o.model, mm3_64("prop_am_server_small_01a"));

    p.press_prompt("RIG");
    assert_eq!(p.m.screen(), Some(Screen::Rig(0)));
    p.key(TAB);
    p.key(BOTTOM);
    p.key(ENTER); // fill slots
    assert_eq!(p.e().rigs[0].cards(), 4, "{:?}", p.m.message());
    p.paint();
    assert!(p.game.loose() >= 5, "the screen appears");
    p.key(BACK);
    p.seconds(3.0);
    assert_eq!(p.m.props_ready(), 2, "with more than three cards, two servers");
    p.correct();

    assert_eq!(p.e().status(0), Status::Mining);
    p.pass_hours(40);
    assert!(p.e().coins[0] > 0, "a block came out");
    assert!(p.game.point, "the app gives notice");
    assert!(p.game.events.iter().any(|a| a.0 == "Power bill"), "{:?}", p.game.events);

    p.open_on_phone();
    assert!(!p.game.point && p.game.about == 1 && p.game.held() == [1; 3]);
    p.page(0, Screen::PhoneCoins);
    p.page(0, Screen::PhoneCoin(0));
    p.page(1, Screen::PhoneSell(0));
    p.paint();
    let (before, sat) = (p.game.wallet, p.e().coins[0]);
    let valid = p.e().sale_value(0, sat);
    p.page(3, Screen::PhoneCoin(0)); // 10%, 25%, 50%, 100%
    p.seconds(1.0);
    assert_eq!((p.e().coins[0], p.game.wallet), (0, before + valid));
    // Pay the bill.
    p.key(BACK);
    p.key(BACK);
    assert_eq!(p.m.screen(), Some(Screen::Phone));
    p.page(2, Screen::PhonePower);
    let bill = p.e().bill();
    assert!(bill > 0);
    p.key(ENTER);
    p.seconds(1.0);
    assert_eq!(p.game.wallet, before + valid - bill);
    p.put_phone_away();
    assert_eq!(p.game.leftovers(), [""; 0], "the phone belongs to the game again");
    p.seconds(6.0);
    p.correct();
    let rows = p.game.log_text.join("\n");
    for wanted in ["new mining", "shop open", "rig 1 placed", "first prop ready", "first block", "the game confirmed", "cost: average", "in stage 1", "the player 0.0 m"] {
        assert!(rows.contains(wanted), "missing from the log: {wanted}\n{rows}");
    }
    p.game.leaving = true;
    p.m.shut_down(false);
    p.correct();
}

#[test]
fn loading_another_save_brings_everything_back_together() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    p.seconds(6.0);
    let stored = p.game.saves.clone();
    assert_eq!(stored.len(), 1);
    // Goes on playing, buys more, and then loads the earlier save, with the phone screen open.
    p.game.minutes += 300;
    p.seconds(1.0);
    p.open_on_phone();
    p.game.saves = stored.clone();
    p.game.generation = 2;
    p.game.dots.clear();
    p.game.player = None;
    p.game.phone = false;
    p.seconds(2.0);
    assert_eq!((p.m.screen(), p.game.leftovers()), (None, vec![]));
    p.go(GARAGE, 556);
    p.seconds(6.0);
    assert_eq!((p.e().rigs.len(), p.e().stored.len()), (1, 4));
    assert_eq!(p.game.objects.len(), 1, "no prop extra or missing");
    assert_eq!(p.m.props_ready(), 1);
    // A save with nothing of the mod: it starts from zero, and the rig is gone.
    p.game.saves.clear();
    p.game.generation = 3;
    p.seconds(6.0);
    assert_eq!((p.e().rigs.len(), p.game.objects.len()), (0, 0));
    p.correct();
}

#[test]
fn a_save_that_was_not_read_is_never_overwritten() {
    let mut p = Session::new();
    p.game.saves.insert("bitvice".into(), b"0102".to_vec());
    p.game.present = -1;
    p.go(GARAGE, 555);
    p.seconds(8.0);
    assert!(p.m.state().is_none());
    assert_eq!(p.game.saves["bitvice"], b"0102");
    assert_eq!(p.game.events.len(), 1, "notifies only once");
    // Read, but damaged: it does not touch it either.
    p.game.present = 0;
    p.game.generation = 2;
    p.seconds(8.0);
    assert!(p.m.state().is_none());
    assert_eq!(p.game.saves["bitvice"], b"0102");
    p.correct();
}

/// Up to 0.4.1 the mod kept its data under another name.
#[test]
fn the_save_of_an_older_version_comes_along() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    p.seconds(6.0);
    let old = p.game.saves.remove("bitvice").unwrap();
    assert!(p.game.saves.is_empty());
    let mut p = Session::new();
    p.game.saves.insert("farol_mineracao".into(), old.clone());
    p.go(GARAGE, 555);
    p.seconds(8.0);
    assert_eq!((p.e().rigs.len(), p.e().stored.len(), p.m.props_ready()), (1, 4, 1));
    // From here on it is kept under the new name, and that is the one that counts.
    p.m.state_mut().unwrap().stored.clear();
    p.seconds(8.0);
    assert!(p.game.saves["farol_mineracao"] == old && p.game.saves["bitvice"] != old);
    p.game.generation = 2;
    p.game.dots.clear();
    p.seconds(3.0);
    assert_eq!((p.e().rigs.len(), p.e().stored.len()), (1, 0));
    p.correct();
}

/// The new name is empty and the old one could not be read: there may be a mining there, so nothing starts over.
#[test]
fn an_old_save_that_could_not_be_read_is_not_started_over() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    p.seconds(6.0);
    let old = p.game.saves.remove("bitvice").unwrap();
    let mut p = Session::new();
    p.game.saves.insert("farol_mineracao".into(), old.clone());
    p.game.failed_name = "farol_mineracao";
    p.go(GARAGE, 555);
    p.seconds(20.0);
    assert!(p.m.state_mut().is_none() && p.game.saves.len() == 1 && p.game.saves["farol_mineracao"] == old);
    // The player loads the saved game once more, and this time the reading works.
    p.game.failed_name = "";
    p.game.generation = 2;
    p.game.dots.clear();
    p.seconds(8.0);
    assert_eq!((p.e().rigs.len(), p.e().stored.len()), (1, 4));
}

#[test]
fn the_mod_speaks_the_language_of_the_game_and_changes_with_it() {
    let mut p = Session::new();
    p.game.texts.insert(0xBEE1_7E6B, ELECTRONICS.to_string());
    p.seconds(1.0);
    p.build_up();
    p.seconds(8.0);
    assert!(p.game.dots.iter().any(|b| b.text == "MINING RIG 1"), "{:?}", p.game.dots);
    assert!(p.game.overridden[&0xBEE1_7E6B].ends_with("ACPC and Simply Sound."));
    // The player changes the language in the settings, and the game now has names of its own.
    let district = bitvice_core::districts::NAMES.iter().position(|n| *n == "Port Gellhorn").unwrap();
    let portuguese = [(GAME_WORD, "Jogo"), (0xBEE1_7E6B, "Loja de eletrônicos."), (bitvice_core::districts::KEYS[district], "Porto Gelado")];
    p.game.texts.remove(&SHOWER);
    p.game.texts.extend(portuguese.map(|(c, t)| (c, t.to_string())));
    let before = p.game.saves.clone();
    p.seconds(8.0);
    assert_eq!((p.log_text("language: en"), p.log_text("language: pt-BR"), p.log_text("1 of 95 places")), (1, 1, 1), "{:#?}", p.game.log_text);
    assert!(p.game.dots.iter().any(|b| b.text == "ESTAÇÃO DE MINERAÇÃO 1"), "{:?}", p.game.dots);
    let description = &p.game.overridden[&0xBEE1_7E6B];
    assert!(description.starts_with("Loja de eletrônicos. Placas de vídeo") && description.ends_with("Simply Sound."), "{description}");
    assert_eq!(p.game.texts[&ICON_NAME], "Estação de mineração");
    assert_eq!((p.e().name(0).as_str(), p.e().local(0).as_str()), ("Estação 1", "Garagem · Porto Gelado"));
    assert_eq!(p.game.saves, before, "the save does not depend on the language");
    // The app opens in it, and buying gives notice in it.
    p.open_on_phone();
    p.paint();
    p.put_phone_away();
    p.go(SHOP, 77);
    p.press_prompt("PLACAS DE VÍDEO");
    p.page(1, Screen::ShopRigs);
    p.key(ENTER);
    p.seconds(3.0);
    assert!(p.of_bitvice().contains(&"Estação 2 é sua. Ponha em casa pelo BitVice."), "{:?}", p.game.events);
    p.correct();
}

/// The game saves by itself less than a second after money changes hands: what was paid for, given back or taken has to
/// be with VISE by then, or the money goes into the save without it.
#[test]
fn what_changes_hands_is_in_the_save_at_once() {
    let saved = |p: &Session| bitvice_core::storage::read_from(p.game.saves.values().next().unwrap()).unwrap().stored.len();
    let mut p = Session::new();
    p.seconds(6.0);
    p.go(SHOP, 77);
    p.see_the_cards();
    p.key(ENTER);
    assert_eq!((p.e().stored.len(), saved(&p)), (1, 1), "bought");
    p.seconds(6.0);
    p.game.refuse_bill = true;
    p.key(ENTER);
    assert_eq!((p.e().stored.len(), saved(&p)), (2, 2), "the game has not answered yet");
    for _ in 0..90 {
        p.frames(1);
        assert_eq!(p.e().stored.len(), saved(&p), "the payment was refused and the card stayed in the save");
    }
    assert_eq!(saved(&p), 1);
    // The data also goes to VISE every five seconds: at any point of that round, not only when it happens to be due.
    for later in 0..5 {
        let mut p = at_the_bench(2);
        p.seconds(later as f32);
        let card = p.e().benches[2].card.unwrap();
        p.press_prompt(MODELS[card.model as usize].name);
        assert_eq!((p.e().stored.len(), saved(&p)), (1, 1), "taken from the back of the shop, {later} s later");
    }
}

#[test]
fn money_the_game_does_not_take_undoes_the_purchase() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.go(SHOP, 77);
    p.see_the_cards();
    p.game.refuse_bill = true;
    p.key(ENTER);
    assert_eq!(p.e().stored.len(), 1);
    p.key(ENTER);
    assert_eq!(p.e().stored.len(), 1, "waits for the previous payment");
    p.seconds(2.5);
    assert_eq!((p.e().stored.len(), p.game.wallet), (0, 200_000));
    assert_eq!(p.m.message(), Some("The payment did not go through. Nothing changed"));
    // Without money in the wallet, BuckMe pays; without either, nothing is bought.
    p.game.refuse_bill = false;
    (p.game.wallet, p.game.bank) = (10, 700);
    p.seconds(1.0);
    assert_eq!(p.m.balances(), Balances { wallet: Some(10), buckme: Some(700) });
    // The game posts the debit a few frames later, and the screen does not show the old balance in the meantime.
    KEYS.with_borrow_mut(|k| k[ENTER as usize] = true);
    p.frames(2);
    assert_eq!((p.e().stored.len(), p.game.bank, p.m.balances().buckme), (1, 700, Some(100)));
    KEYS.with_borrow_mut(|k| k[ENTER as usize] = false);
    p.frames(4);
    assert_eq!((p.game.bank, p.m.balances().buckme), (100, Some(100)));
    assert_eq!(p.m.message(), Some("Purchased"), "the price says where the money came from");
    p.key(ENTER);
    assert_eq!(p.e().stored.len(), 1);
    assert_eq!(p.m.message(), Some("Not enough money"));
    p.seconds(2.0);
    assert_eq!(p.m.balances().buckme, Some(100));
    assert_eq!(p.log_text("BuckMe went from 700 to Some(100) after paying 600"), 1, "{:#?}", p.game.log_text);
    // A BuckMe that does not answer is left empty, and the wallet stays.
    p.game.no_buckme = true;
    p.seconds(1.5);
    assert_eq!(p.m.balances(), Balances { wallet: Some(10), buckme: None });
    p.correct();
}

const FIRST: &str = "Rig 1 is yours. Place it at home, in BitVice.";

#[test]
fn buying_a_rig_says_once_what_to_do_with_it() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    assert_eq!(p.of_bitvice(), [FIRST], "neither the cards nor placing the rig give notice");
    p.seconds(10.0);
    assert_eq!(p.of_bitvice().len(), 1);
    // The second comes out of BuckMe, which pays at once.
    p.go(SHOP, 77);
    (p.game.wallet, p.game.bank) = (10, 200_000);
    p.see_the_rigs();
    p.key(ENTER);
    p.seconds(3.0);
    assert_eq!(p.e().rigs.len(), 2);
    assert_eq!(p.of_bitvice(), [FIRST, &FIRST.replace("Rig 1", "Rig 2")]);
    // What the notice says to choose is what is written in the app.
    let mut menu = bitvice_core::menu::Menu::default();
    menu.open(Screen::PhoneRigs);
    let l = &menu.rows(p.e())[1];
    assert_eq!((l.text.as_str(), l.value.as_str()), ("Rig 2", "Place here"));
    // One already owned and one the money cannot pay for are not a purchase.
    p.key(ENTER);
    p.game.bank = 0;
    p.key(RIGHT);
    p.key(ENTER);
    p.seconds(3.0);
    assert_eq!((p.e().rigs.len(), p.of_bitvice().len()), (2, 2));
    p.correct();
}

#[test]
fn a_rig_the_game_did_not_charge_for_does_not_notify() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.go(SHOP, 77);
    p.see_the_rigs();
    p.game.refuse_bill = true;
    p.key(ENTER);
    assert_eq!(p.e().rigs.len(), 1);
    p.seconds(3.0);
    assert_eq!((p.e().rigs.len(), p.of_bitvice()), (0, vec![]), "the purchase was undone");
    // Another save comes in before the game confirms: the purchase belonged to the earlier save.
    p.key(ENTER);
    assert_eq!(p.e().rigs.len(), 1);
    p.game.saves.clear();
    p.game.generation = 2;
    p.seconds(3.0);
    assert_eq!((p.e().rigs.len(), p.of_bitvice()), (0, vec![]));
    // And the one it charges for gives notice only once.
    p.game.refuse_bill = false;
    p.see_the_rigs();
    p.key(ENTER);
    p.seconds(3.0);
    assert_eq!(p.of_bitvice(), [FIRST]);
    p.correct();
}

#[test]
fn placing_only_indoors_and_cancelling_leaves_nothing() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.go(STREET, 0);
    p.m.state_mut().unwrap().rigs.push(Rig::default());
    p.place_here();
    assert!(!p.m.is_moving() && !p.m.is_lowering());
    assert_eq!(p.m.message(), Some("Homes and garages only"));
    p.put_phone_away();
    p.go(GARAGE, 555);
    p.place_here();
    p.seconds(2.0);
    assert!(p.m.is_moving());
    assert_eq!(p.game.objects.len(), 1, "the rig shows while the place is being chosen");
    p.paint();
    p.key(BACK);
    p.seconds(3.0);
    assert!(!p.m.is_moving() && p.e().rigs[0].spot.is_none());
    assert_eq!(p.game.objects.len(), 0);
    assert_eq!(p.game.leftovers(), [""; 0]);
    // Holding the arrow moves several times, and the rig does not run away from the player.
    p.place_here();
    p.seconds(0.5);
    KEYS.with_borrow_mut(|k| k[TOP as usize] = true);
    p.seconds(15.0);
    KEYS.with_borrow_mut(|k| k[TOP as usize] = false);
    p.seconds(1.0);
    p.key(ENTER);
    let l = p.e().rigs[0].spot.unwrap();
    let d = distance([l.x, l.y, l.z], GARAGE);
    assert!((5.8..6.1).contains(&d), "{d}");
    assert!(distance(p.game.objects[0].pos, [l.x, l.y, l.z]) < 0.001);
    p.correct();
}

#[test]
fn shops_and_random_buildings_are_refused_and_homes_accepted() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.m.state_mut().unwrap().rigs.push(Rig::default());
    for (pos, interior, row) in [
        (SHOP, 77, "interior 77, 0000000000007777 at -385.1, 1562.2, 3.1, is neither home nor garage"),
        (FORBIDDEN, 321, "interior 321, 0000000000003210 at -469.5, 1244.2, 7.1, is neither home nor garage"),
        (STREET, 0, "interior 0 has no record"),
    ] {
        p.go(pos, interior);
        p.place_here();
        p.seconds(1.0);
        assert_eq!((p.m.screen(), p.m.message()), (Some(Screen::PhoneRigs), Some("Homes and garages only")));
        assert!(p.game.phone && !p.m.is_moving() && !p.m.is_lowering() && p.game.back_on_pad == 0 && p.game.taps.is_empty(), "the phone does not go away");
        assert_eq!(p.log_text(&format!("place refused for the rig: {row}")), 1, "{:#?}", p.game.log_text);
        p.put_phone_away();
    }
    p.go(HOUSE, 666);
    p.place_here();
    p.seconds(1.0);
    p.key(ENTER);
    p.seconds(3.0);
    assert!(p.e().rigs[0].spot.is_some() && p.m.props_ready() == 1);
    // The apartment version 0.2.2 refused: nm16_apt_1_gfa_bespoke.
    p.game.rooms.push((17153, 0x790A_C523_0AD6_F1F3, APARTMENT, 7.0));
    p.m.state_mut().unwrap().rigs[0].spot = None;
    p.go(APARTMENT, 17153);
    p.place_here();
    p.seconds(1.0);
    p.key(ENTER);
    p.seconds(6.0);
    assert!(p.e().rigs[0].spot.is_some() && p.m.props_ready() == 1 && p.of_bitvice().is_empty(), "{:#?}", p.game.log_text);
    p.correct();
}

#[test]
fn the_rig_does_not_go_through_walls() {
    for arrow in [TOP, BOTTOM, RIGHT, 0x25] {
        let mut p = in_garage(|_| {});
        // At 1 m from the wall, which is 11 m from the center: one of the arrows points outside.
        p.go([GARAGE[0] + 10.0, GARAGE[1], GARAGE[2]], 555);
        p.place_here();
        p.seconds(0.5);
        KEYS.with_borrow_mut(|k| k[arrow as usize] = true);
        p.seconds(12.0);
        KEYS.with_borrow_mut(|k| k[arrow as usize] = false);
        p.frames(2);
        assert!(p.m.is_moving());
        p.key(ENTER);
        let l = p.e().rigs[0].spot.unwrap();
        let from_middle = (l.x - GARAGE[0]).hypot(l.y - GARAGE[1]);
        assert!(from_middle < 11.0, "the rig ended up {from_middle} m from the center");
        p.correct();
    }
}

#[test]
fn a_rig_in_a_forbidden_place_goes_back_in_its_box_with_the_cards() {
    let mut p = Session::new();
    p.seconds(1.0);
    let at = |v: V3| Some(Spot { x: v[0], y: v[1] + 1.0, z: v[2] - 1.0, heading: 0.3 });
    let mut slots = [None; 6];
    slots[..3].fill(Some(Card::new(2)));
    p.m.state_mut().unwrap().rigs = vec![
        Rig { slots, cooling: 2, on: true, spot: at(FORBIDDEN), ..Default::default() },
        Rig { on: true, spot: at(GARAGE), ..Default::default() },
        Rig { on: true, spot: at(HOUSE), ..Default::default() },
    ];
    // From afar, or with the interior still loading, nothing changes.
    p.go([FORBIDDEN[0] + 60.0, FORBIDDEN[1], FORBIDDEN[2]], 0);
    p.seconds(3.0);
    let record = p.game.rooms.pop().unwrap();
    p.go([FORBIDDEN[0] + 14.0, FORBIDDEN[1], FORBIDDEN[2]], 0);
    p.seconds(3.0);
    assert!(p.e().rigs[0].spot.is_some() && p.of_bitvice().is_empty());
    p.game.rooms.push(record);
    p.go(FORBIDDEN, 321);
    p.seconds(3.0);
    let e = &p.e().rigs[0];
    assert_eq!((e.spot, e.cards(), e.cooling), (None, 3, 2));
    assert_eq!((p.game.objects.len(), p.m.props_ready()), (0, 0));
    assert_eq!(p.log_text("rig 1 taken back: interior 321, 0000000000003210 at -469.5, 1244.2, 7.1, is neither home nor garage"), 1, "{:#?}", p.game.log_text);
    // The ones in the garage and in the home stay, with the player next to them and after leaving and coming back.
    for _ in 0..2 {
        for (pos, interior) in [(GARAGE, 555), (HOUSE, 666), (GARAGE, 556), (FORBIDDEN, 321)] {
            p.go(pos, interior);
            p.seconds(3.0);
        }
    }
    assert!(p.e().rigs[1].spot.is_some() && p.e().rigs[2].spot.is_some());
    assert_eq!(p.of_bitvice(), ["Rig 1 is back in its box. Homes and garages only."]);
    p.correct();
}

/// A borrowed apartment closes when the player moves on to the next one: the rig left in it gets out through the
/// phone.
#[test]
fn a_rig_in_a_closed_apartment_comes_back_by_phone() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    p.m.state_mut().unwrap().rigs[0].slots = [Some(Card::new(3)), Some(Card { model: 1, state: 0.4 }), None, None, None, None];
    let slots = p.e().rigs[0].slots;
    assert!(p.e().rigs[0].spot.is_some() && p.e().rigs[0].cards() > 0);
    // Far from it, on the street, where no rig can be placed.
    p.go(STREET, 0);
    p.seconds(3.0);
    p.open_on_phone();
    p.page(1, Screen::PhoneRigs);
    p.page(0, Screen::PhoneRig(0));
    (0..3).for_each(|_| p.key(BOTTOM));
    p.key(ENTER);
    assert_eq!((p.m.screen(), p.m.message()), (Some(Screen::PhoneRigs), Some("Rig 1 is in its box with the cards")));
    assert!(p.game.phone && !p.m.is_moving(), "the phone stays in hand");
    let s = &p.e().rigs[0];
    assert_eq!((s.spot, s.on, s.slots), (None, false, slots));
    p.put_phone_away();
    // In the new home it is placed again, with the same cards.
    p.go(HOUSE, 666);
    p.place_here();
    p.seconds(1.0);
    assert!(p.m.is_moving());
    p.key(ENTER);
    p.seconds(2.0);
    let s = &p.e().rigs[0];
    assert!(s.spot.is_some_and(|l| distance([l.x, l.y, l.z], HOUSE) < 6.0) && s.slots == slots);
    assert!(p.m.props_ready() > 0);
    p.correct();
}

impl Session {
    fn rename(&mut self) {
        self.open_on_phone();
        self.page(1, Screen::PhoneRigs);
        self.page(0, Screen::PhoneRig(0));
        self.page(2, Screen::PhoneName(0));
        self.frames(2);
    }
    /// Letters on the real keyboard: a capital is with Shift, tilde and acute are the dead keys.
    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            let shift = c.is_uppercase();
            KEYS.with_borrow_mut(|k| k[0x10] = shift);
            self.key(match c {
                'ç' => 0xBA,
                '~' => 0xDE,
                '´' => 0xDB,
                '<' => 0x08,
                c => c.to_ascii_uppercase() as u8,
            });
        }
        KEYS.with_borrow_mut(|k| k[0x10] = false);
    }
}

#[test]
fn renaming_on_the_real_keyboard() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    p.seconds(3.0);
    assert!(p.game.dots.iter().any(|b| b.text == "MINING RIG 1"), "{:?}", p.game.dots);
    p.rename();
    // Every letter is text, also the ones that are menu buttons: Q and E of the tabs, F that switches the glass.
    p.type_text("qef");
    assert_eq!(p.m.draft(), "Qef");
    // Backspace erases, and repeats for whoever holds it; on an empty name it does nothing, not even go back.
    KEYS.with_borrow_mut(|k| k[BACK as usize] = true);
    p.seconds(1.0);
    KEYS.with_borrow_mut(|k| k[BACK as usize] = false);
    p.frames(2);
    assert_eq!((p.m.draft(), p.m.screen()), ("", Some(Screen::PhoneName(0))));
    p.type_text("attic of v´o ~cida<<<<ZE");
    assert_eq!(p.m.draft(), "Attic of Vó ZE");
    // An accent without a vowel: Backspace only gives up on it.
    p.type_text("~<~");
    p.key(ENTER);
    assert_eq!((p.m.screen(), p.m.message(), p.e().name(0).as_str()), (Some(Screen::PhoneRig(0)), Some("Name saved"), "Attic of Vó ZE"));
    assert_eq!(p.game.held(), [1; 3], "none of this reaches the game's phone");
    p.paint();
    p.put_phone_away();
    p.seconds(6.0);
    assert!(p.game.dots.iter().any(|b| b.text == "ATTIC OF VÓ ZE"), "{:?}", p.game.dots);
    // The name goes with the save, and comes back with it.
    p.game.generation = 2;
    p.game.dots.clear();
    p.go(GARAGE, 556);
    p.seconds(3.0);
    assert_eq!(p.e().name(0), "Attic of Vó ZE");
    // The notices call it by its name.
    p.m.state_mut().unwrap().rigs[0].slots = [Some(Card { model: 0, state: 0.0001 }), None, None, None, None, None];
    p.pass_hours(6);
    assert!(p.game.events.iter().any(|a| a.1 == "Attic of Vó ZE: Gecko 4G. A shop can repair it."), "{:?}", p.game.events);
    p.correct();
}

/// Keys changed by the player: accept on Space, back on left Ctrl, alt on R and extra on Y.
#[test]
fn renaming_with_space_as_accept() {
    let mut p = Session::new();
    save_keys(&[(0x3085_88E6, 0xA2, 1), (0x43DB_F61F, 0x20, 1), (0xFBD7_B3E6, 0x52, 1), (0xD596_CFB0, 0x59, 1)]);
    p.seconds(1.0);
    p.build_up();
    p.seconds(3.0);
    p.rename();
    // Someone moving with the arrows presses the highlighted key with Space, and W is not the one that moves.
    p.key(0x20);
    p.key(RIGHT);
    p.key(0x20);
    assert_eq!(p.m.draft(), "Qw");
    // Someone typing writes a space, and the letters of the menu are letters.
    p.type_text("r y");
    assert_eq!(p.m.draft(), "Qwr Y");
    p.key(TOP);
    p.key(0x20);
    assert_eq!(p.m.draft(), "Qwr Y ", "the cursor went up from Save to the space key");
    // With Ctrl pressed nothing is text, and letting go of a letter does not write.
    KEYS.with_borrow_mut(|k| k[0x11] = true);
    p.type_text("a");
    KEYS.with_borrow_mut(|k| k[0x11] = false);
    assert_eq!(p.m.draft(), "Qwr Y ");
    p.key(0xA2);
    assert_eq!((p.m.screen(), p.e().name(0).as_str()), (Some(Screen::PhoneRig(0)), "Rig 1"), "back does not save");
    // Outside the page, Space is accept again.
    p.key(0x20);
    assert_eq!(p.m.screen(), Some(Screen::PhoneName(0)));
    p.put_phone_away();
    assert_eq!(p.game.leftovers(), [""; 0]);
    p.correct();
}

#[test]
fn the_rig_remembers_its_property_and_district() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    p.seconds(3.0);
    assert_eq!((p.e().rigs[0].property, p.e().local(0).as_str()), (1, "Garage · Port Gellhorn"));
    assert_eq!(p.log_text("rig 1 is at: Garage · Port Gellhorn"), 1, "{:#?}", p.game.log_text);
    // From afar it still knows, also after loading the save.
    p.seconds(6.0);
    p.go(STREET, 0);
    p.game.generation = 2;
    p.seconds(6.0);
    assert_eq!(p.e().local(0), "Garage · Port Gellhorn");
    // In another home, the location changes along.
    p.m.state_mut().unwrap().rigs[0].spot = None;
    assert_eq!(p.e().local(0), "");
    p.go(HOUSE, 666);
    p.place_here();
    p.seconds(1.0);
    p.key(ENTER);
    p.seconds(3.0);
    assert_eq!(p.e().local(0), "9th Ave House · La Perle");
    p.correct();
}

#[test]
fn the_breaker_trips_is_reset_at_the_rig_and_the_burned_card_goes_to_the_shop() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    // Port Gellhorn, weak power: 1200 W in the property. Four of the strongest draw 1800.
    let slots = |p: &mut Session, n: usize| p.m.state_mut().unwrap().rigs[0].slots = std::array::from_fn(|v| (v < n).then(|| Card::new(3)));
    slots(&mut p, 4);
    p.game.minutes += 10;
    p.seconds(1.0);
    assert_eq!(p.e().status(0), Status::Breaker);
    assert_eq!(p.game.events.last().unwrap(), &("Breaker tripped".to_string(), "Rig 1: too much load. Remove cards and reset it.".to_string()));
    assert_eq!(p.log_text("breaker of rig 1 tripped: 1800 of 1200 W"), 1, "{:#?}", p.game.log_text);
    p.pass_hours(5);
    assert_eq!(p.log_text("breaker of rig"), 1, "notifies only once");
    p.press_prompt("RIG");
    p.key(TAB);
    p.key(ENTER);
    assert_eq!((p.m.message(), p.e().status(0)), (Some("Tripped again. Remove cards first"), Status::Breaker));
    slots(&mut p, 2);
    p.key(ENTER);
    assert_eq!((p.m.message(), p.e().status(0)), (Some("Breaker reset"), Status::Mining));

    // One burns: it leaves the rig, stays at the shop and comes back like new.
    let stored = p.e().stored.len();
    p.m.state_mut().unwrap().rigs[0].slots[1] = Some(Card { model: 3, state: 0.0 });
    p.key(BOTTOM);
    p.key(BOTTOM);
    p.key(ENTER);
    assert_eq!((p.m.message(), p.e().stored.len(), p.e().rigs[0].cards()), (Some("1 removed"), stored + 1, 1));
    p.key(BACK);
    p.go(SHOP, 77);
    let on_repair_tab = |p: &mut Session| {
        p.press_prompt("CARDS");
        p.key(TAB);
        p.key(TAB);
    };
    on_repair_tab(&mut p);
    p.page(0, Screen::ShopRepair);
    let before = p.game.wallet;
    p.paint();
    p.key(ENTER);
    p.seconds(1.0);
    assert_eq!((p.game.wallet, p.e().stored.len(), p.e().repairs.len()), (before - 4_400, stored, 1));
    p.key(BACK);
    p.key(BACK);
    p.pass_hours(23);
    assert!(!p.game.events.iter().any(|a| a.0 == "Repair done"));
    p.pass_hours(2);
    assert!(p.game.events.contains(&("Repair done".into(), "Marlin Ti 24G: pick it up at Electric Boulevard.".into())), "{:?}", p.game.events);
    // The cursor already starts on "Collect cards", the only one that can be chosen.
    on_repair_tab(&mut p);
    p.key(ENTER);
    assert_eq!((p.m.message(), p.e().stored.last(), p.e().repairs.len()), (Some("1 card back"), Some(&Card::new(3)), 0));
    p.correct();
}

#[test]
fn an_outage_notifies_when_it_starts_and_when_it_ends() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    let e = p.m.state_mut().unwrap();
    e.rigs[0].slots[0] = Some(Card::new(0));
    // With this luck the outage comes in the first hour.
    e.bad_luck = 1_000.0;
    p.pass_hours(1);
    p.m.state_mut().unwrap().bad_luck = 0.0;
    assert_eq!(p.e().status(0), Status::Blackout);
    let outage = p.game.events.iter().find(|a| a.0 == "Power outage").expect("no notice");
    assert!(outage.1.starts_with("Port Gellhorn has no power. Back in "), "{outage:?}");
    // The phone shows the power of the district the player is in.
    p.open_on_phone();
    assert_eq!(p.m.here(), Some("Port Gellhorn"));
    p.put_phone_away();
    p.pass_hours(7);
    assert_ne!(p.e().status(0), Status::Blackout);
    assert!(p.game.events.contains(&("Power is back".into(), "Port Gellhorn has power again.".into())), "{:?}", p.game.events);
    assert_eq!((p.log_text("power outage: Port Gellhorn"), p.log_text("power is back: Port Gellhorn")), (1, 1));
    p.correct();
}

#[test]
fn the_shop_prompt_says_only_graphics_cards() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.go(SHOP, 77);
    assert_eq!(p.game.dots.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), ["GRAPHICS CARDS"]);
    p.correct();
}

/// In the game, P opens the pause menu, M the map, and N is the phone.
#[test]
fn the_letters_of_the_name_do_nothing_else_in_the_game() {
    const PAUSE_MAP_PHONE: [u32; 3] = [0xD82E_0BD2, 0xE31C_6A41, 0x4CF8_71D0];
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    p.seconds(3.0);
    let are_off = |p: &Session| PAUSE_MAP_PHONE.map(|a| p.game.off.contains(&a));
    p.open_on_phone();
    p.frames(1);
    assert_eq!(are_off(&p), [false; 3], "on the other pages they are the game's");
    p.page(1, Screen::PhoneRigs);
    p.page(0, Screen::PhoneRig(0));
    p.page(2, Screen::PhoneName(0));
    p.frames(2);
    assert_eq!(are_off(&p), [true; 3], "from the first moment");
    p.type_text("pmn");
    assert_eq!(are_off(&p), [true; 3], "and while typing");
    assert_eq!(p.m.screen(), Some(Screen::PhoneName(0)));
    p.put_phone_away();
    // The mod holds the phone key for a few seconds after the phone goes away, for whoever takes it out right after.
    p.seconds(4.0);
    assert_eq!(are_off(&p), [false; 3], "the keys go back to the game");
    p.correct();
}

/// In the game, E also opens the shop's own shelf and Left Ctrl also makes the player crouch.
#[test]
fn the_keys_of_a_full_screen_do_nothing_else_in_the_game() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.go(SHOP, 77);
    let is_kept = |p: &Session| p.game.blocked && menu_actions().all(|a| p.game.kept.contains(&a));
    let is_free = |p: &Session| !p.game.blocked && p.game.kept.is_empty();
    assert!(is_free(&p), "with nothing open the keys are the game's");
    p.press_prompt("CARDS");
    for t in [TAB, TAB, BOTTOM, BACK] {
        KEYS.with_borrow_mut(|k| k[t as usize] = true);
        for _ in 0..5 {
            p.frames(1);
            assert!(is_kept(&p), "key {t:02X} held");
        }
        KEYS.with_borrow_mut(|k| k[t as usize] = false);
        p.frames(3);
        assert!(is_kept(&p), "key {t:02X} just let go");
    }
    assert_eq!(p.m.screen(), None);
    p.seconds(0.3);
    assert!(is_free(&p), "the keys go back to the game");
    // On the phone they are the phone's own actions, and it still has to hear Back.
    p.build_up();
    p.open_on_phone();
    p.frames(1);
    assert!(is_free(&p));
    p.put_phone_away();
    p.correct();
}

#[test]
fn the_first_rig_in_hand_does_not_weigh_on_a_single_frame() {
    let mut p = in_garage(|_| {});
    // The first use of each function was when the save came in, one per frame, and nothing was born.
    let first_time = |p: &Session, h: u64| p.game.heavy_calls.iter().find(|c| c.1 == h).map(|c| c.0);
    let mut frames: Vec<_> = [FLOOR, EXISTS, FIND, CREATE, INTERIOR_AT].iter().map(|h| first_time(&p, *h).expect("no first use")).collect();
    frames.sort();
    frames.dedup();
    assert_eq!((frames.len(), p.game.objects.len(), p.game.incoming.len()), (5, 0, 0));
    // No hurry in the app: it would be time to read the player's keys again.
    p.open_on_phone();
    p.seconds(31.0);
    p.page(1, Screen::PhoneRigs);
    p.key(ENTER);
    while p.log_text("placing rig 1") == 0 {
        p.frames(1);
    }
    let q = p.game.frame;
    p.seconds(1.0);
    assert!(p.m.is_moving() && p.game.objects.len() == 1);
    let in_frame = |q: i32| p.game.heavy_calls.iter().filter(|c| c.0 == q && c.1 != INTERIOR_AT).map(|c| c.1).collect::<Vec<_>>();
    assert_eq!(in_frame(q), [FLOOR], "in the frame the rig goes to the hand, only the floor: no prop and no memory");
    for q in q..p.game.frame {
        assert!(in_frame(q).len() <= 1, "frame {q}: {:X?}", in_frame(q));
    }
    p.correct();
}

#[test]
fn the_log_says_which_function_stalled_the_frame() {
    let mut p = in_garage(|_| {});
    p.game.sluggish = Some((CREATE, 15));
    p.place_here();
    p.seconds(1.0);
    assert!(p.m.is_moving());
    assert_eq!(p.log_text("the largest, 5649534543524F31, took "), 1, "{:#?}", p.game.log_text);
    // If everything is slow, the log does not fill up.
    p.game.sluggish = Some((0x030E_FF3E_8820_56A7, 6));
    p.frames(80);
    assert_eq!(p.log_text("slow frame"), 40);
    p.correct();
}

/// Between two frames the game does its own work, and that time belongs to no part of the mod.
#[test]
fn the_time_between_frames_is_not_a_part_of_the_mod() {
    let mut p = in_garage(|_| {});
    p.game.sluggish = Some((CREATE, 15));
    p.place_here();
    let before = p.log_text("slow frame");
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(25));
        p.frames(1);
        if p.log_text("slow frame") > before {
            break;
        }
    }
    assert!(p.log_text("slow frame") > before, "the slow function never ran");
    assert_eq!(p.log_text("the slowest part, , took "), 0, "{:#?}", p.game.log_text);
    p.correct();
}

/// VISE reads the file of the save again for each name first asked for after the load: some 10 ms each.
#[test]
fn a_name_of_the_save_per_frame_and_the_old_one_only_if_needed() {
    let mut p = in_garage(|_| {});
    p.seconds(6.0);
    let now = p.game.saves.clone();
    for (name, asked) in [("bitvice", 1), ("farol_mineracao", 2)] {
        let mut p = Session::new();
        p.game.saves = [(name.to_string(), now["bitvice"].clone())].into();
        p.game.save_takes = 12;
        p.go(GARAGE, 555);
        p.seconds(3.0);
        assert_eq!(p.e().rigs.len(), 1, "{name}");
        let first: Vec<_> = p.game.save_reads.iter().scan(HashSet::new(), |seen, r| Some(seen.insert(&r.1).then_some(r.0))).flatten().collect();
        assert_eq!(first.len(), asked, "{name}: {:?}", p.game.save_reads);
        assert!(first.iter().collect::<HashSet<_>>().len() == asked, "{name}: the two in the same frame");
        // The log says which part of the mod it was, though no function of the game took long.
        assert_eq!(p.log_text("the slowest part, the save, took "), asked, "{:#?}", p.game.log_text);
        p.correct();
    }
}

#[test]
fn props_leave_when_far_and_return_when_near() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    p.m.state_mut().unwrap().rigs[0].cooling = 3;
    p.seconds(3.0);
    assert_eq!(p.m.props_ready(), 3);
    for _ in 0..3 {
        p.go([GARAGE[0] + 60.0, GARAGE[1], GARAGE[2]], 0);
        p.seconds(3.0);
        assert_eq!((p.game.objects.len(), p.game.dots.len()), (0, 0));
        p.go(GARAGE, 555);
        p.seconds(4.0);
        assert_eq!((p.game.objects.len(), p.m.props_ready(), p.game.dots.len()), (3, 3, 1));
    }
    // The game took everything away by itself: the mod notices and puts it back.
    let ids: Vec<u64> = p.game.objects.drain(..).map(|o| o.id).collect();
    p.game.erased_count.extend(ids);
    p.seconds(8.0);
    assert_eq!((p.game.objects.len(), p.m.props_ready()), (3, 3));
    // Walking away with the screen open closes the screen.
    p.press_prompt("RIG");
    p.game.player = Some([GARAGE[0] + 5.0, GARAGE[1], GARAGE[2]]);
    p.frames(3);
    assert_eq!(p.m.screen(), None);
    // Props that only appear after the player is gone are not forgotten in the world.
    p.go([GARAGE[0] + 60.0, GARAGE[1], GARAGE[2]], 0);
    p.seconds(3.0);
    p.game.lag = 90;
    p.go(GARAGE, 555);
    p.go([GARAGE[0] + 60.0, GARAGE[1], GARAGE[2]], 0);
    assert!(p.game.objects.is_empty() && !p.game.incoming.is_empty(), "they have not appeared yet");
    p.seconds(6.0);
    assert!(p.game.objects.is_empty() && p.game.incoming.is_empty(), "{:?}", p.game.objects);
    p.game.lag = 7;
    p.go(GARAGE, 555);
    // A busy game refuses objects for a while.
    p.go([GARAGE[0] + 60.0, GARAGE[1], GARAGE[2]], 0);
    p.seconds(3.0);
    p.game.refuse_objects = true;
    p.go(GARAGE, 555);
    p.seconds(3.0);
    p.game.refuse_objects = false;
    p.seconds(4.0);
    assert_eq!(p.m.props_ready(), 3);
    p.correct();
}

#[test]
fn the_shop_measured_in_game_beats_the_map() {
    let mut p = Session::new();
    p.seconds(1.0);
    // Interior 0x1207 of the downtown shop, with the rotation opposite to what the files say.
    let (interior, list, records, step) = (0x1207i32, 0x1_0000_0000u64, 0x2_0000_0000u64, 0x400u64);
    let heading = -60f32.to_radians();
    let q = [0.0, 0.0, (heading / 2.0).sin(), (heading / 2.0).cos(), -388.48273, 1567.2877, 2.108];
    MEMORY.with_borrow_mut(|m| {
        m.insert(BASE + 0x09E5_76C8, list.to_le_bytes().to_vec());
        let mut d = records.to_le_bytes().to_vec();
        d.extend((step as u32).to_le_bytes());
        m.insert(list, d);
        m.insert(records + (interior as u64 >> 8) * step + 0x10, q.iter().flat_map(|v: &f32| v.to_le_bytes()).collect());
    });
    p.go([-388.0, 1567.0, 3.0], interior);
    let placed = p.game.dots.iter().map(|b| b.pos).min_by(|a, b| distance(*a, [-388.0, 1567.0, 3.0]).total_cmp(&distance(*b, [-388.0, 1567.0, 3.0]))).unwrap();
    let (s, c) = heading.sin_cos();
    let wanted = [-388.48273 - 3.45 * c + 5.5 * s, 1567.2877 - 3.45 * s - 5.5 * c, 3.308];
    assert!(distance(placed, wanted) < 0.02, "{placed:?} and not {wanted:?}");
    assert!(p.game.log_text.iter().any(|r| r.contains("measured: rotation -60.0")), "{:#?}", p.game.log_text);
    p.correct();
}

/// The game's key table as it sits in memory, with these saved keys.
fn save_keys(saved_keys: &[(u32, u32, u8)]) {
    let (table, groups, actions, excess) = (BASE + 0x0AB7_7B90, 0x3_0000_0000u64, 0x4_0000_0000u64, 0x5_0000_0000u64);
    let how_many = 4u32;
    let mut t = vec![0u8; 0x50];
    t[0x30..0x34].copy_from_slice(&how_many.to_le_bytes());
    t[0x38..0x40].copy_from_slice(&groups.to_le_bytes());
    t[0x48..0x50].copy_from_slice(&actions.to_le_bytes());
    let mut g = vec![0u8; 0x90 * how_many as usize];
    (0..how_many as usize).for_each(|i| g[0x90 * i..][..16].fill(0x80));
    let mut a = vec![0u8; 0x160 * saved_keys.len()];
    let mut s = vec![0u8; 0x100 * saved_keys.len()];
    for (n, (action, key, on)) in saved_keys.iter().enumerate() {
        let base = 0x90 * (action / 128 % how_many) as usize;
        let i = (0..16).find(|i| g[base + i] == 0x80).unwrap();
        g[base + i] = (action % 128) as u8;
        g[base + 0x10 + 8 * i..][..4].copy_from_slice(&action.to_le_bytes());
        g[base + 0x14 + 8 * i..][..2].copy_from_slice(&(n as u16).to_le_bytes());
        let o = excess + 0x100 * n as u64;
        a[0x160 * n + 4..][..4].copy_from_slice(&1u32.to_le_bytes());
        a[0x160 * n + 8..][..8].copy_from_slice(&o.to_le_bytes());
        let d = &mut s[0x100 * n..][..0x100];
        d[0..8].copy_from_slice(&(o + 0x10).to_le_bytes()); // the list of uses
        d[0x20..0x28].copy_from_slice(&(o + 0x80).to_le_bytes()); // the set of this use
        d[0x51] = *on;
        d[0x84..0x88].copy_from_slice(&1u32.to_le_bytes());
        d[0x88..0x90].copy_from_slice(&(o + 0xA0).to_le_bytes());
        d[0xA0..0xA4].copy_from_slice(&key.to_le_bytes());
    }
    MEMORY.with_borrow_mut(|m| {
        m.insert(BASE + 0x0677_FB61, b"OceanWaveSim".to_vec());
        m.extend([(table, t), (groups, g), (actions, a), (excess, s)]);
    });
}

#[test]
fn the_keys_the_player_saved_are_used() {
    let mut p = Session::new();
    // Back on left Ctrl, accept on E, which by default is the next tab, and the next tab on the mouse button.
    save_keys(&[(0x3085_88E6, 0xA2, 1), (0x43DB_F61F, 0x45, 1), (0x110A_D1D2, 0x05, 0)]);
    p.seconds(1.0);
    p.go(SHOP, 77);
    p.press_prompt("CARDS");
    assert!(p.game.log_text.iter().any(|r| r.contains("accept=45 back=A2")), "{:#?}", p.game.log_text);
    p.key(0x45);
    assert_eq!(p.m.screen(), Some(Screen::ShopCards), "E opens, and does not switch tabs");
    p.key(0x45);
    p.seconds(0.5);
    assert_eq!(p.e().stored.len(), 1, "E buys, and does not switch tabs");
    p.key(ENTER);
    p.seconds(0.5);
    assert_eq!(p.e().stored.len(), 2, "Enter still works: nobody uses it for anything else");
    p.key(0xA2);
    p.key(0x05);
    p.key(0x45);
    assert_eq!(p.m.screen(), Some(Screen::ShopSell), "the tab changed with the mouse button");
    p.key(0xA2);
    p.key(0xA2);
    assert_eq!(p.m.screen(), None);
    p.correct();
}

/// A session with the slow questions to Windows on a thread of their own, as in the real game.
fn apart(saved_keys: &[(u32, u32, u8)]) -> Session {
    let p = Session::new();
    (PAD_APART.store(false, SeqCst), WAIT_APART.store(false, SeqCst));
    change_apart(saved_keys);
    p
}
fn change_apart(saved_keys: &[(u32, u32, u8)]) {
    save_keys(saved_keys);
    *APART.lock().unwrap() = Some(MEMORY.with_borrow(|m| m.clone()));
}
/// The other thread runs on the PC's clock, not on the fake game's.
fn until(p: &mut Session, what: &str, is_it: impl Fn(&Session) -> bool) {
    for _ in 0..600 {
        p.frames(1);
        if is_it(p) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("{what}: {:#?}", p.game.log_text);
}

/// Reading the memory of the game and asking for a pad that does not exist took up to 17 ms of a frame.
#[test]
fn no_frame_waits_for_the_saved_keys_or_for_a_missing_pad() {
    let _alone = ONE_APART.lock().unwrap_or_else(|e| e.into_inner());
    let mut p = apart(&[(0x3085_88E6, 0xA2, 1), (0x43DB_F61F, 0x45, 1)]);
    assert!(p.m.work_apart());
    p.go(GARAGE, 555);
    // Known since the save came in, without any menu open.
    until(&mut p, "the keys did not arrive", |p| p.log_text("player's keys: accept=45 back=A2") == 1);
    // While the other thread waits, the game goes on: the phone opens, the app opens and closes, the phone goes away.
    WAIT_APART.store(true, SeqCst);
    p.seconds(31.0);
    p.open_on_phone();
    p.seconds(3.0);
    p.key(0xA2);
    p.seconds(1.0);
    assert_eq!(p.m.screen(), None);
    p.put_phone_away();
    p.seconds(4.0);
    WAIT_APART.store(false, SeqCst);
    p.open_on_phone();
    p.seconds(3.0);
    assert!(p.game.heavy_calls.iter().all(|c| c.1 != 0) && p.game.no_pad.is_empty(), "{:?}", p.game.no_pad);
    // A pad plugged in is noticed, and from there on it is read in the frame, where the answer is quick.
    PAD_APART.store(true, SeqCst);
    BUTTONS.set(Some(0));
    p.seconds(2.5);
    for _ in 0..40 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        p.frames(1);
    }
    BUTTONS.set(Some(B));
    p.frames(3);
    BUTTONS.set(Some(0));
    p.seconds(1.0);
    assert_eq!((p.m.pad(), p.m.screen()), (Some(Pad::Xbox), None), "{:#?}", p.game.log_text);
    // Unplugged, one frame notices and the others do not wait.
    (PAD_APART.store(false, SeqCst), BUTTONS.set(None));
    p.seconds(6.0);
    assert!(p.game.no_pad.len() <= 1, "{:?}", p.game.no_pad);
    p.put_phone_away();
    p.correct();
}

/// The player changed a key, and the answer comes with the menu already open and that key still down from before.
#[test]
fn a_key_that_arrives_with_the_menu_open_does_not_press_anything() {
    let _alone = ONE_APART.lock().unwrap_or_else(|e| e.into_inner());
    const G: u8 = 0x47;
    let mut p = apart(&[(0x43DB_F61F, 0x45, 1)]);
    assert!(p.m.work_apart());
    p.go(SHOP, 77);
    until(&mut p, "the keys did not arrive", |p| p.log_text("player's keys: accept=45") == 1);
    p.seconds(31.0);
    change_apart(&[(0x43DB_F61F, G as u32, 1)]);
    WAIT_APART.store(true, SeqCst);
    KEYS.with_borrow_mut(|k| k[G as usize] = true);
    p.press_prompt("CARDS");
    let shop = p.m.screen();
    assert!(shop.is_some());
    p.frames(5);
    WAIT_APART.store(false, SeqCst);
    until(&mut p, "the new key did not arrive", |p| p.log_text("player's keys: accept=47") == 1);
    p.frames(10);
    assert_eq!(p.m.screen(), shop, "the key was down before the menu knew it");
    KEYS.with_borrow_mut(|k| k[G as usize] = false);
    p.frames(3);
    p.key(G);
    assert_eq!(p.m.screen(), Some(Screen::ShopCards));
    p.correct();
}

#[test]
fn the_phone_opened_again_right_away_still_has_the_app() {
    const PHONE_KEY: u8 = 0x54;
    let press = |p: &mut Session, by_pad: bool| {
        KEYS.with_borrow_mut(|k| k[PHONE_KEY as usize] = !by_pad);
        BUTTONS.set(by_pad.then_some(1));
        p.frames(1);
        if !p.game.off.contains(&PHONE) {
            p.game.phone_button();
        }
        p.frames(1);
        KEYS.with_borrow_mut(|k| k[PHONE_KEY as usize] = false);
        BUTTONS.set(by_pad.then_some(0));
        p.frames(2);
    };
    let mut p = in_garage(|j| j.late_notice = true);
    save_keys(&[(PHONE, PHONE_KEY as u32, 1)]);
    // The keys were read when the save came in, and it takes a while to read them again.
    p.seconds(31.0);
    for by_pad in [false, true] {
        // A pad that has just been plugged in is noticed after a while.
        BUTTONS.set(by_pad.then_some(0));
        p.seconds(2.5);
        for after in [0.6, 1.0, 2.0, 2.9, 3.5] {
            p.open_on_phone();
            p.paint();
            p.put_phone_away();
            p.seconds(after);
            press(&mut p, by_pad);
            p.seconds(1.5);
            assert_eq!((p.game.phone, p.game.is_lost), (after >= 2.0, false), "{after} {by_pad}");
            p.seconds(3.0);
            assert!(p.game.phone && !p.game.is_lost, "{after} {by_pad}: {:#?}", p.game.log_text);
            p.game.launched = true;
            p.frames(3);
            assert_eq!(p.m.screen(), Some(Screen::Phone), "{after} {by_pad}");
            p.put_phone_away();
            p.seconds(4.0);
            assert!(!p.game.phone, "nobody asked for it");
            assert!(!p.game.off.contains(&PHONE), "the button is the game's again");
            p.correct();
        }
    }
    // Too soon, the game itself ignores the button. Holding it from before does not count either.
    p.open_on_phone();
    p.paint();
    p.put_phone_away();
    press(&mut p, false);
    p.seconds(5.0);
    assert!(!p.game.phone);
    p.correct();
}

#[test]
fn by_pad() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.go(SHOP, 77);
    p.press_prompt("CARDS");
    p.seconds(0.5);
    let button = |p: &mut Session, b: u16| {
        BUTTONS.set(Some(b));
        p.frames(2);
        BUTTONS.set(Some(0));
        p.frames(2);
    };
    BUTTONS.set(Some(0));
    p.seconds(2.5);
    button(&mut p, 0x1000);
    assert_eq!(p.m.screen(), Some(Screen::ShopCards));
    button(&mut p, 0x0008);
    button(&mut p, 0x1000);
    p.seconds(0.5);
    assert_eq!(p.e().stored, vec![Card::new(1)]);
    // The game gets the keyboard as if it were a pad: the key must not count twice.
    KEYS.with_borrow_mut(|k| k[ENTER as usize] = true);
    button(&mut p, 0x1000);
    KEYS.with_borrow_mut(|k| k[ENTER as usize] = false);
    p.seconds(0.5);
    assert_eq!(p.e().stored.len(), 2);
    button(&mut p, 0x2000);
    assert_eq!(p.m.screen(), Some(Screen::Shop(0)));
    button(&mut p, 0x2000);
    assert_eq!(p.m.screen(), None);
    p.correct();
}

const A: u16 = 0x1000;
const B: u16 = 0x2000;
const RB: u16 = 0x0200;
const D_PAD: [u16; 4] = [1, 2, 4, 8];

/// "I cannot go back to the phone's screen using the controller": the pad was one XInput does not know, the app kept the
/// phone's Back to itself and never saw the button.
#[test]
fn back_to_the_phone_with_a_pad_only_the_game_reads() {
    for families in 0..=7 {
        let mut p = Session::new();
        p.seconds(1.0);
        p.build_up();
        p.game.manner.families = families;
        p.game.open_phone(APP);
        p.seconds(1.0);
        p.button(A);
        assert_eq!(p.m.screen(), Some(Screen::Phone), "families {families}: A opens the app");
        p.wait_for_symbol();
        p.seconds(1.0);
        p.button(B);
        p.seconds(1.0);
        assert_eq!((p.m.screen(), p.game.phone), (None, true), "families {families}: B gives the phone back");
        assert_eq!(p.game.leftovers_on_icon(), [""; 0]);
        // Each press is one step, although the pad, the game and VISE all tell about it.
        p.button(A);
        p.wait_for_symbol();
        p.seconds(1.0);
        if families != 0 {
            p.button(D_PAD[1]);
        }
        p.button(A);
        p.seconds(1.0);
        let page = if families == 0 { Screen::PhoneCoins } else { Screen::PhoneRigs };
        assert_eq!(p.m.screen(), Some(page), "families {families}");
        p.button(B);
        p.seconds(1.0);
        assert_eq!(p.m.screen(), Some(Screen::Phone), "families {families}");
        p.button(B);
        p.seconds(1.0);
        assert_eq!((p.m.screen(), p.game.phone), (None, true), "families {families}");
        p.button(B);
        p.seconds(1.0);
        assert!(!p.game.phone, "families {families}: on the home screen, B puts the phone away");
        p.correct();
    }
}

/// Every screen from beginning to end without touching the keyboard, with a pad only the game reads and with one of XInput.
#[test]
fn everything_by_pad() {
    for by_xinput in [false, true] {
        let mut p = Session::new();
        let button = |p: &mut Session, b: u16| {
            if by_xinput {
                BUTTONS.set(Some(b));
                p.frames(3);
                BUTTONS.set(Some(0));
                p.frames(3);
            } else {
                p.button(b);
            }
        };
        let row = |p: &mut Session, n: usize| {
            (0..n).for_each(|_| button(p, D_PAD[1]));
            button(p, A);
            p.seconds(0.6);
        };
        BUTTONS.set(by_xinput.then_some(0));
        p.seconds(1.0);
        // The shop: two cards, a rig, the tab for selling, and back to the street.
        p.go(SHOP, 77);
        let dot = p.game.dots.iter().position(|b| b.text.contains("CARDS")).unwrap();
        p.game.dots[dot].complete = true;
        BUTTONS.set(by_xinput.then_some(A));
        GAME_PAD.set(if by_xinput { 0 } else { A });
        p.frames(3);
        BUTTONS.set(by_xinput.then_some(0));
        GAME_PAD.set(0);
        p.frames(2);
        p.game.dots.iter_mut().for_each(|b| b.complete = false);
        assert_eq!(p.m.screen(), Some(Screen::Shop(0)), "the press of the prompt chooses nothing");
        row(&mut p, 0);
        assert_eq!((p.m.screen(), p.e().stored.len()), (Some(Screen::ShopCards), 0));
        row(&mut p, 0);
        row(&mut p, 0);
        assert_eq!(p.e().stored.len(), 2);
        button(&mut p, B);
        row(&mut p, 1);
        assert_eq!(p.m.screen(), Some(Screen::ShopRigs));
        row(&mut p, 0);
        assert_eq!(p.e().rigs.len(), 1);
        button(&mut p, B);
        button(&mut p, RB);
        row(&mut p, 0);
        assert_eq!(p.m.screen(), Some(Screen::ShopSell));
        button(&mut p, B);
        button(&mut p, B);
        assert_eq!(p.m.screen(), None);
        // The game gets its buttons back, and the phone only puts itself away in the player's hand.
        p.seconds(1.0);
        assert!(p.game.off.is_empty() && !p.game.blocked, "{by_xinput}: {:X?}", p.game.off);
        // At home, the app places the rig, and the pad moves it.
        p.go(GARAGE, 555);
        p.game.open_phone(APP);
        p.seconds(1.0);
        button(&mut p, A);
        p.wait_for_symbol();
        row(&mut p, 1);
        assert_eq!(p.m.screen(), Some(Screen::PhoneRigs));
        row(&mut p, 0);
        p.seconds(0.5);
        assert!(p.m.is_moving() && !p.game.phone, "{by_xinput}: {:?}", p.m.screen());
        for b in [D_PAD[0], RB, 0x4000, 0x8000, 0x8000] {
            button(&mut p, b);
        }
        button(&mut p, A);
        assert!(!p.m.is_moving());
        let l = p.e().rigs[0].spot.unwrap();
        // One step forward, one up, and one turn to the side of Y.
        assert!((l.z - (GARAGE[2] - 1.0)).abs() < 1e-3 && (l.heading - (0.4 - 5f32.to_radians())).abs() < 1e-3, "{l:?}");
        assert!(((l.x - GARAGE[0]).hypot(l.y - GARAGE[1]) - 1.35).abs() < 1e-3, "{l:?}");
        p.seconds(3.0);
        // The rig: fill the slots, look at one and leave.
        p.press_prompt("RIG");
        assert_eq!(p.m.screen(), Some(Screen::Rig(0)));
        p.seconds(0.5);
        button(&mut p, RB);
        row(&mut p, 1);
        assert_eq!(p.e().rigs[0].cards(), 2, "{by_xinput}: {:?}", p.m.message());
        button(&mut p, B);
        assert_eq!(p.m.screen(), None);
        p.seconds(1.0);
        // The name, on the keyboard of the app.
        p.game.open_phone(APP);
        p.seconds(1.0);
        button(&mut p, A);
        p.wait_for_symbol();
        row(&mut p, 1);
        row(&mut p, 0);
        assert_eq!(p.m.screen(), Some(Screen::PhoneRig(0)));
        row(&mut p, 2);
        assert_eq!(p.m.screen(), Some(Screen::PhoneName(0)));
        button(&mut p, A);
        button(&mut p, D_PAD[3]);
        button(&mut p, A);
        assert_eq!(p.m.draft(), "Qw");
        button(&mut p, B);
        assert_eq!(p.m.screen(), Some(Screen::PhoneRig(0)), "B leaves the name as it was");
        for wanted in [Some(Screen::PhoneRigs), Some(Screen::Phone), None] {
            button(&mut p, B);
            p.seconds(0.7);
            assert_eq!((p.m.screen(), p.game.phone), (wanted, true));
        }
        button(&mut p, B);
        p.seconds(1.0);
        assert!(!p.game.phone);
        assert_eq!(p.game.leftovers(), [""; 0]);
        assert_eq!(p.log_text("heard from XInput"), if by_xinput { 8 } else { 0 }, "{:#?}", p.game.log_text);
        p.correct();
    }
}

/// Steam presses keys of the keyboard for the pad when the game was not opened by it: A is Enter, B is Esc, LB is Left Ctrl.
#[test]
fn a_program_that_presses_keys_for_the_pad() {
    for by_xinput in [false, true] {
        let mut p = Session::new();
        save_keys(&[(0x3085_88E6, 0xA2, 1)]);
        // For the game too, Left Ctrl is Back.
        p.game.back_key = 0xA2;
        BUTTONS.set(by_xinput.then_some(0));
        p.seconds(1.0);
        p.go(SHOP, 77);
        p.press_prompt("CARDS");
        p.seconds(0.5);
        let both = |p: &mut Session, b: u16, key: u8| {
            BUTTONS.set(by_xinput.then_some(b));
            GAME_PAD.set(if by_xinput { 0 } else { b });
            p.frames(1);
            KEYS.with_borrow_mut(|k| k[key as usize] = true);
            p.frames(15);
            BUTTONS.set(by_xinput.then_some(0));
            GAME_PAD.set(0);
            p.frames(1);
            KEYS.with_borrow_mut(|k| k[key as usize] = false);
            p.seconds(0.5);
        };
        both(&mut p, A, ENTER);
        assert_eq!((p.m.screen(), p.e().stored.len()), (Some(Screen::ShopCards), 0), "one press, one step");
        both(&mut p, A, ENTER);
        assert_eq!(p.e().stored.len(), 1);
        both(&mut p, B, 0x1B);
        assert_eq!(p.m.screen(), Some(Screen::Shop(0)), "{by_xinput}");
        if by_xinput {
            both(&mut p, RB, 0x12);
            both(&mut p, 0x0100, 0xA2);
            assert_eq!(p.m.screen(), Some(Screen::Shop(0)), "LB is the tab before, not Back");
            both(&mut p, A, ENTER);
            assert_eq!(p.m.screen(), Some(Screen::ShopCards));
            both(&mut p, B, 0x1B);
        }
        both(&mut p, B, 0x1B);
        assert_eq!(p.m.screen(), None, "{by_xinput}");
        if by_xinput {
            // On the phone, which hears that Left Ctrl as its own Back.
            p.seconds(1.0);
            p.open_on_phone();
            p.seconds(1.0);
            both(&mut p, 0x0100, 0xA2);
            assert_eq!((p.m.screen(), p.game.phone), (Some(Screen::Phone), true), "LB does not close the app");
            both(&mut p, B, 0x1B);
            assert_eq!((p.m.screen(), p.game.phone), (None, true));
        }
        p.correct();
    }
}

/// The drawings follow what is in the player's hands, also in the middle of a screen.
#[test]
fn from_the_keyboard_to_the_pad_and_back() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.go(SHOP, 77);
    p.press_prompt("CARDS");
    p.seconds(0.5);
    assert_eq!(p.m.pad(), None);
    // The wheel of the mouse: the list moves, the drawings stay.
    p.button(D_PAD[1]);
    assert_eq!(p.m.pad(), None);
    p.button(RB);
    assert_eq!(p.m.pad(), Some(Pad::PlayStation));
    p.button(D_PAD[1]);
    assert_eq!(p.m.pad(), Some(Pad::PlayStation));
    // The keyboard reaches the game as if it were a pad: the drawings are the keys, always.
    for t in [0x51, 0x45, TOP, BOTTOM] {
        KEYS.with_borrow_mut(|k| k[t as usize] = true);
        for _ in 0..20 {
            p.frames(1);
            assert_eq!(p.m.pad(), None, "{t:02X} down");
        }
        KEYS.with_borrow_mut(|k| k[t as usize] = false);
        for _ in 0..20 {
            p.frames(1);
            assert_eq!(p.m.pad(), None, "{t:02X} up");
        }
    }
    BUTTONS.set(Some(0));
    p.seconds(9.0);
    BUTTONS.set(Some(D_PAD[1]));
    p.frames(2);
    assert_eq!(p.m.pad(), Some(Pad::Xbox));
    BUTTONS.set(Some(0));
    p.seconds(0.5);
    p.key(BACK);
    assert_eq!((p.m.pad(), p.m.screen()), (None, None));
    p.correct();
}

/// The game never lets go of one of its actions: the menu still opens, works and closes, and gives the controls back.
#[test]
fn an_action_the_game_never_lets_go_of() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.go(SHOP, 77);
    GAME_PAD.set(D_PAD[0] | 0x8000);
    p.press_prompt("CARDS");
    p.key(ENTER);
    p.seconds(0.5);
    assert_eq!(p.m.screen(), Some(Screen::ShopCards));
    p.key(BACK);
    p.key(BACK);
    p.seconds(1.0);
    assert_eq!(p.m.screen(), None);
    assert!(p.game.off.is_empty(), "{:X?}", p.game.off);
    p.correct();
}

/// In the game of 26 December: the first opening worked, and after closing the app the icon did nothing anymore. VISE
/// forgets which icon is highlighted, and without knowing it, it leaves Accept to the game.
#[test]
fn the_app_opens_again_with_the_phone_in_hand() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    p.open_on_phone();
    for n in 0..3 {
        p.key(BACK);
        p.seconds(1.0);
        assert_eq!((p.m.screen(), p.game.phone), (None, true), "Back closes the app and not the phone");
        p.game.known = [0, APP, 0][n];
        p.frames(3);
        p.key(ENTER);
        p.frames(3);
        assert_eq!(p.m.screen(), Some(Screen::Phone), "opening {}", n + 2);
        p.wait_for_symbol();
    }
    p.paint();
    p.put_phone_away();
    p.seconds(1.0);
    assert_eq!(p.game.leftovers(), [""; 0]);
    assert_eq!(p.log_text("BitVice open, by the"), 3, "{:#?}", p.game.log_text);
    // One more came from placing the first rig.
    assert_eq!((p.log_text("BitVice open, by"), p.log_text("BitVice closed")), (5, 5));
    p.correct();
}

/// Without the highlight, VISE also takes away the phone's Select: the press never becomes an opening.
#[test]
fn the_app_opens_even_with_select_gone() {
    let mut p = Session::new();
    save_keys(&[(0x43DB_F61F, 0x20, 1)]);
    p.seconds(1.0);
    p.build_up();
    p.game.open_phone(APP);
    p.seconds(1.0);
    (p.game.known, p.game.selectable) = (0, false);
    p.frames(3);
    p.key(0x20);
    p.frames(3);
    assert_eq!(p.m.screen(), Some(Screen::Phone));
    p.wait_for_symbol();
    p.put_phone_away();
    p.seconds(1.0);
    p.key(0x20);
    p.frames(5);
    assert_eq!(p.m.screen(), None, "with the phone away, Accept is the game's");
    assert_eq!(p.log_text("BitVice open, by the key"), 1, "{:#?}", p.game.log_text);
    p.correct();
}

#[test]
fn accept_belongs_to_the_other_icons_and_to_the_rest_of_the_phone() {
    let mut p = Session::new();
    save_keys(&[(0xFBD7_B3E6, 0x52, 1)]);
    p.seconds(1.0);
    p.build_up();
    const MAPS: u32 = OTHER + 5;
    p.game.open_phone(APP);
    p.seconds(0.5);
    assert_eq!(p.game.held(), [1, 0, 0], "on the icon, the opening is the mod's");
    p.game.move_to(MAPS);
    p.seconds(0.5);
    assert_eq!(p.game.held(), [0; 3], "on another one, it is the game's");
    p.key(ENTER);
    p.frames(5);
    assert_eq!((p.m.screen(), p.game.others_opened), (None, 1));
    // VISE forgets the other icon: it is still not BitVice.
    p.game.known = 0;
    p.frames(5);
    p.key(ENTER);
    p.frames(5);
    assert_eq!((p.m.screen(), p.game.others_opened), (None, 2));
    // From BitVice's icon to Reminders: the Accept given there is not for the icon.
    p.game.move_to(APP);
    p.frames(5);
    p.key(0x52);
    (p.game.known, p.game.selectable) = (0, false);
    p.frames(5);
    p.key(ENTER);
    p.frames(5);
    assert_eq!(p.m.screen(), None);
    // The home screen came back, with the highlight on it.
    p.game.move_to(APP);
    p.frames(5);
    p.key(ENTER);
    p.frames(3);
    assert_eq!(p.m.screen(), Some(Screen::Phone));
    p.wait_for_symbol();
    p.put_phone_away();
    p.seconds(1.0);
    assert_eq!(p.game.leftovers(), [""; 0]);
    p.correct();
}

/// The arrows given inside the app moved the phone's highlight underneath: on closing, it was on another icon.
#[test]
fn arrows_inside_the_app_leave_the_phone_where_it_was() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    p.open_on_phone();
    p.key(BOTTOM);
    p.key(TOP);
    p.key(TOP);
    assert_eq!(p.game.highlight, APP);
    p.key(BACK);
    p.seconds(1.0);
    assert_eq!((p.m.screen(), p.game.phone, p.game.highlight), (None, true, APP));
    // Outside the app the arrows are the phone's again.
    p.key(TOP);
    assert_eq!(p.game.highlight, FADED);
    p.key(ENTER);
    p.frames(5);
    assert_eq!(p.m.screen(), None);
    p.key(BOTTOM);
    p.key(ENTER);
    p.frames(3);
    assert_eq!(p.m.screen(), Some(Screen::Phone));
    p.wait_for_symbol();
    p.put_phone_away();
    p.correct();
}

/// From the first icon of the home screen to BitVice's.
const TO_THE_APP: [u8; 5] = [BOTTOM, BOTTOM, BOTTOM, RIGHT, RIGHT];

/// VISE 1.1.0 can lose the home screen with the phone in the player's hand, about 1.2 s after it opens: the app opens and
/// works all the same, by the keyboard and by a pad, wherever the highlight was by then.
#[test]
fn the_app_opens_with_the_home_screen_lost_by_vise() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    for by_pad in [false, true] {
        for known in 0..=TO_THE_APP.len() {
            let what = format!("by pad {by_pad}, lost after {known} arrows");
            let press = |p: &mut Session, t: u8| match [TOP, BOTTOM, LEFT, RIGHT].iter().position(|x| *x == t) {
                _ if !by_pad => p.key(t),
                Some(i) => p.button(1 << i),
                None => p.button(if t == ENTER { 0x1000 } else { 0x2000 }),
            };
            let others = p.game.others_opened;
            p.game.open_phone_anew();
            p.seconds(0.5);
            TO_THE_APP[..known].iter().for_each(|t| press(&mut p, *t));
            p.game.is_lost = true;
            p.seconds(0.5);
            TO_THE_APP[known..].iter().for_each(|t| press(&mut p, *t));
            assert_eq!(p.game.highlight, APP);
            for n in 0..2 {
                p.seconds(0.4);
                press(&mut p, ENTER);
                p.frames(3);
                assert_eq!(p.m.screen(), Some(Screen::Phone), "{what}, opening {n}: {:#?}", p.game.log_text.iter().rev().take(9).collect::<Vec<_>>());
                p.wait_for_symbol();
                p.seconds(0.4);
                // The arrows are of the app, and the highlight underneath stays.
                press(&mut p, BOTTOM);
                press(&mut p, ENTER);
                p.seconds(0.4);
                assert_eq!((p.m.screen(), p.game.highlight), (Some(Screen::PhoneRigs), APP), "{what}");
                press(&mut p, BACK);
                p.seconds(0.4);
                press(&mut p, BACK);
                p.seconds(1.0);
                assert_eq!((p.m.screen(), p.game.phone), (None, true), "{what}: Back closes the app and not the phone");
            }
            press(&mut p, BACK);
            p.seconds(1.0);
            assert_eq!((p.game.phone, p.game.others_opened, p.game.leftovers()), (false, others, vec![]), "{what}");
            p.seconds(4.0);
            p.correct();
        }
    }
}

/// The question about the icons took up to 20 ms: it is asked once for each save, and again only when the icons are no longer
/// the ones the mod knows.
#[test]
fn the_icons_are_asked_for_once_and_again_when_they_change() {
    let mut p = in_garage(|_| {});
    let open = |p: &mut Session| {
        p.game.open_phone_anew();
        p.seconds(0.5);
    };
    let close = |p: &mut Session| {
        p.put_phone_away();
        p.seconds(4.0);
    };
    for _ in 0..4 {
        open(&mut p);
        TO_THE_APP.iter().for_each(|t| p.key(*t));
        close(&mut p);
    }
    assert_eq!(p.game.grids, 1);
    // The story unlocks an app, and all the others move one place: the first arrow shows it.
    p.game.unlocked = 1;
    open(&mut p);
    p.key(BOTTOM);
    assert_eq!(p.game.grids, 2);
    p.game.is_lost = true;
    p.seconds(0.5);
    [BOTTOM, BOTTOM, RIGHT, RIGHT, RIGHT].iter().for_each(|t| p.key(*t));
    assert_eq!(p.game.highlight, APP);
    p.key(ENTER);
    p.frames(3);
    assert_eq!(p.m.screen(), Some(Screen::Phone), "{:#?}", p.game.log_text);
    p.wait_for_symbol();
    close(&mut p);
    // The highlight on an icon that is not in the answer does not make it ask over and over.
    p.game.unlocked = 2;
    open(&mut p);
    p.key(BOTTOM);
    p.game.unlocked = 3;
    p.key(BOTTOM);
    p.seconds(3.0);
    assert_eq!(p.game.grids, 3);
    close(&mut p);
    // Another save has other apps.
    p.game.generation = 2;
    p.game.dots.clear();
    p.seconds(3.0);
    open(&mut p);
    assert_eq!(p.game.grids, 4);
    close(&mut p);
    p.correct();
}

/// The arrow that VISE never got to tell about: the home screen was lost right after it.
#[test]
fn an_arrow_pressed_as_vise_loses_the_home_screen_counts() {
    for last in 0..TO_THE_APP.len() {
        let mut p = Session::new();
        p.seconds(1.0);
        p.build_up();
        p.game.says_late = true;
        p.game.open_phone_anew();
        p.seconds(0.5);
        TO_THE_APP[..last].iter().for_each(|t| p.key(*t));
        KEYS.with_borrow_mut(|k| k[TO_THE_APP[last] as usize] = true);
        p.frames(1);
        p.game.is_lost = true;
        p.frames(2);
        KEYS.with_borrow_mut(|k| k[TO_THE_APP[last] as usize] = false);
        p.frames(3);
        TO_THE_APP[last + 1..].iter().for_each(|t| p.key(*t));
        assert_eq!((p.game.highlight, p.game.held()), (APP, [1, 0, 0]), "arrow {last}: {:#?}", p.game.log_text);
        p.key(ENTER);
        p.frames(3);
        assert_eq!(p.m.screen(), Some(Screen::Phone));
        p.correct();
    }
}

/// The app opened and closed with VISE knowing everything, and only then the home screen was lost.
#[test]
fn the_app_opens_again_after_vise_loses_the_home_screen() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    p.game.open_phone_anew();
    p.seconds(0.5);
    TO_THE_APP.iter().for_each(|t| p.key(*t));
    p.key(ENTER);
    p.frames(3);
    assert_eq!(p.m.screen(), Some(Screen::Phone));
    p.wait_for_symbol();
    p.key(BACK);
    p.seconds(1.0);
    assert_eq!(p.game.grids, 1, "once for all the openings of the phone, and it opened before to place the rig");
    p.game.is_lost = true;
    p.seconds(0.5);
    p.key(ENTER);
    p.frames(3);
    assert_eq!(p.m.screen(), Some(Screen::Phone), "{:#?}", p.game.log_text);
    p.wait_for_symbol();
    // And lost with the app open: it stays, and Back still belongs to it.
    p.game.is_lost = false;
    p.seconds(1.0);
    p.game.is_lost = true;
    p.seconds(1.0);
    assert_eq!((p.m.screen(), p.game.held()), (Some(Screen::Phone), [1; 3]));
    // From there a rig goes into its box and out to another place: the phone goes away first, by the hand of the player.
    p.page(1, Screen::PhoneRigs);
    p.page(0, Screen::PhoneRig(0));
    p.page(3, Screen::PhoneRigs);
    p.seconds(0.5);
    p.key(ENTER);
    p.seconds(3.0);
    assert!(p.m.is_moving() && !p.game.phone, "{:#?}", p.game.log_text);
    p.key(BACK);
    p.seconds(5.0);
    assert_eq!(p.game.leftovers(), [""; 0]);
    p.correct();
}

/// With the home screen lost, the other apps are still the game's, and what the mod is not sure of is not BitVice.
#[test]
fn with_the_home_screen_lost_the_other_icons_belong_to_the_game() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    let begin = |p: &mut Session| {
        p.game.phone = false;
        p.seconds(5.0);
        assert_eq!(p.game.leftovers(), [""; 0]);
        p.game.open_phone_anew();
        p.game.others_opened = 0;
        p.seconds(0.5);
    };
    // The last opening ended on BitVice; this one begins on the first icon, and VISE never said so.
    p.open_on_phone();
    begin(&mut p);
    p.game.is_lost = true;
    p.seconds(0.5);
    p.key(ENTER);
    p.seconds(0.5);
    assert_eq!((p.m.screen(), p.game.others_opened), (None, 1), "{:#?}", p.game.log_text);
    // Another app is open now: the arrows are of that app.
    TO_THE_APP.iter().for_each(|t| p.key(*t));
    assert_eq!(p.game.held(), [0; 3]);
    p.key(ENTER);
    p.seconds(0.5);
    assert_eq!(p.m.screen(), None);
    // At the ends the highlight stays, and Right goes on to the next row.
    begin(&mut p);
    p.game.is_lost = true;
    p.seconds(0.5);
    [LEFT, TOP, RIGHT, RIGHT, RIGHT, RIGHT, BOTTOM, BOTTOM, BOTTOM, RIGHT, RIGHT].iter().for_each(|t| p.key(*t));
    assert_eq!(p.game.highlight, APP);
    p.key(ENTER);
    p.frames(3);
    assert_eq!((p.m.screen(), p.game.others_opened), (Some(Screen::Phone), 0));
    p.wait_for_symbol();
    // An arrow held down may walk more than one icon in the game: from there on the mod does not guess.
    begin(&mut p);
    p.game.is_lost = true;
    p.seconds(0.5);
    [BOTTOM, BOTTOM, RIGHT, RIGHT].iter().for_each(|t| p.key(*t));
    KEYS.with_borrow_mut(|k| k[BOTTOM as usize] = true);
    p.seconds(0.8);
    KEYS.with_borrow_mut(|k| k[BOTTOM as usize] = false);
    p.seconds(0.3);
    assert_eq!(p.game.held(), [0; 3]);
    p.key(ENTER);
    p.seconds(0.5);
    assert_eq!(p.m.screen(), None);
    // The next opening is as good as new.
    begin(&mut p);
    TO_THE_APP.iter().for_each(|t| p.key(*t));
    p.key(ENTER);
    p.frames(3);
    assert_eq!(p.m.screen(), Some(Screen::Phone));
    p.wait_for_symbol();
    p.game.phone = false;
    p.seconds(1.0);
    assert_eq!((p.m.screen(), p.log_text("lost sight")), (None, 2), "a phone that went away was not lost: {:#?}", p.game.log_text);
    p.correct();
}

/// With a window of the mod over the phone, the arrows are of the window: the highlight of the phone stays, and the mod
/// still knows where it is when VISE does not.
#[test]
fn the_arrows_of_a_window_do_not_reach_the_phone_behind_it() {
    for is_lost in [false, true] {
        let mut p = Session::new();
        p.seconds(1.0);
        p.build_up();
        p.go(SHOP, 77);
        p.game.open_phone_anew();
        p.seconds(0.5);
        TO_THE_APP.iter().for_each(|t| p.key(*t));
        p.game.is_lost = is_lost;
        p.seconds(0.5);
        p.game.dots.iter_mut().filter(|b| b.text.contains("CARDS")).for_each(|b| b.complete = true);
        p.frames(3);
        p.game.dots.iter_mut().for_each(|b| b.complete = false);
        p.seconds(0.5);
        assert!(p.m.screen().is_some_and(|s| !s.on_phone()), "{:?}", p.m.screen());
        [RIGHT, TOP, LEFT, LEFT].iter().for_each(|t| p.key(*t));
        p.key(BACK);
        // The arrow right after Back is still of the window.
        p.key(RIGHT);
        p.seconds(1.0);
        assert_eq!((p.m.screen(), p.game.highlight), (None, APP), "lost {is_lost}: {:#?}", p.game.log_text);
    }
}

/// Nobody presses anything, on the keyboard or on any pad.
fn let_go() {
    KEYS.with_borrow_mut(|t| *t = [false; 256]);
    GAME_PAD.set(0);
    BUTTONS.set(BUTTONS.get().map(|_| 0));
}

/// A player in a hurry: presses everything, walks, switches saves and puts the phone away at any time.
fn make_chaos(seed: u64, frames: usize, in_3d: bool) {
    let start = std::time::Instant::now();
    let mut p = Session::new();
    p.game.manner.in_3d = in_3d;
    p.seconds(1.0);
    p.build_up();
    // From here on everything can go wrong, and far more than in the game.
    p.m.bad_luck = 20.0;
    {
        let e = p.m.state_mut().unwrap();
        e.bad_luck = 20.0;
        for i in 1..4 {
            let spot = Some(Spot { x: GARAGE[0] + i as f32, y: GARAGE[1] + 2.0, z: 4.0, heading: i as f32 });
            e.rigs.push(Rig { cooling: 1 + (i % 3) as u8, spot, on: true, ..Default::default() });
        }
        e.stored = vec![Card::new(2); 20];
    }
    let mut s = seed;
    let mut chance = |n: u64| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s % n
    };
    let places = [(GARAGE, 555), (STREET, 0), (SHOP, 77), ([-6640.0, 3660.0, 5.0], 0), (ACPC, 88)];
    let mut seen = [0usize; 9];
    let mut paths = [0usize; 2];
    let (mut on_street, mut taken) = (0, 0);
    let keys = [ENTER, ENTER, ENTER, BACK, BOTTOM, TOP, TAB, 0x51, 0x25, 0x27, 0x20, 0x46, 0x41, 0xDE];
    let buttons = [A, A, A, B, D_PAD[0], D_PAD[1], D_PAD[2], D_PAD[3], 0x0100, RB, 0x4000, 0x8000];
    for q in 0..frames {
        match chance(400) {
            0..=59 => {
                let t = keys[chance(keys.len() as u64) as usize] as usize;
                KEYS.with_borrow_mut(|k| k[t] = !k[t]);
            }
            60..=62 => {
                let (pos, inside) = places[chance(5) as usize];
                (p.game.player, p.game.interior) = (Some(pos), inside);
            }
            63..=68 => {
                if let Some(b) = p.game.dots.first_mut() {
                    b.complete = !b.complete;
                }
            }
            69..=71 if p.game.phone => p.game.phone = false,
            69 => p.game.open_phone_anew(),
            70 | 71 => p.game.open_phone([APP, FADED][chance(2) as usize]),
            // A pad that only the game reads, one of XInput, and plugging it in or out.
            310..=335 => GAME_PAD.set(GAME_PAD.get() ^ buttons[chance(buttons.len() as u64) as usize]),
            336..=361 => BUTTONS.set(BUTTONS.get().map(|b| b ^ buttons[chance(buttons.len() as u64) as usize])),
            362 => BUTTONS.set(BUTTONS.get().is_none().then_some(0)),
            // VISE forgets the highlighted icon, or another one gets the highlight.
            300..=302 => p.game.known = 0,
            303 | 304 => p.game.move_to([APP, FADED][chance(2) as usize]),
            // VISE loses the phone that is open. Seen in the game: with the app open the arrows never reach the phone, and
            // nobody could follow the highlight if they did.
            305 | 306 => p.game.is_lost = p.game.phone && !p.game.manner.arrows_leak,
            72..=80 => p.game.launched = p.game.phone,
            81..=120 => p.game.minutes += chance(90) as i64,
            121 if q % 7 == 0 => {
                p.game.generation += 1;
                p.game.dots.clear();
                // With the save, the game sometimes takes the map icons away.
                if q % 2 == 0 {
                    p.game.icons.clear();
                }
            }
            122 => p.game.refuse_bill = !p.game.refuse_bill,
            123 => p.game.refuse_objects = !p.game.refuse_objects,
            124 => p.game.wallet += 100_000,
            129 => p.game.lag = [2, 7, 60, 200][chance(4) as usize],
            125 => p.game.player = None,
            130..=139 if p.game.hand.is_none() && !p.game.phone => {
                let rare = |n: u64| n == 0;
                p.game.manner = Style {
                    in_3d,
                    no_object: rare(chance(5)), model: if rare(chance(5)) { 0xCE11 } else { PHONE_MODEL },
                    lowers: chance(5) as u8, lock_leaks: rare(chance(4)),
                    lookup: chance(4) as usize, other_thing: rare(chance(2)), arrives: [0, 0, 9, 40, 60][chance(5) as usize], screen: MOD_SCREEN,
                    arrows_leak: rare(chance(4)), families: chance(8) as u8, late_notice: rare(chance(3)),
                };
            }
            140 => p.game.in_front = chance(4) != 0,
            148 | 149 => p.game.hidden_until = p.game.frame + [3, 20, 40][chance(3) as usize],
            141 => p.game.other_images = [0, 50, 55, 63][chance(4) as usize],
            // On purpose: place a boxed rig from the phone, and drop everything at any point along the way.
            142..=147 if p.m.screen().is_none() && !p.m.is_moving() && !p.m.is_lowering() && p.m.state().is_some() => {
                let_go();
                p.game.dots.iter_mut().for_each(|b| b.complete = false);
                p.put_phone_away();
                p.game.in_front = true;
                let which = chance(4) as usize;
                p.go([GARAGE[0], GARAGE[1] - 1.5 * which as f32, GARAGE[2]], 555);
                if let Some(s) = p.m.state_mut().and_then(|e| e.rigs.get_mut(which)) {
                    s.spot = None;
                }
                p.game.phone = true;
                p.frames(5);
                p.game.launched = true;
                p.frames(5);
                (0..100).for_each(|_| if p.m.is_opening() { p.frames(1) });
                if p.m.screen() == Some(Screen::Phone) {
                    p.key(BOTTOM);
                    p.key(ENTER);
                    (0..which).for_each(|_| p.key(BOTTOM));
                    p.key(ENTER);
                }
            }
            // On purpose: some faulty cards for the shop's repair, and the rest of the mess inside it.
            154 | 155 if p.m.screen().is_none() && !p.m.is_moving() && !p.m.is_lowering() && p.m.state().is_some() => {
                let_go();
                p.game.dots.iter_mut().for_each(|b| b.complete = false);
                p.put_phone_away();
                p.game.in_front = true;
                p.go(SHOP, 77);
                for g in p.m.state_mut().unwrap().stored.iter_mut().take(3) {
                    g.state = [0.0, 0.3, 0.9][chance(3) as usize];
                }
                if p.m.screen().is_none() && p.game.dots.iter().any(|b| b.text.contains("CARDS")) {
                    p.press_prompt("CARDS");
                    p.key(0x51);
                    p.key([ENTER, BOTTOM][chance(2) as usize]);
                    p.key(ENTER);
                }
            }
            // On purpose: the page of the name, a few letters, and the rest of the mess with it open.
            150..=153 if p.m.screen().is_none() && !p.m.is_moving() && !p.m.is_lowering() && p.m.state().is_some() => {
                let_go();
                p.game.dots.iter_mut().for_each(|b| b.complete = false);
                p.put_phone_away();
                p.game.in_front = true;
                p.go(GARAGE, 555);
                p.game.phone = true;
                p.frames(5);
                p.game.launched = true;
                p.frames(5);
                (0..100).for_each(|_| if p.m.is_opening() { p.frames(1) });
                let which = chance(4) as usize;
                for (n, wanted) in [(1, Screen::Phone), (which, Screen::PhoneRigs), (2, Screen::PhoneRig(which))] {
                    if p.m.screen() == Some(wanted) {
                        (0..n).for_each(|_| p.key(BOTTOM));
                        p.key(ENTER);
                    }
                }
                (0..chance(9)).for_each(|_| p.key([0x41, 0xBA, 0xDE, 0x20, 0x31, BACK][chance(6) as usize]));
            }
            // On purpose: the card at the back of a shop, and whatever comes next while it leaves.
            156..=158 if in_3d && p.m.screen().is_none() && !p.m.is_moving() && !p.m.is_lowering() && p.m.state().is_some() => {
                let_go();
                p.put_phone_away();
                let (pos, inside) = [(SHOP, 77), (ACPC, 88)][chance(2) as usize];
                p.go(pos, inside);
                p.frames(chance(200) as usize);
                if let Some(b) = p.game.dots.iter_mut().find(|b| MODELS.iter().any(|m| m.name == b.text)) {
                    b.complete = true;
                    taken += 1;
                }
            }
            126..=128 if p.m.screen().is_none() && !p.m.is_moving() && p.m.state().is_some() => {
                // On purpose: the nearest rig changes place, or goes back to its box.
                let_go();
                p.game.dots.iter_mut().for_each(|b| b.complete = false);
                p.go(GARAGE, 555);
                if p.m.screen().is_none() && p.game.dots.iter().any(|b| b.text.contains("RIG")) {
                    p.press_prompt("RIG");
                    if chance(3) != 0 {
                        p.key(TAB);
                    }
                    for _ in 0..1 + chance(3) {
                        p.key(TOP);
                    }
                    p.key(ENTER);
                }
            }
            _ => {}
        }
        p.frames(1);
        match p.m.screen() {
            Some(Screen::Shop(_) | Screen::ShopCards | Screen::ShopRigs | Screen::ShopSell | Screen::ShopRepair) => seen[0] += 1,
            Some(Screen::Rig(_) | Screen::Slot(..) | Screen::Mine(_)) => seen[1] += 1,
            Some(_) => seen[2] += 1,
            None => seen[3] += p.m.is_moving() as usize,
        }
        seen[5] += p.m.is_lowering() as usize;
        seen[6] += matches!(p.m.screen(), Some(Screen::PhoneName(_))) as usize;
        seen[7] = seen[7].max(p.m.state().map_or(0, |e| e.repairs.len()));
        seen[8] += p.m.state().is_some_and(|e| (0..e.rigs.len()).any(|i| e.status(i).trouble())) as usize;
        if let Some(c) = p.m.route() {
            paths[c as usize] += 1;
        }
        seen[4] = seen[4].max(p.game.objects.len());
        on_street = if p.game.player.is_some() && [0, 77, 88].contains(&p.game.interior) { on_street + 1 } else { 0 };
        assert!(p.game.icons.len() <= if on_street > 45 { 0 } else { 8 }, "frame {q}, seed {seed}, on the street there are {on_street}: {:?}", p.game.icons);
        let on_phone = p.m.screen().is_some_and(Screen::on_phone);
        let held = p.game.held();
        assert!(if on_phone { held == [1; 3] } else { held.iter().all(|n| *n <= 1) && p.stuck < 42 }, "frame {q}, seed {seed}: {held:?} for {} frames", p.stuck);
        assert!(on_phone || p.game.about == 0, "frame {q}, seed {seed}: {:?}", p.game.leftovers());
        let bill = (p.game.wallet, p.game.dots.len(), p.game.objects.len());
        assert!(bill.0 >= 0 && bill.1 <= 6 && bill.2 <= if in_3d { 80 } else { 40 }, "frame {q}, seed {seed}: {bill:?}, {:?} {:#?} {:#?}", p.m.screen(), p.game.dots, p.game.log_text.iter().rev().take(12).collect::<Vec<_>>());
        assert!(p.game.errors.is_empty(), "frame {q}, seed {seed}: {:#?}, player {:?}, hidden for {}, {:?} {:#?}", p.game.errors, p.game.player,
            p.game.frame - p.game.hidden_until, p.game.manner, p.game.log_text.iter().rev().take(8).collect::<Vec<_>>());
    }
    assert!(seen[3] > 0 && seen[5] > 0, "seed {seed}: did not go through everything {seen:?}");
    println!("seed {seed}: frames in the shop, rig, phone, moving, props, putting away, writing, cards in repair and with trouble {seen:?}; glass {paths:?}; {taken} taken from a shop; {} deleted; {:.1} s", p.game.erased_count.len(), start.elapsed().as_secs_f32());
    // In the end, standing still in the garage, what is seen is exactly what is owned.
    let_go();
    (p.game.refuse_bill, p.game.refuse_objects, p.game.phone, p.game.in_front) = (false, false, false, true);
    p.go(GARAGE, 555);
    if p.m.is_moving() || p.m.screen().is_some() {
        for _ in 0..3 {
            p.key(BACK);
        }
    }
    p.seconds(75.0);
    let wanted: usize = p.e().rigs.iter().filter(|s| s.spot.is_some_and(|l| distance([l.x, l.y, l.z], GARAGE) < 35.0))
        .map(|s| 1 + if in_3d { s.cards() } else { 0 } + (s.cards() > 3) as usize + (s.cooling >= 2) as usize + (s.cooling >= 3) as usize).sum();
    assert_eq!(p.m.props_ready(), wanted, "seed {seed}");
    let near = p.game.objects.iter().filter(|o| distance(o.pos, GARAGE) < 35.0).count();
    // Known gap: the mod finds the prop by model and place, and two rigs at the same point get mixed up. These seeds
    // have none.
    assert_eq!(near, wanted, "seed {seed}: extra or missing prop in the world");
    icons_right(&p, &format!("seed {seed}"));
    assert_eq!(p.game.leftovers(), [""; 0], "seed {seed}");
    assert!(p.game.panel.is_none(), "seed {seed}: the mod's screen was left in the game");
    // VISE may have refused images: the mess is what used them up.
    p.game.log_text.retain(|r| !r.contains("picture_rgba answered 5"));
    p.correct();
    p.game.leaving = true;
    p.m.shut_down(false);
    p.correct();
}

/// One icon on each rig placed near the player, and none extra.
fn icons_right(p: &Session, when: &str) {
    let player = p.game.player.unwrap();
    let mut wanted: Vec<V3> = p.e().rigs.iter().filter_map(|s| s.spot).map(|l| [l.x, l.y, l.z + 0.5]).filter(|l| distance(*l, player) < 34.0).collect();
    let mut elapsed_since: Vec<V3> = p.game.icons.iter().map(|i| i.pos).collect();
    for v in [&mut wanted, &mut elapsed_since] {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    }
    assert_eq!(elapsed_since, wanted, "{when}: {:?}", p.game.icons);
    assert!(p.game.icons.iter().all(|i| (i.style, i.name) == (MAP_STYLE, ICON_NAME)), "{when}: {:?}", p.game.icons);
}

/// Many seeds, outside the normal set: SEEDS=100..250 cargo test -p bitvice -- --ignored long_mess --nocapture
#[test]
#[ignore]
fn chaos_long() {
    let band = std::env::var("SEEDS").unwrap_or("100..160".into());
    let (from, until) = band.split_once("..").unwrap();
    (from.parse().unwrap()..until.parse().unwrap()).for_each(|s: u64| make_chaos(s * 7919, 6_000, s % 2 == 0));
}
#[test]
fn chaos_1() {
    (1..=6).for_each(|s| make_chaos(s * 7919, 6_000, s % 2 == 0));
}
#[test]
fn chaos_2() {
    (7..=12).for_each(|s| make_chaos(s * 7919, 6_000, s % 2 == 0));
}

/// A player in a garage, with a boxed rig.
fn in_garage(manner: impl FnOnce(&mut Style)) -> Session {
    let mut p = Session::new();
    manner(&mut p.game.manner);
    p.seconds(1.0);
    p.go(GARAGE, 555);
    p.m.state_mut().unwrap().rigs.push(Rig::default());
    p
}

#[test]
fn the_log_says_the_path_and_where_the_app_showed() {
    let mut p = in_garage(|_| {});
    p.open_on_phone();
    p.paint();
    p.seconds(2.0);
    let rows = ["path Glass, screen 32767 of the mod on the phone in place of 35, ", "path Screen, fixed place, 2 images in the frame"];
    for turn in 1..=2 {
        for row in rows {
            assert_eq!(p.log_text(row), turn, "once per switch, not per frame: {row} {:#?}", p.game.log_text);
            p.key(EXTRA);
            p.paint();
            p.seconds(2.0);
        }
    }
    // Opened again, it says it again. On closing, it tells how it went.
    p.put_phone_away();
    assert_eq!(p.log_text(" frames drawn on the mod's screen, put on the phone 3 times"), 1, "{:#?}", p.game.log_text);
    p.seconds(1.0);
    p.open_on_phone();
    p.paint();
    assert_eq!(p.log_text(rows[0]), 4, "{:#?}", p.game.log_text);
    p.correct();
}

#[test]
fn any_phone_in_the_game_works() {
    let mut p = in_garage(|j| j.model = 0xCE11);
    p.open_on_phone();
    p.paint();
    assert_eq!((p.m.route(), p.game.on_glass(), p.game.loose()), (Some(Route::Glass), 2, 0), "{:#?}", p.game.log_text);
    p.correct();
}

#[test]
fn without_a_screen_of_its_own_the_mod_leaves_the_phones_alone() {
    // The game gives no screen at all, or gives the phone's own: the app goes to the fixed place and the glass stays
    // as it was.
    for screen in [0, -1, GAME_SCREEN] {
        let mut p = in_garage(|j| j.screen = screen);
        // Drawing on the phone's screen for a few frames changes nothing: the game repaints it. Swapping or releasing
        // it does.
        p.open_on_phone();
        p.paint();
        p.game.errors.retain(|e| !e.starts_with("went to draw on screen 35"));
        assert_eq!((p.m.route(), p.game.on_glass(), p.game.loose(), p.game.placed), (Some(Route::Screen), 0, 2, 0), "{:#?}", p.game.log_text);
        assert_eq!(p.log_text("; drawing at a fixed place on the screen"), 1, "{:#?}", p.game.log_text);
        p.page(0, Screen::PhoneCoins);
        p.put_phone_away();
        p.seconds(1.0);
        assert_eq!(p.game.leftovers(), [""; 0]);
        p.correct();
    }
}

#[test]
fn opening_and_closing_fast_does_not_destroy_the_screen_too_soon() {
    // The fake game reports a screen released while the phone shows it, used a moment ago, or attached without a
    // drawing.
    let mut p = in_garage(|_| {});
    for pending in [0, 1, 3, 5, 8, 14, 16, 17, 40] {
        p.tap_app();
        p.frames(pending);
        p.key(BACK);
        p.frames(pending);
        assert!(p.game.phone && p.m.screen().is_none(), "{pending}");
        p.correct();
    }
    p.seconds(1.0);
    assert!(p.game.panel.is_none() && p.game.leftovers_on_icon().is_empty(), "{:?}", p.game.leftovers());
    // The phone vanishes from the hand with the app open and the player leaves it: the screen waits for it before
    // being released.
    p.open_on_phone();
    p.paint();
    // After the painting arrives, the new screen still warms up for a few frames before going to the device.
    p.seconds(0.2);
    assert!(p.game.on_glass() > 0);
    p.game.hidden_until = p.game.frame + 170;
    p.key(BACK);
    p.seconds(5.0);
    assert!(p.game.panel.is_some() && p.m.screen().is_none(), "{:#?}", p.game.log_text);
    p.seconds(2.0);
    assert!(p.game.panel.is_none() && p.game.leftovers_on_icon().is_empty(), "{:?}", p.game.leftovers());
    p.correct();
}

#[test]
fn the_app_shows_on_the_phone_glass_and_gives_it_back() {
    let mut p = in_garage(|_| {});
    p.open_on_phone();
    p.paint();
    assert_eq!(p.m.route(), Some(Route::Glass));
    assert_eq!((p.game.on_glass(), p.game.loose()), (2, 0), "nothing outside the phone");
    let wanted: Vec<_> = bitvice_core::painting::paint_splash().iter().map(|c| c.pos).collect();
    assert!(wanted[0][1] == 0.0 && wanted[0][3] >= wanted[1][1] && wanted[1][1] + wanted[1][3] == 1.0, "the bottom one over the top one: {wanted:?}");
    // A new half screen with an old half never appears.
    p.key(ENTER);
    let mut pairs = Vec::new();
    for _ in 0..40 {
        p.frames(1);
        std::thread::sleep(std::time::Duration::from_millis(1));
        let v = p.game.seen();
        assert_eq!(v.len(), 2);
        if pairs.last() != Some(&v) {
            pairs.push(v);
        }
    }
    let recent = &pairs[pairs.len() - 1];
    assert!(pairs.iter().all(|v| v == recent || v.iter().all(|k| !recent.contains(k))), "{pairs:?}");
    // Back changes the page, and on the home page closes the app; the phone stays open on the home screen.
    p.key(BACK);
    p.seconds(0.5);
    assert_eq!((p.m.screen(), p.game.phone), (Some(Screen::Phone), true));
    p.key(BACK);
    p.seconds(1.0);
    assert_eq!((p.m.screen(), p.game.phone), (None, true));
    assert_eq!(p.game.leftovers_on_icon(), [""; 0]);
    assert!(p.game.panel.is_none(), "the mod's screen leaves the game");
    assert_eq!(p.log_text("BitVice closed: 2 Back from the player, 1 taken"), 1, "{:#?}", p.game.log_text);
    // Without the app, Back belongs to the phone again.
    p.key(BACK);
    p.seconds(0.5);
    assert!(!p.game.phone);
    p.correct();
}

#[test]
fn the_symbol_shows_on_the_glass_while_the_app_opens() {
    let symbol: Vec<u64> = bitvice_core::painting::paint_splash().iter().map(|c| content(&c.canvas.px)).collect();
    let mut p = in_garage(|_| {});
    p.tap_app();
    let (mut phases, mut frames) = (vec![], 0);
    for q in 0..45 {
        // Choosing blindly, with the symbol still on the glass, does not count.
        KEYS.with_borrow_mut(|k| k[ENTER as usize] = (8..11).contains(&q));
        p.frames(1);
        // A real frame lasts 33 ms; with a busy PC, the painting gets more time before the next frame.
        std::thread::sleep(std::time::Duration::from_millis(if p.m.is_painting() { 120 } else { 10 }));
        let v = p.game.seen();
        let phase = if v.is_empty() { "nothing" } else if v == symbol { "symbol" } else { "app" };
        frames += (phase == "symbol") as usize;
        if phases.last() != Some(&phase) {
            phases.push(phase);
        }
    }
    // Empty, only before the symbol.
    if phases[0] == "nothing" {
        phases.remove(0);
    }
    assert_eq!(phases, ["symbol", "app"]);
    let s = frames as f32 / 30.0;
    assert!((0.5..0.85).contains(&s), "the symbol stayed {s:.2} s");
    assert_eq!((p.m.screen(), p.log_text("opening: symbol on the glass")), (Some(Screen::Phone), 1), "{:#?}", p.game.log_text);
    p.page(0, Screen::PhoneCoins);
    // Back works at any time, and the next time the symbol appears again.
    p.put_phone_away();
    p.seconds(1.0);
    p.tap_app();
    assert!(p.m.is_opening());
    p.key(BACK);
    p.seconds(0.5);
    assert_eq!((p.m.screen(), p.m.is_opening(), p.game.phone, p.game.leftovers_on_icon()), (None, false, true, vec![]));
    // Without an image from VISE there is no symbol, and the app does not get stuck waiting for it.
    p.put_phone_away();
    let mut p = in_garage(|_| {});
    p.game.other_images = 63;
    p.tap_app();
    p.seconds(1.6);
    assert!(!p.m.is_opening());
    p.page(0, Screen::PhoneCoins);
    p.correct();
}

#[test]
fn with_no_phone_the_drawing_goes_to_a_fixed_place_on_screen() {
    let sentence = "phone not found";
    let mut p = in_garage(|j| j.no_object = true);
    p.open_on_phone();
    p.paint();
    assert_eq!((p.m.route(), p.game.loose(), p.game.on_glass(), p.log_text(sentence)), (Some(Route::Screen), 2, 0, 1), "{:#?}", p.game.log_text);
    let [x, y, w, h] = p.game.draws_before[0].2;
    let half = 0.485 * bitvice_core::painting::paint_splash()[0].pos[3];
    assert!((x - 0.775).abs() < 1e-5 && (y - 0.445).abs() < 1e-5 && (w - 0.175).abs() < 1e-5 && (h - half).abs() < 1e-5, "{x} {y} {w} {h}");
    p.seconds(2.0);
    assert_eq!(p.log_text(sentence), 1, "it does not fill the log");
    // As soon as it appears, the drawing goes to it; if it vanishes midway, it comes back.
    p.game.manner.no_object = false;
    p.seconds(1.0);
    assert_eq!((p.m.route(), p.game.on_glass(), p.game.loose()), (Some(Route::Glass), 2, 0), "{:#?}", p.game.log_text);
    p.game.manner.no_object = true;
    p.seconds(3.0);
    assert_eq!((p.m.route(), p.game.loose(), p.game.on_glass()), (Some(Route::Screen), 2, 0));
    p.put_phone_away();
    p.seconds(1.0);
    assert_eq!(p.game.leftovers(), [""; 0]);
    p.correct();
}

#[test]
fn the_phone_is_found_by_any_of_the_queries() {
    for (i, name) in ["current action", "main hand", "right hand", "left hand"].into_iter().enumerate() {
        for other_thing in [false, true] {
            let mut p = in_garage(|j| (j.lookup, j.other_thing) = (i, other_thing));
            p.open_on_phone();
            p.paint();
            assert_eq!((p.m.route(), p.log_text(&format!("phone found by the {name}"))), (Some(Route::Glass), 1), "{name}: {:#?}", p.game.log_text);
            assert_eq!((p.game.on_glass(), p.game.loose()), (2, 0), "{name}");
            p.put_phone_away();
            p.seconds(1.0);
            assert_eq!(p.game.leftovers(), [""; 0], "{name}");
            p.correct();
        }
    }
    // Only the cup in hand: it is not the phone, and the log says what each question gave.
    let mut p = in_garage(|j| (j.no_object, j.other_thing) = (true, true));
    p.open_on_phone();
    assert_eq!(p.m.route(), Some(Route::Screen));
    assert_eq!(p.log_text("phone not found (model 27FF07A669B198F4) in 1.5 s; drawing at a fixed place on the screen; current action: model 000000000000C0B0 at 0.00 m; main hand: "), 1, "{:#?}", p.game.log_text);
    p.correct();
}

#[test]
fn until_the_phone_reaches_the_hand_nothing_shows_outside_it() {
    // In frames, until the phone arrives.
    for arrives in [0, 20, 30] {
        let mut p = in_garage(|j| j.arrives = arrives);
        p.tap_app();
        let mut before = 0;
        for _ in 0..90 {
            assert_eq!(p.game.loose(), 0, "drew on the screen, outside the phone");
            before += (p.game.on_glass() == 0) as usize;
            p.frames(1);
            std::thread::sleep(std::time::Duration::from_millis(if p.m.is_painting() { 30 } else { 2 }));
        }
        assert!((1..35).contains(&before), "{before} empty frames");
        assert_eq!((p.m.route(), p.m.is_opening(), p.game.on_glass()), (Some(Route::Glass), false, 2));
        assert_eq!(p.log_text("no phone yet"), (arrives > 0) as usize, "{:#?}", p.game.log_text);
        assert_eq!((p.log_text("glass: phone found"), p.log_text("not found")), (1, 0), "{:#?}", p.game.log_text);
        p.put_phone_away();
        p.seconds(1.0);
        assert_eq!(p.game.leftovers(), [""; 0]);
        p.correct();
    }
    // Back and putting the phone away work during the wait.
    let mut p = in_garage(|j| j.arrives = 40);
    p.tap_app();
    p.key(BACK);
    p.seconds(0.5);
    assert_eq!((p.m.screen(), p.game.phone, p.game.leftovers_on_icon()), (None, true, vec![]));
    p.correct();
}

#[test]
fn a_phone_gone_for_a_few_frames_does_not_blank_the_glass() {
    let mut p = in_garage(|_| {});
    p.open_on_phone();
    p.paint();
    // No question finds it for a while, as when the hand changes gesture: the screen stays on it, without blinking.
    for vanish in [5, 5, 30] {
        p.game.hidden_until = p.game.frame + vanish;
        for _ in 0..40 {
            p.frames(1);
            assert_eq!((p.game.on_glass(), p.game.loose()), (2, 0));
        }
    }
    assert_eq!((p.log_text("glass: phone found"), p.game.placed), (1, 1), "{:#?}", p.game.log_text);
    // What comes back to the hand may be another phone.
    p.game.hidden_until = p.game.frame + 28;
    p.frames(16);
    p.game.hand = None;
    p.seconds(2.0);
    assert_eq!((p.game.on_glass(), p.game.loose(), p.game.placed), (2, 0, 2), "{:#?}", p.game.log_text);
    p.put_phone_away();
    p.seconds(1.0);
    assert_eq!(p.game.leftovers(), [""; 0]);
    p.correct();
}

#[test]
fn a_phone_remade_by_the_game_gets_the_app_back() {
    // It happens when something takes the player's hands off the phone: the one that comes back is another, and for a
    // while it has no screen.
    let remade = |p: &mut Session, frames: i32| {
        p.game.hidden_until = p.game.frame + 28;
        p.frames(16);
        p.game.hand = None;
        p.game.screenless_until = p.game.frame + frames;
    };
    let mut p = in_garage(|_| {});
    p.open_on_phone();
    p.paint();
    remade(&mut p, 50);
    p.seconds(2.5);
    assert_eq!((p.m.route(), p.game.on_glass(), p.game.loose(), p.game.placed), (Some(Route::Glass), 2, 0, 2), "{:#?}", p.game.log_text);
    assert_eq!(p.log_text("cannot swap"), 0, "{:#?}", p.game.log_text);
    // With no screen for long, the app goes to the fixed place, and only in this opening.
    remade(&mut p, 100_000);
    p.seconds(4.0);
    assert_eq!((p.m.route(), p.game.on_glass(), p.game.loose()), (Some(Route::Screen), 0, 2), "{:#?}", p.game.log_text);
    assert_eq!(p.log_text("cannot swap"), 1, "{:#?}", p.game.log_text);
    p.put_phone_away();
    p.seconds(1.0);
    p.game.screenless_until = 0;
    p.open_on_phone();
    p.paint();
    p.seconds(0.2);
    assert_eq!((p.m.route(), p.game.on_glass(), p.game.loose()), (Some(Route::Glass), 2, 0), "{:#?}", p.game.log_text);
    p.put_phone_away();
    p.seconds(1.0);
    assert_eq!(p.game.leftovers(), [""; 0]);
    p.correct();
}

#[test]
fn the_extra_key_switches_the_glass_path() {
    let mut p = in_garage(|_| {});
    p.open_on_phone();
    for wanted in [Route::Screen, Route::Glass, Route::Screen, Route::Glass] {
        p.key(EXTRA);
        p.paint();
        let (glass, screen) = if wanted == Route::Screen { (0, 2) } else { (2, 0) };
        assert_eq!((p.m.route(), p.game.on_glass(), p.game.loose()), (Some(wanted), glass, screen));
    }
    assert_eq!(p.log_text("path switched by the key"), 4);
    // Holding the key switches only once, and the choice holds the next time the app opens.
    KEYS.with_borrow_mut(|k| k[EXTRA as usize] = true);
    p.seconds(2.0);
    KEYS.with_borrow_mut(|k| k[EXTRA as usize] = false);
    p.frames(2);
    assert_eq!(p.m.route(), Some(Route::Screen));
    p.put_phone_away();
    p.seconds(1.0);
    p.open_on_phone();
    assert_eq!(p.m.route(), Some(Route::Screen));
    p.correct();
}

#[test]
fn changing_saves_and_leaving_leave_nothing_held() {
    // With the app open: the save changes, the player vanishes, VISE leaves, or the mod is turned off in the middle of
    // a tick.
    for case in 0..4 {
        let mut p = in_garage(|_| {});
        p.game.texts.insert(0xBEE1_7E6B, ELECTRONICS.to_string());
        p.game.manner.lowers = 0;
        p.seconds(6.0);
        assert_eq!(p.game.overridden.len(), 1);
        p.open_on_phone();
        p.page(1, Screen::PhoneRigs);
        p.paint();
        assert_eq!(p.game.leftovers().len(), 5, "{:?}", p.game.leftovers());
        match case {
            0 => {
                p.game.generation += 1;
                p.seconds(2.0);
            }
            1 => {
                p.game.player = None;
                p.seconds(2.0);
            }
            2 => {
                p.game.leaving = true;
                p.m.shut_down(false);
                // Here VISE no longer lets us call the game: the screen stays until the phone is put away, and the
                // game makes another next time.
                p.game.hand = None;
            }
            _ => p.m.shut_down(true),
        }
        // The save changed with the phone open: its icon is still highlighted.
        assert_eq!(if case == 0 { p.game.leftovers_on_icon() } else { p.game.leftovers() }, [""; 0], "case {case}");
        assert_eq!(p.game.overridden.len(), (case < 2) as usize, "the texts come back on leaving, and only then");
        p.correct();
    }
    // The player appears far away in the same frame the save changes: the phone went along.
    let mut p = in_garage(|_| {});
    for i in 0..12 {
        p.tap_app();
        p.frames([i, i * 4][i % 2]);
        p.game.generation += 1;
        p.go(if i % 2 == 0 { STREET } else { GARAGE }, 555);
        p.seconds(1.0);
        p.game.phone = false;
        p.seconds(1.5);
        assert_eq!(p.game.leftovers(), [""; 0]);
        p.correct();
    }
    // And with the player's key pressed by the mod.
    for case in 0..3 {
        let mut p = in_garage(|j| j.lowers = 0);
        p.place_here();
        for _ in 0..60 {
            if p.game.taps.last().is_some_and(|t| t.1) {
                break;
            }
            p.frames(1);
        }
        assert_eq!(p.game.taps, [(BACK, true)]);
        match case {
            0 => {
                p.game.generation += 1;
                p.m.update(0.5);
                p.seconds(1.0);
            }
            1 => {
                p.game.player = None;
                p.frames(1);
                p.seconds(1.5);
            }
            _ => {
                p.game.leaving = true;
                p.m.shut_down(false);
            }
        }
        assert_eq!(p.game.taps, [(BACK, true), (BACK, false)], "case {case}");
        assert_eq!(if case == 0 { p.game.leftovers_on_icon() } else { p.game.leftovers() }, [""; 0], "case {case}");
        p.correct();
    }
}

#[test]
fn place_here_lowers_the_phone_any_way_that_works() {
    for (lowers, sentence, until) in [
        (1, "in stage 1: Back through the game's control", 0.3),
        (2, "in stage 2: the player's Back key", 0.9),
        (3, "in stage 3: phone state", 1.4),
        (4, "in stage 4: delete the phone", 2.0),
        (0, "did not go away in 2.4 s", 2.6),
    ] {
        let mut p = in_garage(|j| j.lowers = lowers);
        p.place_here();
        assert!(p.m.screen().is_none() && p.game.about == 0, "the app lets go of everything first");
        let disabled = p.game.disabled;
        while p.m.is_lowering() {
            assert!(!p.m.is_moving() && p.game.disabled == disabled, "no control disabled while the phone goes away");
            p.frames(1);
        }
        assert!(p.log_text(sentence) == 1 && p.m.is_moving(), "{lowers}: {:#?}", p.game.log_text);
        assert_eq!(p.game.phone, lowers == 0);
        assert_eq!(p.game.taps.len(), if lowers == 1 { 0 } else { 2 });
        assert_eq!(p.game.leftovers(), [""; 0]);
        // The key the mod pressed does not cancel the rig, and the player places it.
        p.seconds(until);
        assert!(p.m.is_moving());
        p.key(ENTER);
        assert!(p.e().rigs[0].spot.is_some(), "{lowers}");
        p.correct();
    }
    // The key is the one the player saved; without the game in front, none is pressed.
    for in_front in [true, false] {
        let mut p = Session::new();
        save_keys(&[(0x3085_88E6, 0xA2, 1)]);
        (p.game.back_key, p.game.manner.lowers) = (0xA2, 2);
        p.seconds(1.0);
        p.go(GARAGE, 555);
        p.m.state_mut().unwrap().rigs.push(Rig::default());
        p.place_here();
        p.game.in_front = in_front;
        p.seconds(3.0);
        assert_eq!(p.game.taps, if in_front { vec![(0xA2, true), (0xA2, false)] } else { vec![] });
        assert_eq!(p.game.phone, !in_front);
        p.correct();
    }
    // Leaving the home while the phone goes away: there is nowhere to place it.
    let mut p = in_garage(|j| j.lowers = 4);
    p.place_here();
    p.go(STREET, 0);
    p.seconds(2.0);
    assert!(!p.m.is_moving() && !p.m.is_lowering() && p.log_text("place refused for the rig: interior 0 has no record") == 1);
    p.correct();
}

#[test]
fn several_rigs_placed_from_the_same_spot_end_up_side_by_side() {
    let mut p = in_garage(|_| {});
    // The real game took 1.0 s to put the first prop.
    p.game.lag = 30;
    p.m.state_mut().unwrap().rigs = vec![Rig::default(); 4];
    for i in 0..4 {
        p.open_on_phone();
        p.page(1, Screen::PhoneRigs);
        (0..i).for_each(|_| p.key(BOTTOM));
        p.key(ENTER);
        p.seconds(0.5);
        assert!(p.m.is_moving());
        // The ones already there do not move, not even for one frame.
        let placed: Vec<V3> = p.e().rigs.iter().filter_map(|s| s.spot).map(|l| [l.x, l.y, l.z]).collect();
        KEYS.with_borrow_mut(|k| k[TOP as usize] = true);
        for q in 0..150 {
            if q == 30 {
                KEYS.with_borrow_mut(|k| k[TOP as usize] = false);
            }
            p.frames(1);
            assert!(placed.iter().all(|a| p.game.objects.iter().any(|o| distance(o.pos, *a) < 0.01)), "rig {i}, frame {q}");
        }
        p.key(ENTER);
        p.seconds(1.0);
    }
    p.seconds(10.0);
    let l: Vec<V3> = p.e().rigs.iter().filter_map(|s| s.spot).map(|l| [l.x, l.y, l.z]).collect();
    assert_eq!((l.len(), p.game.objects.len(), p.m.props_ready()), (4, 4, 4));
    assert!((0..4).all(|i| (0..i).all(|k| distance(l[i], l[k]) > 0.6)), "{l:?}");
    p.correct();
}

/// The world has exactly the props of the rigs, each at its place.
fn only_the_right_props(p: &Session, when: &str) {
    let mut free: Vec<(u64, V3)> = p.game.objects.iter().map(|o| (o.model, o.pos)).collect();
    for (i, s) in p.e().rigs.iter().enumerate() {
        let cards = |l| if p.game.manner.in_3d { bitvice::props::card_props(i, s, l) } else { vec![] };
        for q in s.spot.map_or(vec![], |l| [bitvice::props::of_rig(i, s, l), cards(l)].concat()) {
            let found = free.iter().position(|o| o.0 == mm3_64(q.model) && distance(o.1, q.pos) < 0.01);
            free.remove(found.unwrap_or_else(|| panic!("{when}: missing {q:?} in {free:?}")));
        }
    }
    assert!(free.is_empty(), "{when}: extra {free:?}");
}

/// The cards appear in the server only when the game has their models, follow the slots and are never left behind in
/// the air.
#[test]
fn the_3d_cards_follow_the_slots() {
    let cards = |p: &Session| p.game.objects.iter().filter(|o| CARDS.iter().any(|m| mm3_64(m) == o.model)).count();
    let mut p = in_garage(|_| {});
    let l = Spot { x: GARAGE[0] + 2.0, y: GARAGE[1], z: 4.0, heading: 0.7 };
    let put = |p: &mut Session, slots| p.m.state_mut().unwrap().rigs[0] = Rig { slots, spot: Some(l), ..Default::default() };
    let v = |m: u8| Some(Card::new(m));
    put(&mut p, [v(0), None, v(3), None, v(1), v(2)]);
    p.seconds(35.0);
    // Without vise-vfs: everything as before, and the log says why, once.
    assert_eq!((cards(&p), p.game.objects.len()), (0, 2));
    assert_eq!(p.log_text("3D cards: the game does not have bitvice_card_0 yet"), 1, "{:#?}", p.game.log_text);
    only_the_right_props(&p, "without the models");
    // With it, each card is its own, at its place.
    p.game.manner.in_3d = true;
    p.seconds(15.0);
    assert_eq!(p.log_text("3D cards: the game has the four models"), 1, "{:#?}", p.game.log_text);
    assert_eq!(cards(&p), 4);
    only_the_right_props(&p, "with the models");
    // Taking a card out takes its object out.
    put(&mut p, [v(0), None, v(3), None, None, v(2)]);
    p.seconds(5.0);
    assert_eq!(cards(&p), 3);
    only_the_right_props(&p, "one less");
    // In hand, only the server moves; once placed again, they come back.
    p.press_prompt("RIG");
    p.key(TAB);
    (0..6).for_each(|_| p.key(BOTTOM)); // change place
    p.key(ENTER);
    p.seconds(2.0);
    assert!(p.m.is_moving(), "{:?}", p.m.screen());
    assert_eq!(cards(&p), 0, "{:?}", p.game.objects);
    p.key(ENTER);
    p.seconds(5.0);
    assert!(!p.m.is_moving());
    assert_eq!(cards(&p), 3);
    only_the_right_props(&p, "placed again");
    // Boxed, nothing is left; on leaving the game, neither.
    let pos = p.e().rigs[0].spot;
    p.m.state_mut().unwrap().rigs[0].spot = None;
    p.seconds(5.0);
    assert_eq!(p.game.objects.len(), 0);
    p.m.state_mut().unwrap().rigs[0].spot = pos;
    p.seconds(5.0);
    assert_eq!(cards(&p), 3);
    p.correct();
    p.game.leaving = true;
    p.m.shut_down(false);
    p.correct();
}

#[test]
fn rigs_in_the_same_spot_neither_lose_nor_leave_props() {
    let full = |spot| Rig { slots: [Some(Card::new(0)); 6], cooling: 3, spot: Some(spot), ..Default::default() };
    let here = Spot { x: GARAGE[0] + 2.0, y: GARAGE[1], z: 4.0, heading: 0.7 };
    for (lag, dx, in_3d) in [(2, 0.0, false), (30, 0.0, false), (30, 0.04, false), (30, 0.3, false), (200, 0.0, false), (200, 0.1, false), (2, 0.0, true), (30, 0.04, true), (200, 0.1, true)] {
        let name = format!("delay of {lag} frames, at {dx} m, 3D cards: {in_3d}");
        let there = Spot { x: here.x + dx, ..here };
        let mut p = in_garage(|j| j.in_3d = in_3d);
        p.game.lag = lag;
        // Three are born at the same point, at the same time.
        p.m.state_mut().unwrap().rigs = vec![full(here), full(there), full(there)];
        p.seconds(60.0);
        only_the_right_props(&p, &format!("{name}, born"));
        // One passes over the others, stops, and goes away.
        for x in [0.1, 0.05, 0.0, 3.0] {
            p.m.state_mut().unwrap().rigs[1].spot = Some(Spot { x: here.x + x, ..here });
            p.seconds(1.0);
        }
        p.seconds(8.0);
        only_the_right_props(&p, &format!("{name}, one left"));
        // Boxing one does not take the other's prop.
        p.m.state_mut().unwrap().rigs[0].spot = None;
        p.seconds(8.0);
        only_the_right_props(&p, &format!("{name}, one boxed"));
        // The game takes everything away: they come back by themselves.
        p.m.state_mut().unwrap().rigs[0].spot = Some(there);
        p.seconds(40.0);
        p.game.objects.clear();
        p.seconds(60.0);
        only_the_right_props(&p, &format!("{name}, the game took them away"));
        p.correct();
    }
}

#[test]
fn a_rig_passing_where_another_will_spawn_does_not_take_it() {
    let at = |dx: f32| Rig { cooling: 3, spot: Some(Spot { x: GARAGE[0] + dx, y: GARAGE[1], z: 4.0, heading: 0.7 }), ..Default::default() };
    for (lag, dx) in [(30, 0.0), (60, 0.0), (60, 0.03), (60, 0.4), (200, 0.0)] {
        let mut p = in_garage(|_| {});
        p.game.lag = 7;
        p.m.state_mut().unwrap().rigs = vec![at(-2.0)];
        p.seconds(5.0);
        // The second is requested there, and the first arrives before it is born.
        p.game.lag = lag;
        p.m.state_mut().unwrap().rigs.push(at(2.0));
        p.frames(15);
        assert!(p.game.incoming.len() == 3, "{:?}", p.game.incoming);
        p.m.state_mut().unwrap().rigs[0] = at(2.0 + dx);
        p.seconds(10.0);
        only_the_right_props(&p, &format!("delay {lag}, at {dx} m, together"));
        p.m.state_mut().unwrap().rigs[0] = at(-2.0);
        p.seconds(10.0);
        only_the_right_props(&p, &format!("delay {lag}, at {dx} m, apart"));
        p.correct();
    }
}

#[test]
fn a_prop_slow_to_spawn_is_never_left_over() {
    // Taking the rig out and putting it back at the same place now and then, with the prop still to be born; 330
    // frames is more than the mod waits.
    for lag in [2, 7, 30, 60, 200, 330] {
        for each in [1, 3, 9, 25, 70, 190] {
            let mut p = in_garage(|_| {});
            p.game.lag = lag;
            let spot = Spot { x: GARAGE[0] + 2.0, y: GARAGE[1], z: 4.0, heading: 0.7 };
            p.m.state_mut().unwrap().rigs = vec![Rig { cooling: 3, spot: Some(spot), ..Default::default() }];
            for i in 0..9 {
                p.frames(each);
                p.m.state_mut().unwrap().rigs[0].spot = (i % 2 == 1).then_some(Spot { x: spot.x + [0.0, 0.0, 0.05][i % 3], ..spot });
            }
            for (ret_vals, pos) in [("boxed", None), ("at its place", Some(spot))] {
                p.m.state_mut().unwrap().rigs[0].spot = pos;
                p.seconds(75.0);
                only_the_right_props(&p, &format!("delay {lag}, every {each}, {ret_vals}"));
            }
            p.correct();
        }
    }
}

#[test]
fn a_back_press_that_slips_through_the_lock_is_logged() {
    let mut p = in_garage(|j| j.lock_leaks = true);
    p.open_on_phone();
    p.page(0, Screen::PhoneCoins);
    p.key(BACK);
    p.seconds(0.5);
    assert_eq!((p.m.screen(), p.game.phone), (None, false));
    assert_eq!(p.log_text("the phone closed with BitVice open at Some(Phone), 0."), 1, "{:#?}", p.game.log_text);
    assert_eq!(p.game.leftovers(), [""; 0]);
    p.correct();
}

#[test]
fn each_frame_delivers_one_image_and_only_a_changed_one() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.go(SHOP, 77);
    p.game.worst_deliveries = 0;
    let before = p.game.all_deliveries;
    p.press_prompt("CARDS");
    // The shop appears whole, and not piece by piece.
    let mut seen = Vec::new();
    for _ in 0..60 {
        p.frames(1);
        std::thread::sleep(std::time::Duration::from_millis(1));
        seen.push(p.game.loose());
    }
    p.paint();
    let layers = p.game.loose();
    assert!(layers >= 5, "{layers}");
    assert!(seen.iter().all(|n| *n == 0 || *n == layers), "{seen:?}");
    assert_eq!(p.game.all_deliveries - before, layers);
    // Moving sideways: only what changed goes to the game, one per frame, and the halves of a figure switch in the
    // same frame.
    p.page(0, Screen::ShopCards);
    p.paint();
    let photo = |p: &Session| p.game.draws_before.clone();
    let (a, n) = (photo(&p), p.game.all_deliveries);
    KEYS.with_borrow_mut(|k| k[RIGHT as usize] = true);
    let mut halves = 0;
    for q in 0..40 {
        p.frames(1);
        KEYS.with_borrow_mut(|k| k[RIGHT as usize] = q < 1);
        std::thread::sleep(std::time::Duration::from_millis(1));
        let v = photo(&p);
        assert_eq!(v.len(), a.len(), "no layer vanishes along the way");
        let new = |d: &(i32, u64, [f32; 4])| !a.iter().any(|x| x.1 == d.1);
        for (x, y) in v.iter().flat_map(|x| v.iter().map(move |y| (x, y))) {
            if (x.2[0] - y.2[0]).abs() < 1e-4 && (x.2[2] - y.2[2]).abs() < 1e-4 && (x.2[1] + x.2[3] - y.2[1]).abs() < 1e-3 {
                halves += 1;
                assert_eq!(new(x), new(y), "a new half figure with an old half");
            }
        }
    }
    println!("halves seen: {halves}");
    p.paint();
    let (b, m) = (photo(&p), p.game.all_deliveries);
    let fresh = b.iter().filter(|d| !a.iter().any(|x| x.1 == d.1)).count();
    assert!(m - n == fresh && (1..a.len()).contains(&fresh), "{fresh} of {} layers, {} deliveries", a.len(), m - n);
    // The order is the painting's, the same as before: the photo, which is the second, has the size of its card; the
    // rest does not change height.
    assert!(a.iter().zip(&b).enumerate().all(|(i, (x, y))| i == 1 || x.1 == y.1 || x.2[1] == y.2[1]), "{a:?} {b:?}");
    // Back again: what still fits in the 12 images does not go once more.
    p.key(0x25);
    p.paint();
    assert_eq!((p.game.all_deliveries - m, photo(&p)), ((a.len() + fresh).saturating_sub(12), a));
    // Holding the arrow through every screen does not go over 12 images or swap one that is in sight.
    p.m.state_mut().unwrap().stored = (0..30).map(|i| Card { model: i % 4, state: 1.0 - i as f32 * 0.03 }).collect();
    for t in [RIGHT, 0x25, BOTTOM, TOP, TAB] {
        KEYS.with_borrow_mut(|k| k[t as usize] = true);
        for _ in 0..120 {
            p.frames(1);
            std::thread::sleep(std::time::Duration::from_micros(300));
        }
        KEYS.with_borrow_mut(|k| k[t as usize] = false);
        p.frames(2);
    }
    p.paint();
    assert_eq!(p.game.images.len(), 13, "12 in rotation and the icon");
    p.correct();
}

#[test]
fn with_vise_images_used_up_the_screen_opens_with_what_there_is() {
    with_images(|full| full);
}
#[test]
fn with_three_images_the_screen_opens_with_three() {
    with_images(|_| 3);
}
#[test]
fn with_no_images_at_all_buying_and_closing_still_work() {
    with_images(|_| 0);
}

fn with_images(count_of: fn(usize) -> usize) {
    // How many layers the strip of cards has, with room to spare.
    let mut p = Session::new();
    p.seconds(1.0);
    p.go(SHOP, 77);
    p.see_the_cards();
    p.paint();
    let full = p.game.loose();
    assert!((5..=12).contains(&full), "{full} layers do not fit in 12 images");
    let own = count_of(full);
    {
        let mut p = Session::new();
        p.game.other_images = 63 - own;
        p.seconds(1.0);
        p.go(SHOP, 77);
        p.see_the_cards();
        p.paint();
        assert_eq!((p.game.loose(), p.game.images.len()), (own, own + 1));
        // The screen does not freeze: what changes shows up, with the same images.
        let before = p.game.all_deliveries;
        p.key(RIGHT);
        p.paint();
        assert_eq!((p.game.loose(), p.game.images.len()), (own, own + 1));
        assert!(own == 0 || p.game.all_deliveries > before);
        assert!(own < full || !p.m.is_painting(), "with one image per layer, everything arrives");
        // Even so it is possible to buy and close.
        p.key(ENTER);
        p.seconds(0.5);
        assert_eq!(p.e().stored.len(), 1);
        p.key(BACK);
        p.key(BACK);
        assert_eq!(p.m.screen(), None);
        assert!(p.game.errors.is_empty() && p.game.worst_deliveries <= 1, "{:#?}", p.game.errors);
        assert!(p.log_text("did not accept image") <= 12);
    }
}

#[test]
fn map_descriptions_gain_the_sentence_and_go_back() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.go(STREET, 0);
    p.seconds(12.0);
    assert!(p.game.overridden.is_empty() && p.log_text("map: 0 of 15") == 1, "the game has not loaded the texts yet");
    let key_hashes = [0xBEE1_7E6Bu32, 0xBBE1_D446, 0x20AA_450A, 0x8DB2_6D1C, 0x434A_C227, 0x1D6D_30A7, 0xA335_4796, 0xA765_A508, 0x46F6_4CFB,
        0x7A57_0A75, 0x9337_54CF, 0xB1A7_725E, 0xA2D7_B0CE, 0x1D5F_CB8C, 0x6787_F6D3];
    p.game.texts.extend(key_hashes.iter().map(|c| (*c, ELECTRONICS.to_string())));
    // One already changed, from when the mod was reloaded: it does not get the sentence twice.
    let sentence = " Graphics cards and mining rigs at Electric Boulevard, Super Friki Inc., ACPC and Simply Sound.";
    p.game.overridden.insert(key_hashes[3], format!("{ELECTRONICS}{sentence}"));
    p.seconds(7.0);
    assert_eq!(p.game.overridden.len(), 15);
    assert!(p.game.overridden.values().all(|t| *t == format!("{ELECTRONICS}{sentence}")), "{:?}", p.game.overridden);
    assert_eq!(p.log_text("map: 15 of 15"), 1);
    p.game.leaving = true;
    p.m.shut_down(false);
    assert!(p.game.overridden.is_empty());
    p.correct();
}

#[test]
fn a_save_loaded_on_any_frame_leaves_no_duplicate_prompt() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    p.seconds(6.0);
    for lag in 0..40 {
        p.frames(31 + lag);
        assert_eq!(p.game.dots.len(), 1);
        p.game.generation += 1;
        p.game.dots.clear();
        p.seconds(3.0);
        assert_eq!(p.game.dots.len(), 1, "save changed {lag} frames later");
    }
    p.correct();
}

#[test]
fn the_rig_is_on_the_map_only_for_someone_inside_the_property() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    p.seconds(20.0);
    assert_eq!(p.game.on_map, [1, 1], "the figure goes to the map only once");
    icons_right(&p, "in the garage");
    assert_eq!((p.game.icons.len(), p.game.texts[&ICON_NAME].as_str()), (1, "Mining rig"));
    // On the street, next to the garage, and in a shop: nothing. Back again, only one.
    for (pos, interior) in [([GARAGE[0] + 13.0, GARAGE[1], GARAGE[2]], 0), (SHOP, 77)] {
        p.go(pos, interior);
        p.seconds(1.0);
        assert_eq!(p.game.icons, [], "in interior {interior}");
        p.go(GARAGE, 555);
        icons_right(&p, "back again");
    }
    // From one room to another the game goes through a moment without an interior: the icon does not blink.
    let before = p.game.icons.clone();
    p.game.interior = 0;
    p.frames(15);
    p.game.interior = 555;
    p.frames(15);
    assert_eq!(p.game.icons, before);
    // The rig in hand has no icon, and it comes back at the new place.
    p.press_prompt("RIG");
    let stale = p.e().rigs[0].spot;
    p.key(TAB);
    (0..6).for_each(|_| p.key(BOTTOM)); // change place
    p.key(ENTER);
    assert!(p.m.is_moving(), "{:?}", p.m.screen());
    p.seconds(0.5);
    assert_eq!(p.game.icons, []);
    p.key(RIGHT);
    p.key(ENTER);
    p.seconds(1.0);
    assert_ne!(p.e().rigs[0].spot, stale);
    icons_right(&p, "at the new place");
    // On another floor of the same home, with the rig on the other side of the wall.
    p.go(HOUSE, 666);
    p.m.state_mut().unwrap().rigs.push(Rig { spot: Some(Spot { x: HOUSE[0] + 12.0, y: HOUSE[1], z: 1.0, heading: 0.0 }), ..Default::default() });
    p.seconds(1.0);
    icons_right(&p, "on another floor");
    assert_eq!(p.game.icons.len(), 1);
    // A save without any rig.
    p.game.saves.clear();
    p.game.generation += 1;
    p.seconds(2.0);
    assert_eq!(p.game.icons, []);
    p.correct();
}

#[test]
fn an_icon_the_game_takes_comes_back_and_a_foreign_one_stays() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    let my_own = p.game.icons[0].clone();
    p.game.icons.clear();
    p.seconds(1.5);
    icons_right(&p, "the game took it");
    // The number of the one that vanished goes to an icon of the game: the mod neither removes it nor takes it as its
    // own.
    let foreign = Icon { id: p.game.icons[0].id, style: 7, pos: [10.0, 20.0, 3.0], ..my_own };
    p.game.icons = vec![foreign.clone()];
    p.go(STREET, 0);
    p.seconds(2.0);
    assert_eq!(p.game.icons, [foreign.clone()]);
    p.go(GARAGE, 555);
    assert_eq!(p.game.icons.len(), 2);
    p.game.icons.retain(|i| *i != foreign);
    icons_right(&p, "after someone else's");
    p.correct();
    // A game that removes every icon: the mod gives up checking instead of filling the map.
    for _ in 0..80 {
        p.game.icons.clear();
        p.seconds(1.5);
    }
    assert!(p.game.icons.len() <= 1 && p.log_text("the game removed the icon") == 2, "{:#?}", p.game.log_text);
    p.correct();
}

#[test]
fn without_the_map_icon_the_mod_goes_on() {
    for (refusal, has) in [(3, 1), (usize::MAX, 0)] {
        let mut p = Session::new();
        p.game.map_refuses = refusal;
        p.seconds(1.0);
        p.build_up();
        p.seconds(150.0);
        assert_eq!((p.game.icons.len(), p.log_text("the map did not accept")), (has, 1 - has));
        assert_eq!(p.m.props_ready(), 1);
        assert_eq!(p.log_text("map_sprite_add answered 7"), 1);
        p.game.log_text.retain(|r| !r.contains("map_sprite_add answered"));
        p.correct();
    }
}

#[test]
fn one_prompt_per_shop_and_only_at_the_shelf() {
    // Math done separately with the origin and the degrees of the map: the shelf, and the player in front of it.
    for (name, shelf, player) in [
        ("Electric Boulevard", [-385.4446, 1561.5499, 3.308], SHOP),
        ("Super Friki Inc.", [-1250.3527, 285.5582, 1.2444], [-1250.36, 285.0, 1.0]),
        ("ACPC", [1775.8597, 906.2192, 4.5632], ACPC),
        ("Simply Sound", [-861.356, 105.6922, 3.2], [-860.7, 105.7, 3.0]),
    ] {
        let mut p = Session::new();
        p.seconds(1.0);
        p.go(player, 77);
        assert_eq!(p.game.dots.len(), 1, "{name}");
        assert!(distance(p.game.dots[0].pos, shelf) < 0.01 && distance(shelf, player) < 1.0, "{name}: {:?}", p.game.dots[0]);
        p.press_prompt("GRAPHICS CARDS");
        assert_eq!((p.m.screen(), p.log_text(&format!("shop open: {name}"))), (Some(Screen::Shop(SHOPS.iter().position(|l| *l == name).unwrap() as u8)), 1));
        p.correct();
    }
}

// The workbenches of the shops -------------------------------------------------------------------------------------------

/// Where the player stands at the back of each shop, and the middle of the card there. Math done separately with the
/// origin and the degrees of the map.
const BENCHES: [(&str, V3, V3); 4] = [
    ("Electric Boulevard", [-389.4616, 1568.0722, 3.108], [-390.0661, 1568.1152, 3.045]),
    ("Super Friki Inc.", [-1256.6122, 283.3375, 1.0], [-1256.5201, 282.8155, 1.0644]),
    ("ACPC", [1780.6208, 902.8781, 4.2132], [1780.6437, 903.1873, 4.1502]),
    ("Simply Sound", [-855.656, 109.8422, 3.0], [-855.656, 109.2422, 3.07]),
];

fn cards_in_sight(p: &Session) -> Vec<&Object> {
    p.game.objects.iter().filter(|o| CARDS.iter().any(|m| mm3_64(m) == o.model)).collect()
}

/// In the backroom of a shop, with the models of the cards in the game.
fn at_the_bench(shop: usize) -> Session {
    let mut p = Session::new();
    p.game.manner.in_3d = true;
    p.seconds(1.0);
    p.go(BENCHES[shop].1, 77);
    p.seconds(14.0);
    p
}

#[test]
fn a_card_lies_on_the_workbench_of_each_shop() {
    for (shop, (name, player, middle)) in BENCHES.into_iter().enumerate() {
        let mut p = at_the_bench(shop);
        let card = p.e().benches[shop].card.unwrap();
        let v = cards_in_sight(&p);
        assert_eq!(v.len(), 1, "{name}: {:?}", p.game.objects);
        assert_eq!(v[0].model, mm3_64(CARDS[card.model as usize]), "{name}");
        // Lying on its back, 37 cm long, with the fans up; the origin is one of the tips.
        assert!((v[0].tilt + std::f32::consts::FRAC_PI_2).abs() < 0.01 && v[0].frozen && v[0].interior == 77, "{name}: {:?}", v[0]);
        let (s, c) = v[0].heading.sin_cos();
        let found = [v[0].pos[0] - s * 0.185, v[0].pos[1] + c * 0.185, v[0].pos[2]];
        assert!(distance(found, middle) < 0.02, "{name}: the middle of the card is at {found:?}");
        // Where there is no free table, the server of the mod holds it.
        assert_eq!(p.game.objects.len() - 1, [0, 1, 0, 1][shop], "{name}: {:?}", p.game.objects);
        // The prompt has the name of the card, within reach of who stands there.
        let dot = p.game.dots.iter().find(|b| b.text == MODELS[card.model as usize].name).unwrap_or_else(|| panic!("{name}: {:?}", p.game.dots));
        assert!(distance(dot.pos, middle) < 0.2 && distance(dot.pos, player) < 1.6, "{name}: {dot:?}");
        p.correct();
    }
}

#[test]
fn the_card_of_the_workbench_goes_to_the_stored_ones_and_another_comes_days_later() {
    let mut p = at_the_bench(2);
    let card = p.e().benches[2].card.unwrap();
    p.press_prompt(MODELS[card.model as usize].name);
    p.seconds(5.0);
    assert_eq!((p.m.screen(), p.e().stored.clone(), p.e().benches[2].card), (None, vec![card], None));
    assert_eq!((cards_in_sight(&p).len(), p.game.dots.iter().filter(|b| b.text != "GRAPHICS CARDS").count()), (0, 0), "{:?}", p.game.dots);
    assert_eq!(p.game.events.iter().filter(|a| a.0 == MODELS[card.model as usize].name).count(), 1, "{:?}", p.game.events);
    // It costs nothing and it is in the save.
    assert_eq!((p.game.wallet, p.game.bank), (200_000, 0));
    p.seconds(6.0);
    let saved = bitvice_core::storage::read_from(p.game.saves.values().next().unwrap()).unwrap();
    assert_eq!((saved.stored.iter().map(|c| c.model).collect::<Vec<_>>(), saved.benches[2]), (vec![card.model], p.e().benches[2]));
    // The time passes with the player anywhere; back there, another card.
    let days = p.e().benches[2].minutes;
    p.go(GARAGE, 555);
    p.pass_hours(days / 60 + 1);
    let new = p.e().benches[2].card.expect("no card came");
    p.go(BENCHES[2].1, 77);
    p.seconds(8.0);
    assert_eq!(cards_in_sight(&p).iter().map(|o| o.model).collect::<Vec<_>>(), [mm3_64(CARDS[new.model as usize])]);
    p.correct();
}

/// The game shows the key of a prompt from almost two meters, and the hand of the gesture reaches less than one: from
/// farther than that, the card would fly to it.
#[test]
fn the_prompt_of_the_card_comes_within_reach_of_the_hand() {
    let [x, y, z] = BENCHES[3].2;
    for (away, offered) in [(1.7, false), (1.2, false), (0.8, true), (0.5, true), (1.2, false)] {
        let mut p = at_the_bench(3);
        p.go([x, y + away, z], 77);
        p.seconds(1.0);
        assert_eq!(cards_in_sight(&p).len(), 1, "{away} m");
        assert_eq!(p.game.dots.iter().any(|b| b.text != "GRAPHICS CARDS"), offered, "{away} m: {:?}", p.game.dots);
        p.correct();
    }
}

#[test]
fn with_no_room_left_the_card_stays_on_the_workbench() {
    let mut p = at_the_bench(0);
    p.m.state_mut().unwrap().stored = vec![Card::new(0); bitvice_core::economy::MAX_STORED];
    let card = p.e().benches[0].card.unwrap();
    p.press_prompt(MODELS[card.model as usize].name);
    p.seconds(1.0);
    assert_eq!((p.e().benches[0].card, cards_in_sight(&p).len()), (Some(card), 1));
    assert_eq!(p.game.events.iter().filter(|a| a.1 == "No room to store more cards").count(), 1, "{:?}", p.game.events);
    p.correct();
}

/// The game's own gesture of taking something small in a robbery: the card stays on the table until the hand gets there,
/// goes with the hand and leaves when it is put away. Only then comes the notice.
#[test]
fn the_player_takes_the_card_with_the_gesture_of_the_game() {
    let mut p = at_the_bench(2);
    let card = p.e().benches[2].card.unwrap();
    let name = MODELS[card.model as usize].name;
    p.press_prompt(name);
    assert_eq!(p.game.played.len(), 1);
    assert_eq!((p.e().stored.clone(), p.e().benches[2].card), (vec![card], None), "it is already the player's");
    let seen = |p: &Session| cards_in_sight(p).iter().map(|o| (o.held, distance(o.pos, BENCHES[2].2) < 0.3)).collect::<Vec<_>>();
    assert_eq!(seen(&p), [(false, true)], "it left the table before the hand got there");
    // Nothing else to press meanwhile: the shelf is a few steps away.
    assert!(p.game.dots.is_empty(), "{:?}", p.game.dots);
    let (mut in_hand, mut notice) = (0, None);
    for _ in 0..150 {
        p.frames(1);
        let v = seen(&p);
        assert!(v.len() <= 1, "{v:?}");
        in_hand += v.iter().filter(|o| o.0).count();
        if notice.is_none() && p.game.events.iter().any(|a| a.0 == name) {
            notice = Some(v.iter().any(|o| o.0));
        }
    }
    assert!(in_hand > 10, "{in_hand} frames in the hand");
    assert_eq!((notice, seen(&p).len(), p.game.played.len()), (Some(false), 0, 1));
    assert_eq!(p.game.events.iter().filter(|a| a.0 == name).count(), 1, "{:?}", p.game.events);
    p.correct();
}

/// The hand of the gesture goes straight ahead: whoever looks elsewhere turns to the card first, at the pace of a person.
#[test]
fn the_player_turns_to_the_card_before_taking_it() {
    use std::f32::consts::{PI, TAU};
    let ([px, py, _], [cx, cy, _]) = (BENCHES[2].1, BENCHES[2].2);
    let to_card = (px - cx).atan2(cy - py);
    let turn = |a: f32, b: f32| ((a - b + PI).rem_euclid(TAU) - PI).abs();
    for turned in [0.0, 0.4, -0.4, -1.4, 1.4, 3.1, 6.0] {
        let mut p = at_the_bench(2);
        p.game.heading = to_card + turned;
        let card = p.e().benches[2].card.unwrap();
        p.press_prompt(MODELS[card.model as usize].name);
        if turned == 3.1 {
            // The game stutters right at the beginning: the turn does not make up for it at once.
            p.m.update(0.4);
        }
        let mut in_hand = 0;
        for _ in 0..90 {
            let (before, played) = (p.game.heading, p.game.played.len());
            p.frames(1);
            assert!(turn(p.game.heading, before) < 0.31, "turned {turned}: it spun");
            if played == 0 && p.game.played.len() == 1 {
                assert!(turn(p.game.heading, to_card) < 0.5, "turned {turned}: the hand went elsewhere");
            }
            if cards_in_sight(&p).iter().any(|o| o.held) {
                in_hand += 1;
                // With the card in the hand, the player looks wherever they want again.
                let wanted = if in_hand > 3 { to_card + 1.0 } else { to_card };
                assert!(turn(p.game.heading, wanted) < 0.02, "turned {turned}: {} left", turn(p.game.heading, wanted));
                if in_hand == 3 {
                    p.game.heading = to_card + 1.0;
                }
            }
        }
        assert!(in_hand > 10, "turned {turned}: {in_hand} frames in the hand");
        assert_eq!(p.game.played.iter().map(|x| x.2).collect::<Vec<_>>(), [joaat("rf_base")], "turned {turned}");
        p.seconds(3.0);
        assert_eq!(cards_in_sight(&p).len(), 0);
        // From here on the player looks wherever they want.
        p.game.heading = to_card + 2.0;
        p.seconds(1.0);
        assert_eq!(p.game.heading, to_card + 2.0);
        p.correct();
    }
}

#[test]
fn without_the_animation_the_card_is_taken_all_the_same() {
    let mut p = Session::new();
    (p.game.manner.in_3d, p.game.no_anims) = (true, true);
    p.seconds(1.0);
    p.go(BENCHES[2].1, 77);
    p.seconds(14.0);
    let card = p.e().benches[2].card.unwrap();
    p.press_prompt(MODELS[card.model as usize].name);
    p.seconds(1.0);
    assert_eq!((p.game.played.len(), p.e().stored.clone(), cards_in_sight(&p).len()), (0, vec![card], 0));
    assert_eq!(p.game.events.iter().filter(|a| a.0 == MODELS[card.model as usize].name).count(), 1);
    p.correct();
}

/// Loaded another game, or carried away by the story, with the card in the hand: nothing stays in the hand.
#[test]
fn nothing_stays_in_the_hand() {
    for loads in [true, false] {
        let mut p = at_the_bench(2);
        let card = p.e().benches[2].card.unwrap();
        p.press_prompt(MODELS[card.model as usize].name);
        for _ in 0..90 {
            if cards_in_sight(&p).iter().any(|o| o.held) {
                break;
            }
            p.frames(1);
        }
        assert!(cards_in_sight(&p).iter().any(|o| o.held), "it never got to the hand");
        if loads {
            p.game.generation += 1;
            p.game.saves.clear();
        }
        p.go(STREET, 0);
        p.seconds(5.0);
        assert_eq!(p.game.objects.len(), 0, "{:?}", p.game.objects);
        assert_eq!(p.game.events.iter().filter(|a| a.0 == MODELS[card.model as usize].name).count(), !loads as usize, "{:?}", p.game.events);
        p.correct();
    }
}

/// The set of animations is only in the memory of the game while there is a card to take.
#[test]
fn the_animations_are_given_back_to_the_game() {
    let mut p = at_the_bench(2);
    assert_eq!((p.game.anims.len(), p.game.anim_requests), (1, 1));
    p.go(STREET, 0);
    p.seconds(2.0);
    assert_eq!(p.game.anims.len(), 0);
    p.correct();
}

/// What holds the card belongs to the room: it does not vanish in front of whoever took it.
#[test]
fn the_server_stays_when_the_card_is_taken() {
    let mut p = at_the_bench(3);
    let servers = |p: &Session| p.game.objects.iter().filter(|o| o.model == mm3_64(SERVER)).count();
    assert_eq!(servers(&p), 1);
    let card = p.e().benches[3].card.unwrap();
    p.press_prompt(MODELS[card.model as usize].name);
    for _ in 0..200 {
        p.frames(1);
        assert_eq!(servers(&p), 1);
    }
    assert_eq!(cards_in_sight(&p).len(), 0);
    p.correct();
}

/// Nothing to see, nothing to take: without vise-vfs, from the street or from the next building.
#[test]
fn the_card_of_the_workbench_is_only_there_for_someone_inside_the_shop() {
    let mut p = at_the_bench(3);
    assert_eq!((cards_in_sight(&p).len(), p.game.dots.len()), (1, 2));
    // On the street, in front of the shop.
    p.go([-857.4, 96.0, 3.0], 0);
    p.seconds(3.0);
    assert_eq!((p.game.objects.len(), p.game.dots.iter().filter(|b| b.text != "GRAPHICS CARDS").count()), (0, 0), "{:?}", p.game.dots);
    p.correct();
    let mut without = Session::new();
    without.seconds(1.0);
    without.go(BENCHES[3].1, 77);
    without.seconds(14.0);
    assert_eq!((without.game.objects.len(), without.game.dots.len()), (0, 1), "{:?}", without.game.dots);
    without.correct();
}

// The market -------------------------------------------------------------------------------------------------------------

use bitvice_core::market::{Feed, COINS, LIST};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

/// Two quiet weeks and a rise of one percent, in every coin.
fn quiet_feed() -> Feed {
    let of = |base: f64| [vec![base * 2.0; 55], vec![base * 2.02]].concat();
    Feed { prices: std::array::from_fn(|c| Some(of(LIST[c].base))) }
}

/// Lets the thread of the request work: it runs on the PC's clock, not on the fake game's.
fn until_answered(p: &mut Session, calls: &AtomicUsize, wanted: usize) {
    for _ in 0..400 {
        p.frames(1);
        if calls.load(SeqCst) >= wanted {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(calls.load(SeqCst), wanted);
    std::thread::sleep(std::time::Duration::from_millis(30));
    p.frames(2);
}

#[test]
fn buying_and_selling_a_coin_moves_the_games_money() {
    let mut p = in_garage(|_| {});
    p.open_on_phone();
    p.page(0, Screen::PhoneCoins);
    p.page(4, Screen::PhoneCoin(4));
    p.page(0, Screen::PhoneBuy(4));
    let before = p.game.wallet.max(p.game.bank);
    let (all, wallet, buckme) = (before / 2, p.game.wallet, p.game.bank);
    p.page(2, Screen::PhoneCoin(4));
    p.seconds(3.0);
    assert_eq!((wallet + buckme) - (p.game.wallet + p.game.bank), all, "half of the fuller pocket went out, once");
    assert_eq!((p.m.message(), p.e().paid[4]), (Some("Purchased"), all as f64));
    let (held, before) = (p.e().coins[4], p.game.wallet);
    assert!(held > 0);
    p.page(1, Screen::PhoneSell(4));
    let value = p.e().sale_value(4, held);
    p.page(3, Screen::PhoneCoin(4));
    p.seconds(1.0);
    assert_eq!((p.e().coins[4], p.e().paid[4], p.game.wallet), (0, 0.0, before + value));
    p.put_phone_away();
    p.seconds(1.0);
    p.correct();
}

#[test]
fn real_prices_arrive_without_holding_the_game_and_follow_the_save() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn answers(_: &AtomicBool) -> Feed {
        CALLS.fetch_add(1, SeqCst);
        quiet_feed()
    }
    let mut p = in_garage(|_| {});
    p.m.web.download = Some(answers);
    until_answered(&mut p, &CALLS, 1);
    let q = &p.e().market.quotes[0];
    let without_sway = q.price() / q.sway.exp() / (LIST[0].base * 2.0);
    assert!(p.e().market.live && q.real == LIST[0].base * 2.02 && (without_sway - 1.051).abs() < 0.001, "{q:?}");
    assert_eq!(p.log_text("market: 7 coins from the internet"), 1, "{:#?}", p.game.log_text);
    // Only every five minutes, and without repeating the line in the log.
    p.seconds(290.0);
    assert_eq!(CALLS.load(SeqCst), 1);
    p.seconds(11.0);
    until_answered(&mut p, &CALLS, 2);
    assert_eq!(p.log_text("market: 7 coins from the internet"), 1);
    // A state without live prices, like the one of a save that has just been loaded, gets the last answer at once.
    let e = p.m.state_mut().unwrap();
    e.market = Default::default();
    p.frames(1);
    assert!(p.e().market.live && p.e().market.quotes[6].real == LIST[6].base * 2.02);
    assert_eq!(CALLS.load(SeqCst), 2);
    p.correct();
}

#[test]
fn without_internet_the_last_prices_stay_and_it_asks_again() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn works_only_the_first_time(_: &AtomicBool) -> Feed {
        match CALLS.fetch_add(1, SeqCst) {
            0 => quiet_feed(),
            1 => panic!("a fault of the thread is the same as no answer"),
            _ => Feed::default(),
        }
    }
    let mut p = in_garage(|_| {});
    p.m.web.download = Some(works_only_the_first_time);
    until_answered(&mut p, &CALLS, 1);
    let price = p.e().price(0);
    p.seconds(301.0);
    until_answered(&mut p, &CALLS, 2);
    assert!(!p.e().market.live && (p.e().price(0) / price - 1.0).abs() < 0.2, "from {price} to {}", p.e().price(0));
    p.seconds(61.0);
    until_answered(&mut p, &CALLS, 3);
    assert_eq!(p.log_text("market: offline, last prices kept"), 1, "{:#?}", p.game.log_text);
    p.correct();
}

#[test]
fn turned_off_in_the_app_nothing_goes_online() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    static STOPPED: AtomicBool = AtomicBool::new(false);
    fn slow(stop: &AtomicBool) -> Feed {
        CALLS.fetch_add(1, SeqCst);
        for _ in 0..1000 {
            if stop.load(SeqCst) {
                STOPPED.store(true, SeqCst);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        quiet_feed()
    }
    let mut p = in_garage(|_| {});
    p.m.web.download = Some(slow);
    until_answered(&mut p, &CALLS, 1);
    // While it waits the game goes on, and turning it off gives up on the request.
    p.open_on_phone();
    p.page(0, Screen::PhoneCoins);
    p.page(COINS, Screen::PhoneCoins);
    assert!(!p.e().market.online);
    p.seconds(1.0);
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(STOPPED.load(SeqCst));
    p.seconds(400.0);
    assert!(!p.e().market.live && CALLS.load(SeqCst) == 1);
    // Turned on again, it asks right away; and leaving in the middle of a request holds nothing.
    p.page(0, Screen::PhoneCoins);
    until_answered(&mut p, &CALLS, 2);
    p.put_phone_away();
    p.correct();
}

#[test]
fn the_coin_of_a_rig_is_chosen_mined_and_kept_in_the_save() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.build_up();
    // At the rig, from the list of the controls.
    p.press_prompt("RIG");
    p.key(TAB);
    p.page(1, Screen::Rig(0)); // fill slots
    p.page(2, Screen::Mine(0));
    p.paint();
    p.page(1, Screen::Rig(0));
    assert_eq!((p.m.message(), p.e().rigs[0].coin), (Some("Will mine Dogecoin"), 4));
    p.key(BACK);
    p.pass_hours(30);
    assert!(p.e().coins[4] > 0 && p.e().coins[0] == 0, "{:?}", p.e().coins);
    // On the phone, starting on the coin of now.
    p.open_on_phone();
    p.page(1, Screen::PhoneRigs);
    p.page(0, Screen::PhoneRig(0));
    p.page(1, Screen::PhoneMine(0));
    p.paint();
    p.page(2, Screen::PhoneRig(0));
    assert_eq!((p.m.message(), p.e().rigs[0].coin, p.e().rigs[0].block), (Some("Will mine Ethereum Classic"), 6, 0.0));
    p.put_phone_away();
    p.seconds(6.0);
    // Loading that save brings the coin, its block and the difficulties back.
    let difficulty = p.e().market.quotes[6].difficulty;
    p.game.generation += 1;
    p.seconds(6.0);
    assert_eq!(p.e().rigs[0].coin, 6);
    assert!((p.e().market.quotes[6].difficulty - difficulty).abs() < 1e-6);
    for wanted in ["rig 1 now mines Dogecoin", "first block of Dogecoin: 2,500 DOGE from rig 1", "difficulty of the day: BTC ", "rigs on [ETC]; difficulty: BTC "] {
        assert!(p.log_text(wanted) >= 1, "missing from the log: {wanted}\n{:#?}", p.game.log_text);
    }
    p.correct();
}

#[test]
fn the_shop_charges_the_price_the_market_makes() {
    let mut p = Session::new();
    p.seconds(1.0);
    p.m.state_mut().unwrap().market.quotes.iter_mut().for_each(|q| q.real = q.average * 1.2);
    p.go(STREET, 0);
    p.build_up();
    assert_eq!(p.game.wallet, 200_000 - 4 * 720 - 5_000, "cards 20% above, the rig at its price");
    p.correct();
}
