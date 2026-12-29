//! Draws the screens into preview/<language>/ to look at them without the game:
//!
//! cargo run --release -p bitvice-core --example screens -- [width height] [language]
//!
//! The shop and the rig come out at the size of the given screen; the app comes out as on the phone glass (576 x 1024
//! stretched). The language is one of the files in core/lang, like "fr"; without it, English.
use bitvice_core::lang::{lang, speak, t, Lang};
use bitvice_core::{economy::*, figures::*, market::*, menu::*, painting::*, png::png};

struct Frame {
    w: usize,
    h: usize,
    px: Vec<f32>,
}

impl Frame {
    fn new(w: usize, h: usize, color: [f32; 3]) -> Self {
        Frame { w, h, px: (0..w * h).flat_map(|_| color).collect() }
    }

    /// Puts the image in this rectangle, blending the four neighboring pixels as the graphics card does.
    fn put(&mut self, px: &[u8], iw: usize, ih: usize, [x, y, w, h]: [f32; 4]) {
        for ty in (y.max(0.0) as usize)..((y + h).round() as usize).min(self.h) {
            for tx in (x.max(0.0) as usize)..((x + w).round() as usize).min(self.w) {
                let u = ((tx as f32 + 0.5 - x) / w * iw as f32 - 0.5).clamp(0.0, iw as f32 - 1.0);
                let v = ((ty as f32 + 0.5 - y) / h * ih as f32 - 0.5).clamp(0.0, ih as f32 - 1.0);
                let (x0, y0) = (u as usize, v as usize);
                let (fx, fy) = (u - x0 as f32, v - y0 as f32);
                let mut c = [0.0f32; 4];
                for (dx, dy, p) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
                    let i = ((y0 + dy).min(ih - 1) * iw + (x0 + dx).min(iw - 1)) * 4;
                    (0..4).for_each(|k| c[k] += px[i + k] as f32 * p);
                }
                let a = c[3] / 255.0;
                let i = (ty * self.w + tx) * 3;
                (0..3).for_each(|k| self.px[i + k] = self.px[i + k] * (1.0 - a) + c[k] * a);
            }
        }
    }

    fn store_away(&self, name: &str) {
        let px: Vec<u8> = self.px.chunks(3).flat_map(|p| [p[0] as u8, p[1] as u8, p[2] as u8, 255]).collect();
        std::fs::write(format!("preview/{}/{name}.png", lang().code()), png(self.w, self.h, &px)).unwrap();
    }
}

struct Nothing;
impl Wallet for Nothing {
    fn balance(&mut self) -> Option<i64> { None }
    fn charge(&mut self, _: i64) -> Result<(), Refusal> { Err(Refusal::Busy) }
    fn receive(&mut self, _: i64) -> Result<(), Refusal> { Err(Refusal::Busy) }
}

