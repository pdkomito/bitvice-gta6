//! What each screen shows and what each row does. The same list is used to draw and to act.

use crate::economy::*;
use crate::lang::{capital, lang, n, place, plural, t};
use crate::market::{mined, COINS, LIST};
use crate::power::grid;
use crate::tf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
    TabLeft,
    TabRight,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Screen {
    /// The shop, with tabs and a list, like the game's gun store. The number is the one in `SHOPS`.
    Shop(u8),
    /// The four strips of tiles the list opens.
    ShopCards,
    ShopRigs,
    ShopSell,
    ShopRepair,
    Rig(usize),
    Slot(usize, usize),
    /// The coins this rig can mine.
    Mine(usize),
    /// The phone app: the home page and the ones inside.
    Phone,
    /// Every coin, one of them, and how much of it to buy or sell. The number is the one in `LIST`.
    PhoneCoins,
    PhoneCoin(u8),
    PhoneBuy(u8),
    PhoneSell(u8),
    PhoneRigs,
    /// A rig, from anywhere on the map: this is where one left in a home the game has closed is picked up.
    PhoneRig(usize),
    PhoneMine(usize),
    /// The name of a rig, typed letter by letter.
    PhoneName(usize),
    PhonePower,
}

impl Screen {
    pub fn on_phone(self) -> bool {
        matches!(self, Screen::Phone | Screen::PhoneCoins | Screen::PhoneCoin(_) | Screen::PhoneBuy(_) | Screen::PhoneSell(_) | Screen::PhoneRigs | Screen::PhoneRig(_) | Screen::PhoneMine(_) | Screen::PhoneName(_) | Screen::PhonePower)
    }
}

/// The game's shops with a computer shelf, with the names the game gives them.
pub const SHOPS: [&str; 4] = ["Electric Boulevard", "Super Friki Inc.", "ACPC", "Simply Sound"];
/// The key of each name in the game's texts.
pub const SHOP_KEYS: [u32; 4] = [0x6D81_D31D, 0xA7D8_1A24, 0x0EAA_5E86, 0x4C9A_DA84];
pub const SHOP_TABS: [&str; 3] = [n("BUY"), n("SELL"), n("REPAIR")];
pub const RIG_TABS: [&str; 2] = [n("CARDS"), n("CONTROLS")];
/// How much of the money, or of the coin, goes in one operation, in percent.
const PORTIONS: [u8; 4] = [10, 25, 50, 100];

// The keyboard of the name page: the five lines of ten letters of `Lang::keyboard`; below, space and erase; then the save
// and back buttons.
pub const KEY_SPACE: usize = 50;
pub const KEY_ERASE: usize = 51;
pub const KEY_SAVE: usize = 52;

/// The key the cursor goes to. The wide ones are below columns 0 to 6 and 7 to 9; the buttons, below them all.
fn neighbor(t: usize, b: Button) -> usize {
    let (line, column) = match t {
        0..KEY_SPACE => (t / 10, t % 10),
        KEY_SPACE => (5, 3),
        KEY_ERASE => (5, 8),
        _ => (t - 46, 4),
    };
    let in_line = |line: usize| match line {
        0..=4 => line * 10 + column,
        5 => if column < 7 { KEY_SPACE } else { KEY_ERASE },
        _ => line + 46,
    };
    match (b, line) {
        (Button::Up, _) => in_line((line + 7) % 8),
        (Button::Down, _) => in_line((line + 1) % 8),
        (Button::Left, 0..=4) => line * 10 + (column + 9) % 10,
        (Button::Right, 0..=4) => line * 10 + (column + 1) % 10,
        (Button::Left | Button::Right, 5) => KEY_SPACE + KEY_ERASE - t,
        _ => t,
    }
}

/// The player's money, in the two places the game keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Balances {
    pub wallet: Option<i64>,
    pub buckme: Option<i64>,
}

impl Balances {
    /// The most one purchase can cost: it comes out of one of the two, never of both.
    pub fn most(self) -> i64 {
        self.wallet.max(self.buckme).unwrap_or(0).max(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Nothing,
    Back,
    Open(Screen),
    BuyCard(u8),
    BuyRig,
    SellCard(usize),
    Toggle(usize),
    OpenSlot(usize, usize),
    InstallCard(usize, usize, usize),
    RemoveCard(usize, usize),
    /// Leave this stored card at the shop, and take the ones already done.
    Repair(usize),
    Collect,
    /// Take the worn and burned ones out of the rig, to bring them to repair.
    RemoveBad(usize),
    ResetBreaker(usize),
    Fill(usize),
    Cool(usize),
    /// The rig, and the coin it will mine.
    Mine(usize, u8),
    PayBill,
    Move(usize),
    Place(usize),
    PackUp(usize),
    /// A letter in the name being typed.
    Letter(char),
    EraseLetter,
    Rename(usize),
    /// The coin, and the dollars to spend.
    BuyCoin(u8, i64),
    /// The coin, and the percentage of the balance.
    SellCoin(u8, u8),
    /// Let the mod read the real prices on the internet, or not.
    ToggleOnline,
}

impl Action {
    /// What the accept button says it will do.
    pub fn verb(self) -> &'static str {
        match self {
            Action::BuyCard(_) | Action::BuyRig | Action::BuyCoin(..) => t("BUY"),
            Action::SellCard(_) | Action::SellCoin(..) => t("SELL"),
            Action::InstallCard(..) => t("INSTALL"),
            Action::Repair(_) => t("REPAIR"),
            Action::Collect => t("COLLECT"),
            Action::ResetBreaker(_) => t("RESET"),
            _ => t("SELECT"),
        }
    }
}

/// The badge in the corner of the tile. The one for missing money is not here: the drawing code compares `price` with
/// the balance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Badge {
    Nil,
    /// The player already owns it, and how many.
    Has(usize),
    Locked,
    Burned,
}

/// The photo on the tile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Photo {
    Nil,
    /// The card model, and whether it still works.
    Card(u8, bool),
    Rig,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub text: String,
    pub value: String,
    /// Second line, smaller. Only the phone uses it.
    pub note: String,
    pub can: bool,
    pub action: Action,
    pub photo: Photo,
    pub badge: Badge,
    /// The status line, at the foot of the strip. The drawing code replaces it with "Not enough money" when `price` is
    /// above the balance.
    pub footer: String,
    /// What the player pays on accept.
    pub price: Option<i64>,
    /// The sentence at the foot of the screen when the row is selected.
    pub about: &'static str,
    /// Condition of the card, from 0 to 1.
    pub state: Option<f32>,
}

fn row(text: impl Into<String>, value: impl Into<String>, can: bool, action: Action) -> Row {
    Row { text: text.into(), value: value.into(), note: String::new(), can, action, photo: Photo::Nil, badge: Badge::Nil, footer: String::new(), price: None, about: "", state: None }
}

/// "1 card", "2 cards".
fn cards(n: usize) -> String {
    plural("{n} card|{n} cards", n)
}

/// The tile of a card the player already owns.
fn tile(p: &Card, value: String, action: Action) -> Row {
    let (badge, footer) = if p.burned() { (Badge::Burned, t("Burned").into()) } else { (Badge::Nil, tf!("Condition: {percent}", percent = percent(p.state as f64))) };
    Row { photo: Photo::Card(p.model, !p.burned()), badge, footer, state: Some(p.state), ..row(p.record().name, value, true, action) }
}

/// What the game has to do after a button press.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    Close,
    /// Put a boxed rig in front of the player.
    Place(usize),
    /// Move one that is already on the floor.
    Move(usize),
    /// The parts of the rig changed: cards, cooling, or it left its place.
    Rebuild(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    NoMoney,
    /// The game is still working on the previous payment, or did not answer.
    Busy,
}

/// The character's wallet.
pub trait Wallet {
    fn balance(&mut self) -> Option<i64>;
    fn charge(&mut self, value: i64) -> Result<(), Refusal>;
    fn receive(&mut self, value: i64) -> Result<(), Refusal>;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub text: String,
    pub good: bool,
    pub left_over: f32,
}

#[derive(Clone)]
pub struct Menu {
    /// The top screen is the last one; each keeps its tab and row.
    stack: Vec<(Screen, usize, usize)>,
    pub message: Option<Message>,
    /// The name being typed.
    pub draft: String,
    /// The district the player is in, so that the phone can say what the power is like there.
    pub here: Option<&'static str>,
    /// What the player can spend, to say what each part of it buys.
    pub balances: Balances,
}

fn with_commas(v: u64) -> String {
    let n = v.to_string();
    let mut s = String::new();
    for (i, c) in n.chars().enumerate() {
        if i > 0 && (n.len() - i) % 3 == 0 {
            s.push(',');
        }
        s.push(c);
    }
    s
}

/// $4,053, as in the game.
pub fn dollars(v: i64) -> String {
    format!("{}${}", if v < 0 { "-" } else { "" }, with_commas(v.unsigned_abs()))
}

