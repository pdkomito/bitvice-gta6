//! The mod, frame by frame: joins the economy, the screens and the game.

use crate::prompts::{distance, Target, Prompts, Wanted};
use crate::pocket::{Opened, Pocket};
use crate::phone::{Forgotten, HomeIcon, Lowering, Locks, Reopening};
use crate::controls::{ARROWS, DISABLE, LETTERS, PHONE};
use crate::typing::Typing;
use crate::icons::Icons;
use crate::shops::Shops;
use crate::places::Interior;
use crate::map::Map;
use crate::props::{card_props, on_bench, until, of_rig, of_button, Props, CARDS, SERVER};
use crate::bridge::{mm3_64, Id, Image, Bridge, Save, DELIVERY, ICONS, LINE, V3};
use crate::keys::{menu_actions, Key, Keys, COUNT, Pad};
use crate::language::Language;
use crate::screen::{Scene, Display};
use crate::thread::Worker;
use crate::web::Web;
use crate::glass::{in_hand, Route, Glass};
use crate::gesture::Gesture;
use bitvice_core::districts::district;
use bitvice_core::economy::{Card, Event, State, Spot, Status, MODELS};
use bitvice_core::figures::app_icon;
use bitvice_core::lang::{self, n, place, plural, t};
use bitvice_core::market::{mined, BTC, LIST};
use bitvice_core::storage;
use bitvice_core::menu::{amount, Button, SHOPS, Menu, Request, Balances, Screen, dollars};
use bitvice_core::painting::{Hints, Viewport};
use bitvice_core::tf;
use std::f32::consts::TAU;
use std::time::Instant;

const SAVE_KEY: &str = "bitvice";
/// The name of the data before version 0.4.2: read when there is nothing under the new one.
const OLD_SAVE_KEY: &str = "farol_mineracao";
/// Meters: from where the props of a rig appear and disappear, and the distance at which the prompts exist.
const PROPS_COME: f32 = 35.0;
const PROPS_LEAVE: f32 = 42.0;
const PROMPT: f32 = 12.0;
/// The same for the card at the back of a shop, only for someone inside.
const BENCH_COMES: f32 = 20.0;
const BENCH_LEAVES: f32 = 25.0;
/// From how far the card at the back of a shop can be taken: the game shows the key of any prompt from 1.7 m.
const AT_HAND: f32 = 0.9;
/// How far the rig shows on the minimap of someone inside the property: a large house has several interiors, one per
/// floor or garage. And how many seconds the icon waits after the player leaves, so that it does not blink between one
/// room and another.
const ON_MAP: f32 = 35.0;
const DELAY: f64 = 1.0;
/// Seconds of the symbol on the glass before asking for the painting of the app, which takes about 0.1 s more to
/// arrive: that makes about 0.6 s, as in the game.
const SYMBOL: f64 = 0.5;
/// Seconds until the app opens without the symbol, if VISE gives no image for it.
const NO_SYMBOL: f64 = 1.5;
/// The player walked away from the open screen.
const RELEASED: f32 = 4.0;
/// Seconds the keys still belong to a full screen after the player lets go: the game acts on the release too.
const LET_GO: f64 = 0.2;
/// How far from the player the rig goes while the place is being chosen, and the distance that cancels the choice.
const REACH: f32 = 6.0;
const CANCEL: f32 = 7.0;
/// The height of the middle of the rig: at the floor itself, the game may answer for the floor below.
const MIDDLE: f32 = 0.5;
/// At what distance a rig placed where it cannot be goes back to its box.
const PICK_UP: f32 = 20.0;
/// A frame in which the mod goes over this freezes the game visibly: the log says what took long, up to this many
/// times.
const SLOW: f64 = 5.0;
const SLOW_LINES: u32 = 40;
const HOME_ONLY: &str = n("Homes and garages only");

struct Move {
    rig: usize,
    spot: Spot,
    first_time_ever: bool,
    /// Where the player was looking at the start: the arrows follow it.
    front: f32,
    /// The interior it does not leave. Empty if the game cannot answer by place: then only the meters count.
    fence: Option<i32>,
}

pub struct Mod {
    p: Bridge,
    now: f64,
    frame: Option<i32>,
    keys: Keys,
    typing: Typing,
    display: Display,
    prompts: Prompts,
    icons: Icons,
    /// Until when the player counts as inside the property.
    home_until: f64,
    props: Props,
    with_props: [bool; 4],
    with_bench: [bool; SHOPS.len()],
    gesture: Gesture,
    /// How many of the card models the game has already shown it has, and when to ask again.
    in_3d: (usize, f64),
    shops: Shops,
    menu: Menu,
    state: Option<State>,
    generation: Option<u64>,
    /// The load in which the new name of the save was empty, and when: the old one is asked for after it.
    old_name: Option<(u64, f64)>,
    saved: String,
    save_at: f64,
    clock: Option<i64>,
    pocket: Pocket,
    balances: Balances,
    /// The number of the purchased rig, until the game confirms the payment and the notice goes out.
    bought: Option<usize>,
    opened_where: V3,
    moving: Option<Move>,
    icon: Option<Image>,
    app: Option<u32>,
    /// The app took over the phone's home screen.
    phone: bool,
    /// The symbol on the glass: when the app opened and when the symbol appeared.
    splash: Option<(f64, Option<f64>)>,
    locks: Locks,
    reopening: Reopening,
    forgotten: Forgotten,
    /// The app's icon on the phone's home screen.
    home: HomeIcon,
    glass: Glass,
    lowering: Option<Lowering>,
    /// How many times the player pressed Back inside the app, and the last one.
    back_presses: (u32, f64),
    map: Map,
    language: Language,
    hints: Hints,
    repaint: bool,
    /// After closing, the game still does not receive the buttons the player is letting go of.
    is_releasing: bool,
    /// The screen that is open, or the last one that was, covers the game instead of being on the phone; and until when
    /// the keys stay with it after the player lets go.
    is_full: bool,
    let_go_at: f64,
    screen_size: (f32, f32),
    // When the next time is for each thing that does not have to happen every frame.
    ui_due: f64,
    clock_due: f64,
    spots_due: f64,
    props_due: f64,
    phone_due: f64,
    balance_due: f64,
    pick_up_due: f64,
    report_due: f64,
    cost: (f64, f64, u32),
    slow_frames: u32,
    /// How many functions already had their first use.
    warmed: u8,
    /// How often the random trouble happens: 1 in the game. The tests about something else set it to 0.
    pub bad_luck: f64,
    /// The real prices of the coins.
    pub web: Web,
}

/// "BTC 92%, DOGE 110%": how hard each coin is today, for the log.
fn difficulties(e: &State) -> String {
    mined().map(|c| format!("{} {:.0}%", LIST[c].ticker, e.market.quotes[c].difficulty * 100.0)).collect::<Vec<_>>().join(", ")
}

