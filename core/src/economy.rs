//! The mining math: cards, rigs, heat, power, exchange rate and bitcoin. Time is the game clock, in minutes.

use crate::districts::district;
use crate::lang::{n, place, t};
use crate::market::{mined, Market, BTC, COINS, LIST};
use crate::power::{grid, Grid, AVERAGE};
use crate::tf;

pub const SLOTS: usize = 6;
pub const MAX_RIGS: usize = 4;
pub const MAX_STORED: usize = 48;
pub const MAX_REPAIRS: usize = 24;
/// The electronics shops, each with a workbench at the back.
pub const BENCHES: usize = 4;
pub const DAY_MINUTES: i64 = 1440;
/// One bitcoin is a hundred million satoshis. Every coin is counted in parts this small, so that no cent gets lost.
pub const SAT: u64 = 100_000_000;
/// What 1 MH/s mines in one ordinary game day, at the average price of the week, whatever the coin. As in real life,
/// the coins get harder to mine when they are worth more: a card pays for itself in the same time at any price.
const DOLLARS_PER_MH_DAY: f64 = 12.0;
/// What it costs to keep 1 kW on for a whole day in a district with average power.
const DOLLARS_PER_KW_DAY: f64 = 480.0;
/// With three overdue bills the power is cut.
pub const DAYS_UNTIL_CUT: u8 = 3;
/// The exchange keeps 1% of every purchase and every sale.
const FEE: f64 = 0.01;
/// Rigs closer to each other than this many meters are in the same property and share the breaker.
const PROPERTY: f32 = 40.0;
/// The chance of a new, cool card burning in a whole day of work in a district with average power.
const BURN_PER_DAY: f64 = 0.004;
/// The chance of burning a card when resetting the breaker: with the load at the limit, and when forcing it above the
/// limit.
const BURN_ON_RESET: [f64; 2] = [0.04, 0.3];

pub struct Model {
    pub name: &'static str,
    pub price: i64,
    pub mh: f64,
    pub watts: f64,
    pub fans: u8,
    pub color: (u8, u8, u8),
    pub about: &'static str,
}

pub const MODELS: [Model; 4] = [
    Model { name: "Gecko 4G", price: 600, mh: 30.0, watts: 120.0, fans: 1, color: (98, 190, 120), about: n("Used by an internet cafe. Cheap and cool.") },
    Model { name: "Gecko 8G", price: 1_500, mh: 70.0, watts: 200.0, fans: 2, color: (77, 175, 214), about: n("The best value for money.") },
    Model { name: "Marlin 16G", price: 3_500, mh: 160.0, watts: 320.0, fans: 2, color: (240, 160, 70), about: n("Mines well, but needs cooling.") },
    Model { name: "Marlin Ti 24G", price: 8_000, mh: 340.0, watts: 450.0, fans: 3, color: (253, 138, 180), about: n("The strongest. Runs very hot.") },
];

/// Price of the 1st, 2nd, 3rd and 4th rig.
pub const RIG_PRICES: [i64; MAX_RIGS] = [5_000, 12_000, 25_000, 50_000];
/// Price of cooling levels 2 and 3.
pub const COOLING_PRICES: [i64; 2] = [2_500, 7_500];
/// How many watts each level handles before the rig goes above 75 °C.
pub const COOLING_WATTS: [f64; 3] = [900.0, 1_800.0, 3_200.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub model: u8,
    /// From 1 (new) to 0 (burned).
    pub state: f32,
}

impl Card {
    pub fn new(model: u8) -> Self {
        Card { model, state: 1.0 }
    }
    pub fn record(&self) -> &'static Model {
        &MODELS[self.model as usize % MODELS.len()]
    }
    /// Below half, the card loses power along with its condition; at zero it stops.
    pub fn strength(&self) -> f64 {
        if self.state <= 0.0 { 0.0 } else { (0.5 + self.state as f64).min(1.0) }
    }
    pub fn burned(&self) -> bool {
        self.state <= 0.0
    }
    /// Already losing power, or stopped.
    pub fn bad(&self) -> bool {
        self.state < 0.5
    }
    /// How many game hours it stays at the shop.
    pub fn repair_hours(&self) -> i64 {
        if self.burned() { 24 } else { 2 + (6.0 * (1.0 - self.state)).ceil() as i64 }
    }
}

/// The workbench at the back of a shop: the card on it or, after someone took it, how long until another arrives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bench {
    pub card: Option<Card>,
    pub minutes: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// In radians.
    pub heading: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rig {
    pub slots: [Option<Card>; SLOTS],
    pub on: bool,
    /// 1 to 3.
    pub cooling: u8,
    pub temperature: f32,
    /// The coin it mines, as a number in `LIST`, and the parts of it in the block being mined.
    pub coin: u8,
    pub block: f64,
    /// Where it is on the map; without a spot, it is boxed.
    pub spot: Option<Spot>,
    /// The name the player gave it. When empty, "Rig 1" is used.
    pub name: String,
    /// The property it is in, as an index into `PROPERTIES`; 0 until the game says which.
    pub property: u8,
    /// The breaker tripped while this rig was on it. It counts for every rig in the property: see
    /// `State::breaker_tripped`.
    pub tripped: bool,
}

/// The properties a rig can be placed in. The index goes into the save: new names only at the end.
pub const PROPERTIES: [&str; 18] = [
    "", n("Garage"), n("Apartment"), n("House"), "10th Ave Apartment", "9th Ave House", "Belville House", "Lake Bonner House", "Salton House",
    "Hamlet Cottage", "Lake Tallaloko Cabin", "Watson Lake House", "Kelly County House", "Southside House", "Capri", "Star Island",
    "Leaf Links", "Vespucci",
];

/// How many letters fit in a rig's name.
pub const NAME_MAX: usize = 18;

/// What a rig without a name is called.
pub fn default_name(i: usize) -> String {
    tf!("Rig {n}", n = i + 1)
}

/// The letters a name can have: every font of the mod draws them.
pub fn name_letter(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || " -.#'&!+ąćęłńśźżĄĆĘŁŃŚŹŻœŒ".contains(c)
        || (('À'..='ÿ').contains(&c) && !"×÷".contains(c))
        || (('А'..='я').contains(&c) || "Ёё".contains(c))
}

impl Default for Rig {
    fn default() -> Self {
        Rig { slots: [None; SLOTS], on: false, cooling: 1, temperature: AMBIENT, coin: BTC as u8, block: 0.0, spot: None, name: String::new(), property: 0, tripped: false }
    }
}

pub const AMBIENT: f32 = 28.0;