/// The price of a coin, with the cents that matter: $49,364, $60.01, $0.0488.
pub fn price(v: f64) -> String {
    if v >= 1_000.0 { dollars(v.round() as i64) } else if v >= 1.0 { format!("${v:.2}") } else { format!("${v:.4}") }
}

/// How much of a coin, with its ticker: 0.0825 BTC, 312.50 LTC, 102,459 DOGE.
pub fn amount(coin: usize, parts: u64) -> String {
    let v = parts as f64 / SAT as f64;
    let number = match parts {
        0 => "0".into(),
        _ if v >= 1_000.0 => with_commas(v as u64),
        _ if v >= 10.0 => format!("{v:.2}"),
        _ => format!("{v:.4}"),
    };
    format!("{number} {}", LIST[coin].ticker)
}

/// The card prices of the day, when they are not the usual ones: "Market: +12%".
fn market_note(e: &State) -> Option<String> {
    Some(e.market.cards()).filter(|p| *p != 0).map(|p| tf!("Market: {change}", change = format!("{p:+}%")))
}

/// The coins a rig can mine, with what each would make in a day.
fn coins_to_mine(e: &State, i: usize) -> Vec<Row> {
    let Some(s) = e.rigs.get(i) else { return Vec::new() };
    let mh = if e.status(i) == Status::Mining { s.mh() } else { s.mh_full() };
    mined().map(|c| {
        // Without a working card everything would be zero: then it is what each 100 MH/s would make.
        let value = if mh > 0.0 { dollars(e.income_per_day(c, mh) as i64) } else { format!("{} · 100 MH/s", dollars(e.income_per_day(c, 100.0) as i64)) };
        let what = if s.coin as usize == c { t("Chosen") } else { t("Changing coins loses the block in progress") };
        Row { footer: format!("{} · {what}", difficulty(e, c)), ..row(LIST[c].name, value, true, Action::Mine(i, c as u8)) }
    }).collect()
}

/// How hard the coin is to mine today, compared with an ordinary day.
pub fn difficulty(e: &State, coin: usize) -> String {
    tf!("Difficulty: {percent}", percent = percent(e.market.quotes[coin].difficulty))
}

pub fn percent(v: f64) -> String {
    format!("{:.0}%", v * 100.0)
}

/// The game's sentence for when the money is not enough.
pub const NO_MONEY: &str = n("Not enough money");

fn refused(r: Refusal) -> String {
    match r {
        Refusal::NoMoney => t(NO_MONEY).into(),
        Refusal::Busy => t("Payment in progress. Try again").into(),
    }
}

impl Default for Menu {
    fn default() -> Self {
        Menu { stack: Vec::new(), message: None, draft: String::new(), here: None, balances: Balances::default() }
    }
}