impl Mod {
    pub fn new(p: Bridge) -> Self {
        let keys = Keys::default();
        let hints = keys.hints();
        Mod {
            p,
            now: 0.0,
            frame: None,
            keys,
            typing: Typing::default(),
            display: Display::new(),
            prompts: Prompts::default(),
            icons: Icons::default(),
            home_until: 0.0,
            props: Props::default(),
            with_props: [false; 4],
            with_bench: [false; SHOPS.len()],
            gesture: Gesture::default(),
            in_3d: (0, 0.0),
            shops: Shops::default(),
            menu: Menu::default(),
            state: None,
            generation: None,
            old_name: None,
            saved: String::new(),
            save_at: 0.0,
            clock: None,
            pocket: Pocket::default(),
            balances: Balances::default(),
            bought: None,
            opened_where: [0.0; 3],
            moving: None,
            icon: None,
            app: None,
            phone: false,
            splash: None,
            locks: Locks::default(),
            reopening: Reopening::default(),
            forgotten: Forgotten::default(),
            home: HomeIcon::default(),
            glass: Glass::default(),
            lowering: None,
            back_presses: (0, 0.0),
            map: Map::default(),
            language: Language::default(),
            hints,
            repaint: false,
            is_releasing: false,
            is_full: false,
            let_go_at: 0.0,
            screen_size: (1920.0, 1080.0),
            ui_due: 0.0,
            clock_due: 0.0,
            spots_due: 0.0,
            props_due: 0.0,
            phone_due: 0.0,
            balance_due: 0.0,
            pick_up_due: 0.0,
            report_due: 60.0,
            cost: (0.0, 0.0, 0),
            slow_frames: 0,
            warmed: 0,
            bad_luck: 1.0,
            web: Web::default(),
        }
    }