impl Rig {
    /// The property, if known yet, and the district.
    pub fn pos(&self) -> Option<(&'static str, &'static str)> {
        self.spot.map(|l| (PROPERTIES.get(self.property as usize).copied().unwrap_or(""), district(l.x, l.y)))
    }
    /// The power of the district it is in; boxed, it counts as average.
    pub fn grid(&self) -> &'static Grid {
        self.spot.map_or(&AVERAGE, |l| grid(district(l.x, l.y)))
    }
    pub fn cards(&self) -> usize {
        self.slots.iter().flatten().count()
    }
    /// What the working cards use, which is also the heat they make.
    pub fn watts(&self) -> f64 {
        self.slots.iter().flatten().filter(|p| !p.burned()).map(|p| p.record().watts).fold(0.0, |a, w| a + w)
    }
    /// What it draws from the outlet: too hot, up to a quarter more.
    pub fn consumption(&self) -> f64 {
        self.watts() * (1.0 + 0.25 * too_hot(self.temperature))
    }
    /// Where the temperature is heading with everything on.
    pub fn target_temperature(&self) -> f32 {
        let slack = COOLING_WATTS[(self.cooling.clamp(1, 3) - 1) as usize];
        (AMBIENT as f64 + 47.0 * self.watts() / slack).min(110.0) as f32
    }
    /// Up to 75 °C the yield is full; from there it drops to half at 100 °C.
    pub fn yield_factor(temperature: f32) -> f64 {
        1.0 - 0.5 * too_hot(temperature)
    }
    pub fn mh_full(&self) -> f64 {
        self.slots.iter().flatten().map(|p| p.record().mh * p.strength()).sum()
    }
    /// What it is mining now.
    pub fn mh(&self) -> f64 {
        self.mh_full() * Self::yield_factor(self.temperature)
    }
    pub fn power_per_day(&self) -> f64 {
        self.consumption() / 1000.0 * DOLLARS_PER_KW_DAY * self.grid().price
    }
    pub fn progress(&self) -> f64 {
        (self.block / LIST[self.coin as usize].block as f64).clamp(0.0, 1.0)
    }
}

/// From 0, up to 75 °C, to 1, at 100 °C.
fn too_hot(temperature: f32) -> f64 {
    ((temperature as f64 - 75.0) / 25.0).clamp(0.0, 1.0)
}

/// A district without power, and how many minutes until it is back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outage {
    pub district: &'static str,
    pub minutes: i64,
}

/// A card left at a shop, already paid for. At zero minutes it is ready.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepairJob {
    pub model: u8,
    pub shop: u8,
    pub minutes: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    Boxed,
    NoCard,
    Off,
    NoPower,
    Blackout,
    Breaker,
    Mining,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Status::Boxed => t("Boxed"),
            Status::NoCard => t("No cards"),
            Status::Off => t("Off"),
            Status::NoPower => t("Power cut off"),
            Status::Blackout => t("Power outage"),
            Status::Breaker => t("Breaker tripped"),
            Status::Mining => t("Mining"),
        }
    }
    /// It stopped because there is no power, not because the player wanted to.
    pub fn trouble(self) -> bool {
        matches!(self, Status::NoPower | Status::Blackout | Status::Breaker)
    }
}