impl Menu {
    pub fn open(&mut self, screen: Screen) {
        self.stack = vec![(screen, 0, 0)];
        self.message = None;
    }
    pub fn close(&mut self) {
        self.stack.clear();
        self.message = None;
    }
    pub fn screen(&self) -> Option<Screen> {
        self.stack.last().map(|p| p.0)
    }
    pub fn tab(&self) -> usize {
        self.stack.last().map_or(0, |p| p.1)
    }
    pub fn cursor(&self) -> usize {
        self.stack.last().map_or(0, |p| p.2)
    }
    pub fn tabs(&self) -> &'static [&'static str] {
        match self.screen() {
            Some(Screen::Shop(_)) => &SHOP_TABS,
            Some(Screen::Rig(_)) => &RIG_TABS,
            _ => &[],
        }
    }
    pub fn say(&mut self, text: impl Into<String>, good: bool) {
        self.message = Some(Message { text: text.into(), good, left_over: 4.0 });
    }
    /// Returns true when the message goes away and the screen has to change.
    pub fn update(&mut self, dt: f32) -> bool {
        if let Some(r) = &mut self.message {
            r.left_over -= dt;
            if r.left_over <= 0.0 {
                self.message = None;
                return true;
            }
        }
        false
    }

    /// The next letter starts a word: it comes out as a capital, as on the phone.
    pub fn starts_word(&self) -> bool {
        self.draft.is_empty() || self.draft.ends_with(' ')
    }
    fn write_text(&mut self, c: char) {
        let start = self.starts_word();
        if self.draft.chars().count() < NAME_MAX && name_letter(c) && !(start && c == ' ') {
            // "House of Joe": the "Of" goes lowercase once the word ends. The words come from the language.
            if let (' ', Some(i)) = (c, self.draft.rfind(' ')) {
                let word = self.draft[i + 1..].to_lowercase();
                if lang().small_words().contains(&word.as_str()) {
                    self.draft.replace_range(i + 1.., &word);
                }
            }
            self.draft.extend(Some(if start { capital(c) } else { c }));
        }
    }
    /// A letter from the real keyboard, or erase the last one. The cursor goes to Save: all that is left is to
    /// confirm.
    pub fn type_text(&mut self, c: Option<char>) {
        let Some(Screen::PhoneName(_)) = self.screen() else { return };
        match c {
            Some(c) => self.write_text(c),
            None => drop(self.draft.pop()),
        }
        if let Some(t) = self.stack.last_mut() {
            t.2 = KEY_SAVE;
        }
    }

    /// True when the screen is a strip of tiles, which moves sideways; otherwise it is a list.
    pub fn strip(&self, e: &State) -> bool {
        match self.screen() {
            Some(Screen::ShopCards | Screen::ShopRigs) => true,
            Some(Screen::ShopSell) => !e.stored.is_empty(),
            Some(Screen::ShopRepair) => e.stored.iter().any(|p| p.state < 1.0),
            Some(Screen::Slot(i, v)) => !e.stored.is_empty() && e.rigs.get(i).is_some_and(|s| s.slots[v].is_none()),
            _ => false,
        }
    }

    pub fn rows(&self, e: &State) -> Vec<Row> {
        match self.screen() {
            None => Vec::new(),
            Some(Screen::Shop(_)) if self.tab() == 0 => vec![
                Row { photo: Photo::Card(2, true), about: t("They mine coins inside a rig."), ..row(t("Graphics cards"), "", true, Action::Open(Screen::ShopCards)) },
                Row { photo: Photo::Rig, about: t("Holds 6 cards. Place it at home or in a garage."), ..row(t("Mining rigs"), "", true, Action::Open(Screen::ShopRigs)) },
            ],
            Some(Screen::Shop(n)) if self.tab() == 2 => repair_rows(e, n),
            Some(Screen::Shop(_)) => vec![Row {
                photo: e.stored.first().map_or(Photo::Nil, |p| Photo::Card(p.model, p.state > 0.0)),
                about: if e.stored.is_empty() { t("You have no stored cards.") } else { t("The value drops with wear.") },
                ..row(t("Used cards"), format!("{}", e.stored.len()), !e.stored.is_empty(), Action::Open(Screen::ShopSell))
            }],
            Some(Screen::ShopCards) => MODELS.iter().enumerate()
                .map(|(i, m)| {
                    let (badge, footer) = match e.stored.iter().filter(|g| g.model as usize == i).count() {
                        0 => (Badge::Nil, t("Not owned").into()),
                        n => (Badge::Has(n), tf!("Owned: {n}", n = n)),
                    };
                    let (price, footer) = (e.card_price(i as u8), [Some(footer), market_note(e)].into_iter().flatten().collect::<Vec<_>>().join(" · "));
                    Row { photo: Photo::Card(i as u8, true), badge, footer, price: Some(price), about: t(m.about), ..row(m.name, dollars(price), true, Action::BuyCard(i as u8)) }
                })
                .collect(),
            Some(Screen::ShopRigs) => RIG_PRICES.iter().enumerate()
                .map(|(i, p)| {
                    let (action, badge, footer) = match i.cmp(&e.rigs.len()) {
                        std::cmp::Ordering::Less => (Action::Nothing, Badge::Has(1), t("Owned")),
                        std::cmp::Ordering::Equal => (Action::BuyRig, Badge::Nil, t("Not owned")),
                        std::cmp::Ordering::Greater => (Action::Nothing, Badge::Locked, t("Buy the previous rig first")),
                    };
                    let price = (badge != Badge::Has(1)).then_some(*p);
                    Row { photo: Photo::Rig, badge, footer: footer.into(), price, ..row(e.name(i), price.map(dollars).unwrap_or_default(), badge == Badge::Nil, action) }
                })
                .collect(),
            Some(Screen::ShopSell) if e.stored.is_empty() => vec![row(t("No stored cards"), "", false, Action::Nothing)],
            Some(Screen::ShopSell) => e.stored.iter().enumerate()
                .map(|(i, p)| {
                    let l = tile(p, dollars(e.resale(p)), Action::SellCard(i));
                    Row { footer: [Some(l.footer), market_note(e)].into_iter().flatten().collect::<Vec<_>>().join(" · "), ..l }
                })
                .collect(),
            Some(Screen::ShopRepair) => {
                let v: Vec<Row> = e.stored.iter().enumerate().filter(|(_, p)| p.state < 1.0)
                    .map(|(i, p)| {
                        let l = tile(p, dollars(e.repair_price(p)), Action::Repair(i));
                        let about = if p.burned() { t("Comes back like new after a day at the shop.") } else { t("Comes back like new. Pay now, collect here.") };
                        Row { footer: format!("{} · {}", l.footer, tf!("Takes {hours} h at the shop", hours = p.repair_hours())), price: Some(e.repair_price(p)), about, ..l }
                    })
                    .collect();
                if v.is_empty() { vec![row(t("No faulty cards"), "", false, Action::Nothing)] } else { v }
            }
            Some(Screen::Rig(i)) => self.rig_rows(e, i),
            Some(Screen::Mine(i)) => coins_to_mine(e, i),
            Some(Screen::PhoneMine(i)) => coins_to_mine(e, i).into_iter().chain([row(t("Back"), "", true, Action::Back)]).collect(),
            Some(Screen::Slot(i, v)) => match e.rigs.get(i).and_then(|s| s.slots[v]) {
                Some(p) => {
                    let about = if p.burned() {
                        t("Burned. Take it to an electronics shop for repair.")
                    } else if p.bad() {
                        t("Worn, mines less. An electronics shop can repair it.")
                    } else {
                        t("Goes back to your stored cards.")
                    };
                    vec![Row { about, ..row(t("Remove card"), "", true, Action::RemoveCard(i, v)) }]
                }
                None if e.stored.is_empty() => vec![row(t("No stored cards"), "", false, Action::Nothing)],
                None => e.stored.iter().enumerate().map(|(n, p)| tile(p, String::new(), Action::InstallCard(i, v, n))).collect(),
            },
            Some(Screen::Phone) => vec![
                row(t("Coins"), "", true, Action::Open(Screen::PhoneCoins)),
                row(t("Rigs"), "", true, Action::Open(Screen::PhoneRigs)),
                row(t("Power"), if e.bill() > 0 { dollars(e.bill()) } else { String::new() }, true, Action::Open(Screen::PhonePower)),
            ],
            Some(Screen::PhoneCoins) => (0..COINS)
                .map(|c| row(LIST[c].name, price(e.price(c)), true, Action::Open(Screen::PhoneCoin(c as u8))))
                .chain([
                    row(match (e.market.online, e.market.live) {
                        (true, true) => t("Live prices: on"),
                        (true, false) => t("No internet: last prices"),
                        (false, _) => t("Live prices: off"),
                    }, "", true, Action::ToggleOnline),
                    row(t("Back"), "", true, Action::Back),
                ])
                .collect(),
            Some(Screen::PhoneCoin(c)) => vec![
                row(t("Buy"), "", true, Action::Open(Screen::PhoneBuy(c))),
                row(t("Sell"), "", e.coins[c as usize] > 0, Action::Open(Screen::PhoneSell(c))),
                row(t("Back"), "", true, Action::Back),
            ],
            Some(Screen::PhoneBuy(c)) => PORTIONS.iter()
                .map(|q| {
                    let v = self.balances.most() * *q as i64 / 100;
                    row(format!("{q}% · {}", dollars(v)), "", e.bought_with(c as usize, v) > 0, Action::BuyCoin(c, v))
                })
                .chain([row(t("Back"), "", true, Action::Back)])
                .collect(),
            Some(Screen::PhoneSell(c)) => PORTIONS.iter()
                .map(|q| {
                    let v = e.sale_value(c as usize, e.portion(c as usize, *q));
                    row(format!("{q}% · {}", dollars(v)), "", v > 0, Action::SellCoin(c, *q))
                })
                .chain([row(t("Back"), "", true, Action::Back)])
                .collect(),
            Some(Screen::PhoneRigs) => (0..e.rigs.len())
                .map(|i| {
                    let (s, status) = (&e.rigs[i], e.status(i));
                    let mut l = if status == Status::Boxed {
                        row(e.name(i), t("Place here"), true, Action::Place(i))
                    } else {
                        row(e.name(i), status.name(), true, Action::Open(Screen::PhoneRig(i)))
                    };
                    l.note = match status {
                        Status::Boxed => match self.here {
                            // Before placing the rig, the player sees how much the district can take.
                            Some(district) => format!("{}\n{}", place(district), tf!("Power: {quality}, handles {limit} W", quality = t(grid(district).name), limit = grid(district).limit)),
                            None => t("Boxed. Enter a home or garage.").into(),
                        },
                        _ => format!("{}\n{:.0} MH/s · {:.0} °C · {}", e.local(i), if status == Status::Mining { s.mh() } else { 0.0 }, s.temperature, cards(s.cards())),
                    };
                    l
                })
                .chain([row(t("Back"), "", true, Action::Back)])
                .collect(),
            Some(Screen::PhoneRig(i)) => match e.rigs.get(i) {
                Some(s) if s.spot.is_some() => vec![
                    // The breaker is on the wall of the house: it cannot be reset from afar.
                    if e.status(i) == Status::Breaker { row(t("Reset it at the rig"), "", false, Action::ResetBreaker(i)) } else { row(if s.on { t("Turn off") } else { t("Turn on") }, "", true, Action::Toggle(i)) },
                    row(tf!("Mine: {coin}", coin = LIST[s.coin as usize].name), "", true, Action::Open(Screen::PhoneMine(i))),
                    row(t("Rename"), "", true, Action::Open(Screen::PhoneName(i))),
                    row(t("Box up"), "", true, Action::PackUp(i)),
                ],
                Some(_) => vec![row(t("Place here"), "", true, Action::Place(i)), row(t("Rename"), "", true, Action::Open(Screen::PhoneName(i)))],
                None => Vec::new(),
            }.into_iter().chain([row(t("Back"), "", true, Action::Back)]).collect(),
            Some(Screen::PhoneName(i)) => {
                let letter = |c: char| row(if self.starts_word() { capital(c) } else { c }.to_string(), "", true, Action::Letter(c));
                let below = [(t("Space"), Action::Letter(' ')), (t("Erase"), Action::EraseLetter), (t("Save"), Action::Rename(i)), (t("Back"), Action::Back)];
                lang().keyboard().iter().flat_map(|f| f.chars()).map(letter).chain(below.map(|(t, a)| row(t, "", true, a))).collect()
            }
            Some(Screen::PhonePower) => {
                let c = e.bill();
                vec![row(t("Pay bill"), dollars(c), c > 0, Action::PayBill), row(t("Back"), "", true, Action::Back)]
            }
        }
    }

    fn rig_rows(&self, e: &State, i: usize) -> Vec<Row> {
        let Some(s) = e.rigs.get(i) else { return Vec::new() };
        if self.tab() == 0 {
            return s.slots.iter().enumerate()
                .map(|(v, p)| match p {
                    Some(p) => tile(p, percent(p.state as f64), Action::OpenSlot(i, v)),
                    None => row(t("Empty"), "", true, Action::OpenSlot(i, v)),
                })
                .collect();
        }
        let (status, too_much) = (e.status(i), e.wattage(i) > e.limit(i));
        let mut l = vec![if status == Status::Breaker {
            row(t("Reset breaker"), t("Tripped"), true, Action::ResetBreaker(i))
        } else {
            row(if s.on { t("Turn off") } else { t("Turn on") }, status.name(), true, Action::Toggle(i))
        }];
        let good = e.stored.iter().filter(|p| !p.burned()).count();
        let free = s.slots.iter().filter(|v| v.is_none()).count().min(good);
        l.push(row(t("Fill slots"), if good == 0 { t("No stored cards").into() } else { plural("{n} stored|{n} stored", good) }, free > 0, Action::Fill(i)));
        let bad = s.slots.iter().flatten().filter(|p| p.bad()).count();
        l.push(row(t("Take out for repair"), if bad == 0 { t("None").into() } else { cards(bad) }, bad > 0, Action::RemoveBad(i)));
        l.push(row(t("Coin to mine"), LIST[s.coin as usize].name, true, Action::Open(Screen::Mine(i))));
        l.push(match COOLING_PRICES.get(s.cooling as usize - 1) {
            Some(p) => row(tf!("Upgrade cooling to {level}", level = s.cooling + 1), dollars(*p), true, Action::Cool(i)),
            None => row(t("Cooling"), t("Max"), false, Action::Nothing),
        });
        let c = e.bill();
        l.push(row(t("Pay power bill"), dollars(c), c > 0, Action::PayBill));
        l.push(row(t("Move rig"), "", true, Action::Move(i)));
        l.push(row(t("Box up"), "", true, Action::PackUp(i)));
        let about = [
            match status {
                Status::Breaker if too_much => t("Too much load here. Remove cards before resetting."),
                Status::Breaker => t("The surge can burn a card."),
                Status::Blackout => t("The district has no power. It comes back by itself."),
                _ if too_much => t("Too much load for the district: the breaker will trip."),
                _ => t("It only mines when on, with cards and the bill paid."),
            },
            t("Puts the best stored cards in the free slots."),
            t("Takes out worn and burned cards for the shop."),
            t("Each coin pays a different amount every day."),
            t("Holds the heat. Too hot, it mines less and burns cards."),
            t("Three days without paying and the power is cut."),
            t("Choose another place for the rig."),
            t("Stores the rig with the cards inside."),
        ];
        l.iter_mut().zip(about).for_each(|(l, s)| l.about = s);
        l
    }

    fn go_to_tab(&mut self, steps: usize, e: &State) {
        let n = self.tabs().len();
        if let Some(t) = self.stack.last_mut() {
            (t.1, t.2) = ((t.1 + steps) % n, 0);
        }
        self.on_first(e);
    }

    /// Starts on the first one that can be chosen: for the rigs, the next one for sale.
    fn on_first(&mut self, e: &State) {
        let c = self.rows(e).iter().position(|l| l.can).unwrap_or(0);
        if let Some(t) = self.stack.last_mut() {
            t.2 = c;
        }
    }

    fn enter(&mut self, t: Screen, e: &State) {
        self.stack.push((t, 0, 0));
        self.message = None;
        self.on_first(e);
        if let (Screen::PhoneName(i), Some(top)) = (t, self.stack.last_mut()) {
            self.draft = e.rigs.get(i).map_or(String::new(), |s| s.name.clone());
            // On the line of the Q, not the one with the numbers.
            top.2 = 10;
        }
        // On the coin the rig is on.
        if let (Screen::Mine(i) | Screen::PhoneMine(i), Some(top)) = (t, self.stack.last_mut()) {
            top.2 = mined().position(|c| e.rigs.get(i).is_some_and(|s| s.coin as usize == c)).unwrap_or(0);
        }
    }

    pub fn press(&mut self, b: Button, e: &mut State, c: &mut dyn Wallet) -> Option<Request> {
        self.screen()?;
        let rows = self.rows(e);
        let n = rows.len().max(1);
        let (tabs, strip) = (self.tabs().len(), self.strip(e));
        let top = self.stack.last_mut()?;
        top.2 = top.2.min(n - 1);
        match b {
            Button::Up | Button::Down | Button::Left | Button::Right if matches!(top.0, Screen::PhoneName(_)) => top.2 = neighbor(top.2, b),
            Button::TabLeft if tabs > 0 => self.go_to_tab(tabs - 1, e),
            Button::TabRight if tabs > 0 => self.go_to_tab(1, e),
            Button::Left if strip => top.2 = top.2.saturating_sub(1),
            Button::Right if strip => top.2 = (top.2 + 1).min(n - 1),
            Button::Up | Button::Down if strip => {}
            Button::Up => top.2 = (top.2 + n - 1) % n,
            Button::Down => top.2 = (top.2 + 1) % n,
            Button::Back => return self.back(),
            Button::Accept => {
                let l = rows.get(top.2)?.clone();
                if l.can {
                    return self.run_action(l.action, e, c);
                }
                if let Some(t) = why_not(self.screen()?, &l) {
                    self.say(t, false);
                }
            }
            _ => {}
        }
        None
    }

    /// The shop the player is in.
    fn shop(&self) -> Option<u8> {
        self.stack.iter().find_map(|t| if let Screen::Shop(n) = t.0 { Some(n) } else { None })
    }

    fn back(&mut self) -> Option<Request> {
        self.stack.pop();
        self.message = None;
        self.stack.is_empty().then_some(Request::Close)
    }

    fn charge(&mut self, value: i64, c: &mut dyn Wallet) -> bool {
        match c.charge(value) {
            Ok(()) => true,
            Err(r) => {
                self.say(refused(r), false);
                false
            }
        }
    }

    fn run_action(&mut self, a: Action, e: &mut State, c: &mut dyn Wallet) -> Option<Request> {
        match a {
            Action::Nothing => {}
            Action::Back => return self.back(),
            Action::Open(t) => self.enter(t, e),
            Action::BuyCard(m) => {
                if e.stored.len() >= MAX_STORED {
                    self.say(t("No room to store more cards"), false);
                } else if self.charge(e.card_price(m), c) {
                    e.stored.push(Card::new(m));
                    self.say(t("Purchased"), true);
                }
            }
            Action::BuyRig => {
                let price = *RIG_PRICES.get(e.rigs.len())?;
                if self.charge(price, c) {
                    e.rigs.push(Rig::default());
                    self.say(t("Purchased"), true);
                }
            }
            Action::SellCard(n) => {
                let p = *e.stored.get(n)?;
                match c.receive(e.resale(&p)) {
                    Ok(()) => {
                        e.stored.remove(n);
                        self.say(t("Sold"), true);
                    }
                    Err(r) => self.say(refused(r), false),
                }
            }
            Action::Toggle(i) => {
                let s = e.rigs.get_mut(i)?;
                s.on = !s.on;
                let (on, is_blank) = (s.on, s.watts() <= 0.0);
                if on && is_blank {
                    self.say(t("On, but with no working card"), false);
                } else if on && e.no_power() {
                    self.say(t("Power cut off. Pay the bill"), false);
                } else if on && e.status(i) == Status::Blackout {
                    self.say(t("On, but the district has no power"), false);
                } else if on && e.wattage(i) > e.limit(i) {
                    self.say(t("On, with too much load for the district"), false);
                } else {
                    self.say(if on { t("On") } else { t("Off") }, true);
                }
            }
            Action::OpenSlot(i, v) => self.enter(Screen::Slot(i, v), e),
            Action::InstallCard(i, v, n) => {
                if n < e.stored.len() && e.rigs.get(i)?.slots[v].is_none() {
                    e.rigs[i].slots[v] = Some(e.stored.remove(n));
                    self.stack.pop();
                    self.say(t("Installed"), true);
                    return Some(Request::Rebuild(i));
                }
            }
            Action::RemoveCard(i, v) => {
                if e.stored.len() >= MAX_STORED {
                    self.say(t("No room to store more cards"), false);
                } else if let Some(p) = e.rigs.get_mut(i)?.slots[v].take() {
                    e.stored.push(p);
                    self.stack.pop();
                    self.say(t("Removed"), true);
                    return Some(Request::Rebuild(i));
                }
            }
            Action::ResetBreaker(i) => {
                if i >= e.rigs.len() {
                    return None;
                }
                let (came_back, has_burned) = e.reset_breaker(i);
                let card = has_burned.map(|m| MODELS[m as usize].name);
                match (came_back, card) {
                    (true, None) => self.say(t("Breaker reset"), true),
                    (true, Some(p)) => self.say(tf!("Reset, but a {card} burned", card = p), false),
                    (false, None) => self.say(t("Tripped again. Remove cards first"), false),
                    (false, Some(p)) => self.say(tf!("Tripped again and a {card} burned", card = p), false),
                }
            }
            Action::Repair(n) => {
                let p = *e.stored.get(n)?;
                let shop = self.shop()?;
                if e.repairs.len() >= MAX_REPAIRS {
                    self.say(t("The shop is full. Collect the ready ones"), false);
                } else if self.charge(e.repair_price(&p), c) {
                    e.stored.remove(n);
                    e.repairs.push(RepairJob { model: p.model, shop, minutes: p.repair_hours() * 60 });
                    self.say(tf!("Ready in {hours} h", hours = p.repair_hours()), true);
                }
            }
            Action::Collect => match e.collect_ready(self.shop()?) {
                0 => self.say(t("No room to store more cards"), false),
                n => self.say(plural("{n} card back|{n} cards back", n), true),
            },
            Action::RemoveBad(i) => {
                let space = MAX_STORED.saturating_sub(e.stored.len());
                let bad = e.rigs.get_mut(i)?.slots.iter_mut().filter(|v| v.is_some_and(|p| p.bad())).take(space);
                let removed: Vec<Card> = bad.filter_map(|v| v.take()).collect();
                if removed.is_empty() {
                    self.say(t("No room to store more cards"), false);
                    return None;
                }
                self.say(plural("{n} removed|{n} removed", removed.len()), true);
                e.stored.extend(removed);
                return Some(Request::Rebuild(i));
            }
            Action::Fill(i) => {
                // The ones that mine the most go in first.
                let mut placed = 0;
                for v in 0..SLOTS {
                    let best = (0..e.stored.len()).filter(|n| !e.stored[*n].burned()).max_by(|a, b| {
                        let f = |n: usize| e.stored[n].record().mh * e.stored[n].strength();
                        f(*a).total_cmp(&f(*b))
                    });
                    if let (None, Some(n)) = (e.rigs.get(i)?.slots[v], best) {
                        e.rigs[i].slots[v] = Some(e.stored.remove(n));
                        placed += 1;
                    }
                }
                self.say(plural("{n} installed|{n} installed", placed), true);
                return Some(Request::Rebuild(i));
            }
            Action::Cool(i) => {
                let price = *COOLING_PRICES.get(e.rigs.get(i)?.cooling as usize - 1)?;
                if self.charge(price, c) {
                    e.rigs[i].cooling += 1;
                    self.say(t("Installed"), true);
                    return Some(Request::Rebuild(i));
                }
            }
            Action::Mine(i, coin) => {
                if i >= e.rigs.len() {
                    return None;
                }
                let new = e.mine(i, coin);
                self.stack.pop();
                if new {
                    self.say(tf!("Will mine {coin}", coin = LIST[coin as usize].name), true);
                }
            }
            Action::PayBill => {
                if self.charge(e.bill(), c) {
                    let cut_off = e.no_power();
                    e.bill_paid();
                    self.say(if cut_off { t("Paid. The power is back") } else { t("Paid") }, true);
                }
            }
            Action::Move(i) => return Some(Request::Move(i)),
            Action::Place(i) => return Some(Request::Place(i)),
            Action::Letter(c) => self.write_text(c),
            Action::EraseLetter => drop(self.draft.pop()),
            Action::Rename(i) => {
                let name = self.draft.trim();
                // With no name, or the default one, it goes back to "Rig 1".
                e.rigs.get_mut(i)?.name = if name == default_name(i) { String::new() } else { name.into() };
                self.stack.pop();
                self.say(t("Name saved"), true);
            }
            Action::PackUp(i) => {
                let name = e.name(i);
                let s = e.rigs.get_mut(i)?;
                (s.on, s.tripped) = (false, false);
                s.spot = None;
                let has_cards = s.cards() > 0;
                if self.screen()?.on_phone() {
                    // Back to the list, where the same rig now says "Place here".
                    self.stack.pop();
                    self.say(if has_cards { tf!("{name} is in its box with the cards", name = name) } else { tf!("{name} is in its box", name = name) }, true);
                } else {
                    self.close();
                }
                return Some(Request::Rebuild(i));
            }
            Action::BuyCoin(coin, value) => {
                if self.charge(value, c) {
                    e.buy(coin as usize, value);
                    // Back to the page of the coin, which shows what the player has now.
                    self.stack.pop();
                    self.say(t("Purchased"), true);
                }
            }
            Action::SellCoin(coin, percent) => {
                let parts = e.portion(coin as usize, percent);
                let value = e.sale_value(coin as usize, parts);
                match c.receive(value) {
                    Ok(()) => {
                        e.sell(coin as usize, parts);
                        self.stack.pop();
                        self.say(tf!("Sold for {value}", value = dollars(value)), true);
                    }
                    Err(r) => self.say(refused(r), false),
                }
            }
            Action::ToggleOnline => {
                e.market.online = !e.market.online;
                e.market.live = false;
            }
        }
        None
    }
}