fn main() {
    let n: Vec<f32> = std::env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
    let viewport = Viewport { w: *n.first().unwrap_or(&1920.0), h: *n.get(1).unwrap_or(&1080.0) };
    let gray = [110.0, 118.0, 124.0];
    speak(Lang::ALL.into_iter().find(|l| std::env::args().any(|a| a == l.code())).unwrap_or_default());
    std::fs::create_dir_all(format!("preview/{}", lang().code())).unwrap();
    let keyboard = Hints {
        accept: Hint::Key(0x0D), back: Hint::Key(0xA2), tab_left: Hint::Key(0x51), tab_right: Hint::Key(0x45),
        turn_left: Hint::Key(0x52), turn_right: Hint::Key(0x59), up: Hint::Key(0x26), down: Hint::Key(0x28),
        left: Hint::Key(0x25), right: Hint::Key(0x27),
    };
    let pad = Hints {
        accept: Hint::Pad("A"), back: Hint::Pad("B"), tab_left: Hint::Pad("LB"), tab_right: Hint::Pad("RB"),
        turn_left: Hint::Pad("X"), turn_right: Hint::Pad("Y"), ..keyboard
    };
    let playstation = Hints {
        accept: Hint::Pad("cross"), back: Hint::Pad("circle"), tab_left: Hint::Pad("L1"), tab_right: Hint::Pad("R1"),
        turn_left: Hint::Pad("square"), turn_right: Hint::Pad("triangle"), ..keyboard
    };
    // Without surprises: the scenes with trouble make their own.
    let mut e = State { bad_luck: 0.0, ..State::new(11) };
    for (i, slots) in [[Some(3), Some(3), Some(2), Some(2), Some(1), None], [Some(1), Some(1), Some(0), None, None, None], [None; 6]].iter().enumerate() {
        let mut s = Rig { on: i < 2, cooling: 2, ..Default::default() };
        // The first in an apartment; the second with a name, in a purchased house.
        let (property, x, y, name) = [(2, -671.9, 1379.4, ""), (4, -1001.5, 1070.5, "Grandma's Attic 2"), (0, 0.0, 0.0, "")][i];
        s.spot = (i < 2).then_some(Spot { x, y, ..Default::default() });
        (s.property, s.name) = (property, name.into());
        for (v, m) in slots.iter().enumerate() {
            s.slots[v] = m.map(|m| Card { model: m, state: [1.0, 0.82, 0.45, 0.93, 0.0, 1.0][v] });
        }
        e.rigs.push(s);
    }
    e.skip_ahead(2000);
    e.stored = vec![Card::new(1), Card { model: 0, state: 0.64 }, Card::new(3), Card { model: 2, state: 0.12 }];
    let mut new = State::new(3);

    let scene = |name: &str, screen: Screen, tab: usize, press_down: &[Button], message: Option<(&'static str, bool)>, d: &Hints, e: &mut State, s: Balances| {
        let mut m = Menu::default();
        m.open(screen);
        m.here = Some("Crosstown");
        m.balances = s;
        (0..tab).for_each(|_| { m.press(Button::TabRight, e, &mut Nothing); });
        press_down.iter().for_each(|b| { m.press(*b, e, &mut Nothing); });
        if let Some((text, good)) = message { m.say(t(text), good); }
        let t0 = std::time::Instant::now();
        let layers = paint(&m, e, s, d, viewport);
        println!("{name}: {} layers in {:.1} ms", layers.len(), t0.elapsed().as_secs_f64() * 1000.0);
        let glass = screen.on_phone();
        let mut q = if glass { Frame::new(864, 1536, [0.0; 3]) } else { Frame::new(viewport.w as usize, viewport.h as usize, gray) };
        for c in &layers {
            let [x, y, w, h] = c.pos;
            println!("    {:?} {:.0},{:.0} {:.0}x{:.0}{}", c.part, x, y, w, h, if glass { " (fractions of the glass)" } else { "" });
            let pos = if glass { [x * 864.0, y * 1536.0, w * 864.0, h * 1536.0] } else { c.pos };
            q.put(&c.canvas.px, c.canvas.w, c.canvas.h, pos);
        }
        q.store_away(name);
    };
    use Button::*;
    // Someone halfway there: the wallet pays for the cheap card, BuckMe pays for the expensive one, and nothing pays
    // for rig 4.
    let rich = Balances { wallet: Some(4_250), buckme: Some(18_730) };
    let poor = Balances { wallet: Some(343), buckme: Some(1_120) };
    let has_bought = Some(("Purchased", true));
    scene("shop", Screen::Shop(0), 0, &[], None, &keyboard, &mut e, rich);
    scene("shop-sell-tab", Screen::Shop(1), 1, &[], None, &pad, &mut e, rich);
    scene("shop-playstation", Screen::Shop(0), 0, &[], None, &playstation, &mut e, rich);
    scene("shop-sell-tab-no-cards", Screen::Shop(1), 1, &[], None, &keyboard, &mut new, poor);
    scene("shop-rigs-row", Screen::Shop(1), 0, &[Down], None, &keyboard, &mut e, rich);
    scene("shop-cards", Screen::ShopCards, 0, &[Right], has_bought, &keyboard, &mut e, rich);
    scene("shop-cards-end", Screen::ShopCards, 0, &[Right, Right, Right], None, &keyboard, &mut e, rich);
    scene("shop-cards-no-money", Screen::ShopCards, 0, &[Right, Right], None, &keyboard, &mut e, poor);
    scene("shop-rigs", Screen::ShopRigs, 0, &[], None, &keyboard, &mut e, Balances { wallet: Some(61_300), ..rich });
    scene("shop-sell", Screen::ShopSell, 0, &[Right], None, &keyboard, &mut e, rich);
    scene("shop-sell-empty", Screen::ShopSell, 0, &[], None, &keyboard, &mut new, poor);
    scene("rig-cards", Screen::Rig(0), 0, &[Down], None, &keyboard, &mut e, rich);
    scene("rig-controls", Screen::Rig(0), 1, &[Down, Down, Down, Down], Some(("Not enough money", false)), &keyboard, &mut e, rich);
    scene("slot-empty", Screen::Slot(0, 5), 0, &[Right], None, &keyboard, &mut e, rich);
    scene("slot-no-cards", Screen::Slot(0, 5), 0, &[], None, &keyboard, &mut new, poor);
    scene("slot-taken", Screen::Slot(0, 2), 0, &[Down], None, &keyboard, &mut e, rich);
    scene("phone", Screen::Phone, 0, &[], None, &keyboard, &mut e, rich);
    // Two weeks of prices for each coin, up and down some 1% every six hours.
    let mut feed = Feed::default();
    for (c, prices) in feed.prices.iter_mut().enumerate() {
        let (mut seed, mut price) = (c as u64 * 7919 + 5, LIST[c].base);
        *prices = Some((0..56).map(|_| {
            seed = (seed ^ seed << 13 ^ seed >> 7).wrapping_mul(0x2545_F491_4F6C_DD1D);
            price *= 1.0 + ((seed >> 40) as f64 / (1u64 << 24) as f64 - 0.5) * 0.04;
            price
        }).collect());
    }
    e.market.receive(&feed);
    e.coins[0] = 8_250_000;
    e.buy(4, 5_000);
    e.buy(5, 12_000);
    e.paid[5] *= 1.3;
    scene("phone-day", Screen::Phone, 0, &[], None, &keyboard, &mut e, rich);
    scene("phone-coins", Screen::PhoneCoins, 0, &[Down, Down, Down, Down], None, &keyboard, &mut e, rich);
    scene("phone-coin", Screen::PhoneCoin(0), 0, &[], None, &keyboard, &mut e, rich);
    scene("phone-coin-loss", Screen::PhoneCoin(5), 0, &[Down], Some(("Purchased", true)), &keyboard, &mut e, rich);
    scene("phone-coin-new", Screen::PhoneCoin(2), 0, &[Down], None, &keyboard, &mut e, rich);
    scene("phone-buy", Screen::PhoneBuy(4), 0, &[Down], None, &keyboard, &mut e, rich);
    scene("phone-sell", Screen::PhoneSell(0), 0, &[Down, Down], None, &keyboard, &mut e, rich);
    scene("phone-rigs", Screen::PhoneRigs, 0, &[Down, Down], None, &keyboard, &mut e, rich);
    scene("phone-rig", Screen::PhoneRig(0), 0, &[Down], None, &keyboard, &mut e, rich);
    scene("phone-mine", Screen::PhoneMine(0), 0, &[Down, Down], None, &keyboard, &mut e, rich);
    scene("rig-mine", Screen::Mine(0), 0, &[Down], None, &keyboard, &mut e, rich);
    scene("rig-controls-day", Screen::Rig(0), 1, &[Down, Down, Down], None, &keyboard, &mut e, rich);
    scene("shop-cards-day", Screen::ShopCards, 0, &[Right], None, &keyboard, &mut e, rich);
    scene("shop-sell-day", Screen::ShopSell, 0, &[Right], None, &keyboard, &mut e, rich);
    let mut other = e.clone();
    other.mine(1, 6);
    other.rigs[1].slots = [None; 6];
    scene("phone-mine-no-cards", Screen::PhoneMine(1), 0, &[], None, &keyboard, &mut other, rich);
    scene("phone-rig-etc", Screen::PhoneRig(1), 0, &[Down], Some(("Paid", true)), &keyboard, &mut other, rich);
    scene("phone-rig-named", Screen::PhoneRig(1), 0, &[Down], None, &keyboard, &mut e, rich);
    scene("phone-name-new", Screen::PhoneRig(0), 0, &[Down, Accept], None, &keyboard, &mut e, rich);
    scene("phone-name", Screen::PhoneRig(1), 0, &[Down, Accept, Down, Down, Down, Down, Down], None, &keyboard, &mut e, rich);
    let mut four = e.clone();
    four.rigs.push(four.rigs[0].clone());
    four.rigs[2] = four.rigs[1].clone();
    scene("phone-four", Screen::PhoneRigs, 0, &[Down], None, &keyboard, &mut four, rich);
    for s in &mut four.rigs {
        // The worst name instead of the most common longest one.
        (s.name, s.property, s.spot) = ("W".repeat(NAME_MAX), 12, Some(Spot { x: 1000.0, y: -1700.0, ..Default::default() }));
    }
    four.rigs.iter_mut().for_each(|s| s.coin = 6);
    println!("{}", four.local(0));
    scene("phone-worst-list", Screen::PhoneRigs, 0, &[Down], None, &keyboard, &mut four, rich);
    scene("phone-worst-rig", Screen::PhoneRig(1), 0, &[], None, &keyboard, &mut four, rich);
    scene("phone-worst-name", Screen::PhoneRig(0), 0, &[Down, Accept], None, &keyboard, &mut four, rich);
    scene("shop-worst", Screen::ShopRigs, 0, &[Left, Left, Left], None, &keyboard, &mut four, rich);
    scene("rig-name", Screen::Rig(1), 1, &[], None, &keyboard, &mut e, rich);
    scene("slot-name", Screen::Slot(1, 5), 0, &[], None, &keyboard, &mut e, rich);
    scene("phone-boxed", Screen::PhoneRigs, 0, &[Accept, Down, Down, Accept], None, &keyboard, &mut e.clone(), rich);
    // Repair, breaker, power outage and the power of the district.
    let mut bad = e.clone();
    bad.repairs = vec![RepairJob { model: 2, shop: 1, minutes: 0 }, RepairJob { model: 0, shop: 1, minutes: 300 }];
    bad.stored.push(Card { model: 3, state: 0.0 });
    scene("shop-repair-tab", Screen::Shop(1), 2, &[], None, &keyboard, &mut bad, rich);
    scene("shop-repair-collect", Screen::Shop(1), 2, &[Down], Some(("Ready in 24 h", true)), &keyboard, &mut bad, rich);
    scene("shop-repair", Screen::ShopRepair, 0, &[Right], None, &keyboard, &mut bad, rich);
    scene("shop-repair-burned", Screen::ShopRepair, 0, &[Right, Right, Right], None, &keyboard, &mut bad, rich);
    bad.rigs[0].tripped = true;
    for (p, state) in bad.rigs[0].slots.iter_mut().flatten().zip([1.0, 0.82, 0.45, 0.93, 0.0]) { p.state = state; }
    scene("rig-breaker", Screen::Rig(0), 1, &[], None, &keyboard, &mut bad, rich);
    scene("slot-burned", Screen::Slot(0, 4), 0, &[], None, &keyboard, &mut bad, rich);
    scene("phone-breaker", Screen::PhoneRig(0), 0, &[], None, &keyboard, &mut bad, rich);
    bad.outages = vec![Outage { district: "Crosstown", minutes: 170 }];
    scene("phone-outage", Screen::PhoneRigs, 0, &[], None, &keyboard, &mut bad, rich);
    scene("phone-rig-outage", Screen::PhoneRig(0), 0, &[], None, &keyboard, &mut bad, rich);
    scene("phone-power", Screen::PhonePower, 0, &[], None, &keyboard, &mut e, rich);
    scene("phone-message", Screen::Phone, 0, &[], Some(("No bill to pay", false)), &keyboard, &mut e, rich);
    scene("phone-new", Screen::Phone, 0, &[], None, &keyboard, &mut new, poor);
    scene("phone-coins-offline", Screen::PhoneCoins, 0, &[Up, Up], None, &keyboard, &mut new, poor);
    scene("phone-sell-new", Screen::PhoneSell(6), 0, &[], None, &keyboard, &mut new, poor);

    for (name, hints) in [("move", &keyboard), ("move-xbox", &pad), ("move-playstation", &playstation)] {
        let mut q = Frame::new(viewport.w as usize, viewport.h as usize, gray);
        for c in paint_moving(hints, viewport) {
            q.put(&c.canvas.px, c.canvas.w, c.canvas.h, c.pos);
        }
        q.store_away(name);
    }
    let mut q = Frame::new(864, 1536, [0.0; 3]);
    for c in paint_splash() {
        q.put(&c.canvas.px, c.canvas.w, c.canvas.h, [0.0, c.pos[1] * 1536.0, 864.0, c.pos[3] * 1536.0]);
    }
    q.store_away("phone-opening");
    let i = app_icon();
    let mut q = Frame::new(i.w, i.h, gray);
    q.put(&i.px, i.w, i.h, [0.0, 0.0, i.w as f32, i.h as f32]);
    q.store_away("icon-app");
    // The map icon: at the size it is delivered and at the minimap's, over dark, medium and light ground.
    let i = map_icon();
    let mut q = Frame::new(192, 128, gray);
    for (n, tone) in [30.0, 118.0, 215.0].into_iter().enumerate() {
        for y in n * 128 / 3..(n + 1) * 128 / 3 {
            q.px[y * 192 * 3..(y + 1) * 192 * 3].fill(tone);
        }
        q.put(&i.px, i.w, i.h, [148.0, n as f32 * 42.0 + 9.0, 24.0, 24.0]);
    }
    q.put(&i.px, i.w, i.h, [0.0, 0.0, 128.0, 128.0]);
    q.store_away("icon-map");
}