/// What happened while time went by, to be shown as a notification.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Each closed block goes into the BitVice wallet.
    Block { rig: usize, coin: u8, parts: u64 },
    /// A new day: the coins got easier or harder to mine.
    Difficulty,
    CardBurned { rig: usize, model: u8 },
    BillClosed { value: i64, days: u8 },
    PowerCut,
    Blackout { district: &'static str, hours: i64 },
    PowerBack { district: &'static str },
    Breaker { rig: usize },
    RepairReady { model: u8, shop: u8 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub rigs: Vec<Rig>,
    pub stored: Vec<Card>,
    /// What the player has of each coin, and what was paid for it. What was mined cost nothing.
    pub coins: [u64; COINS],
    pub paid: [f64; COINS],
    /// All the bitcoin ever mined and everything ever received from sales.
    pub sat_total: u64,
    pub sold: i64,
    pub open_bill: f64,
    pub overdue_bill: i64,
    pub days_overdue: u8,
    /// Minutes since the last bill was closed.
    pub bill_minutes: i64,
    pub market: Market,
    /// Minutes since the last whole hour.
    pub hour_minutes: i64,
    /// Whole hours since the difficulty last changed.
    pub day_hours: u8,
    pub rng: u64,
    /// The districts without power right now, and the cards left at the shops.
    pub outages: Vec<Outage>,
    pub repairs: Vec<RepairJob>,
    pub benches: [Bench; BENCHES],
    /// How often random trouble happens: 1 in the game. It does not go into the save; tests about something else set
    /// it to 0.
    pub bad_luck: f64,
}

/// The next number between 0 and 1. xorshift64*: enough for prices and bad luck, and it fits in the save.
fn draw(rng: &mut u64) -> f64 {
    *rng ^= *rng >> 12;
    *rng ^= *rng << 25;
    *rng ^= *rng >> 27;
    (rng.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
}

/// The luck of one bench, apart from the rest: what lies there does not change the prices or the outages to come.
fn bench_luck(rng: u64, shop: usize) -> u64 {
    let mut own = (rng ^ (shop as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)) | 1;
    draw(&mut own);
    own
}

/// What a customer left to be looked at: used, and rarely one of the best.
fn bench_card(luck: &mut u64) -> Card {
    let (which, worn) = (draw(luck), draw(luck));
    let model = [0.45, 0.75, 0.93].iter().filter(|limit| which >= **limit).count() as u8;
    Card { model, state: (0.6 + 0.39 * worn) as f32 }
}

impl State {
    pub fn new(seed: u64) -> Self {
        let mut e = State {
            rigs: Vec::new(),
            stored: Vec::new(),
            coins: [0; COINS],
            paid: [0.0; COINS],
            sat_total: 0,
            sold: 0,
            open_bill: 0.0,
            overdue_bill: 0,
            days_overdue: 0,
            bill_minutes: 0,
            market: Market::default(),
            hour_minutes: 0,
            day_hours: 0,
            rng: seed | 1,
            outages: Vec::new(),
            repairs: Vec::new(),
            benches: std::array::from_fn(|i| Bench { card: Some(bench_card(&mut bench_luck(seed, i))), minutes: 0 }),
            bad_luck: 1.0,
        };
        // A week of prices, so that the chart does not start empty.
        for _ in 0..7 * 24 {
            e.market_step();
        }
        e.draw_difficulty();
        e
    }

    /// Where the difficulty of each coin would be after a week, so that they do not all start alike.
    pub fn draw_difficulty(&mut self) {
        (0..7).for_each(|_| self.difficulty_step());
    }

    /// What the rig is called.
    pub fn name(&self, i: usize) -> String {
        self.rigs.get(i).map(|s| s.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| default_name(i))
    }

    /// The property and the district of a rig. A property whose name already includes the district goes alone.
    pub fn local(&self, i: usize) -> String {
        match self.rigs.get(i).and_then(Rig::pos) {
            None => String::new(),
            Some(("", district)) => place(district),
            Some((property, district)) if property.contains(district) => property.into(),
            Some((property, district)) => format!("{} · {}", t(property), place(district)),
        }
    }

    fn chance(&mut self) -> f64 {
        draw(&mut self.rng)
    }

    fn market_step(&mut self) {
        let rng = &mut self.rng;
        self.market.hour(|| draw(rng));
    }

    fn difficulty_step(&mut self) {
        let rng = &mut self.rng;
        self.market.day(|| draw(rng));
    }

    pub fn no_power(&self) -> bool {
        self.days_overdue >= DAYS_UNTIL_CUT
    }

    /// The outage that hits this rig.
    pub fn outage(&self, i: usize) -> Option<Outage> {
        // There is almost never one, and finding the district walks the whole map.
        if self.outages.is_empty() {
            return None;
        }
        let l = self.rigs[i].spot?;
        self.blackout_left(district(l.x, l.y))
    }
    pub fn blackout_left(&self, district: &str) -> Option<Outage> {
        self.outages.iter().find(|q| q.district == district).copied()
    }

    /// The rigs in the same property, this one included: each close to the next, like a chain.
    pub fn of_property(&self, i: usize) -> Vec<usize> {
        let mut v = vec![i];
        let mut n = 0;
        while let Some(a) = v.get(n).and_then(|j| self.rigs[*j].spot) {
            let near = |b: Spot| (a.x - b.x).hypot(a.y - b.y).hypot(a.z - b.z) < PROPERTY;
            v.extend((0..self.rigs.len()).filter(|j| !v.contains(j) && self.rigs[*j].spot.is_some_and(near)).collect::<Vec<_>>());
            n += 1;
        }
        v.sort();
        v
    }
    /// What everything switched on in the property draws, with the breaker up or not.
    pub fn wattage(&self, i: usize) -> f64 {
        self.of_property(i).into_iter().map(|j| &self.rigs[j]).filter(|s| s.on && s.spot.is_some()).map(Rig::consumption).fold(0.0, |a, w| a + w)
    }
    /// How much the property can take. On the border of two districts the first rig's counts.
    pub fn limit(&self, i: usize) -> f64 {
        self.rigs[self.of_property(i)[0]].grid().limit
    }
    pub fn breaker_tripped(&self, i: usize) -> bool {
        self.rigs.iter().any(|s| s.tripped) && self.of_property(i).into_iter().any(|j| self.rigs[j].tripped)
    }

    /// Resets the property's breaker. Says whether it held, and which card burned in the surge, if any.
    pub fn reset_breaker(&mut self, i: usize) -> (bool, Option<u8>) {
        let (together, too_much) = (self.of_property(i), self.wattage(i) > self.limit(i));
        let risk = BURN_ON_RESET[too_much as usize] * if too_much { 1.0 } else { self.rigs[i].grid().risk };
        let alive: Vec<(usize, usize)> = together.iter().filter(|j| self.rigs[**j].on)
            .flat_map(|j| (0..SLOTS).map(|v| (*j, v)))
            .filter(|(j, v)| self.rigs[*j].slots[*v].is_some_and(|p| !p.burned()))
            .collect();
        let (draw_lot, which) = (self.chance(), self.chance());
        let mut has_burned = None;
        if let Some((j, v)) = alive.get((which * alive.len() as f64) as usize).filter(|_| draw_lot < risk * self.bad_luck) {
            if let Some(p) = &mut self.rigs[*j].slots[*v] {
                p.state = 0.0;
                has_burned = Some(p.model);
            }
        }
        if !too_much {
            together.into_iter().for_each(|j| self.rigs[j].tripped = false);
        }
        (!too_much, has_burned)
    }

    /// How many cards can be collected at this shop now, and how many minutes until the next of the others.
    pub fn in_shop(&self, shop: u8) -> (usize, Option<i64>) {
        let from_here = || self.repairs.iter().filter(move |c| c.shop == shop);
        (from_here().filter(|c| c.minutes == 0).count(), from_here().filter(|c| c.minutes > 0).map(|c| c.minutes).min())
    }
    /// The ready ones at this shop go back to the player while there is room. Returns how many.
    pub fn collect_ready(&mut self, shop: u8) -> usize {
        let before = self.stored.len();
        let stored = &mut self.stored;
        self.repairs.retain(|c| {
            let comes = c.shop == shop && c.minutes == 0 && stored.len() < MAX_STORED;
            if comes {
                stored.push(Card::new(c.model));
            }
            !comes
        });
        self.stored.len() - before
    }

    /// The player takes the card on the bench of this shop, if there is one and room for it.
    pub fn take_from_bench(&mut self, shop: usize) -> Option<Card> {
        if self.stored.len() >= MAX_STORED {
            return None;
        }
        let card = self.benches.get_mut(shop)?.card.take()?;
        // From three to almost six days until someone leaves another.
        self.benches[shop].minutes = ((3.0 + 2.9 * draw(&mut bench_luck(self.rng, shop))) * DAY_MINUTES as f64) as i64;
        self.stored.push(card);
        Some(card)
    }

    pub fn status(&self, i: usize) -> Status {
        let e = &self.rigs[i];
        if e.spot.is_none() {
            Status::Boxed
        } else if self.no_power() {
            Status::NoPower
        } else if self.outage(i).is_some() {
            Status::Blackout
        } else if self.breaker_tripped(i) {
            Status::Breaker
        } else if !e.on {
            Status::Off
        } else if e.watts() <= 0.0 {
            Status::NoCard
        } else {
            Status::Mining
        }
    }

    /// Moves the clock forward. Returns what happened.
    pub fn skip_ahead(&mut self, minutes: i64) -> Vec<Event> {
        let mut events = Vec::new();
        // Ten minutes at a time, so that temperature and wear follow a whole night of sleep.
        let mut left_over = minutes.max(0);
        while left_over > 0 {
            let step = left_over.min(10);
            left_over -= step;
            self.step(step, &mut events);
        }
        events
    }

    fn step(&mut self, minutes: i64, events: &mut Vec<Event>) {
        let day = minutes as f64 / DAY_MINUTES as f64;
        self.outages.retain_mut(|q| {
            q.minutes -= minutes;
            if q.minutes <= 0 {
                events.push(Event::PowerBack { district: q.district });
            }
            q.minutes > 0
        });
        for c in self.repairs.iter_mut().filter(|c| c.minutes > 0) {
            c.minutes = (c.minutes - minutes).max(0);
            if c.minutes == 0 {
                events.push(Event::RepairReady { model: c.model, shop: c.shop });
            }
        }
        for (i, b) in self.benches.iter_mut().enumerate().filter(|(_, b)| b.card.is_none()) {
            b.minutes = (b.minutes - minutes).max(0);
            if b.minutes == 0 {
                b.card = Some(bench_card(&mut bench_luck(self.rng, i)));
            }
        }
        for i in 0..self.rigs.len() {
            if self.status(i) == Status::Mining && self.wattage(i) > self.limit(i) {
                self.of_property(i).into_iter().for_each(|j| self.rigs[j].tripped = true);
                events.push(Event::Breaker { rig: i });
            }
        }
        for i in 0..self.rigs.len() {
            let mines = self.status(i) == Status::Mining;
            let coin = self.rigs[i].coin as usize;
            let per_mh = self.parts_per_mh_day(coin);
            let e = &mut self.rigs[i];
            let target = if mines { e.target_temperature() } else { AMBIENT };
            e.temperature += (target - e.temperature) * (1.0 - (-(minutes as f32) / 20.0).exp());
            if !mines {
                continue;
            }
            e.block += e.mh() * per_mh * day;
            self.open_bill += e.power_per_day() * day;
            // Cool, a card lasts about 33 days; at 100 °C, about 8.
            let wear = 0.03 * (1.0 + 3.0 * too_hot(e.temperature)) * day;
            for p in e.slots.iter_mut().flatten() {
                if p.state > 0.0 {
                    p.state = (p.state - wear as f32).max(0.0);
                    if p.state <= 0.0 {
                        events.push(Event::CardBurned { rig: i, model: p.model });
                    }
                }
            }
            let size = LIST[coin].block as f64;
            if e.block >= size {
                let blocks = (e.block / size).floor();
                e.block -= blocks * size;
                let parts = (blocks * size) as u64;
                self.coins[coin] = self.coins[coin].saturating_add(parts);
                if coin == BTC {
                    self.sat_total += parts;
                }
                events.push(Event::Block { rig: i, coin: coin as u8, parts });
            }
        }
        self.hour_minutes += minutes;
        while self.hour_minutes >= 60 {
            self.hour_minutes -= 60;
            self.market_step();
            self.trouble_step(events);
            self.day_hours += 1;
            if self.day_hours >= 24 {
                self.day_hours = 0;
                self.difficulty_step();
                events.push(Event::Difficulty);
            }
        }
        self.bill_minutes += minutes;
        while self.bill_minutes >= DAY_MINUTES {
            self.bill_minutes -= DAY_MINUTES;
            self.close_bill(events);
        }
    }

    /// Once an hour, like the prices: sleeping gives the same as staying awake.
    fn trouble_step(&mut self, events: &mut Vec<Event>) {
        let mut seen = Vec::new();
        for i in 0..self.rigs.len() {
            let Some((_, district)) = self.rigs[i].pos() else { continue };
            let grid = grid(district);
            if !seen.contains(&district) {
                seen.push(district);
                let (drops, lasts) = (self.chance(), self.chance());
                if drops < grid.outages / 24.0 * self.bad_luck && self.blackout_left(district).is_none() {
                    let hours = (grid.hours.0 + (grid.hours.1 - grid.hours.0) * lasts).round() as i64;
                    self.outages.push(Outage { district, minutes: hours * 60 });
                    events.push(Event::Blackout { district, hours });
                }
            }
            if self.status(i) != Status::Mining {
                continue;
            }
            let heat = 1.0 + 5.0 * too_hot(self.rigs[i].temperature);
            for v in 0..SLOTS {
                let Some(p) = self.rigs[i].slots[v].filter(|p| !p.burned()) else { continue };
                let old_state = 1.0 + 3.0 * (1.0 - p.state as f64);
                if self.chance() < BURN_PER_DAY / 24.0 * old_state * heat * grid.risk * self.bad_luck {
                    self.rigs[i].slots[v] = Some(Card { state: 0.0, ..p });
                    events.push(Event::CardBurned { rig: i, model: p.model });
                }
            }
        }
    }

    fn close_bill(&mut self, events: &mut Vec<Event>) {
        let value = self.open_bill.round() as i64;
        self.open_bill = 0.0;
        self.overdue_bill += value;
        if self.overdue_bill <= 0 {
            self.days_overdue = 0;
            return;
        }
        let before = self.no_power();
        self.days_overdue = self.days_overdue.saturating_add(1).min(99);
        if self.no_power() {
            if !before {
                events.push(Event::PowerCut);
            }
        } else {
            events.push(Event::BillClosed { value: self.overdue_bill, days: DAYS_UNTIL_CUT - self.days_overdue });
        }
    }

    /// Everything owed right now: what is overdue and what was already used today.
    pub fn bill(&self) -> i64 {
        self.overdue_bill + self.open_bill.ceil() as i64
    }

    pub fn bill_paid(&mut self) {
        self.overdue_bill = 0;
        self.open_bill = 0.0;
        self.days_overdue = 0;
        self.bill_minutes = 0;
    }

    pub fn price(&self, coin: usize) -> f64 {
        self.market.quotes[coin].price()
    }

    pub fn in_dollars(&self, coin: usize, parts: u64) -> f64 {
        parts as f64 / SAT as f64 * self.price(coin)
    }

    /// The parts of the coin this percentage of the balance is. All of it is all of it, to the last part.
    pub fn portion(&self, coin: usize, percent: u8) -> u64 {
        if percent >= 100 { self.coins[coin] } else { (self.coins[coin] as u128 * percent as u128 / 100) as u64 }
    }

    /// What comes in when this is sold, after the fee.
    pub fn sale_value(&self, coin: usize, parts: u64) -> i64 {
        (self.in_dollars(coin, parts) * (1.0 - FEE)).floor() as i64
    }

    /// How much of the coin this money buys, after the fee.
    pub fn bought_with(&self, coin: usize, dollars: i64) -> u64 {
        (dollars.max(0) as f64 * (1.0 - FEE) / self.price(coin) * SAT as f64).floor() as u64
    }

    pub fn buy(&mut self, coin: usize, dollars: i64) {
        self.coins[coin] = self.coins[coin].saturating_add(self.bought_with(coin, dollars));
        self.paid[coin] += dollars as f64;
    }

    pub fn sell(&mut self, coin: usize, parts: u64) {
        self.sold += self.sale_value(coin, parts);
        let left = self.coins[coin].saturating_sub(parts);
        // What was paid leaves in the same proportion as the coins.
        self.paid[coin] = if left == 0 { 0.0 } else { self.paid[coin] * (left as f64 / self.coins[coin] as f64) };
        self.coins[coin] = left;
    }

    /// How much more, or less, the balance is worth than what was paid for it.
    pub fn profit(&self, coin: usize) -> f64 {
        self.in_dollars(coin, self.coins[coin]) - self.paid[coin]
    }

    /// What all the coins are worth, now and at the prices of a day ago.
    pub fn total(&self) -> (f64, f64) {
        let all = |price: fn(&crate::market::Quote) -> f64| (0..COINS).map(|c| self.coins[c] as f64 / SAT as f64 * price(&self.market.quotes[c])).sum();
        (all(|q| q.price()), all(|q| q.yesterday()))
    }

    /// The coin with the most money in it; bitcoin, with nothing in any.
    pub fn main_coin(&self) -> usize {
        (0..COINS).rev().max_by(|a, b| self.in_dollars(*a, self.coins[*a]).total_cmp(&self.in_dollars(*b, self.coins[*b]))).unwrap_or(BTC)
    }

    /// How many parts of the coin 1 MH/s mines in a day.
    fn parts_per_mh_day(&self, coin: usize) -> f64 {
        let q = &self.market.quotes[coin];
        DOLLARS_PER_MH_DAY / (q.average * q.difficulty) * SAT as f64
    }

    /// The rig starts to mine this coin. Changing loses the block it was in; choosing the same one changes nothing.
    pub fn mine(&mut self, i: usize, coin: u8) -> bool {
        let new = self.rigs[i].coin != coin;
        if new {
            (self.rigs[i].coin, self.rigs[i].block) = (coin, 0.0);
        }
        new
    }

    /// The coin that pays the most to whoever mines it now.
    pub fn best_coin(&self) -> usize {
        mined().max_by(|a, b| self.income_per_day(*a, 1.0).total_cmp(&self.income_per_day(*b, 1.0))).unwrap_or(BTC)
    }

    /// What the shop asks for a new card today.
    pub fn card_price(&self, model: u8) -> i64 {
        MODELS[model as usize].price * (100 + self.market.cards()) / 100
    }

    /// What the shop charges to make the card like new.
    pub fn repair_price(&self, card: &Card) -> i64 {
        let price = self.card_price(card.model);
        if card.burned() { (price * 55 + 99) / 100 } else { (price as f64 * 0.4 * (1.0 - card.state as f64)).ceil() as i64 }
    }

    /// What the shop pays for the card.
    pub fn resale(&self, card: &Card) -> i64 {
        (self.card_price(card.model) as f64 * 0.5 * (0.2 + 0.8 * card.state as f64)).floor() as i64
    }

    pub fn power_per_day(&self) -> f64 {
        (0..self.rigs.len()).filter(|&i| self.status(i) == Status::Mining).map(|i| self.rigs[i].power_per_day()).sum()
    }

    /// Gross income in dollars per day for this hash rate on this coin, at the current price.
    pub fn income_per_day(&self, coin: usize, mh: f64) -> f64 {
        mh * self.parts_per_mh_day(coin) / SAT as f64 * self.price(coin)
    }

    /// The same for all the rigs at work, each on its coin.
    pub fn income(&self) -> f64 {
        (0..self.rigs.len()).filter(|&i| self.status(i) == Status::Mining).map(|i| self.income_per_day(self.rigs[i].coin as usize, self.rigs[i].mh())).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // One place in each kind of district: Midtown, Starfish Island and Hamlet.
    const MEDIUM: Spot = Spot { x: -671.9, y: 1379.4, z: 2.0, heading: 0.0 };
    const RICH_AREA: Spot = Spot { x: 595.0, y: 379.0, ..MEDIUM };
    const POOR: Spot = Spot { x: -2962.0, y: -3442.0, ..MEDIUM };

    fn with_rig(cards: &[u8]) -> State {
        let mut e = State { bad_luck: 0.0, ..State::new(7) };
        e.market.quotes.iter_mut().for_each(|q| q.difficulty = 1.0);
        let mut s = Rig { on: true, spot: Some(MEDIUM), ..Default::default() };
        for (i, &m) in cards.iter().enumerate() {
            s.slots[i] = Some(Card::new(m));
        }
        e.rigs.push(s);
        e
    }

    #[test]
    fn one_day_yields_what_was_agreed() {
        let mut e = with_rig(&[0]);
        e.skip_ahead(DAY_MINUTES);
        let total = (e.coins[BTC] as f64 + e.rigs[0].block) / SAT as f64 * e.market.quotes[BTC].average;
        assert!((total - 360.0).abs() < 1.0, "30 MH/s yield $360 per day at the average price, got {total}");
        assert_eq!(e.overdue_bill, 58, "120 W cost $57.60 per day");
    }

    #[test]
    fn every_card_pays_off_within_four_days() {
        for (i, m) in MODELS.iter().enumerate() {
            let e = with_rig(&[i as u8]);
            let cleaned = m.mh * DOLLARS_PER_MH_DAY - e.rigs[0].power_per_day();
            let days = m.price as f64 / cleaned;
            assert!((1.5..4.0).contains(&days), "{} pays off in {days:.1} days", m.name);
        }
    }

    #[test]
    fn sleeping_gives_the_same_as_staying_awake() {
        let (mut a, mut b) = (with_rig(&[3, 3, 3]), with_rig(&[3, 3, 3]));
        a.skip_ahead(480);
        for _ in 0..480 {
            b.skip_ahead(1);
        }
        let (x, y) = (a.coins[BTC] as f64 + a.rigs[0].block, b.coins[BTC] as f64 + b.rigs[0].block);
        assert!((x - y).abs() / y < 0.03, "{x} e {y}");
    }

    #[test]
    fn off_boxed_or_empty_neither_mines_nor_spends() {
        let mut e = with_rig(&[1]);
        e.rigs[0].on = false;
        assert_eq!(e.status(0), Status::Off);
        e.skip_ahead(DAY_MINUTES);
        assert_eq!((e.coins[BTC], e.bill()), (0, 0));
        e.rigs[0].on = true;
        e.rigs[0].spot = None;
        assert_eq!(e.status(0), Status::Boxed);
        e.rigs[0].spot = Some(Spot::default());
        e.rigs[0].slots = [None; SLOTS];
        assert_eq!(e.status(0), Status::NoCard);
        // The sum of nothing is a plain zero: the screens would show "-0 W".
        assert_eq!((format!("{:.0}", e.rigs[0].watts()), format!("{:.0}", e.wattage(0))), ("0".into(), "0".into()));
        e.skip_ahead(DAY_MINUTES);
        assert_eq!((e.coins[BTC], e.bill()), (0, 0));
    }

    #[test]
    fn three_unpaid_days_cut_the_power_and_paying_restores_it() {
        let mut e = with_rig(&[1]);
        let mut events = e.skip_ahead(DAY_MINUTES * 2);
        assert_eq!(e.days_overdue, 2);
        assert!(!e.no_power());
        events.extend(e.skip_ahead(DAY_MINUTES));
        assert!(e.no_power());
        assert_eq!(events.iter().filter(|a| **a == Event::PowerCut).count(), 1);
        assert_eq!(e.status(0), Status::NoPower);
        let (sat, bill) = (e.coins[BTC], e.bill());
        let after = e.skip_ahead(DAY_MINUTES * 5);
        assert_eq!((e.coins[BTC], e.bill()), (sat, bill), "cut off, it neither mines nor spends");
        assert!(!after.contains(&Event::PowerCut), "notifies about the cut only once");
        e.bill_paid();
        assert_eq!(e.status(0), Status::Mining);
        assert_eq!(e.bill(), 0);
    }

    #[test]
    fn who_spends_nothing_owes_nothing() {
        let mut e = State::new(3);
        assert!(e.skip_ahead(DAY_MINUTES * 10).iter().all(|a| *a == Event::Difficulty));
        assert_eq!(e.days_overdue, 0);
    }

    #[test]
    fn heat_cuts_the_yield_and_cooling_fixes_it() {
        let mut e = with_rig(&[3; 6]);
        // Only a rich district keeps six of these on.
        e.rigs[0].spot = Some(RICH_AREA);
        assert!(!e.skip_ahead(10).contains(&Event::Breaker { rig: 0 }));
        e.skip_ahead(230);
        assert!(e.rigs[0].temperature > 95.0 || e.breaker_tripped(0));
        e.rigs[0].tripped = false;
        e.rigs[0].temperature = 100.0;
        assert!(Rig::yield_factor(e.rigs[0].temperature) < 0.6);
        e.rigs[0].cooling = 3;
        e.skip_ahead(240);
        assert!(e.rigs[0].temperature < 75.0, "{}", e.rigs[0].temperature);
        assert_eq!(Rig::yield_factor(e.rigs[0].temperature), 1.0);
    }

    #[test]
    fn a_worn_card_loses_power_burns_and_notifies() {
        let mut p = Card { model: 0, state: 0.6 };
        assert_eq!(p.strength(), 1.0);
        p.state = 0.25;
        assert_eq!(p.strength(), 0.75);
        let mut e = with_rig(&[0]);
        e.rigs[0].slots[0].as_mut().unwrap().state = 0.01;
        let events = e.skip_ahead(DAY_MINUTES);
        assert!(events.contains(&Event::CardBurned { rig: 0, model: 0 }));
        assert_eq!(e.rigs[0].watts(), 0.0);
        assert_eq!(e.status(0), Status::NoCard);
    }

    #[test]
    fn the_breaker_adds_up_the_property_and_only_resets_by_hand() {
        // Four of the strongest, 1800 W, fit in an average district; one more does not.
        let mut e = with_rig(&[3; 4]);
        e.rigs[0].cooling = 3;
        assert!(!e.skip_ahead(600).iter().any(|a| matches!(a, Event::Breaker { .. })));
        // The second is in the same property; the third, in another one of the same district.
        for x in [1.5, 90.0] {
            let mut s = with_rig(&[3]).rigs.remove(0);
            s.spot = Some(Spot { x: MEDIUM.x + x, ..MEDIUM });
            e.rigs.push(s);
        }
        assert_eq!((e.of_property(0), e.of_property(1), e.of_property(2)), (vec![0, 1], vec![0, 1], vec![2]));
        assert!(e.wattage(1) > e.limit(1) && e.wattage(2) < e.limit(2));
        let events = e.skip_ahead(30);
        assert_eq!(events.iter().filter(|a| matches!(a, Event::Breaker { .. })).count(), 1, "notifies only once");
        assert_eq!([0, 1, 2].map(|i| e.status(i)), [Status::Breaker, Status::Breaker, Status::Mining]);
        e.skip_ahead(DAY_MINUTES);
        assert!(e.breaker_tripped(0), "does not come back by itself");
        // With the same load it is no use; without the second rig it comes back.
        assert_eq!((e.reset_breaker(0), e.status(0)), ((false, None), Status::Breaker));
        e.rigs[1].on = false;
        assert_eq!((e.reset_breaker(1), e.status(0), e.status(1)), ((true, None), Status::Mining, Status::Off));
    }

    #[test]
    fn a_hot_rig_draws_more_and_can_trip_the_breaker_alone() {
        // 1920 W fit in an average district when cool. With stock cooling it goes above 75 °C and the load goes above
        // the limit.
        let mut e = with_rig(&[2; 6]);
        assert!(e.wattage(0) < e.limit(0));
        assert!(e.skip_ahead(120).contains(&Event::Breaker { rig: 0 }));
        let mut e = with_rig(&[2; 6]);
        e.rigs[0].cooling = 3;
        assert!(!e.skip_ahead(DAY_MINUTES).contains(&Event::Breaker { rig: 0 }));
    }

    #[test]
    fn forcing_an_overload_burns_far_more_than_a_proper_reset() {
        let count_of = |cards: &[u8]| {
            (0..2_000).filter(|n| {
                let mut e = with_rig(cards);
                (e.bad_luck, e.rng, e.rigs[0].tripped) = (1.0, n * 7919 + 1, true);
                let (came_back, has_burned) = e.reset_breaker(0);
                assert_eq!(came_back, cards.len() < 5);
                assert_eq!(e.rigs[0].slots.iter().flatten().filter(|p| p.burned()).count(), has_burned.is_some() as usize);
                has_burned.is_some()
            }).count()
        };
        let (correct, too_much) = (count_of(&[3; 4]), count_of(&[3; 5]));
        assert!((30..150).contains(&correct) && (450..750).contains(&too_much), "{correct} and {too_much} in 2000");
        // Without a working card there is nothing to burn.
        let mut e = with_rig(&[]);
        assert_eq!(e.reset_breaker(0), (true, None));
    }

    /// Ten game years in a district: outages per day, share of the time without power and how many times the normal
    /// burn rate.
    fn ten_years(spot: Spot, luck: u64) -> (f64, f64, f64) {
        const DAYS: i64 = 3_650;
        let mut e = with_rig(&[1, 1]);
        (e.bad_luck, e.rigs[0].spot, e.rng) = (1.0, Some(spot), luck);
        let (mut tripped, mut stopped, mut has_burned) = (0, 0, 0);
        for _ in 0..DAYS * 24 {
            for a in e.skip_ahead(60) {
                match a {
                    Event::Blackout { hours, .. } => {
                        tripped += 1;
                        assert!((1..=6).contains(&hours));
                    }
                    Event::CardBurned { .. } => has_burned += 1,
                    _ => {}
                }
            }
            stopped += (e.status(0) == Status::Blackout) as i64;
            e.bill_paid();
            // Always new: what is counted here is the sudden burn.
            e.rigs[0].slots.iter_mut().flatten().for_each(|p| p.state = 1.0);
        }
        (tripped as f64 / DAYS as f64, stopped as f64 / (DAYS * 24) as f64, has_burned as f64 / DAYS as f64 / 0.008)
    }

    #[test]
    fn trouble_comes_in_measure_and_worse_in_poor_areas() {
        let cases = [(RICH_AREA, "good", 0.1, 0.01, 0.6), (MEDIUM, "average", 0.3, 0.05, 1.0), (POOR, "weak", 0.6, 0.13, 1.6)];
        // In one life of ten years a card burns some thirty times, and luck alone changes that by half: four are added.
        let succeeded = std::thread::scope(|s| {
            let lives = cases.map(|c| [11, 22, 33, 44].map(|luck| s.spawn(move || ten_years(c.0, luck))));
            lives.map(|four| four.map(|t| t.join().unwrap()).iter().fold((0.0, 0.0, 0.0), |a, v| (a.0 + v.0 / 4.0, a.1 + v.1 / 4.0, a.2 + v.2 / 4.0)))
        });
        for ((spot, name, outages, blackout, burns), (day, part, thousandths)) in cases.into_iter().zip(succeeded) {
            assert_eq!(Rig { spot: Some(spot), ..Default::default() }.grid().name, name);
            assert!((day / outages - 1.0).abs() < 0.2, "{name}: {day} outages per day");
            assert!((blackout / 3.0..blackout).contains(&part), "{name}: {part} of the time without power");
            assert!((thousandths / burns - 1.0).abs() < 0.4, "{name}: {thousandths} times the normal burn rate");
        }
        assert!(succeeded[0].1 < succeeded[1].1 && succeeded[1].1 < succeeded[2].1);
    }

    #[test]
    fn a_blackout_hits_the_whole_district_and_ends_by_itself() {
        let mut e = with_rig(&[1]);
        e.rigs.push(Rig { spot: Some(RICH_AREA), ..e.rigs[0].clone() });
        e.outages = vec![Outage { district: "Crosstown", minutes: 120 }];
        assert_eq!([e.status(0), e.status(1)], [Status::Blackout, Status::Mining]);
        assert!(e.skip_ahead(110).is_empty());
        assert_eq!((e.rigs[0].block, e.outage(0).unwrap().minutes), (0.0, 10));
        assert_eq!(e.skip_ahead(20), vec![Event::PowerBack { district: "Crosstown" }]);
        assert!(e.status(0) == Status::Mining && e.rigs[0].block > 0.0);
    }

    #[test]
    fn sleeping_gives_the_same_trouble_as_staying_awake() {
        let mut e = with_rig(&[1, 1, 2]);
        (e.bad_luck, e.rigs[0].spot) = (1.0, Some(POOR));
        let mut b = e.clone();
        let mut asleep = Vec::new();
        (0..60).for_each(|_| asleep.extend(e.skip_ahead(480)));
        let awake = b.skip_ahead(60 * 480);
        let only = |v: Vec<Event>| v.into_iter().filter(|a| matches!(a, Event::Blackout { .. })).count();
        let (x, y) = (only(asleep), only(awake));
        assert!(x > 3 && x == y, "{x} e {y}");
    }

    #[test]
    fn a_card_taken_from_the_bench_is_yours_and_another_comes_days_later() {
        let mut e = State { bad_luck: 0.0, ..State::new(7) };
        let there = e.benches[2].card.expect("every shop starts with a card on the bench");
        assert_eq!((e.take_from_bench(2), e.stored.clone()), (Some(there), vec![there]));
        assert_eq!((e.take_from_bench(2), e.stored.len()), (None, 1), "it can only be taken once");
        assert!(e.benches[0].card.is_some(), "the other shops keep theirs");
        e.skip_ahead(3 * DAY_MINUTES - 10);
        assert_eq!(e.benches[2].card, None, "not before three days");
        e.skip_ahead(3 * DAY_MINUTES + 10);
        assert!(e.benches[2].card.is_some(), "after six days at the latest");
    }

    #[test]
    fn with_no_room_the_card_stays_on_the_bench() {
        let mut e = State { bad_luck: 0.0, ..State::new(7) };
        e.stored = vec![Card::new(0); MAX_STORED];
        let there = e.benches[1];
        assert_eq!((e.take_from_bench(1), e.benches[1], e.stored.len()), (None, there, MAX_STORED));
    }

    /// A robbery pays, but it does not replace the shop: most of the cards are the cheap ones, and none is new.
    #[test]
    fn the_cards_on_the_benches_are_used_and_mostly_cheap() {
        let mut count = [0; MODELS.len()];
        for seed in 1..=1_000 {
            for b in State::new(seed).benches {
                let c = b.card.unwrap();
                assert!((0.6..1.0).contains(&c.state), "{c:?}");
                count[c.model as usize] += 1;
            }
        }
        assert!(count.is_sorted_by(|a, b| a > b), "{count:?}");
        assert!((150..450).contains(&count[3]), "the best one is rare: {count:?}");
    }

    #[test]
    fn repairs_take_time_and_are_collected_at_the_same_shop() {
        assert_eq!([1.0, 0.5, 0.01, 0.0].map(|state| Card { model: 0, state }.repair_hours()), [2, 5, 8, 24]);
        let mut e = State::new(3);
        e.repairs = vec![RepairJob { model: 1, shop: 2, minutes: 90 }, RepairJob { model: 3, shop: 0, minutes: 500 }];
        assert_eq!((e.in_shop(2), e.in_shop(1), e.collect_ready(2)), ((0, Some(90)), (0, None), 0));
        assert_eq!(e.skip_ahead(90), vec![Event::RepairReady { model: 1, shop: 2 }]);
        assert_eq!((e.in_shop(2), e.collect_ready(0), e.collect_ready(2)), ((1, None), 0, 1));
        assert_eq!((&e.stored, e.repairs.len()), (&vec![Card::new(1)], 1));
        // Without room, the card waits at the shop.
        e.skip_ahead(600);
        e.stored = vec![Card::new(0); MAX_STORED];
        assert_eq!((e.collect_ready(0), e.repairs.len()), (0, 1));
    }

    #[test]
    fn power_cost_depends_on_the_district() {
        let mut e = with_rig(&[0]);
        let mut at = |spot| {
            e.rigs[0].spot = spot;
            (e.rigs[0].power_per_day() * 100.0).round()
        };
        assert_eq!([at(None), at(Some(MEDIUM)), at(Some(RICH_AREA)), at(Some(POOR))], [5_760.0, 5_760.0, 7_200.0, 4_032.0]);
    }

    #[test]
    fn repair_and_resale_never_turn_a_profit() {
        for m in 0..MODELS.len() as u8 {
            for i in 0..=100 {
                let p = Card { model: m, state: i as f32 / 100.0 };
                let new = Card::new(m);
                for e in [with_cards_at(-20), with_cards_at(0), with_cards_at(20)] {
                    assert!(e.repair_price(&p) >= 0 && e.resale(&p) > 0 && e.resale(&p) < e.card_price(m));
                    assert!(e.resale(&new) - e.resale(&p) <= e.repair_price(&p), "repairing to resell would turn a profit: {p:?}");
                }
            }
            // Bought on the cheapest day and sold on the most expensive one.
            assert!(with_cards_at(20).resale(&Card::new(m)) < with_cards_at(-20).card_price(m));
        }
    }

    /// A market where graphics cards cost this much more or less.
    fn with_cards_at(percent: i64) -> State {
        let mut e = State::new(1);
        e.market.quotes.iter_mut().for_each(|q| q.real = q.average * [0.8, 1.0, 1.2][(percent.signum() + 1) as usize]);
        assert_eq!(e.market.cards(), percent);
        e
    }

    #[test]
    fn card_prices_follow_the_market_in_whole_dollars() {
        assert_eq!([-20, 0, 20].map(|p| with_cards_at(p).card_price(0)), [480, 600, 720]);
        assert_eq!([-20, 0, 20].map(|p| with_cards_at(p).repair_price(&Card { model: 3, state: 0.0 })), [3_520, 4_400, 5_280]);
        assert_eq!([-20, 0, 20].map(|p| with_cards_at(p).resale(&Card::new(2))), [1_400, 1_750, 2_100]);
    }

    #[test]
    fn each_rig_mines_the_coin_the_player_chose() {
        for coin in mined() {
            let mut e = with_rig(&[1]);
            e.rigs[0].block = 1_000.0;
            assert!(!e.mine(0, BTC as u8) && e.rigs[0].block == 1_000.0, "the same coin keeps the block");
            assert_eq!(e.mine(0, coin as u8), coin != BTC);
            e.rigs[0].block = 0.0;
            let events = e.skip_ahead(DAY_MINUTES);
            let parts: u64 = events.iter().map(|a| if let Event::Block { rig: 0, coin: c, parts } = a { assert_eq!(*c as usize, coin); *parts } else { 0 }).sum();
            assert!(parts > 0 && parts == e.coins[coin] && e.coins.iter().sum::<u64>() == parts, "only this one comes in: {:?}", e.coins);
            assert_eq!(parts % LIST[coin].block, 0);
            // 70 MH/s make 840 dollars on an ordinary day, whatever the coin.
            let worth = (parts as f64 + e.rigs[0].block) / SAT as f64 * e.market.quotes[coin].average;
            assert!((worth - 840.0).abs() < 2.0, "{}: {worth}", LIST[coin].name);
            assert_eq!(e.sat_total, if coin == BTC { parts } else { 0 });
        }
        // Changing halfway loses what was in the block, and nothing else.
        let mut e = with_rig(&[1]);
        e.skip_ahead(100);
        assert!(e.rigs[0].block > 0.0 && e.mine(0, 4));
        assert_eq!((e.rigs[0].block, e.rigs[0].progress(), e.rigs[0].on), (0.0, 0.0, true));
    }

    #[test]
    fn the_difficulty_changes_once_a_day_and_moves_the_income() {
        let mut e = with_rig(&[1]);
        let hard = |e: &State| e.market.quotes.each_ref().map(|q| q.difficulty);
        let before = hard(&e);
        assert!(!e.skip_ahead(23 * 60).contains(&Event::Difficulty) && hard(&e) == before);
        assert!(e.skip_ahead(60).contains(&Event::Difficulty) && hard(&e) != before);
        // A week asleep is seven days.
        assert_eq!(e.skip_ahead(7 * DAY_MINUTES).iter().filter(|a| **a == Event::Difficulty).count(), 7);
        let mut e = at_price(50_000.0);
        for (difficulty, income) in [(1.0, 360.0), (1.25, 288.0), (0.8, 450.0)] {
            e.market.quotes[BTC].difficulty = difficulty;
            assert!((e.income_per_day(BTC, 30.0) - income).abs() < 0.01);
        }
        // Four coins that do not start alike, and the best of them.
        let e = State::new(1);
        let v: Vec<f64> = mined().map(|c| e.income_per_day(c, 100.0)).collect();
        assert!(v.windows(2).all(|p| p[0] != p[1]));
        assert!(v.iter().all(|x| *x <= e.income_per_day(e.best_coin(), 100.0)));
    }

    /// Whoever looks every day and changes coins earns more than whoever never does, but not another game.
    #[test]
    fn choosing_the_best_coin_every_day_is_worth_it_and_not_too_much() {
        let earned = |choose: bool| {
            let mut e = with_rig(&[1, 1]);
            let mut sum = 0.0;
            for _ in 0..400 {
                if choose {
                    e.mine(0, e.best_coin() as u8);
                }
                e.skip_ahead(DAY_MINUTES);
                e.bill_paid();
                e.rigs[0].slots.iter_mut().flatten().for_each(|p| p.state = 1.0);
                for c in mined() {
                    let parts = std::mem::take(&mut e.coins[c]);
                    sum += e.in_dollars(c, parts);
                }
            }
            sum
        };
        let times = earned(true) / earned(false);
        assert!((1.08..1.35).contains(&times), "{times}");
    }

    /// Bitcoin at this price, now and all week.
    fn at_price(price: f64) -> State {
        let mut e = State::new(1);
        let q = &mut e.market.quotes[BTC];
        (q.real, q.average, q.sway, q.past, q.difficulty) = (price, price, 0.0, vec![price; 28], 1.0);
        e
    }

    #[test]
    fn a_card_pays_the_same_at_any_price_of_bitcoin() {
        for price in [9_000.0, 49_000.0, 250_000.0] {
            assert!((at_price(price).income_per_day(BTC, 30.0) - 360.0).abs() < 0.01, "at {price}");
        }
        // The average is what counts: today's rise is all profit.
        let mut e = at_price(50_000.0);
        e.market.quotes[BTC].real = 55_000.0;
        assert!(e.income_per_day(BTC, 30.0) > 500.0);
    }

    #[test]
    fn buying_and_selling_take_one_percent_each() {
        let mut e = at_price(50_000.0);
        assert_eq!((e.sale_value(BTC, SAT), e.sale_value(BTC, 0)), (49_500, 0));
        e.buy(BTC, 50_000);
        assert_eq!((e.coins[BTC], e.paid[BTC]), (99_000_000, 50_000.0));
        assert!((e.profit(BTC) + 500.0).abs() < 0.01);
        // Half goes, and half of what was paid with it.
        e.sell(BTC, e.portion(BTC, 50));
        assert_eq!((e.coins[BTC], e.paid[BTC], e.sold), (49_500_000, 25_000.0, 24_502));
        e.sell(BTC, e.portion(BTC, 100));
        assert_eq!((e.coins[BTC], e.paid[BTC], e.sold), (0, 0.0, 49_004));
        // What was mined cost nothing: it is all profit.
        e.coins[BTC] = SAT;
        assert_eq!(e.profit(BTC), 50_000.0);
    }

    #[test]
    fn the_largest_fortune_fits_in_the_cheapest_coin() {
        let mut e = State::new(1);
        let q = &mut e.market.quotes[4];
        (q.real, q.average, q.sway) = (0.001, 0.001, 0.0);
        for _ in 0..30 {
            e.buy(4, 999_999_999);
        }
        assert!(e.coins[4] > 1 << 60 && e.sale_value(4, e.coins[4]) > 0);
        assert_eq!([0, 1, 99, 100].map(|p| e.portion(4, p) as f64 / e.coins[4] as f64).map(|v| (v * 100.0).round()), [0.0, 1.0, 99.0, 100.0]);
    }

    #[test]
    fn the_total_adds_up_every_coin_and_knows_yesterday() {
        let mut e = at_price(50_000.0);
        assert_eq!((e.total(), e.main_coin()), ((0.0, 0.0), BTC));
        e.coins[BTC] = SAT / 10;
        e.market.quotes[BTC].past[23] = 40_000.0;
        let doge = e.price(4);
        e.coins[4] = 1_000_000 * SAT;
        let (now, before) = e.total();
        assert!((now - 5_000.0 - 1_000_000.0 * doge).abs() < 0.01);
        assert!((before - 4_000.0 - 1_000_000.0 * e.market.quotes[4].yesterday()).abs() < 0.01);
        assert_eq!(e.main_coin(), 4);
    }

    #[test]
    fn a_clock_going_back_or_stopped_does_nothing() {
        let mut e = with_rig(&[2]);
        let before = e.clone();
        assert!(e.skip_ahead(0).is_empty() && e.skip_ahead(-500).is_empty());
        assert_eq!(e, before);
    }
}