/// The repair tab: leave the faulty ones and collect the ones done at this shop.
fn repair_rows(e: &State, shop: u8) -> Vec<Row> {
    let faulty = e.stored.iter().filter(|p| p.state < 1.0).count();
    let (ready, missing) = e.in_shop(shop);
    let photo = |model: Option<u8>, alive| model.map_or(Photo::Nil, |m| Photo::Card(m, alive));
    let worst = e.stored.iter().filter(|p| p.state < 1.0).min_by(|a, b| a.state.total_cmp(&b.state));
    let from_here = e.repairs.iter().filter(|c| c.shop == shop).min_by_key(|c| c.minutes);
    let other = e.repairs.iter().find(|c| c.shop != shop).and_then(|c| SHOPS.get(c.shop as usize));
    vec![
        Row {
            photo: photo(worst.map(|p| p.model), worst.is_some_and(|p| !p.burned())),
            about: if faulty == 0 { t("You have no faulty cards stored.") } else { t("Pay now and collect it here when ready.") },
            ..row(t("Leave for repair"), if faulty == 0 { t("None").into() } else { cards(faulty) }, faulty > 0, Action::Open(Screen::ShopRepair))
        },
        Row {
            photo: photo(from_here.map(|c| c.model), true),
            footer: match (from_here, other) {
                (None, Some(name)) => tf!("Your card is at {shop}.", shop = place(name).trim_end_matches('.')),
                _ => t("Each card returns at the shop where you left it.").into(),
            },
            ..row(t("Collect cards"), match (ready, missing) {
                (0, None) => t("None").into(),
                (0, Some(m)) => tf!("Ready in {hours} h", hours = (m + 59) / 60),
                (n, _) => plural("{n} ready|{n} ready", n),
            }, ready > 0, Action::Collect)
        },
    ]
}