    /// From here on the slow questions to Windows go to a thread of their own. False if there is none to be had.
    pub fn work_apart(&mut self) -> bool {
        self.keys.worker = Worker::new();
        self.keys.worker.is_some()
    }
    pub fn state(&self) -> Option<&State> {
        self.state.as_ref()
    }
    /// Only the tests touch it from outside.
    pub fn state_mut(&mut self) -> Option<&mut State> {
        self.state.as_mut()
    }
    pub fn screen(&self) -> Option<Screen> {
        self.menu.screen()
    }
    /// The symbol is still on the glass.
    pub fn is_opening(&self) -> bool {
        self.splash.is_some()
    }
    pub fn balances(&self) -> Balances {
        self.balances
    }
    pub fn message(&self) -> Option<&str> {
        self.menu.message.as_ref().map(|r| r.text.as_str())
    }
    /// The district the phone screens show as the current one.
    pub fn here(&self) -> Option<&'static str> {
        self.menu.here
    }
    /// The name being written.
    pub fn draft(&self) -> &str {
        &self.menu.draft
    }
    /// The pad the drawings on the screen are for; empty for the keyboard.
    pub fn pad(&self) -> Option<Pad> {
        self.keys.pad
    }
    pub fn is_moving(&self) -> bool {
        self.moving.is_some()
    }
    pub fn props_ready(&self) -> usize {
        self.props.ready()
    }
    pub fn bridge(&self) -> &Bridge {
        &self.p
    }
    pub fn is_painting(&self) -> bool {
        self.display.is_painting()
    }
    /// Where the app shows on the phone; empty when it is closed.
    pub fn route(&self) -> Option<Route> {
        self.glass.route()
    }
    pub fn is_lowering(&self) -> bool {
        self.lowering.is_some()
    }
    fn on_phone(&self) -> bool {
        self.menu.screen().is_some_and(Screen::on_phone)
    }
    /// Nothing open: the prompts work and the app can open.
    fn idle(&self) -> bool {
        self.menu.screen().is_none() && self.moving.is_none() && self.lowering.is_none()
    }

    /// One VISE tick. The game may call more than once in the same frame: only the first one counts.
    pub fn update(&mut self, dt: f64) {
        let start = Instant::now();
        self.now += dt.clamp(0.0, 1.0);
        let frame = self.p.frame();
        if frame.is_none() || frame == self.frame {
            return;
        }
        self.frame = frame;
        // What passed since the last frame was the game, not a part of the mod.
        self.p.slowest_part();
        lang::set(self.language.locale.clone());
        self.step_frame(dt.clamp(0.0, 1.0) as f32);
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        self.cost = (self.cost.0 + ms, self.cost.1.max(ms), self.cost.2 + 1);
        let (g, (took, part)) = (self.p.spent.take(), self.p.slowest_part());
        if ms >= SLOW && self.slow_frames < SLOW_LINES {
            self.slow_frames += 1;
            let which = match g.which {
                DELIVERY => "the delivery of an image".into(),
                ICONS => "the question about the phone's icons".into(),
                LINE => "a line in the log".into(),
                function => format!("{function:016X}"),
            };
            self.p.log_line(&format!("slow frame: {ms:.1} ms; the slowest part, {part}, took {took:.1} ms; {:.1} ms in {} calls; the largest, {which}, took {:.1} ms", g.ms, g.calls, g.largest));
        }
        self.report();
    }

    fn turn(now: f64, when: &mut f64, each: f64) -> bool {
        let yes = now >= *when;
        if yes {
            *when = now + each;
        }
        yes
    }

    fn step_frame(&mut self, dt: f32) {
        let now = self.now;
        self.p.part("the language");
        self.keys.tend(&self.p);
        if Self::turn(now, &mut self.ui_due, 0.5) && self.p.has_ui() && self.p.first_time(3) {
            self.p.log_line("VISE screens ready");
        }
        if self.language.tend(&self.p, now) {
            lang::set(self.language.locale.clone());
            self.icons.rename(&self.p);
            self.map.release(&self.p);
            self.repaint = true;
        }
        // The save is looked at before each round of prompts: the ones placed between the game loading and the mod
        // noticing would be doubled.
        let places = Self::turn(now, &mut self.spots_due, 0.25);
        if places {
            self.p.part("the save");
            self.check_save();
        }
        self.p.part("the glass");
        self.locks.update(&self.p, now, self.is_releasing);
        self.glass.update(&self.p, now);
        let player = self.p.player_ped().and_then(|h| Some((h, self.p.pos(h)?)));
        self.p.part("the map icons");
        if let Some((who, pos)) = player {
            if places {
                self.tend_icons(who, pos);
            }
            self.icons.update(&self.p);
        }
        let (Some((who, pos)), true) = (player, self.state.is_some()) else {
            self.drop_everything();
            return;
        };
        self.p.part("the first use of a function");
        self.warm_up(pos);
        self.p.part("the mining");
        self.pass_time();
        self.p.part("the prices");
        if let Some(e) = &mut self.state {
            self.repaint |= self.web.tend(&self.p, now, &mut e.market);
        }
        self.p.part("the payment");
        if let Some(before) = self.pocket.verify(&self.p, now) {
            self.state = Some(*before);
            self.bought = None;
            self.save_at = 0.0;
            self.menu.say(t("The payment did not go through. Nothing changed"), false);
            self.repaint = true;
        }
        self.notify_purchase();
        let interior = self.p.interior_of(who);
        self.p.part("the phone");
        self.tend_phone(who, pos);
        self.tend_lowering(who, pos, interior);
        self.p.part("the texts of the map");
        if self.language.settled() {
            self.map.tend(&self.p, now);
        }
        self.p.part("the prompts");
        if places {
            self.shops.measure(&self.p, now, pos, interior);
            let wanted = if self.idle() && !self.gesture.is_on() { self.prompts_here(pos) } else { Vec::new() };
            self.prompts.sync(&self.p, now, wanted);
        }
        if self.idle() && !self.gesture.is_on() {
            match self.prompts.pressed(&self.p) {
                Some(Target::Shelf(i)) => {
                    self.p.log_line(&format!("shop open: {}; the player {:.1} m from the expected spot", SHOPS[i], distance(pos, self.shops.standing(i))));
                    self.open(Screen::Shop(i as u8), pos);
                }
                Some(Target::Rig(i)) => self.open(Screen::Rig(i), pos),
                Some(Target::Bench(i)) => self.take_card(i, who, pos),
                None => {}
            }
        }
        self.p.part("the gesture");
        if places {
            let near = (0..SHOPS.len()).any(|i| self.props.on_bench(i));
            self.gesture.prepare(&self.p, near);
        }
        if let Some(card) = self.gesture.tend(&self.p, self.now, who, pos, |i| self.shops.bench(i).0, &mut self.props) {
            self.notify_taken(card);
        }
        self.p.part("the props");
        self.pick_up_outsiders(pos, interior);
        if now >= self.props_due {
            self.want_props(pos, interior);
            if !self.look_for_card_models() {
                self.props.tend(&self.p, now, interior, pos);
            }
        }
        self.p.part("the buttons");
        self.handle_input(dt, who, pos, interior);
        self.p.part("the drawing");
        self.draw();
        self.p.part("the save");
        self.save_now();
    }

    /// The first use of a function can be expensive: the first rig in hand froze the game for 20 ms. One goes per
    /// frame, as soon as the save loads, and the log says which one is heavy. The prop is requested outside the map,
    /// and VISE refuses it: nothing is born.
    fn warm_up(&mut self, pos: V3) {
        const OFF_MAP: V3 = [40_000.0, 40_000.0, 0.0];
        let m = mm3_64(SERVER);
        match self.warmed {
            0 => drop(self.p.ground(pos)),
            1 => drop(self.p.interior_at(pos)),
            2 => drop(self.p.model_exists(m)),
            3 => drop(self.p.find_first(m, pos, 1.0)),
            4 => drop(self.p.create(m, OFF_MAP)),
            // Known before any menu opens.
            5 => self.keys.verify(&self.p, self.now),
            _ => return,
        }
        self.warmed += 1;
    }

    /// The cards only become objects if vise-vfs delivered the four models: without it everything else works the same.
    /// One per frame.
    fn look_for_card_models(&mut self) -> bool {
        let (seen, when) = self.in_3d;
        if seen == CARDS.len() || self.now < when || self.warmed < 6 {
            return false;
        }
        if self.p.model_exists(mm3_64(CARDS[seen])) {
            self.in_3d.0 += 1;
            if seen + 1 == CARDS.len() {
                self.p.log_line("3D cards: the game has the four models");
            }
        } else {
            self.in_3d.1 = self.now + 10.0;
            self.p.log_once(0x3D, &format!("3D cards: the game does not have {} yet; they show up with vise-vfs on", CARDS[seen]));
        }
        true
    }

    // Save and time ----------------------------------------------------------------------------------------------------

    fn check_save(&mut self) {
        let mut data = Vec::new();
        let new = self.p.save_read(SAVE_KEY, &mut data);
        let (Save::Empty(generation) | Save::Has(generation) | Save::NotRead(generation)) = new else { return };
        if self.generation == Some(generation) {
            return;
        }
        let has = match new {
            Save::Has(_) => Some(true),
            Save::Empty(_) => {
                // VISE reads the file of the save again for a name it was not asked for before the load, some 10 ms each:
                // never two in the same frame, and the old one only when the new one has nothing.
                let since = self.old_name.filter(|o| o.0 == generation).map(|o| o.1);
                if since.is_none_or(|t| t == self.now) {
                    self.old_name = Some((generation, self.now));
                    return;
                }
                match self.p.save_read(OLD_SAVE_KEY, &mut data) {
                    // It went unanswered: there may be a mining under it, so nothing starts over.
                    Save::Outside => return,
                    Save::NotRead(_) => None,
                    Save::Has(_) => Some(true),
                    Save::Empty(_) => Some(false),
                }
            }
            _ => {
                // Before 1.1.0 VISE only read what was asked for before the load: the next one needs both names.
                self.p.save_read(OLD_SAVE_KEY, &mut Vec::new());
                None
            }
        };
        self.generation = Some(generation);
        // Another game loaded: nothing from before counts anymore.
        self.close();
        self.moving = None;
        self.prompts.forget();
        self.props.want(self.now, Vec::new());
        self.with_props = [false; 4];
        self.with_bench = [false; SHOPS.len()];
        self.gesture.cut();
        self.props_due = self.now + 2.0;
        self.pocket.forget();
        self.forgotten.forget_icons();
        self.bought = None;
        self.clock = None;
        self.saved.clear();
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        self.state = match has {
            Some(true) => match storage::read_from(&data) {
                Some(e) => {
                    self.p.log_line(&format!("save {generation}: {} rigs, {} stored cards, {} satoshis, {} coins", e.rigs.len(), e.stored.len(), e.coins[BTC], e.coins.iter().filter(|c| **c > 0).count()));
                    let on: Vec<&str> = e.rigs.iter().map(|s| LIST[s.coin as usize].ticker).collect();
                    self.p.log_line(&format!("rigs on [{}]; difficulty: {}; cards {:+}%", on.join(", "), difficulties(&e), e.market.cards()));
                    self.saved = String::from_utf8_lossy(&data).into_owned();
                    Some(e)
                }
                None => {
                    // It does not start over what it did not understand.
                    self.p.log_line(&format!("save {generation}: the mining data is no good ({} letters); the mod stays stopped", data.len()));
                    self.p.notify(t("Mining stopped"), t("The mining data of this save is unreadable."), 0);
                    None
                }
            },
            Some(false) => {
                self.p.log_line(&format!("save {generation}: new mining"));
                Some(State::new(seed))
            }
            None => {
                self.p.log_line(&format!("save {generation}: the game loaded before the mod asked for the data; the mod stays stopped"));
                self.p.notify(t("Mining stopped"), t("Load the saved game once more."), 0);
                None
            }
        };
        if let Some(e) = &mut self.state {
            e.bad_luck = self.bad_luck;
        }
    }

    /// The shop's message is one word; what to do with the rig goes in the notice, and only after the game charges.
    fn notify_purchase(&mut self) {
        if self.pocket.is_waiting() {
            return;
        }
        let Some(n) = self.bought.take() else { return };
        self.p.log_line(&format!("rig {n} purchased; notice sent to the phone"));
        let icon = self.icon.map_or(0, |i| i.key_hash);
        self.p.notify("BitVice", &tf!("Rig {n} is yours. Place it at home, in BitVice.", n = n), icon);
    }

    fn save_now(&mut self) {
        if self.now < self.save_at {
            return;
        }
        self.save_at = self.now + 5.0;
        // Another save may have come in since the last look: then what is in hand is not its own.
        self.check_save();
        let (Some(e), Some(g)) = (&self.state, self.generation) else { return };
        let t = storage::write_text(e);
        if t != self.saved && self.p.save_write(SAVE_KEY, g, &t) {
            self.saved = t;
        }
    }

    fn pass_time(&mut self) {
        if !Self::turn(self.now, &mut self.clock_due, 0.5) {
            return;
        }
        let Some(m) = self.p.minutes() else { return };
        let Some(before) = self.clock.replace(m) else { return };
        let passed = (m - before).rem_euclid(1440);
        // More than half a day at once is the clock going back, not a night of sleep.
        if passed == 0 || passed > 720 {
            return;
        }
        let Some(e) = &mut self.state else { return };
        let events = e.skip_ahead(passed);
        self.repaint = true;
        let icon = self.icon.map_or(0, |i| i.key_hash);
        // A whole night can bring many notices: equal ones become one.
        let burned: Vec<(usize, u8)> = events.iter().filter_map(|a| if let Event::CardBurned { rig, model } = a { Some((*rig, *model)) } else { None }).collect();
        match burned[..] {
            [] => {}
            [(i, m)] => self.p.notify(t("Card burned"), &tf!("{rig}: {card}. A shop can repair it.", rig = e.name(i), card = MODELS[m as usize].name), icon),
            _ => self.p.notify(t("Cards burned"), &plural("{n} card. A shop can repair it.|{n} cards. A shop can repair them.", burned.len()), icon),
        }
        // Power that went out and came back in the same time step is no longer news; an outage still going on is.
        for a in &events {
            match *a {
                Event::Blackout { district, hours } if e.blackout_left(district).is_some() => {
                    self.p.log_line(&format!("power outage: {district}, {hours} h"));
                    self.p.notify(t("Power outage"), &tf!("{district} has no power. Back in {hours} h.", district = place(district), hours = hours), icon);
                }
                Event::PowerBack { district } if e.blackout_left(district).is_none() => {
                    self.p.log_line(&format!("power is back: {district}"));
                    if passed < 60 {
                        self.p.notify(t("Power is back"), &tf!("{district} has power again.", district = place(district)), icon);
                    }
                }
                Event::Breaker { rig: i } if e.breaker_tripped(i) => {
                    self.p.log_line(&format!("breaker of rig {} tripped: {:.0} of {:.0} W", i + 1, e.wattage(i), e.limit(i)));
                    self.p.notify(t("Breaker tripped"), &tf!("{rig}: too much load. Remove cards and reset it.", rig = e.name(i)), icon);
                }
                _ => {}
            }
        }
        let ready: Vec<(u8, u8)> = events.iter().filter_map(|a| if let Event::RepairReady { model, shop } = a { Some((*model, *shop)) } else { None }).collect();
        let at_shop = |shop: u8| place(SHOPS[shop as usize % SHOPS.len()]).trim_end_matches('.').to_string();
        match ready[..] {
            [] => {}
            [(m, shop)] => self.p.notify(t("Repair done"), &tf!("{card}: pick it up at {shop}.", card = MODELS[m as usize].name, shop = at_shop(shop)), icon),
            [(_, shop), ..] if ready.iter().all(|p| p.1 == shop) => self.p.notify(t("Repair done"), &lang::fill(&plural("{n} card to pick up at {shop}.|{n} cards to pick up at {shop}.", ready.len()), &[("shop", &at_shop(shop))]), icon),
            _ => self.p.notify(t("Repair done"), &plural("{n} card to pick up at the shops.|{n} cards to pick up at the shops.", ready.len()), icon),
        }
        if let Some(Event::PowerCut) = events.iter().rev().find(|a| matches!(a, Event::PowerCut)) {
            self.p.notify(t("Power cut off"), t("The bill is overdue. Pay it in BitVice."), icon);
        } else if let Some(Event::BillClosed { value, days }) = events.iter().rev().find(|a| matches!(a, Event::BillClosed { .. })) {
            let days = plural("{n} day|{n} days", *days as usize);
            self.p.notify(t("Power bill"), &tf!("{value} to pay. Power cut in {days}.", value = dollars(*value), days = days), icon);
        }
        if events.contains(&Event::Difficulty) {
            self.p.log_line(&format!("difficulty of the day: {}; cards {:+}%", difficulties(e), e.market.cards()));
        }
        if let Some(Event::Block { rig, coin, parts }) = events.iter().find(|a| matches!(a, Event::Block { .. })) {
            // The first of each coin.
            self.p.log_once(0x420 + *coin as u64, &format!("first block of {}: {} from rig {}", LIST[*coin as usize].name, amount(*coin as usize, *parts), rig + 1));
            if let (Some(a), false) = (self.app, self.on_phone()) {
                self.p.app_dot(a, true);
            }
        }
    }

    // Open and close ---------------------------------------------------------------------------------------------------

    fn open(&mut self, t: Screen, pos: V3) {
        self.keys.verify(&self.p, self.now);
        self.menu.open(t);
        self.menu.here = Some(district(pos[0], pos[1]));
        self.opened_where = pos;
        self.start_screen();
    }

    fn start_screen(&mut self) {
        self.keys.restart();
        self.display.clear_all();
        self.repaint = true;
        self.balance_due = 0.0;
        self.is_releasing = false;
        self.is_full = !self.on_phone();
        self.prompts.remove_all(&self.p);
        if let Some(t) = self.p.resolution() {
            self.screen_size = t;
        }
    }

    fn close(&mut self) {
        if !self.idle() {
            self.is_releasing = true;
        }
        self.menu.close();
        self.splash = None;
        self.moving = None;
        if let Some(mut a) = self.lowering.take() {
            a.release(&self.p);
        }
        self.display.clear_all();
        self.drop_phone();
        self.spots_due = 0.0;
    }

    /// The phone belongs to the game again: its screen, the glass and, as soon as the player lets go of the key, the
    /// button presses.
    fn drop_phone(&mut self) {
        if !std::mem::take(&mut self.phone) {
            return;
        }
        self.glass.close(&self.p);
        if let Some(a) = self.app {
            self.p.app_on_screen(a, false);
        }
        self.locks.presses_held(&self.p);
        self.p.log_line(&format!("BitVice closed: {} Back from the player, {} taken from the phone by VISE", self.back_presses.0, self.locks.backs));
        self.locks.release_soon(self.now);
    }

    /// The player is not playing: loading screen, main menu.
    fn drop_everything(&mut self) {
        if !self.idle() {
            self.close();
        }
        self.is_releasing = false;
        self.clock = None;
        self.leave_icon();
    }

    /// The phone's Accept belongs to the game again.
    fn leave_icon(&mut self) {
        self.home.look(&self.p, None, 0);
        self.locks.watch_icon(&self.p, false);
    }

    // The world --------------------------------------------------------------------------------------------------------

    fn prompts_here(&self, pos: V3) -> Vec<Wanted> {
        let mut v = Vec::new();
        for i in 0..SHOPS.len() {
            let spot = self.shops.shelf(i);
            if distance(spot, pos) < PROMPT {
                v.push(Wanted { target: Target::Shelf(i), pos: spot, text: t("GRAPHICS CARDS").into() });
            }
        }
        for (i, b) in self.state.iter().flat_map(|e| e.benches.iter().enumerate()) {
            // Only with the card in sight, and within reach of the hand.
            let ([x, y, z], _) = self.shops.bench(i);
            if let Some(card) = b.card.filter(|_| self.props.on_bench(i) && distance([x, y, z], pos) < AT_HAND) {
                v.push(Wanted { target: Target::Bench(i), pos: [x, y, z + 0.12], text: MODELS[card.model as usize].name.into() });
            }
        }
        for (i, s) in self.state.iter().flat_map(|e| e.rigs.iter().enumerate()) {
            if let Some(l) = s.spot.filter(|l| until(*l, pos) < PROMPT) {
                let text = if s.name.is_empty() { tf!("MINING RIG {n}", n = i + 1) } else { s.name.to_uppercase() };
                v.push(Wanted { target: Target::Rig(i), pos: of_button(s, l), text });
            }
        }
        v
    }

    /// The icon of each rig on the minimap, only with the player in a home or garage. The rig in hand stays without
    /// one until it has a place.
    fn tend_icons(&mut self, who: Id, pos: V3) {
        if self.icon.is_none() {
            return;
        }
        self.icons.prepare(&self.p, self.now);
        let placed = |e: &State| e.rigs.iter().enumerate().filter_map(|(i, s)| Some((i, s.spot.filter(|l| until(*l, pos) < ON_MAP)?))).collect::<Vec<_>>();
        let mut wanted = self.state.as_ref().map_or(Vec::new(), placed);
        if !wanted.is_empty() && Interior::read_from(&self.p, self.p.interior_of(who)).is_some_and(|i| i.of_player().is_some()) {
            self.home_until = self.now + DELAY;
        }
        let in_hand = self.moving.as_ref().map(|m| m.rig);
        wanted.retain(|(i, _)| self.now < self.home_until && in_hand != Some(*i));
        let wanted: Vec<(usize, V3)> = wanted.into_iter().map(|(i, l)| (i, [l.x, l.y, l.z + MIDDLE])).collect();
        self.icons.sync(&self.p, self.now, &wanted);
    }

    /// The card at the back of a shop goes to the stored ones. What the game makes of the robbery is up to the game.
    fn take_card(&mut self, shop: usize, who: Id, pos: V3) {
        let Some(e) = &mut self.state else { return };
        let Some(there) = e.benches[shop].card else { return };
        let taken = e.take_from_bench(shop).is_some();
        self.save_at = 0.0;
        self.p.log_line(&format!("card at the back of {}: {}", SHOPS[shop], if taken { "taken" } else { "left there, with no room" }));
        self.spots_due = 0.0;
        if !taken {
            self.p.notify(MODELS[there.model as usize].name, t("No room to store more cards"), self.icon.map_or(0, |i| i.key_hash));
        } else if !self.gesture.start(&self.p, self.now, who, pos, shop, there, self.shops.bench(shop).0) {
            self.notify_taken(there);
        }
    }

    fn notify_taken(&mut self, card: Card) {
        self.p.notify(MODELS[card.model as usize].name, t("Stored with your other cards."), self.icon.map_or(0, |i| i.key_hash));
        self.spots_due = 0.0;
    }

    fn want_props(&mut self, pos: V3, interior: i32) {
        let Some(e) = &self.state else { return };
        let mut wanted = Vec::new();
        for (i, s) in e.rigs.iter().enumerate() {
            let moved = self.moving.as_ref().filter(|m| m.rig == i).map(|m| m.spot);
            let Some(l) = moved.or(s.spot) else {
                self.with_props[i] = false;
                continue;
            };
            self.with_props[i] = until(l, pos) < if self.with_props[i] { PROPS_LEAVE } else { PROPS_COME };
            if self.with_props[i] {
                wanted.extend(of_rig(i, s, l));
                // In hand the rig moves every frame, one prop at a time: the cards would be left behind in the air.
                if moved.is_none() && self.in_3d.0 == CARDS.len() {
                    wanted.extend(card_props(i, s, l));
                }
            }
        }
        for (i, b) in e.benches.iter().enumerate() {
            let reach = if self.with_bench[i] { BENCH_LEAVES } else { BENCH_COMES };
            self.with_bench[i] = interior != 0 && self.in_3d.0 == CARDS.len() && distance(self.shops.bench(i).0, pos) < reach;
            if self.with_bench[i] {
                wanted.extend(on_bench(i, self.gesture.on_the_table(i).or(b.card), &self.shops));
            }
        }
        if !wanted.is_empty() || !self.props.is_blank() {
            self.props.want(self.now, wanted);
        }
    }

    fn tend_phone(&mut self, who: Id, pos: V3) {
        if self.icon.is_none() && Self::turn(self.now, &mut self.phone_due, 1.0) {
            let t = app_icon();
            self.icon = self.p.image("bitvice_app", t.w, t.h, &t.px);
        }
        let Some(icon) = self.icon else { return };
        if self.app.is_none() {
            if !Self::turn(self.now, &mut self.phone_due, 1.0) {
                return;
            }
            self.app = self.p.app("bitvice", "BitVice", icon.key_hash);
            if self.app.is_some() {
                self.p.log_line("BitVice app on the phone");
            }
        }
        let Some(a) = self.app else { return };
        let at_home = (self.idle() && !self.is_releasing && (self.p.phone_open() || self.forgotten.is_on())).then(|| {
            let part = self.p.part("the buttons");
            let down = self.keys.down(&self.p, self.now);
            self.p.part(part);
            down
        });
        self.forgotten.tend(&self.p, self.now, who, at_home, self.on_phone(), a);
        let is_open = self.p.phone_open() || self.forgotten.is_on();
        let is_free = self.lowering.is_none() && self.moving.is_none();
        self.reopening.tend(&self.p, &mut self.keys, self.now, who, is_open, is_free);
        if !is_open {
            if self.on_phone() {
                // Close to a Back press, it means its lock did not hold the phone.
                let (n, at) = self.back_presses;
                let back = if n > 0 { format!("{:.2} s after the last Back", self.now - at) } else { "without any Back".into() };
                self.p.log_line(&format!("the phone closed with BitVice open at {:?}, {back}", self.menu.screen()));
                self.close();
                self.locks.release(&self.p);
            }
            self.leave_icon();
            return;
        }
        let was_highlighted = self.home.is_ours();
        // With the home screen lost, what VISE said last is old.
        let screen = self.p.home_screen().filter(|_| !self.forgotten.is_on());
        let is_highlighted = self.home.look(&self.p, screen.as_ref(), a) || self.forgotten.on_ours(a);
        if is_highlighted && !was_highlighted {
            self.keys.verify(&self.p, self.now);
        }
        // Asking uses up the request: one that arrives with something else open is not left for later.
        let mut opened_by = self.p.app_opened(a).then_some("VISE");
        if self.locks.watch_icon(&self.p, is_highlighted && self.idle()) {
            opened_by = Some("the icon");
        }
        if let Some(down) = at_home {
            if self.home.is_pressed(down) && opened_by.is_none() && in_hand(&self.p, who) {
                opened_by = Some("the key, with the icon forgotten by VISE");
            }
        }
        if self.forgotten.is_pressed() {
            opened_by = opened_by.or(Some("the key, with the home screen lost by VISE"));
        }
        if let Some(way) = opened_by.filter(|_| self.idle()) {
            self.home.did_open();
            self.p.app_dot(a, false);
            // It has nowhere to be on, for VISE.
            if !self.forgotten.is_on() {
                self.p.app_on_screen(a, true);
            }
            self.phone = true;
            self.back_presses = (0, self.now);
            self.locks.hold(&self.p);
            self.locks.forget_presses(&self.p);
            self.glass.open(&self.p, self.now, who, pos);
            self.open(Screen::Phone, pos);
            self.splash = Some((self.now, None));
            let [open, back, reminders] = self.locks.held().map(|t| if t { "locked" } else { "free" });
            self.p.log_line(&format!("BitVice open, by {way}; VISE's fixed place {:?}; on the phone, open {open}, back {back} and reminders {reminders}", self.p.phone_glass()));
        }
        if self.on_phone() {
            self.glass.tend(&self.p, self.now, who, pos);
        }
    }

    /// "Place here": the phone goes away first, because placing the rig disables the controls that would put it away.
    fn tend_lowering(&mut self, who: Id, pos: V3, interior: i32) {
        let back = self.keys.of_player(Key::Back);
        let Some(a) = &mut self.lowering else { return };
        if !a.update(&self.p, self.now, who, back) {
            return;
        }
        let i = a.rig;
        self.lowering = None;
        self.locks.release(&self.p);
        if self.house_of(interior).is_some() {
            self.start_moving(i, who, pos, interior);
        }
    }

    // Where a rig can be -----------------------------------------------------------------------------------------------

    /// Which home or garage this interior is. If it is none, the log says which one it was.
    fn house_of(&self, interior: i32) -> Option<&'static str> {
        let i = Interior::read_from(&self.p, interior);
        let which = i.and_then(|i| i.of_player());
        if which.is_none() {
            self.p.log_line(&match i {
                Some(Interior { name, pos: [x, y, z] }) => format!("place refused for the rig: interior {interior}, {name:016X} at {x:.1}, {y:.1}, {z:.1}, is neither home nor garage"),
                None => format!("place refused for the rig: interior {interior} has no record"),
            });
        }
        which
    }

    /// A rig placed where it cannot be goes back to its box, with the cards inside, when the player gets close and the
    /// game says where it is.
    fn pick_up_outsiders(&mut self, pos: V3, interior: i32) {
        if !self.idle() || !Self::turn(self.now, &mut self.pick_up_due, 1.0) {
            return;
        }
        let Some(e) = &mut self.state else { return };
        let valid = |interior: i32| Interior::read_from(&self.p, interior).map(|i| (i, i.of_player().is_some()));
        for i in 0..e.rigs.len() {
            let call = e.name(i);
            let s = &mut e.rigs[i];
            let Some(l) = s.spot.filter(|l| until(*l, pos) < PICK_UP) else { continue };
            // Next to the player, in a home that counts: that is where it was placed. It is also when the property
            // becomes known.
            if let Some((from_here, true)) = valid(interior).filter(|_| until(l, pos) < CANCEL) {
                if s.property != from_here.property() {
                    s.property = from_here.property();
                    let (property, district) = e.rigs[i].pos().unwrap_or_default();
                    self.p.log_line(&format!("rig {} is at: {property} · {district}", i + 1));
                }
                continue;
            }
            let mut its_interior = self.p.interior_at([l.x, l.y, l.z + MIDDLE]);
            if its_interior == 0 && until(l, pos) < 3.0 && self.p.interior_at(pos) == 0 {
                // The game does not answer by place here: next to the player, the interior is the player's.
                its_interior = interior;
            }
            let Some((Interior { name, pos: [x, y, z] }, false)) = valid(its_interior) else { continue };
            (s.spot, s.on, s.tripped) = (None, false, false);
            self.p.log_line(&format!("rig {} taken back: interior {its_interior}, {name:016X} at {x:.1}, {y:.1}, {z:.1}, is neither home nor garage", i + 1));
            self.p.notify("BitVice", &tf!("{rig} is back in its box. Homes and garages only.", rig = call), self.icon.map_or(0, |i| i.key_hash));
            self.save_at = 0.0;
        }
    }

    // The player at the controls ---------------------------------------------------------------------------------------

    fn handle_input(&mut self, dt: f32, who: Id, pos: V3, interior: i32) {
        if self.lowering.is_some() {
            return;
        }
        let with_menu = self.menu.screen().is_some();
        if !with_menu && self.moving.is_none() && !self.is_releasing {
            return;
        }
        let on_phone = self.on_phone();
        let is_writing = matches!(self.menu.screen(), Some(Screen::PhoneName(_)));
        if is_writing && self.keys.typing.is_none() {
            self.typing = Typing::default();
        }
        self.keys.typing = is_writing.then_some(self.typing.is_typing);
        // Before the mod disables them: a disabled action no longer says that its button is down.
        let mut presses = self.keys.update(&self.p, self.now);
        for a in DISABLE {
            // On the phone, its own button still works, except where it may be a letter of the name.
            if !on_phone || is_writing || a != PHONE {
                self.p.disable_control(a);
            }
        }
        if is_writing {
            LETTERS.iter().for_each(|a| self.p.disable_control(*a));
        }
        if on_phone || self.p.phone_open() || self.forgotten.is_on() {
            // Also behind a window of the mod, and until the keys are let go of: the highlight of the home screen stays.
            ARROWS.iter().for_each(|a| self.p.disable_control(*a));
        }
        if self.is_full {
            // Under the menu the game goes on listening: the E of the next tab also opened the shop's own shelf, and the
            // Left Ctrl of Back made the player crouch.
            self.p.block_prompts();
            menu_actions().for_each(|a| self.p.only_for(a));
        }
        if self.is_releasing {
            if self.keys.any_down() {
                self.let_go_at = self.now + if self.is_full { LET_GO } else { 0.0 };
            }
            self.is_releasing = self.now < self.let_go_at;
            return;
        }
        if on_phone {
            for (t, did_hear) in self.locks.presses_held(&self.p) {
                if did_hear && self.keys.missed(t, self.now) {
                    self.p.log_once(30 + t as u64, &format!("pad: {t:?} heard only by the phone"));
                    presses[t as usize] = true;
                }
            }
        }
        let hints = self.keys.hints();
        if hints != self.hints {
            self.hints = hints;
            self.repaint = true;
        }
        if self.moving.is_some() {
            self.nudge_rig(presses, pos);
            return;
        }
        if !on_phone && distance(pos, self.opened_where) > RELEASED {
            self.close();
            return;
        }
        if on_phone && self.keys.just_pressed(Key::Extra, self.now) {
            self.glass.switch_to(&self.p, self.now);
        }
        if Self::turn(self.now, &mut self.balance_due, 1.0) {
            let s = self.pocket.balances(&self.p, self.now);
            self.repaint |= s != self.balances;
            (self.balances, self.menu.balances) = (s, s);
        }
        self.repaint |= self.menu.update(dt);
        if is_writing {
            // An arrow takes the player out of typing: Space presses the highlighted key again.
            if [Key::Up, Key::Down, Key::Left, Key::Right].iter().any(|t| presses[*t as usize]) {
                self.typing.is_typing = false;
            }
            for c in self.typing.update(&self.p, self.now) {
                self.menu.type_text(c);
                self.repaint = true;
            }
        }
        const BUTTONS: [(Key, Button); 8] = [
            (Key::Up, Button::Up),
            (Key::Down, Button::Down),
            (Key::Left, Button::Left),
            (Key::Right, Button::Right),
            (Key::TabLeft, Button::TabLeft),
            (Key::TabRight, Button::TabRight),
            (Key::Back, Button::Back),
            (Key::Accept, Button::Accept),
        ];
        // With the symbol on the glass, only Back: nobody picks what they cannot see yet.
        let is_opening = self.is_opening();
        let Some((_, b)) = BUTTONS.iter().find(|(t, b)| presses[*t as usize] && (!is_opening || *b == Button::Back)) else { return };
        if on_phone && *b == Button::Back {
            self.back_presses = (self.back_presses.0 + 1, self.now);
        }
        let Some(e) = &mut self.state else { return };
        let before = e.clone();
        let mut pocket = Opened { p: &self.p, pocket: &mut self.pocket, now: self.now, before: &before };
        let request = self.menu.press(*b, e, &mut pocket);
        let changed = *e != before;
        self.repaint = true;
        if changed {
            self.save_at = 0.0;
            self.balance_due = 0.0;
            if e.rigs.len() > before.rigs.len() {
                self.bought = Some(e.rigs.len());
            }
            for (i, s) in e.rigs.iter().enumerate().filter(|(i, s)| before.rigs.get(*i).is_some_and(|b| b.coin != s.coin)) {
                self.p.log_line(&format!("rig {} now mines {}: {} a day for each 100 MH/s", i + 1, LIST[s.coin as usize].name, dollars(e.income_per_day(s.coin as usize, 100.0) as i64)));
            }
        }
        match request {
            Some(Request::Close) => {
                // Back already left the last screen, and close() no longer sees that there was one.
                self.is_releasing = self.is_full;
                self.close();
            }
            Some(Request::Place(_) | Request::Move(_)) if self.house_of(interior).is_none() => self.menu.say(t(HOME_ONLY), false),
            Some(Request::Place(i) | Request::Move(i)) if self.p.phone_open() || self.forgotten.is_on() => {
                self.close();
                // Back has to reach the phone; the Accept the player is still holding must not.
                self.locks.release_back(&self.p);
                self.lowering = Some(Lowering::new(i, self.now, self.forgotten.is_on()));
            }
            Some(Request::Place(i) | Request::Move(i)) => self.start_moving(i, who, pos, interior),
            Some(Request::Rebuild(_)) if self.menu.screen().is_none() => self.close(),
            Some(Request::Rebuild(_)) | None => {}
        }
    }

    fn start_moving(&mut self, i: usize, who: Id, pos: V3, interior: i32) {
        let Some(rigs) = self.state.as_ref().map(|e| &e.rigs) else { return };
        let Some(before) = rigs.get(i).map(|s| s.spot) else { return };
        let front = self.p.heading(who).unwrap_or(0.0);
        // It only works as a fence if the game answers right for the very place where the player is.
        let here = self.p.interior_at(pos);
        let fence = (here == interior).then_some(interior);
        if fence.is_none() {
            self.p.log_line(&format!("move: the game says interior {here} at the player's place, who is in {interior}; the fence stays at {REACH} m"));
        }
        let spot = before.unwrap_or_else(|| {
            let (s, c) = front.sin_cos();
            // Next to the one already there: a prop is found by its model and place, and two at the same point get
            // mixed up.
            let is_free = |v: &(f32, f32)| rigs.iter().filter_map(|e| e.spot).all(|l| (l.x - v.0).hypot(l.y - v.1) > 0.7);
            // On this side of the wall.
            let inside = |v: &(f32, f32)| fence.is_none_or(|i| self.p.interior_at([v.0, v.1, pos[2] - 1.0 + MIDDLE]) == i);
            let at = |(long, side): (f32, f32)| (pos[0] - s * long + c * side, pos[1] + c * long + s * side);
            let points = [(1.3, 0.0), (1.3, 0.9), (1.3, -0.9), (1.3, 1.8), (0.7, 0.0), (0.7, 0.9), (0.7, -0.9), (0.0, 0.0)].map(at);
            let (x, y) = points.into_iter().find(|v| is_free(v) && inside(v)).or_else(|| points.into_iter().find(inside)).unwrap_or(points[0]);
            // The floor near the feet; a piece of furniture or the floor above are no good.
            let feet = pos[2] - 1.0;
            let z = self.p.ground([x, y, pos[2]]).filter(|z| (z - feet).abs() < 0.6).unwrap_or(feet);
            Spot { x, y, z, heading: front }
        });
        self.close();
        self.moving = Some(Move { rig: i, spot, first_time_ever: before.is_none(), front, fence });
        self.start_screen();
        // The props start in the next frame.
        self.props_due = self.props_due.max(self.now + 0.01);
        self.p.log_line(&format!("placing rig {} at {:.2}, {:.2}, {:.2}, rotation {:.0}", i + 1, spot.x, spot.y, spot.z, spot.heading.to_degrees()));
    }

    fn nudge_rig(&mut self, a: [bool; COUNT], pos: V3) {
        let Some(m) = &mut self.moving else { return };
        let elapsed_since = |t: Key| a[t as usize] as i32 as f32;
        let (s, c) = m.front.sin_cos();
        let (side, long) = (0.05 * (elapsed_since(Key::Right) - elapsed_since(Key::Left)), 0.05 * (elapsed_since(Key::Up) - elapsed_since(Key::Down)));
        let new = Spot {
            x: m.spot.x + side * c - long * s,
            y: m.spot.y + side * s + long * c,
            z: m.spot.z + 0.02 * (elapsed_since(Key::TabRight) - elapsed_since(Key::TabLeft)),
            heading: (m.spot.heading + 5f32.to_radians() * (elapsed_since(Key::Alt) - elapsed_since(Key::Extra))).rem_euclid(TAU),
        };
        // Close to the player and in the same home: the rig cannot be pushed outside without seeing it.
        let near = until(new, pos) <= REACH || until(new, pos) < until(m.spot, pos);
        let drift = (new.x, new.y, new.z) != (m.spot.x, m.spot.y, m.spot.z);
        let inside = !drift || m.fence.is_none_or(|i| self.p.interior_at([new.x, new.y, new.z + MIDDLE]) == i);
        if near && inside {
            m.spot = new;
        }
        let (i, spot, first_time_ever) = (m.rig, m.spot, m.first_time_ever);
        if a[Key::Accept as usize] {
            if let Some(s) = self.state.as_mut().and_then(|e| e.rigs.get_mut(i)) {
                s.spot = Some(spot);
                // Which property it is, `take_back_outsiders` says in one second.
                s.property = 0;
                s.on |= first_time_ever;
            }
            self.save_at = 0.0;
            self.p.log_line(&format!("rig {} placed at {:.2}, {:.2}, {:.2}, rotation {:.0}", i + 1, spot.x, spot.y, spot.z, spot.heading.to_degrees()));
            self.close();
        } else if a[Key::Back as usize] || until(spot, pos) > CANCEL {
            self.p.log_line(&format!("rig {}: move canceled", i + 1));
            self.close();
        }
    }

    // The screen -------------------------------------------------------------------------------------------------------

    /// The symbol stays a moment and gives way to the app. If it does not show, the app does not wait forever.
    fn advance_splash(&mut self) {
        let Some((did_open, last_seen)) = self.splash else { return };
        // Without the phone in hand there is still nowhere to see the symbol.
        if self.glass.is_waiting() {
            return;
        }
        let last_seen = last_seen.or((self.display.is_showing() && self.glass.in_sight()).then_some(self.now));
        self.splash = Some((did_open, last_seen));
        if last_seen.map_or(self.now - did_open >= NO_SYMBOL, |v| self.now - v >= SYMBOL) {
            self.splash = None;
            self.repaint = true;
            let took_long = last_seen.map_or("did not show".into(), |v| format!("on the glass in {:.2} s", v - did_open));
            self.p.log_once(7, &format!("opening: symbol {took_long}; app painted from {:.2} s on", self.now - did_open));
        }
    }

    fn draw(&mut self) {
        self.display.update(&self.p, self.now);
        self.advance_splash();
        let screen = self.menu.screen();
        if screen.is_none() && self.moving.is_none() {
            return;
        }
        let (w, h) = self.screen_size;
        if self.repaint && self.display.is_free() {
            self.repaint = false;
            let scene = match (&self.state, screen) {
                (_, Some(_)) if self.splash.is_some() => Scene::Splash,
                (Some(e), Some(_)) => Scene::Menu { menu: self.menu.clone(), state: Box::new(e.clone()), balances: self.balances },
                _ => Scene::Move,
            };
            self.display.ask(scene, self.hints, Viewport { w, h });
        }
        let on_phone = self.on_phone();
        if on_phone && self.glass.is_waiting() {
            return;
        }
        let before = self.p.sprites.get();
        // Order 5 stays above everything of the game; 4 is the default, and the only one that reaches the screen of an
        // object. The phone layers come in fractions of the glass; the others, in screen pixels.
        if let Some(screen) = self.glass.panel().filter(|_| on_phone) {
            self.p.draw_order(4);
            self.p.draw_on_screen(screen);
            self.display.show(&self.p, [0.0, 0.0, 1.0, 1.0]);
            self.p.draw_on_screen(0);
        } else {
            self.p.draw_order(5);
            self.display.show(&self.p, if on_phone { self.p.phone_glass() } else { [0.0, 0.0, 1.0 / w, 1.0 / h] });
            self.p.draw_order(4);
        }
        if on_phone {
            self.glass.did_draw(&self.p, self.now, self.p.sprites.get() - before);
        }
    }

    fn report(&mut self) {
        if self.now < self.report_due {
            return;
        }
        self.report_due = self.now + 60.0;
        let (total, peak, n) = std::mem::take(&mut self.cost);
        let v = &mut self.display;
        let mining = self.state.as_ref().map_or(0, |e| (0..e.rigs.len()).filter(|i| e.status(*i) == Status::Mining).count());
        self.p.log_line(&format!(
            "cost: average {:.3} ms, peak {peak:.2} ms in {n} frames; {} sprites; {} paintings, the worst {:.1} ms outside the game; {} images delivered, the worst {:.2} ms; {} props, {mining} mining",
            total / n.max(1) as f64, self.p.sprites.take(), v.paintings, v.worst_painting, v.deliveries, v.worst_delivery, self.props.ready()
        ));
        (v.paintings, v.deliveries, v.worst_painting, v.worst_delivery) = (0, 0, 0.0, 0.0);
    }

    /// The mod is leaving and lets go of everything it held. Outside the tick VISE no longer lets us call the game:
    /// only its own functions work.
    pub fn shut_down(&mut self, in_tick: bool) {
        if let Some(mut a) = self.lowering.take() {
            a.release(&self.p);
        }
        if in_tick {
            self.gesture.drop_card(&self.p);
            self.prompts.remove_all(&self.p);
            self.icons.remove_every(&self.p);
            self.glass.release(&self.p);
        }
        self.drop_phone();
        self.locks.release(&self.p);
        self.map.release(&self.p);
        self.display.close();
        self.p.log_line("left");
    }
}