fn why_not(screen: Screen, l: &Row) -> Option<&'static str> {
    Some(match (screen, l.action) {
        (_, Action::ResetBreaker(_)) => t("Go to the rig to reset it"),
        (_, Action::Collect) if l.photo == Photo::Nil => t("No cards in repair at this shop"),
        (_, Action::Collect) => t("Not ready yet"),
        (_, Action::RemoveBad(_)) => t("No card needs repair"),
        (Screen::ShopRepair, _) | (_, Action::Open(Screen::ShopRepair)) => t("No faulty cards"),
        (_, Action::SellCoin(..) | Action::Open(Screen::PhoneSell(_))) => t("Nothing to sell"),
        (_, Action::BuyCoin(..)) => t(NO_MONEY),
        (_, Action::PayBill) => t("No bill to pay"),
        (Screen::ShopRigs, _) if l.badge == Badge::Locked => t("Buy the previous rig first"),
        (Screen::ShopRigs, _) => t("Owned"),
        (Screen::Shop(_) | Screen::ShopSell, _) => t("No stored cards"),
        (Screen::Slot(..), Action::Nothing) | (_, Action::Fill(_)) => t("Buy cards at an electronics shop"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Pocket(i64, bool);
    impl Wallet for Pocket {
        fn balance(&mut self) -> Option<i64> {
            Some(self.0)
        }
        fn charge(&mut self, v: i64) -> Result<(), Refusal> {
            if self.1 {
                Err(Refusal::Busy)
            } else if self.0 < v {
                Err(Refusal::NoMoney)
            } else {
                self.0 -= v;
                Ok(())
            }
        }
        fn receive(&mut self, v: i64) -> Result<(), Refusal> {
            if self.1 {
                return Err(Refusal::Busy);
            }
            self.0 += v;
            Ok(())
        }
    }

    fn go(m: &mut Menu, e: &mut State, b: &mut Pocket, text: &str) -> Option<Request> {
        let n = m.rows(e).iter().position(|l| l.text.starts_with(text)).unwrap_or_else(|| panic!("no row {text}: {:?}", m.rows(e)));
        for _ in 0..200 {
            if m.cursor() == n {
                break;
            }
            let side = if !m.strip(e) { Button::Down } else if m.cursor() < n { Button::Right } else { Button::Left };
            m.press(side, e, b);
        }
        assert_eq!(m.cursor(), n, "reached {text}");
        m.press(Button::Accept, e, b)
    }

    #[test]
    fn from_the_shop_to_the_sale() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(20_000, false));
        m.open(Screen::Shop(0));
        go(&mut m, &mut e, &mut b, "Graphics cards");
        for _ in 0..2 {
            go(&mut m, &mut e, &mut b, "Gecko 8G");
        }
        assert_eq!(m.rows(&e)[1].badge, Badge::Has(2));
        assert_eq!(m.press(Button::Back, &mut e, &mut b), None);
        go(&mut m, &mut e, &mut b, "Mining rigs");
        go(&mut m, &mut e, &mut b, "Rig 1");
        assert_eq!((b.0, e.stored.len(), e.rigs.len()), (12_000, 2, 1));
        assert_eq!(m.press(Button::Back, &mut e, &mut b), None);
        assert_eq!(m.press(Button::Back, &mut e, &mut b), Some(Request::Close));

        m.open(Screen::Phone);
        go(&mut m, &mut e, &mut b, "Rigs");
        assert_eq!(go(&mut m, &mut e, &mut b, "Rig 1"), Some(Request::Place(0)));
        e.rigs[0].spot = Some(Spot::default());

        m.open(Screen::Rig(0));
        m.press(Button::TabRight, &mut e, &mut b);
        assert_eq!(go(&mut m, &mut e, &mut b, "Fill slots"), Some(Request::Rebuild(0)));
        go(&mut m, &mut e, &mut b, "Turn on");
        assert_eq!(e.status(0), Status::Mining);
        e.skip_ahead(DAY_MINUTES);
        assert!(e.coins[0] > 0);

        go(&mut m, &mut e, &mut b, "Pay power bill");
        assert_eq!(e.bill(), 0);
        let before = b.0;
        m.open(Screen::Phone);
        let value = e.sale_value(0, e.coins[0]);
        go(&mut m, &mut e, &mut b, "Coins");
        go(&mut m, &mut e, &mut b, "Bitcoin");
        go(&mut m, &mut e, &mut b, "Sell");
        go(&mut m, &mut e, &mut b, "100%");
        assert_eq!((e.coins[0], b.0, e.sold), (0, before + value, value));
        // Back by the button on screen and by the key: the coin, the list, the home page, and there the app closes.
        assert_eq!(m.screen(), Some(Screen::PhoneCoin(0)));
        assert_eq!(go(&mut m, &mut e, &mut b, "Back"), None);
        assert_eq!(go(&mut m, &mut e, &mut b, "Back"), None);
        assert_eq!(m.screen(), Some(Screen::Phone));
        assert_eq!(m.press(Button::Back, &mut e, &mut b), Some(Request::Close));
    }

    #[test]
    fn buying_a_coin_and_selling_it_part_by_part() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(1_000, false));
        m.open(Screen::PhoneCoins);
        assert_eq!(m.rows(&e).len(), COINS + 2);
        go(&mut m, &mut e, &mut b, "Dogecoin");
        // With nothing to sell, the button is locked and says why.
        go(&mut m, &mut e, &mut b, "Sell");
        assert_eq!((m.screen(), m.message.as_ref().unwrap().text.as_str()), (Some(Screen::PhoneCoin(4)), "Nothing to sell"));
        go(&mut m, &mut e, &mut b, "Buy");
        // BuckMe has more: the parts are of what is there, and never add the two.
        m.balances = Balances { wallet: Some(300), buckme: Some(1_000) };
        let texts = |m: &Menu, e: &State| m.rows(e).iter().map(|l| l.text.clone()).collect::<Vec<_>>();
        assert_eq!(texts(&m, &e), ["10% · $100", "25% · $250", "50% · $500", "100% · $1,000", "Back"]);
        go(&mut m, &mut e, &mut b, "50%");
        assert_eq!((b.0, e.paid[4], m.screen()), (500, 500.0, Some(Screen::PhoneCoin(4))));
        assert!((e.in_dollars(4, e.coins[4]) - 495.0).abs() < 0.01);
        go(&mut m, &mut e, &mut b, "Sell");
        assert_eq!(texts(&m, &e)[3], "100% · $490");
        go(&mut m, &mut e, &mut b, "25%");
        assert_eq!((b.0, e.paid[4].round()), (622, 375.0));
        go(&mut m, &mut e, &mut b, "Sell");
        go(&mut m, &mut e, &mut b, "100%");
        assert_eq!((b.0, e.coins, e.paid, e.sold), (989, [0; COINS], [0.0; COINS], 489));
    }

    #[test]
    fn with_no_money_or_with_one_dollar_nothing_strange_is_bought() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(1, false));
        for (balances, can) in [(Balances::default(), 0), (Balances { wallet: Some(-5), buckme: None }, 0), (Balances { wallet: Some(1), buckme: Some(0) }, 1)] {
            m.open(Screen::PhoneBuy(0));
            m.balances = balances;
            assert_eq!(m.rows(&e).iter().filter(|l| l.can && l.action != Action::Back).count(), can);
            go(&mut m, &mut e, &mut b, "10%");
            assert_eq!((m.message.as_ref().unwrap().text.as_str(), e.coins[0]), (NO_MONEY, 0));
        }
        go(&mut m, &mut e, &mut b, "100%");
        assert!(b.0 == 0 && e.coins[0] > 0);
    }

    #[test]
    fn the_internet_can_be_turned_off_in_the_app() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(0, false));
        m.open(Screen::PhoneCoins);
        go(&mut m, &mut e, &mut b, "No internet");
        assert!(!e.market.online);
        go(&mut m, &mut e, &mut b, "Live prices: off");
        assert!(e.market.online);
        e.market.live = true;
        go(&mut m, &mut e, &mut b, "Live prices: on");
        assert!(!e.market.online && !e.market.live);
    }

    #[test]
    fn the_phone_boxes_a_rig_from_afar_with_its_cards() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(0, false));
        let slots = [Some(Card { model: 3, state: 0.7 }), None, Some(Card::new(1)), None, None, None];
        for i in 0..2 {
            e.rigs.push(Rig { slots, on: true, cooling: 2, spot: Some(Spot { x: i as f32, ..Default::default() }), ..Default::default() });
        }
        m.open(Screen::Phone);
        go(&mut m, &mut e, &mut b, "Rigs");
        go(&mut m, &mut e, &mut b, "Rig 2");
        assert_eq!(m.rows(&e).iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["Turn off", "Mine: Bitcoin", "Rename", "Box up", "Back"]);
        go(&mut m, &mut e, &mut b, "Turn off");
        assert_eq!((m.screen(), e.status(1)), (Some(Screen::PhoneRig(1)), Status::Off));
        assert_eq!(go(&mut m, &mut e, &mut b, "Box up"), Some(Request::Rebuild(1)));
        // Nothing is lost and the other rig does not change.
        assert_eq!((e.status(1), e.rigs[1].slots, e.rigs[1].cooling), (Status::Boxed, slots, 2));
        assert_eq!((e.status(0), b.0), (Status::Mining, 0));
        assert_eq!((m.screen(), m.message.as_ref().unwrap().text.as_str()), (Some(Screen::PhoneRigs), "Rig 2 is in its box with the cards"));
        assert_eq!(m.rows(&e)[1].value, "Place here");
        assert_eq!(go(&mut m, &mut e, &mut b, "Rig 2"), Some(Request::Place(1)));
        // The page of a rig that leaves its place while open still works.
        go(&mut m, &mut e, &mut b, "Rig 1");
        e.rigs[0].spot = None;
        assert_eq!(go(&mut m, &mut e, &mut b, "Place here"), Some(Request::Place(0)));
        go(&mut m, &mut e, &mut b, "Back");
        assert_eq!(m.screen(), Some(Screen::PhoneRigs));
    }

    #[test]
    fn the_coin_is_chosen_at_the_rig_and_on_the_phone() {
        let (mut m, mut e, mut b) = (Menu::default(), State { bad_luck: 0.0, ..State::new(3) }, Pocket(0, false));
        let slots = [Some(Card::new(1)), None, None, None, None, None];
        e.rigs = vec![Rig { slots, on: true, spot: Some(Spot::default()), ..Default::default() }];
        e.skip_ahead(100);
        let block = e.rigs[0].block;
        assert!(block > 0.0);
        m.open(Screen::Rig(0));
        m.press(Button::TabRight, &mut e, &mut b);
        assert_eq!(m.rows(&e)[3].value, "Bitcoin");
        go(&mut m, &mut e, &mut b, "Coin to mine");
        let l = m.rows(&e);
        assert_eq!(l.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["Bitcoin", "Dogecoin", "Litecoin", "Ethereum Classic"]);
        assert!(l[0].footer.ends_with("· Chosen") && l[1].footer.ends_with("loses the block in progress"), "{}", l[1].footer);
        assert_eq!(l[2].value, dollars(e.income_per_day(5, e.rigs[0].mh()) as i64));
        // The one it is already on: back to the controls, with the block as it was.
        m.press(Button::Accept, &mut e, &mut b);
        assert_eq!((m.screen(), m.cursor(), m.message.is_none(), e.rigs[0].block), (Some(Screen::Rig(0)), 3, true, block));
        go(&mut m, &mut e, &mut b, "Coin to mine");
        go(&mut m, &mut e, &mut b, "Litecoin");
        assert_eq!((m.screen(), m.message.as_ref().unwrap().text.as_str()), (Some(Screen::Rig(0)), "Will mine Litecoin"));
        assert_eq!((e.rigs[0].coin, e.rigs[0].block, e.status(0)), (5, 0.0, Status::Mining));
        // From afar, starting on the one of now; leaving changes nothing.
        m.open(Screen::PhoneRig(0));
        go(&mut m, &mut e, &mut b, "Mine: Litecoin");
        assert_eq!((m.screen(), m.cursor()), (Some(Screen::PhoneMine(0)), 2));
        go(&mut m, &mut e, &mut b, "Back");
        assert_eq!((m.screen(), e.rigs[0].coin), (Some(Screen::PhoneRig(0)), 5));
        go(&mut m, &mut e, &mut b, "Mine: Litecoin");
        go(&mut m, &mut e, &mut b, "Dogecoin");
        assert_eq!((m.screen(), e.rigs[0].coin), (Some(Screen::PhoneRig(0)), 4));
        e.skip_ahead(DAY_MINUTES);
        assert!(e.coins[4] > 0 && e.coins[0] == 0 && e.coins[5] == 0);
        // Without a card, what each 100 MH/s would make.
        e.rigs[0].slots = [None; SLOTS];
        go(&mut m, &mut e, &mut b, "Mine: Dogecoin");
        assert!(m.rows(&e)[0].value.ends_with(" · 100 MH/s") && !m.rows(&e)[0].value.starts_with("$0 "));
    }

    #[test]
    fn the_shop_charges_and_pays_the_price_of_the_day() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(10_000, false));
        m.open(Screen::ShopCards);
        assert_eq!((m.rows(&e)[0].value.as_str(), m.rows(&e)[0].footer.as_str()), ("$600", "Not owned"));
        e.market.quotes.iter_mut().for_each(|q| q.real = q.average * 1.2);
        assert_eq!((m.rows(&e)[0].value.as_str(), m.rows(&e)[0].footer.as_str()), ("$720", "Not owned · Market: +20%"));
        go(&mut m, &mut e, &mut b, "Gecko 4G");
        assert_eq!((b.0, m.rows(&e)[0].footer.as_str()), (9_280, "Owned: 1 · Market: +20%"));
        e.market.quotes.iter_mut().for_each(|q| q.real = q.average * 0.8);
        m.open(Screen::ShopSell);
        assert_eq!((m.rows(&e)[0].value.as_str(), m.rows(&e)[0].footer.as_str()), ("$240", "Condition: 100% · Market: -20%"));
        go(&mut m, &mut e, &mut b, "Gecko 4G");
        assert_eq!((b.0, e.stored.len()), (9_520, 0));
    }

    #[test]
    fn renaming_on_the_phone_keyboard() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(0, false));
        e.rigs = vec![Rig { spot: Some(Spot { x: -672.0, y: 1379.0, ..Default::default() }), ..Default::default() }; 2];
        m.open(Screen::Phone);
        go(&mut m, &mut e, &mut b, "Rigs");
        go(&mut m, &mut e, &mut b, "Rig 2");
        go(&mut m, &mut e, &mut b, "Rename");
        assert_eq!((m.screen(), m.cursor(), m.draft.as_str()), (Some(Screen::PhoneName(1)), 10, ""));
        // Letter by letter, with the arrows only.
        fn key(m: &mut Menu, e: &mut State, b: &mut Pocket, text: &str) {
            let wanted = m.rows(e).iter().position(|l| l.text.to_lowercase() == text).unwrap();
            // Goes down to its line and moves sideways.
            let line = |t: usize| if t < KEY_SPACE { t / 10 } else { t.max(KEY_ERASE) - 46 };
            for _ in 0..20 {
                if m.cursor() != wanted {
                    m.press(if line(m.cursor()) == line(wanted) { Button::Right } else { Button::Down }, e, b);
                }
            }
            assert_eq!(m.cursor(), wanted, "{text}");
            m.press(Button::Accept, e, b);
        }
        for t in ["space", "a", "t", "t", "i", "c", "space", "space", "o", "f", "x", "erase", "space", "2"] {
            key(&mut m, &mut e, &mut b, t);
        }
        assert_eq!(m.draft, "Attic of 2");
        key(&mut m, &mut e, &mut b, "save");
        assert_eq!((m.screen(), e.name(1).as_str(), e.name(0).as_str()), (Some(Screen::PhoneRig(1)), "Attic of 2", "Rig 1"));
        // Leaving without saving changes nothing; the default name, or none, removes the custom one.
        go(&mut m, &mut e, &mut b, "Rename");
        assert_eq!(m.draft, "Attic of 2");
        m.type_text(Some('x'));
        assert_eq!((m.press(Button::Back, &mut e, &mut b), e.name(1).as_str()), (None, "Attic of 2"));
        for name in ["", "Rig 2"] {
            e.rigs[1].name = "Another".into();
            go(&mut m, &mut e, &mut b, "Rename");
            (0..9).for_each(|_| m.type_text(None));
            name.chars().for_each(|c| m.type_text(Some(c)));
            // Whoever types is already on Save.
            m.press(Button::Accept, &mut e, &mut b);
            assert_eq!((e.rigs[1].name.as_str(), e.name(1).as_str()), ("", "Rig 2"));
        }
    }

    #[test]
    fn on_the_keyboard_the_arrows_reach_every_key_and_return() {
        for t in 0..KEY_SAVE + 2 {
            assert_eq!(neighbor(neighbor(t, Button::Right), Button::Left), t);
        }
        let mut seen = vec![10];
        for i in 0..200 {
            let Some(&t) = seen.get(i) else { break };
            for b in [Button::Up, Button::Down, Button::Left, Button::Right] {
                let v = neighbor(t, b);
                if !seen.contains(&v) {
                    seen.push(v);
                }
            }
        }
        assert_eq!(seen.len(), KEY_SAVE + 2);
    }

    #[test]
    fn a_name_has_a_limit_and_only_letters_the_fonts_can_draw() {
        let (mut m, mut e) = (Menu::default(), State::new(3));
        m.type_text(Some('a'));
        assert_eq!(m.draft, "", "outside the page it does not write");
        e.rigs.push(Rig::default());
        m.enter(Screen::PhoneName(0), &e);
        "  shed~|of\n₿ zé, ABC-1.#ççççççççç".chars().for_each(|c| m.type_text(Some(c)));
        assert_eq!((m.draft.as_str(), m.draft.chars().count()), ("Shedof Zé ABC-1.#ç", NAME_MAX));
            }

    #[test]
    fn the_rig_says_where_it_is() {
        let mut e = State::new(3);
        let mut at = |property, x, y| {
            e.rigs = vec![Rig { property, spot: Some(Spot { x, y, ..Default::default() }), ..Default::default() }];
            e.local(0)
        };
        assert_eq!(at(0, -671.89, 1379.42), "Crosstown");
        assert_eq!(at(2, -671.89, 1379.42), "Apartment · Crosstown");
        assert_eq!(at(6, -1444.0, 2986.4), "Belville House");
        assert_eq!(at(14, -6661.0, -263.7), "Capri");
        assert_eq!(at(15, 595.1, 378.9), "Star Island · Starfish Island");
        assert_eq!(at(200, 595.1, 378.9), "Starfish Island");
        e.rigs[0].spot = None;
        assert_eq!(e.local(0), "");
    }

    #[test]
    fn with_no_money_or_a_busy_game_nothing_changes() {
        for (balance, busy) in [(10, false), (999_999, true)] {
            let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(balance, busy));
            e.coins[0] = SAT;
            e.stored.push(Card { model: 0, state: 0.5 });
            let mut s = Rig::default();
            s.slots[0] = Some(Card { model: 3, state: 0.1 });
            e.rigs.push(s);
            e.overdue_bill = 500;
            let before = e.clone();
            for a in [Action::BuyCard(3), Action::BuyRig, Action::Repair(0), Action::Cool(0), Action::PayBill, Action::BuyCoin(1, 500)] {
                m.open(Screen::Shop(0));
                assert_eq!(m.run_action(a, &mut e, &mut b), None);
                assert!(!m.message.as_ref().unwrap().good, "{a:?}");
            }
            if busy {
                m.run_action(Action::SellCoin(0, 100), &mut e, &mut b);
                m.run_action(Action::SellCard(0), &mut e, &mut b);
            }
            assert_eq!((&e, b.0), (&before, balance));
        }
    }

    #[test]
    fn removing_returns_the_same_card_and_none_vanishes() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(0, false));
        let mut s = Rig::default();
        s.slots[2] = Some(Card { model: 1, state: 0.42 });
        e.rigs.push(s);
        m.open(Screen::Rig(0));
        assert_eq!(m.rows(&e)[2].photo, Photo::Card(1, true));
        go(&mut m, &mut e, &mut b, "Gecko 8G");
        assert_eq!(m.screen(), Some(Screen::Slot(0, 2)));
        assert_eq!(go(&mut m, &mut e, &mut b, "Remove"), Some(Request::Rebuild(0)));
        assert_eq!(m.screen(), Some(Screen::Rig(0)));
        assert_eq!(e.stored, vec![Card { model: 1, state: 0.42 }]);
        go(&mut m, &mut e, &mut b, "Empty");
        go(&mut m, &mut e, &mut b, "Gecko 8G");
        assert!(e.stored.is_empty() && e.rigs[0].slots[0] == Some(Card { model: 1, state: 0.42 }));
    }

    #[test]
    fn from_faulty_to_repair_and_back() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(10_000, false));
        let mut s = Rig { spot: Some(Spot::default()), ..Default::default() };
        s.slots = [Some(Card { model: 3, state: 0.0 }), Some(Card::new(1)), Some(Card { model: 0, state: 0.4 }), None, None, None];
        e.rigs.push(s);
        m.open(Screen::Rig(0));
        m.press(Button::TabRight, &mut e, &mut b);
        assert_eq!(go(&mut m, &mut e, &mut b, "Take out for repair"), Some(Request::Rebuild(0)));
        assert_eq!((e.stored.len(), e.rigs[0].cards(), m.message.as_ref().unwrap().text.as_str()), (2, 1, "2 removed"));
        // A burned card does not go back to a slot through "Fill".
        go(&mut m, &mut e, &mut b, "Fill");
        assert_eq!((e.stored.as_slice(), e.rigs[0].cards()), ([Card { model: 3, state: 0.0 }].as_slice(), 2));

        m.open(Screen::Shop(1));
        m.press(Button::TabLeft, &mut e, &mut b);
        let l = m.rows(&e);
        assert_eq!([(&*l[0].value, l[0].can), (&*l[1].value, l[1].can)], [("1 card", true), ("None", false)]);
        go(&mut m, &mut e, &mut b, "Leave");
        assert!(m.strip(&e));
        let l = m.rows(&e).remove(0);
        assert_eq!((l.price, l.footer.as_str(), l.badge, l.action.verb()), (Some(4_400), "Burned · Takes 24 h at the shop", Badge::Burned, "REPAIR"));
        m.press(Button::Accept, &mut e, &mut b);
        assert_eq!((b.0, e.stored.len(), e.repairs.as_slice()), (5_600, 0, [RepairJob { model: 3, shop: 1, minutes: 1440 }].as_slice()));
        assert_eq!((m.strip(&e), m.rows(&e)[0].text.as_str()), (false, "No faulty cards"));
        m.press(Button::Back, &mut e, &mut b);
        assert_eq!((m.tab(), m.rows(&e)[1].value.as_str()), (2, "Ready in 24 h"));
        go(&mut m, &mut e, &mut b, "Collect");
        assert_eq!(m.message.as_ref().unwrap().text, "Not ready yet");
        e.skip_ahead(1440);
        // Only at the shop where it was left.
        m.open(Screen::Shop(2));
        m.press(Button::TabLeft, &mut e, &mut b);
        assert_eq!((m.rows(&e)[1].can, m.rows(&e)[1].footer.as_str()), (false, "Your card is at Super Friki Inc."));
        m.open(Screen::Shop(1));
        m.press(Button::TabLeft, &mut e, &mut b);
        go(&mut m, &mut e, &mut b, "Collect");
        assert_eq!((e.stored.as_slice(), e.repairs.len(), b.0), ([Card::new(3)].as_slice(), 0, 5_600));
    }

    #[test]
    fn the_breaker_is_reset_at_the_rig_and_not_on_the_phone() {
        let (mut m, mut e, mut b) = (Menu::default(), State { bad_luck: 0.0, ..State::new(3) }, Pocket(0, false));
        e.rigs.push(Rig { slots: [Some(Card::new(3)); 6], on: true, spot: Some(Spot::default()), ..Default::default() });
        m.open(Screen::Rig(0));
        m.press(Button::TabRight, &mut e, &mut b);
        assert_eq!(m.rows(&e)[0].about, "Too much load for the district: the breaker will trip.");
        e.skip_ahead(10);
        assert_eq!((e.status(0), m.rows(&e)[0].text.as_str()), (Status::Breaker, "Reset breaker"));
        go(&mut m, &mut e, &mut b, "Reset");
        assert_eq!((m.message.as_ref().unwrap().text.as_str(), e.status(0)), ("Tripped again. Remove cards first", Status::Breaker));
        // It cannot be reset from the phone, but the rig can still go in its box.
        m.open(Screen::PhoneRigs);
        go(&mut m, &mut e, &mut b, "Rig 1");
        assert_eq!(m.cursor(), 1, "the cursor starts on what can be done");
        go(&mut m, &mut e, &mut b, "Reset");
        assert_eq!((m.message.as_ref().unwrap().text.as_str(), e.status(0)), ("Go to the rig to reset it", Status::Breaker));
        // With fewer cards it mines again.
        e.rigs[0].slots[4] = None;
        e.rigs[0].slots[5] = None;
        m.open(Screen::Rig(0));
        m.press(Button::TabRight, &mut e, &mut b);
        go(&mut m, &mut e, &mut b, "Reset");
        assert_eq!((m.message.as_ref().unwrap().text.as_str(), e.status(0)), ("Breaker reset", Status::Mining));
        e.rigs[0].tripped = true;
        m.run_action(Action::PackUp(0), &mut e, &mut b);
        e.rigs[0].spot = Some(Spot::default());
        assert_eq!(e.status(0), Status::Off, "the box clears the breaker");
    }

    #[test]
    fn a_boxed_rig_shows_the_local_power() {
        let (mut m, mut e) = (Menu::default(), State::new(3));
        e.rigs.push(Rig::default());
        m.open(Screen::PhoneRigs);
        assert_eq!(m.rows(&e)[0].note, "Boxed. Enter a home or garage.");
        m.here = Some("Hamlet");
        assert_eq!(m.rows(&e)[0].note, "Hamlet\nPower: weak, handles 1200 W");
    }

    #[test]
    fn fill_picks_the_best_and_respects_the_six_slots() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(0, false));
        e.rigs.push(Rig::default());
        e.stored = [0u8, 3, 1, 3, 2, 0, 0, 1].map(Card::new).to_vec();
        m.run_action(Action::Fill(0), &mut e, &mut b);
        assert_eq!(e.rigs[0].slots.map(|v| v.unwrap().model), [3, 3, 2, 1, 1, 0]);
        assert_eq!(e.stored.len(), 2);
    }

    #[test]
    fn a_shrinking_list_does_not_lose_the_cursor() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(0, false));
        e.stored = vec![Card::new(0); 3];
        m.open(Screen::Shop(3));
        m.press(Button::TabRight, &mut e, &mut b);
        m.press(Button::Accept, &mut e, &mut b);
        (0..5).for_each(|_| { m.press(Button::Right, &mut e, &mut b); });
        assert_eq!(m.cursor(), 2);
        for missing in [2, 1, 0, 0] {
            m.press(Button::Accept, &mut e, &mut b);
            assert_eq!(e.stored.len(), missing);
        }
        assert_eq!(b.0, 900);
    }

    #[test]
    fn good_messages_are_short_and_none_ends_with_a_period() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(500_000, false));
        e.stored = vec![Card { model: 1, state: 0.5 }; 8];
        e.coins[0] = SAT;
        e.overdue_bill = 500;
        e.rigs.push(Rig::default());
        use Action::*;
        for a in [BuyCard(0), BuyRig, SellCard(0), Repair(0), Fill(0), Toggle(0), ResetBreaker(0), RemoveCard(0, 0), InstallCard(0, 0, 0), Cool(0), PayBill, BuyCoin(1, 500), SellCoin(0, 100), Mine(0, 5)] {
            m.open(Screen::Shop(0));
            m.run_action(a, &mut e, &mut b);
            let r = m.message.as_ref().unwrap();
            assert!(r.good && r.text.chars().count() <= 22 && !r.text.ends_with('.'), "{a:?}: {}", r.text);
        }
    }

    #[test]
    fn numbers_like_the_game() {
        assert_eq!([dollars(0), dollars(950), dollars(4_053), dollars(1_234_567), dollars(-2_500)], ["$0", "$950", "$4,053", "$1,234,567", "-$2,500"]);
        assert_eq!(amount(2, 0), "0 SOL");
        assert_eq!([amount(0, 8_250_000), amount(5, 31_250_000_000), amount(4, 10_245_901_639_344)], ["0.0825 BTC", "312.50 LTC", "102,459 DOGE"]);
        assert_eq!([49_363.6, 999.0, 60.014, 0.803, 0.048_8].map(price), ["$49,364", "$999.00", "$60.01", "$0.8030", "$0.0488"]);
    }

    #[test]
    fn the_fourth_rig_is_the_last() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(200_000, false));
        for _ in 0..6 {
            m.open(Screen::Shop(1));
            go(&mut m, &mut e, &mut b, "Mining rigs");
            m.press(Button::Accept, &mut e, &mut b);
        }
        assert_eq!((e.rigs.len(), b.0), (4, 200_000 - 92_000));
        assert_eq!(m.message.as_ref().unwrap().text, "Owned");
    }

    #[test]
    fn the_strip_moves_sideways_and_the_list_up_and_down() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(0, false));
        use Button::*;
        let mut steps = |m: &mut Menu, keys: &[Button]| -> Vec<usize> {
            keys.iter().map(|k| { m.press(*k, &mut e, &mut b); m.cursor() }).collect()
        };
        m.open(Screen::Shop(0));
        assert_eq!(steps(&mut m, &[Right, Down, Left, Down, Up]), [0, 1, 1, 0, 1]);
        m.open(Screen::ShopCards);
        assert_eq!(steps(&mut m, &[Left, Right, Down, Up, Right, Right, Right, Left]), [0, 1, 1, 1, 2, 3, 3, 2]);
    }

    #[test]
    fn with_no_stored_card_selling_says_why() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(0, false));
        m.open(Screen::Shop(0));
        m.press(Button::TabRight, &mut e, &mut b);
        m.press(Button::Accept, &mut e, &mut b);
        assert_eq!((m.screen(), m.message.is_some()), (Some(Screen::Shop(0)), true));
    }

    #[test]
    fn a_locked_rig_says_why() {
        let (mut m, mut e, mut b) = (Menu::default(), State::new(3), Pocket(200_000, false));
        m.open(Screen::ShopRigs);
        m.press(Button::Right, &mut e, &mut b);
        m.press(Button::Accept, &mut e, &mut b);
        assert_eq!((e.rigs.len(), m.message.as_ref().unwrap().good), (0, false));
    }
}
