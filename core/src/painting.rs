//! The finished screens, in layers. The shop, the rig and the slot follow the game's gun store: the list (screens
//! 000554 and 000929) and the strip of tiles (000251 and 000297), with the meter panel (000537). BitVice follows the
//! phone's crypto app (000911 and 000678). Sizes and colors were checked on 4K captures of the game. Everything here
//! is in a height of 1080. The phone glass is 864 by 1536.

use crate::economy::*;
use crate::power::grid;
use crate::figures::{self, dimmed, figure, Hint, CARDS, CARDS_ON_TILE};
use crate::lang::{place, plural, t};
use crate::letter::{fit, cap_height, measure, wrap, Face, Align, Text};
use crate::market;
use crate::menu::*;
use crate::canvas::{Contour, Color, Canvas, Paint};
use crate::tf;

type Rgb = (u8, u8, u8);

const LIGHT: Color = (249, 249, 249, 1.0);
const WHITE: Color = (255, 255, 255, 1.0);
const TEXT: Color = (230, 230, 230, 1.0);
const FAINT: Color = (171, 171, 171, 1.0);
const DISABLED: Color = (103, 103, 103, 1.0);
const DARK: Color = (32, 32, 44, 1.0);
const BLACK: Color = (17, 17, 17, 1.0);
const RED: Color = (216, 48, 58, 1.0);
const GREEN: Color = (122, 221, 149, 1.0);
const FROM_WALLET: Rgb = (119, 215, 119);
const FROM_BUCKME: Rgb = (194, 132, 255);

/// The buttons shown in the footer: the player's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hints {
    pub accept: Hint,
    pub back: Hint,
    pub tab_left: Hint,
    pub tab_right: Hint,
    pub turn_left: Hint,
    pub turn_right: Hint,
    pub up: Hint,
    pub down: Hint,
    pub left: Hint,
    pub right: Hint,
}

/// Each piece of the screen is one image: only what changed goes to the game again. The list and the glass may come in
/// two halves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Background,
    Photo,
    Header,
    Balances,
    List,
    ListBottom,
    Product,
    Panel,
    Buttons,
    Message,
    Move,
    GlassTop,
    GlassBottom,
}

pub struct Layer {
    pub part: Part,
    /// Corner and size in screen pixels; on the phone glass, in fractions of it.
    pub pos: [f32; 4],
    pub canvas: Canvas,
    /// A number made from the pixels: the same number means nothing changed.
    pub checksum: u64,
}

/// The game's screen: width and height in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub w: f32,
    pub h: f32,
}

impl Viewport {
    /// Pixels per unit. On a narrow screen the width decides: the menu needs 1280 units.
    pub fn scale(&self) -> f32 {
        (self.h / 1080.0).min(self.w / 1280.0).max(0.3)
    }
    fn units(&self) -> (f32, f32) {
        (self.w / self.scale(), self.h / self.scale())
    }
}

fn checksum(px: &[u8], w: usize) -> u64 {
    px.chunks_exact(8).fold(0xCBF2_9CE4_8422_2325 ^ w as u64, |h, b| {
        (h.rotate_left(5) ^ u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])).wrapping_mul(0x517C_C1B7_2722_0A95)
    })
}

/// A list larger than this comes in two halves. Delivering 0.9 MB to the game took at most 2.75 ms in 83 tries, one
/// image per frame.
const MAXIMUM: usize = 1 << 20;
/// The product in the middle of the screen is always whole, up to this size.
const PHOTO_MAX: usize = 2 << 20;

struct Sheet {
    scale: f32,
    ready: Vec<Layer>,
}

impl Sheet {
    /// A layer of this size at this place, in units; the corner lands on an exact pixel, or the letters blur.
    fn layer(&mut self, parts: [Part; 2], x: f32, y: f32, w: f32, h: f32, paints: impl FnOnce(&mut Canvas)) {
        let mut t = Canvas::new(w, h, self.scale);
        paints(&mut t);
        let pos = [(x * self.scale).round(), (y * self.scale).round(), t.w as f32, t.h as f32];
        self.put(parts, pos, t);
    }

    /// Stores the image, in two halves when it is large.
    fn put(&mut self, parts: [Part; 2], [x, y, w, h]: [f32; 4], t: Canvas) {
        if parts[0] == parts[1] || t.px.len() <= MAXIMUM {
            self.ready.push(Layer { part: parts[0], pos: [x, y, w, h], checksum: checksum(&t.px, t.w), canvas: t });
            return;
        }
        // How much of the screen one line of the image takes.
        let (scanline, k) = (t.h / 2, h / t.h as f32);
        let [up, down] = halves(&t, scanline);
        for (part, canvas, from) in [(parts[0], up, 0), (parts[1], down, scanline)] {
            let pos = [x, y + from as f32 * k, w, canvas.h as f32 * k];
            self.ready.push(Layer { part, pos, checksum: checksum(&canvas.px, canvas.w), canvas });
        }
    }
}

/// Hides these pixels without changing their color, so that neighbors blended with them do not darken.
fn hide(px: &mut [u8]) {
    px.chunks_exact_mut(4).for_each(|c| c[3] = 0);
}

/// Extra rows of the top half, under the start of the other one.
const EXCESS: usize = 2;

/// Cuts the image at this row. The game blends the edge of every image with black, half and half: the first row of a
/// piece comes out as a dark line, even with the other half underneath. So the top half goes on under the other one,
/// and the first row of the bottom half does not show: it keeps its color, with alpha 0. A translucent pixel must not
/// add up twice: the ones in the second repeated row stay only in the bottom half.
fn halves(t: &Canvas, scanline: usize) -> [Canvas; 2] {
    let (mut up, mut down) = (t.band(0, scanline + EXCESS), t.band(scanline, t.h));
    up.px[(scanline + 1) * t.w * 4..].chunks_exact_mut(4).filter(|c| c[3] < 255).for_each(|c| c[3] = 0);
    hide(&mut down.px[..t.w * 4]);
    [up, down]
}

// The game's letters -------------------------------------------------------------------------------------------------------

fn style(size: f32, face: Face, gap: f32, color: Color) -> Text {
    Text { size, face, color, side: Align::Left, gap, outline: 0.0, edge: (BLACK.0, BLACK.1, BLACK.2) }
}
/// One-line title and product name (MENU_SUBHEADER, STORE_TEXT_TITLE).
fn title(color: Color) -> Text {
    style(36.0, Face::Narrow, 0.3, color)
}
/// Tabs, panel and meters.
fn narrow(color: Color) -> Text {
    style(26.0, Face::Narrow, 0.45, color)
}
/// List, sentences, counter and status.
fn normal(color: Color) -> Text {
    style(26.0, Face::Normal, -0.1, color)
}
/// Button hints.
fn heavy(color: Color) -> Text {
    style(26.0, Face::Heavy, 0.35, color)
}

impl Text {
    fn right(self) -> Self {
        Text { side: Align::Right, ..self }
    }
    fn middle(self) -> Self {
        Text { side: Align::Middle, ..self }
    }
    /// The game's outlines of value 8 and 12, as fractions of the letter size.
    fn outline_8(self) -> Self {
        Text { outline: self.size * 0.046, ..self }
    }
    fn outline_12(self) -> Self {
        Text { outline: self.size * 0.069, ..self }
    }
    fn width(&self, text: &str) -> f32 {
        measure(text, self.size, self.face, self.gap)
    }
    /// The text and the letter that go in this width: the letter shrinks up to a quarter, and only then the text is cut.
    fn fit(self, text: &str, width: f32) -> (String, Self) {
        let k = (width / self.width(text)).clamp(0.75, 1.0);
        let e = Text { size: self.size * k, gap: self.gap * k, ..self };
        // The spare tenth is for the rounding: a text shrunk to fit exactly must not be cut.
        (fit(text, e.size, e.face, e.gap, width + 0.1), e)
    }
}

/// "average" becomes "Average".
fn capitalized(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or(String::new(), |i| i.to_uppercase().chain(c).collect())
}

fn strength(c: Color, a: f32) -> Color {
    (c.0, c.1, c.2, a)
}
fn rgb(c: Color) -> Rgb {
    (c.0, c.1, c.2)
}

/// Text sitting on this line. Returns the width.
fn write_text(p: &mut Canvas, text: &str, x: f32, base: f32, e: Text) -> f32 {
    p.text(text, x, base - cap_height(e.face) * e.size, e)
}
/// The same, inside this width.
fn write_within(p: &mut Canvas, text: &str, x: f32, base: f32, e: Text, width: f32) -> f32 {
    let (text, e) = e.fit(text, width);
    write_text(p, &text, x, base, e)
}

/// The value of one of the game's gradients at this place in the box: the points are (place, strength).
fn ramp(points: &[(f32, f32)], t: f32) -> f32 {
    let i = points.iter().position(|p| t < p.0);
    match i {
        Some(0) => points[0].1,
        None => points[points.len() - 1].1,
        Some(i) => {
            let ((a, x), (b, y)) = (points[i - 1], points[i]);
            x + (y - x) * (t - a) / (b - a)
        }
    }
}

/// Where this place in the box (from 0 to 1) falls on a rotated gradient. The game rotates inside the box already
/// stretched, and its zero points up: the math matches the captures within 0.05.
fn rotated(u: f32, v: f32, degrees: f32) -> f32 {
    let (s, c) = (degrees + 90.0).to_radians().sin_cos();
    0.5 + (u - 0.5) * c + (v - 0.5) * s
}

/// Every layer of the menu's top screen.
pub fn paint(menu: &Menu, e: &State, balances: Balances, hints: &Hints, viewport: Viewport) -> Vec<Layer> {
    match menu.screen() {
        None => Vec::new(),
        Some(t) if t.on_phone() => glass(|p| app(p, menu, e, t)),
        Some(t) => game_screen(menu, e, balances, hints, viewport, t),
    }
}

// The shop, the rig and the slot -------------------------------------------------------------------------------------------

/// The two screen layouts of the gun store. Parts of one do not go into the other.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    List,
    Strip,
}

const MARGIN: f32 = 32.0;
/// All of the game's text starts one pixel after the edge of its box.
const X: f32 = MARGIN + 1.0;
/// Margin around each layer, so that the outline of the letters is not cut.
const SLACK: f32 = 8.0;

/// The strength of the dark veil at this place on the screen (from 0 to 1 both ways).
fn veil(manner: Style, u: f32, v: f32) -> f32 {
    match manner {
        // 000251@239-300: a column 1125 parts of 2160 wide.
        Style::List => ramp(&[(0.13, 1.0), (0.37, 0.5), (0.6, 0.0)], rotated(u * 2160.0 / 1125.0, v, -65.0)),
        // 000251@132-205: a gradient in each left corner, over 1625 parts of 2160. It is the one in captures 112s and
        // 121s.
        Style::Strip => {
            let v = 2.0 * v.min(1.0 - v);
            ramp(&[(0.0, 1.0), (0.15, 0.7), (0.35, 0.0)], rotated(u * 2160.0 / 1625.0, v, -60.0))
        }
    }
}

/// The background: the game, blurred and almost black, as in the shop, with the veil on top. It goes small and the
/// game stretches it.
fn background(manner: Style, viewport: Viewport) -> Layer {
    let mut canvas = Canvas::new(192.0, 108.0, 1.0);
    canvas.per_pixel(0.0, 0.0, 192.0, 108.0, |u, v| {
        let brightness = 5.0 + 15.0 * (-((u - 0.73) / 0.2).powi(2) - ((v - 0.03) / 0.16).powi(2)).exp();
        let a = veil(manner, u, v);
        let m = |c: u8| (brightness + (c as f32 - brightness) * a + 0.5) as u8;
        (m(DARK.0), m(DARK.1), m(DARK.2), 1.0)
    });
    Layer { part: Part::Background, pos: [0.0, 0.0, viewport.w, viewport.h], checksum: checksum(&canvas.px, canvas.w), canvas }
}

/// The big product in the middle of the screen, behind the texts and already with the veil.
fn big_product(f: &mut Sheet, photo: Photo, manner: Style, viewport: Viewport) {
    let Some((fig, alive)) = portrait(photo, false) else { return };
    let (w, h) = viewport.units();
    // A little over half the screen height, like the largest product in the captures.
    let k = 0.9;
    let (fw, fh) = (fig.w as f32 * k, fig.h as f32 * k);
    let (x, y) = (w / 2.0 - fw / 2.0, h * 0.44 - fh / 2.0);
    let scale = f.scale.min(1.0 / k).min((PHOTO_MAX as f32 / 4.0 / (fw * fh)).sqrt());
    let mut p = Canvas::new(fw, fh, scale);
    if alive {
        p.figure(fig, 0.0, 0.0, fw, fh, None, 1.0);
    } else {
        p.figure(&dimmed(fig), 0.0, 0.0, fw, fh, None, 1.0);
    }
    let (pw, ph) = (p.w, p.h);
    for (i, c) in p.px.chunks_exact_mut(4).enumerate().filter(|(_, c)| c[3] > 0) {
        let (u, v) = ((x + (i % pw) as f32 / pw as f32 * fw) / w, (y + (i / pw) as f32 / ph as f32 * fh) / h);
        let a = veil(manner, u, v);
        for (c, e) in c.iter_mut().zip([DARK.0, DARK.1, DARK.2]) {
            *c = (*c as f32 + (e as f32 - *c as f32) * a + 0.5) as u8;
        }
    }
    let e = f.scale;
    // Whole, never in halves: any seam shows in the middle of the product.
    f.put([Part::Photo; 2], [(x * e).round(), (y * e).round(), (fw * e).round(), (fh * e).round()], p);
}

/// The picture of a product, the big one or the tile's, and whether it works.
fn portrait(photo: Photo, tile: bool) -> Option<(&'static crate::canvas::Figure, bool)> {
    match photo {
        Photo::Nil => None,
        Photo::Rig => Some((figure(if tile { "rig_tile" } else { "rig" }), true)),
        Photo::Card(m, alive) => Some((figure(if tile { CARDS_ON_TILE } else { CARDS }[m as usize % CARDS.len()]), alive)),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Pocket {
    Wallet,
    BuckMe,
}

/// Where the money comes from: the wallet; if that is not enough, BuckMe.
fn pocket(s: Balances, price: i64) -> Option<Pocket> {
    let has = |v: Option<i64>| v.is_some_and(|v| v >= price);
    if has(s.wallet) {
        Some(Pocket::Wallet)
    } else {
        has(s.buckme).then_some(Pocket::BuckMe)
    }
}

struct Meter {
    name: &'static str,
    value: String,
    fraction: f32,
    /// In a comparison: where it is today and how much it changes. The value and the fraction are the new ones.
    today: Option<(f32, String)>,
}

/// The panel on the right: what the meters are about.
struct Panel {
    name: String,
    kind: String,
    meters: Vec<Meter>,
}

fn meter(name: &'static str, value: String, fraction: f64) -> Meter {
    Meter { name, value, fraction: fraction.clamp(0.0, 1.0) as f32, today: None }
}

/// Where the bar ends: a little above the best card, so that the tip mark does not leave it.
const MH_FULL: f64 = 400.0;
const WATTS_FULL: f64 = 500.0;

/// What it makes in a day and in which coin: $4,053 · LTC.
fn income(e: &State, coin: usize, mh: f64) -> String {
    format!("{} · {}", dollars(e.income_per_day(coin, mh) as i64), market::LIST[coin].ticker)
}

/// A card and what it makes with this coin: the one of its rig or, at the shop, the one that pays the most today.
fn of_card(e: &State, m: &Card, coin: usize) -> Panel {
    let f = m.record();
    let mh = f.mh * m.strength();
    let only_it = Rig { slots: std::array::from_fn(|i| (i == 0).then_some(Card::new(m.model))), ..Default::default() };
    Panel {
        name: f.name.to_uppercase(),
        kind: t("GRAPHICS CARD").into(),
        meters: vec![
            meter(t("CONDITION"), percent(m.state as f64), m.state as f64),
            meter(t("HASH RATE"), format!("{mh:.0} MH/s"), mh / MH_FULL),
            meter(t("POWER DRAW"), format!("{:.0} W", f.watts), f.watts / WATTS_FULL),
            meter(t("INCOME PER DAY"), income(e, coin, mh), mh / MH_FULL),
            meter(t("POWER COST PER DAY"), dollars(only_it.power_per_day() as i64), f.watts / WATTS_FULL),
        ],
    }
}

/// The same card after the repair, compared with today's.
fn of_repaired_card(e: &State, m: &Card) -> Panel {
    let coin = e.best_coin();
    let (today, mut new) = (of_card(e, m, coin), of_card(e, &Card::new(m.model), coin));
    let mh = m.record().mh * (1.0 - m.strength());
    let changes = [percent(1.0 - m.state as f64), format!("{mh:.0}"), String::new(), dollars(e.income_per_day(coin, mh) as i64), String::new()];
    for ((n, h), changes) in new.meters.iter_mut().zip(today.meters).zip(changes) {
        if n.fraction - h.fraction > 0.005 {
            n.today = Some((h.fraction, changes));
        }
    }
    new
}

/// The rig at work, with the coin it is on or the one being chosen.
fn of_rig(e: &State, i: usize, choosing: Option<u8>) -> Option<Panel> {
    let s = e.rigs.get(i)?;
    let coin = choosing.unwrap_or(s.coin);
    let progress = if coin == s.coin { s.progress() } else { 0.0 };
    let status = e.status(i);
    let (mh, watts, power) = if status == Status::Mining { (s.mh(), s.consumption(), s.power_per_day()) } else { (0.0, 0.0, 0.0) };
    // With the breaker down, what matters is what it would have to handle.
    let (wattage, limit) = (e.wattage(i), e.limit(i));
    let full = MH_FULL * SLOTS as f64;
    Some(Panel {
        name: e.name(i).to_uppercase(),
        kind: status.name().to_uppercase(),
        meters: vec![
            meter(t("HASH RATE"), format!("{mh:.0} MH/s"), mh / full),
            meter(t("PROPERTY LOAD"), format!("{wattage:.0} / {limit:.0} W"), wattage / limit),
            meter(t("INCOME PER DAY"), income(e, coin as usize, mh), mh / full),
            meter(t("POWER COST PER DAY"), dollars(power as i64), watts / (WATTS_FULL * SLOTS as f64)),
            meter(t("TEMPERATURE"), format!("{:.0} °C", s.temperature), (s.temperature as f64 - 20.0) / 85.0),
            meter(t("NEXT BLOCK"), percent(progress), progress),
        ],
    })
}

fn game_screen(menu: &Menu, e: &State, balances: Balances, hints: &Hints, viewport: Viewport, screen: Screen) -> Vec<Layer> {
    let rows = menu.rows(e);
    let cursor = menu.cursor().min(rows.len().saturating_sub(1));
    let l = &rows[cursor];
    let of_slot = |i: usize, v: usize| e.rigs.get(i).and_then(|s| s.slots[v]);
    let manner = if menu.strip(e) { Style::Strip } else { Style::List };
    // What is in the middle of the screen and what the meters are about.
    let (photo, panel) = match (screen, l.action) {
        (Screen::ShopCards, Action::BuyCard(m)) => {
            let mut p = of_card(e, &Card::new(m), e.best_coin());
            p.meters.remove(0);
            (l.photo, Some(p))
        }
        (_, Action::SellCard(n)) => (l.photo, e.stored.get(n).map(|p| of_card(e, p, e.best_coin()))),
        (_, Action::InstallCard(i, _, n)) => (l.photo, e.stored.get(n).zip(e.rigs.get(i)).map(|(p, s)| of_card(e, p, s.coin as usize))),
        (_, Action::Mine(i, coin)) => (Photo::Rig, of_rig(e, i, Some(coin))),
        (_, Action::Repair(n)) => (l.photo, e.stored.get(n).map(|p| of_repaired_card(e, p))),
        (Screen::Rig(i), Action::OpenSlot(..)) if l.photo != Photo::Nil => (l.photo, of_rig(e, i, None)),
        (Screen::Rig(i), _) => (Photo::Rig, of_rig(e, i, None)),
        (Screen::Slot(i, v), _) => match of_slot(i, v) {
            Some(p) => (Photo::Card(p.model, p.state > 0.0), Some(of_card(e, &p, e.rigs[i].coin as usize))),
            None => (Photo::Nil, None),
        },
        _ => (l.photo, None),
    };

    let mut f = Sheet { scale: viewport.scale(), ready: vec![background(manner, viewport)] };
    let (w, h) = viewport.units();
    big_product(&mut f, photo, manner, viewport);
    f.layer([Part::Header; 2], MARGIN - SLACK, 20.0, 748.0 + 2.0 * SLACK, 100.0, |p| header(p, menu, e, hints, screen, manner));
    let paid = l.price.map(|v| pocket(balances, v));
    // The locker, which is the empty slot, does not show money: nothing there is paid for.
    let cabinet = matches!(screen, Screen::Slot(..)) && manner == Style::Strip;
    if !cabinet && (balances.wallet.is_some() || balances.buckme.is_some()) {
        f.layer([Part::Balances; 2], w - MARGIN - 300.0, 20.0, 300.0 + SLACK, 86.0, |p| balances_block(p, balances, paid));
    }
    // From here down everything is counted from the foot of the screen.
    let y = |from_top: f32| h - 1080.0 + from_top;
    match manner {
        Style::List => {
            let height_px = (rows.len() - 1) as f32 * LIST_STEP + 66.0;
            f.layer([Part::List, Part::ListBottom], MARGIN, LIST_Y, 488.0, height_px, |p| list(p, &rows, cursor));
        }
        Style::Strip => {
            f.layer([Part::List; 2], MARGIN - 16.0, y(856.0), 748.0 + 32.0, 144.0, |p| strip(p, &rows, cursor, balances));
            let bill = above_the_tiles(l);
            // With no price above, the layer starts at the name.
            let header = if cabinet { 760.0 } else { 740.0 } - bill.len() as f32 * 33.8;
            f.layer([Part::Product; 2], MARGIN - SLACK, y(header), 748.0 + 2.0 * SLACK, 852.0 - header, |p| {
                product(p, l, &bill, cabinet, -header, (cursor, rows.len()), paid, balances);
            });
        }
    }
    if let Some(d) = panel {
        let header = 992.0 - 84.3 - METER_STEP * d.meters.len() as f32;
        // The layer starts on a whole pixel; the remainder goes inside it.
        f.layer([Part::Panel; 2], w - MARGIN - 418.0, y(header.floor()), 418.0, 992.0 - header.floor(), |p| meters(p, &d, header.fract()));
    }
    let first_time = matches!(screen, Screen::Shop(_) | Screen::Rig(_));
    let no_money = paid == Some(None);
    // The status at the foot and the buttons share the same line and the same layer. At the rig the sentence goes up
    // and gets the divider.
    let (from, base) = if manner == Style::List && !matches!(screen, Screen::Shop(_)) { (992.0, 1019.7) } else { (1012.0, 1043.0) };
    f.layer([Part::Buttons; 2], MARGIN - SLACK, y(from), w - 2.0 * MARGIN + 2.0 * SLACK, 1064.0 - from, |p| {
        footer(p, manner, l, menu.message.as_ref().filter(|r| !r.good), no_money, base - from);
        if base < 1043.0 {
            footer_divider(p, SLACK, 1036.5 - from);
        }
        let buttons = [(if first_time { t("EXIT") } else { t("BACK") }, vec![hints.back], true), (l.action.verb(), vec![hints.accept], l.can && !no_money)];
        footer_hints(p, &buttons, w - 2.0 * MARGIN + SLACK - 6.5, 1037.0 - from);
    });
    if let Some(r) = menu.message.as_ref().filter(|r| r.good) {
        message(&mut f, r, w, y(428.8));
    }
    f.ready
}

/// The name of the screen: on one line in the list, on two in the strip.
fn header(p: &mut Canvas, menu: &Menu, e: &State, hints: &Hints, screen: Screen, manner: Style) {
    let (before, name) = match screen {
        Screen::Shop(n) => (String::new(), place(SHOPS[n as usize % SHOPS.len()]).to_uppercase()),
        Screen::ShopCards => (t(SHOP_TABS[0]).into(), t("GRAPHICS CARDS").into()),
        Screen::ShopRigs => (t(SHOP_TABS[0]).into(), t("MINING RIGS").into()),
        Screen::ShopSell => (t(SHOP_TABS[1]).into(), t("USED CARDS").into()),
        Screen::ShopRepair => (t(SHOP_TABS[2]).into(), t("FAULTY CARDS").into()),
        Screen::Slot(i, v) => (e.name(i).to_uppercase(), tf!("SLOT {n}", n = v + 1)),
        Screen::Rig(i) => (t("MINING").into(), e.name(i).to_uppercase()),
        Screen::Mine(i) => (e.name(i).to_uppercase(), t("Coin to mine").to_uppercase()),
        _ => Default::default(),
    };
    let (x0, y0) = (X - MARGIN + SLACK, -20.0);
    let large = style(48.0, Face::Narrow, 0.35, TEXT);
    if let (Screen::Slot(i, v), Style::Strip) = (screen, manner) {
        // The locker: only the big title, without the path.
        let slot = format!(" - {}", tf!("SLOT {n}", n = v + 1));
        let (name, name_letter) = large.fit(&e.name(i).to_uppercase(), 747.0 - large.width(&slot));
        let x = x0 + write_text(p, &name, x0, y0 + 78.6, name_letter);
        write_text(p, &slot, x, y0 + 78.6, large);
        return;
    }
    let mut x = x0;
    if !before.is_empty() {
        let half = strength(TEXT, 0.5);
        x += write_within(p, &before, x, y0 + 59.0, title(half), 360.0) + 13.1;
        p.polygon(&[(x + 5.0, y0 + 28.0), (x + 10.0, y0 + 28.0), (x + 5.0, y0 + 64.0), (x, y0 + 64.0)], half);
        x += 21.0;
    }
    if manner == Style::Strip {
        write_within(p, &name, x0, y0 + 105.0, large, 747.0);
        return;
    }
    write_within(p, &name, x, y0 + 59.0, title(LIGHT), x0 + 747.0 - x);
    let names = menu.tabs();
    if names.is_empty() {
        return;
    }
    let y = y0 + 76.0;
    figures::button(p, hints.tab_left, SLACK, y + 2.0, 32.0, true);
    // Each text starts 37.1 after the end of the one before; the tab goes 17 past it on each side.
    let mut x = SLACK + 48.0 + 17.0;
    for (i, n) in names.iter().map(|n| t(n)).enumerate() {
        let e = narrow(if i == menu.tab() { BLACK } else { LIGHT });
        let w = e.width(n);
        tab(p, x, y, w, i > 0, i + 1 < names.len(), i == menu.tab());
        write_text(p, n, x, y + 27.4, e);
        x += w + 37.1;
    }
    figures::button(p, hints.tab_right, x - 37.1 + 19.8 + 16.3, y + 2.0, 32.0, true);
}

/// The trapezoid of the tab, measured pixel by pixel on a 4K frame: 83 degrees on each side that touches another tab,
/// straight at the ends. `x` and `w` are the text's. The border is thinner at the bottom and on the right; on the
/// selected one only the top and the left ones are visible.
fn tab(p: &mut Canvas, x: f32, y: f32, w: f32, left: bool, right: bool, chosen: bool) {
    let (up, down, thick, thin) = if chosen { (y + 0.75, y + 35.25, 1.25, 0.0) } else { (y + 0.5, y + 35.9, 1.5, 0.9) };
    let drops = (90f32 - 83.0).to_radians().tan();
    let e = |v: f32| x - if left { 12.65 + (v - y - 0.5) * drops } else { 16.25 };
    let d = |v: f32| x + w + if right { 19.3 - (v - y - 0.5) * drops } else { 19.8 };
    let frame = |from: f32, until: f32, a: f32, b: f32| [(e(from) + a, from), (d(from) - b, from), (d(until) - b, until), (e(until) + a, until)];
    let outside = frame(up, down, 0.0, 0.0);
    p.polygon(&outside, if chosen { LIGHT } else { strength(LIGHT, 0.1) });
    // The inner one, drawn in reverse, opens the hole.
    let mut inside = frame(up + thick, down - thin, thick, thin);
    inside.reverse();
    let mut edge = Contour::default();
    for q in [outside, inside] {
        edge.polygon(&q.map(|(x, y)| (x * p.scale, y * p.scale)));
    }
    p.paint(&mut edge, &Paint::Solid(if chosen { strength(DARK, 0.3) } else { strength(LIGHT, 0.2) }));
}

/// The player's money the way the game shows it: BuckMe above, wallet below, and dimmed the one that will not be used.
fn balances_block(p: &mut Canvas, s: Balances, paid: Option<Option<Pocket>>) {
    let uses = paid.unwrap_or(Some(if s.wallet.is_some() { Pocket::Wallet } else { Pocket::BuckMe }));
    let two = [(s.buckme, Pocket::BuckMe, "buckme", FROM_BUCKME), (s.wallet, Pocket::Wallet, "wallet", FROM_WALLET)];
    for (n, (v, b, icon, color)) in two.into_iter().filter(|d| d.0.is_some()).enumerate() {
        let (y, lit) = (n as f32 * 38.0 - 20.0, uses == Some(b));
        let canvas = if lit { LIGHT } else { DISABLED };
        write_text(p, &dollars(v.unwrap_or(0)), 300.0 - 43.4, y + 54.3, style(32.0, Face::Price, 0.0, canvas).right().outline_12());
        let (cx, cy) = (300.0 - 17.0, y + 45.0);
        p.circle(cx, cy, 16.5, strength(DARK, 0.6));
        p.frame_box(cx - 17.0, cy - 17.0, 34.0, 34.0, 17.0, 1.5, DARK);
        p.circle(cx, cy, 13.0, (49, 49, 49, 1.0));
        p.frame_box(cx - 13.0, cy - 13.0, 26.0, 26.0, 13.0, 1.5, DARK);
        p.figure(figure(icon), cx - 12.0, cy - 12.0, 24.0, 24.0, Some(if lit { color } else { rgb(DISABLED) }), 1.0);
    }
}

/// The gradient of the highlighted row, at -85 degrees, ends at its corners: the math matches three captures within
/// 0.01.
fn row_gradient(u: f32, v: f32) -> f32 {
    let (s, c) = 5f32.to_radians().sin_cos();
    0.5 + (rotated(u, v, -85.0) - 0.5) / (s + c)
}

const LIST_STEP: f32 = 62.5;
const LIST_Y: f32 = 158.0;
/// Where the name and the value of a list row fit.
const LINE_WIDTH: f32 = 454.0;

fn list(p: &mut Canvas, rows: &[Row], cursor: usize) {
    // The highlighted row comes last: it covers the divider of the one above.
    for n in (0..rows.len()).filter(|n| *n != cursor).chain([cursor]) {
        let (l, y) = (&rows[n], n as f32 * LIST_STEP);
        let color = match (n == cursor, l.can) {
            (false, true) => TEXT,
            (false, false) => FAINT,
            (true, true) => DARK,
            (true, false) => DISABLED,
        };
        if n == cursor {
            let full = if l.can { LIGHT } else { TEXT };
            p.per_pixel(0.0, y, 488.0, 64.0, |u, v| strength(full, ramp(&[(0.5, 1.0), (1.0, 0.3)], row_gradient(u, v))));
            p.frame_box(0.0, y, 488.0, 64.0, 0.0, 1.5, strength(LIGHT, 0.3));
        } else {
            p.per_pixel(0.0, y + 62.5, 488.0, 1.5, |u, _| strength(LIGHT, ramp(&[(0.54, 0.2), (1.0, 0.0)], u)));
        }
        let e = normal(color);
        // On the highlighted row the value falls on the dark end of the gradient: the gray of a disabled row would
        // vanish there.
        let v = if n == cursor { normal(DARK) } else { e };
        let vw = if l.value.is_empty() { 0.0 } else { write_within(p, &l.value, 471.0, y + 41.0, v.right(), (LINE_WIDTH - 16.0 - e.width(&l.text)).max(LINE_WIDTH / 2.0)) + 16.0 };
        write_within(p, &l.text, 17.0, y + 41.0, e, LINE_WIDTH - vw);
    }
}

fn footer_divider(p: &mut Canvas, x: f32, y: f32) {
    p.per_pixel(x, y, 748.0, 1.5, |u, _| strength(LIGHT, ramp(&[(0.54, 0.2), (1.0, 0.0)], u)));
}

/// Light at 30% over the blurred game, which is almost black. The veil does not count: in the captures the three tiles
/// have the same gray.
const TILE_BACKGROUND: Color = (78, 78, 78, 1.0);
const TILE_STEP: f32 = 240.0;
const IN_SIGHT: usize = 3;

/// Up to three tiles, the bar that says where the player is and the divider at the foot. The layer starts at (16,
/// 856).
fn strip(p: &mut Canvas, rows: &[Row], cursor: usize, balances: Balances) {
    let (x0, y0) = (16.0, 4.0);
    footer_divider(p, x0, 1002.0 - 856.0);
    if rows[0].photo == Photo::Nil {
        return;
    }
    let first = cursor.saturating_sub(IN_SIGHT - 1).max(cursor.min(1).min(rows.len().saturating_sub(IN_SIGHT))).min(cursor);
    for (n, l) in rows.iter().enumerate().skip(first).take(IN_SIGHT) {
        // The inner part; the ring of the selected one stays 3 outside.
        let (x, y, w, h) = (x0 + (n - first) as f32 * TILE_STEP + 3.0, y0 + 3.0, 230.0, 110.0);
        p.rect(x, y, w, h, TILE_BACKGROUND);
        if let Some((fig, alive)) = portrait(l.photo, true) {
            let (fw, fx) = (h * 2.0, x + (w - h * 2.0) / 2.0);
            let locked = l.badge == Badge::Locked;
            if alive && !locked {
                p.figure(fig, fx, y, fw, h, None, 1.0);
            } else {
                p.figure(&dimmed(fig), fx, y, fw, h, None, if locked { 0.45 } else { 1.0 });
            }
        }
        p.frame_box(x, y, w, h, 0.0, 1.5, strength(LIGHT, 0.3));
        if n == cursor {
            p.frame_box(x - 3.0, y - 3.0, w + 6.0, h + 6.0, 0.0, 3.0, LIGHT);
        }
        let no_money = l.can && l.price.is_some_and(|v| pocket(balances, v).is_none());
        if let Some((name, color)) = badge(l, no_money) {
            p.figure(figure(name), x + w - 36.0, y + h - 36.0, 32.0, 32.0, Some(color), 1.0);
        }
    }
    if rows.len() > IN_SIGHT {
        let part = 716.0 / rows.len() as f32;
        p.rounded(x0 + first as f32 * part, 988.0 - 856.0, part * IN_SIGHT as f32, 6.0, 3.0, strength(LIGHT, 0.2));
        let middle = 919.0 - 856.0;
        if first + IN_SIGHT < rows.len() {
            p.figure(figure("arrow"), x0 + 724.0 - 8.0, middle - 8.0, 16.0, 16.0, None, 1.0);
        }
        if first > 0 {
            p.figure(&flipped(figure("arrow")), x0 - 8.0 - 8.0, middle - 8.0, 16.0, 16.0, None, 1.0);
        }
    }
}

/// The arrow pointing the other way.
fn flipped(f: &crate::canvas::Figure) -> crate::canvas::Figure {
    let px = f.px.chunks(f.w * 4).flat_map(|l| l.chunks(4).rev().flatten().copied().collect::<Vec<u8>>());
    crate::canvas::Figure { w: f.w, h: f.h, px: px.collect() }
}

/// The figure in the corner of the tile and in the status at the foot, in the color the game gives it.
fn badge(l: &Row, no_money: bool) -> Option<(&'static str, Rgb)> {
    match l.badge {
        Badge::Locked => Some(("locked", rgb(DISABLED))),
        _ if no_money => Some(("no_money", rgb(RED))),
        Badge::Has(_) => Some(("owned", rgb(WHITE))),
        _ => None,
    }
}

/// How far the sentence at the foot goes.
const FOOTER_END: f32 = 746.0;

/// The foot, on the left: the status of the tile, with its mark, or the sentence of the list row. Whatever went wrong
/// shows up in its place.
fn footer(p: &mut Canvas, manner: Style, l: &Row, error: Option<&Message>, no_money: bool, base: f32) {
    let missing = Some(("no_money", rgb(RED)));
    let (text, icon) = match error {
        Some(r) if r.text == t(NO_MONEY) => (t(NO_MONEY), missing),
        Some(r) => (r.text.as_str(), Some(("locked", rgb(DISABLED)))),
        None if manner == Style::List => (if l.about.is_empty() { l.footer.as_str() } else { l.about }, None),
        None if no_money && l.can => (t(NO_MONEY), missing),
        None => (l.footer.as_str(), badge(l, false)),
    };
    let e = normal(TEXT).outline_12();
    let x = match icon {
        Some((name, color)) => {
            p.figure(figure(name), SLACK, base - 25.0, 32.0, 32.0, Some(color), 1.0);
            SLACK + 41.0
        }
        // In the strip, text without a mark starts at 41; the sentence of the list, at the margin.
        None if manner == Style::Strip => SLACK + 9.0,
        None => SLACK + 1.0,
    };
    write_within(p, text, x, base, e, FOOTER_END - x);
}

/// The description, already in lines: it sits between the name and the tiles.
fn above_the_tiles(l: &Row) -> Vec<String> {
    if l.about.is_empty() { Vec::new() } else { wrap(l.about, 26.0, Face::Normal, 600.0) }
}

/// The price, the name, the description and the counter, right above the tiles. `dy` goes from the height on the
/// screen to the height in the layer. In the locker, the type comes below the name.
#[allow(clippy::too_many_arguments)]
fn product(p: &mut Canvas, l: &Row, about: &[String], cabinet: bool, dy: f32, (cursor, total): (usize, usize), paid: Option<Option<Pocket>>, balances: Balances) {
    if l.photo == Photo::Nil {
        return;
    }
    let x = X - MARGIN + SLACK;
    // The first line of the description pushes the name up 36.2; each of the others, its own height.
    let goes_up = if about.is_empty() { 0.0 } else { 36.2 + (about.len() - 1) as f32 * 33.8 };
    let e = normal(TEXT).outline_12();
    for (i, s) in about.iter().enumerate() {
        write_text(p, s, x, dy + 843.4 - (about.len() - 1 - i) as f32 * 33.8, e);
    }
    if total > IN_SIGHT {
        let mut dir = SLACK + 711.2;
        for (text, a) in [(total.to_string(), 0.5), ("/".into(), 0.5), ((cursor + 1).to_string(), 1.0)] {
            dir -= write_text(p, &text, dir, dy + 843.4, Text { color: strength(TEXT, a), ..e }.right()) + 14.0;
        }
    }
    let name = title(LIGHT).outline_8();
    let base = if cabinet {
        write_text(p, t("GRAPHICS CARD"), x, dy + 841.3, style(32.0, Face::Narrow, 0.25, LIGHT).outline_8());
        799.9
    } else {
        836.3
    };
    write_within(p, &l.text.to_uppercase(), x, dy + base - goes_up, name, 541.0);
    if !l.value.is_empty() {
        let base = dy + 790.2 - goes_up;
        // With no money anywhere, the symbol is BuckMe's, as in the gun store.
        let from = paid.unwrap_or(Some(Pocket::Wallet));
        let buckme = from == Some(Pocket::BuckMe) || (from.is_none() && balances.buckme.is_some());
        let (icon, color) = if buckme { ("price_buckme", FROM_BUCKME) } else { ("price_wallet", FROM_WALLET) };
        p.figure(figure(icon), SLACK, base - 33.5, 40.0, 40.0, Some(color), 1.0);
        write_text(p, &l.value, SLACK + 49.0, base, style(48.0, Face::Price, 0.0, if from.is_some() { WHITE } else { DISABLED }).outline_8());
    }
}

const METER_STEP: f32 = 61.32;

fn meters(p: &mut Canvas, d: &Panel, y0: f32) {
    let (w, height_px) = (418.0, 84.3 + METER_STEP * d.meters.len() as f32);
    p.tone(0.0, y0, w, 72.6, 0.0, &Paint::Across(strength(DARK, 0.7), DARK));
    p.rect(0.0, y0 + 72.6, w, height_px - 72.6, strength(LIGHT, 0.1));
    p.frame_box(0.0, y0, w, height_px, 0.0, 1.5, strength(DARK, 0.3));
    write_within(p, &d.name, 13.0, y0 + 31.1, narrow(LIGHT), 390.0);
    write_within(p, &d.kind, 13.0, y0 + 59.5, narrow(FAINT), 390.0);
    for (i, m) in d.meters.iter().enumerate() {
        let base = y0 + 111.45 + i as f32 * METER_STEP;
        let edge = rgb(DARK);
        // The boxes of the numbers: only the left side is slanted, and they touch the bar.
        let (header, footer) = (base - 25.5, base + 6.0);
        let bbox = |p: &mut Canvas, x: f32, dir: f32, color: Color| p.polygon(&[(x + 3.9, header), (dir, header), (dir, footer), (x, footer)], color);
        // The fixed-width letter only has the numbers; with a unit, everything goes in the letter of the name.
        let number = |v: &str, color| {
            let face = if v.chars().all(|c| "0123456789.,$/".contains(c)) { Face::Fixed } else { Face::Narrow };
            Text { edge, ..style(26.0, face, 0.45, color).outline_12() }
        };
        let value = number(&m.value, TEXT);
        let x = 406.0 - 4.0 - value.width(&m.value) - 6.0;
        let mut end = x;
        if let Some((_, changes)) = &m.today {
            let e = number(changes, GREEN);
            let dx = x - 5.0 - e.width(changes);
            end = dx - 24.0;
            bbox(p, end, x + 4.0, DARK);
            p.figure(figure("goes_up"), dx - 17.0, base - 17.5, 16.0, 16.0, Some(rgb(GREEN)), 1.0);
            write_text(p, changes, dx, base, e);
        }
        bbox(p, x, 406.0, if m.today.is_some() { BLACK } else { DARK });
        write_text(p, &m.value, 402.0, base, value.right());
        write_within(p, m.name, 13.0, base, Text { edge, ..narrow(TEXT).outline_12() }, end - 13.0 - 6.0);
        // The bar of 12 has a thin dark line around the visible part.
        let (bx, by, bw) = (13.0, footer + 0.75, 392.0);
        p.frame_box(bx - 0.75, footer, bw + 1.5, 12.0, 0.0, 0.75, DARK);
        p.rect(bx, by, bw, 10.5, strength(LIGHT, 0.3));
        let tip = match &m.today {
            Some((today, _)) => {
                p.rect(bx, by, bw * m.fraction, 10.5, GREEN);
                p.rect(bx + bw * m.fraction - 0.6, by, 1.2, 10.5, BLACK);
                *today
            }
            None => m.fraction,
        };
        p.rect(bx, by, bw * tip, 10.5, LIGHT);
        let cx = bx + bw * tip;
        p.rect(cx - 3.0, footer + 6.4 - 10.5, 6.0, 21.0, BLACK);
        p.rect(cx - 1.75, footer + 6.4 - 9.25, 3.5, 18.5, LIGHT);
    }
}

/// The button hints, from right to left, with the text before the icon. `end` is where the last icon ends.
fn footer_hints(p: &mut Canvas, buttons: &[(&str, Vec<Hint>, bool)], end: f32, middle: f32) {
    let mut x = end;
    for (name, keys, can) in buttons {
        for d in keys.iter().rev() {
            x -= 30.0;
            figures::button(p, *d, x, middle - 15.0, 30.0, *can);
        }
        let e = heavy(if *can { LIGHT } else { DISABLED }).outline_12();
        x -= write_text(p, name, x - 10.5, middle + 9.3, e.right()) + 10.5 + 18.0;
    }
}

/// The message for what went well: only the text and the check mark, on the right, without a box, like the shop's
/// "Purchased".
fn message(f: &mut Sheet, r: &Message, w: f32, middle: f32) {
    let e = normal(LIGHT).outline_12();
    let wide = e.width(&r.text) + 58.0;
    f.layer([Part::Message; 2], w - 32.0 - wide, middle - 21.0, wide, 42.0, |p| {
        write_text(p, &r.text, wide - 43.0, 21.0 + 8.6, e.right());
        // The figure has a margin around it: at 32.2 the disc gets the game's 30 and ends at x 1886.
        p.figure(figure("done"), wide - 33.1, 4.9, 32.2, 32.2, None, 1.0);
    });
}

// The phone app ----------------------------------------------------------------------------------------------------------

const GLASS: (f32, f32) = (864.0, 1536.0);
/// Pixels in the image of the glass, with the same proportions. In the hand, the glass takes about 410 by 760 pixels
/// of the screen.
pub const GLASS_PIXELS: (usize, usize) = (576, 1024);
const PINK: Color = (249, 35, 166, 1.0);
const LILAC: Color = (229, 116, 203, 1.0);
const PURPLE: Color = (46, 8, 50, 1.0);
const EDGE: Color = (25, 5, 39, 0.6);
const ROSE: Color = (122, 243, 57, 1.0);
const DROPPED: Color = (255, 53, 56, 1.0);
/// Labels, names and buttons; coins and change; value of the operation; balance.
const LABEL: f32 = 44.0;
const COINS: f32 = 56.0;
const TRADE: f32 = 64.0;
const NUMBER: f32 = 104.0;

fn robin(size: f32, color: Color) -> Text {
    style(size, Face::Robin, 0.0, color)
}
fn strong(size: f32, color: Color) -> Text {
    let gap = if size == NUMBER { 0.7 } else if size == COINS { 0.5 } else if size == TRADE { -0.1 } else { 0.0 };
    style(size, Face::RobinStrong, gap, color)
}
/// The strong white letter in the largest of these sizes that fits the text, or in the last one.
fn that_fits(text: &str, text_sizes: &[f32], width: f32) -> Text {
    let e = |t: &f32| strong(*t, TEXT);
    text_sizes.iter().map(e).find(|e| e.width(text) <= width).unwrap_or(e(&text_sizes[text_sizes.len() - 1]))
}
/// The space an app text takes in the column, already with the negative margins of the file.
fn height_px(size: f32, margins: f32) -> f32 {
    1.3 * size + 4.0 - margins
}
/// Text centered at this height.
fn centered(p: &mut Canvas, text: &str, x: f32, middle: f32, e: Text) -> f32 {
    write_text(p, text, x, middle + 0.34 * e.size, e)
}

/// Paints the whole glass and delivers it in two halves, the top one a little under the other. Nothing underneath may
/// show: the image is fully opaque, except for the first row of the bottom half, which shows the top one (see
/// `halves`).
fn glass(paints: impl FnOnce(&mut Canvas)) -> Vec<Layer> {
    /// Repeated rows: on the tilted phone the seam does not fall on whole pixels of the screen.
    const EXCESS: usize = 4;
    let ((w, h), (points_w, points_h)) = (GLASS, GLASS_PIXELS);
    let mut p = Canvas::new(w, h, points_w as f32 / w);
    p.rect(0.0, 0.0, w, h, PURPLE);
    paints(&mut p);
    let middle = points_h / 2;
    [(Part::GlassTop, 0, middle + EXCESS), (Part::GlassBottom, middle, points_h)]
        .map(|(part, from, until)| {
            let (mut canvas, at) = (p.band(from, until), |scanline: usize| scanline as f32 / points_h as f32);
            if part == Part::GlassBottom {
                hide(&mut canvas.px[..points_w * 4]);
            }
            Layer { part, pos: [0.0, at(from), 1.0, at(until - from)], checksum: checksum(&canvas.px, canvas.w), canvas }
        })
        .into()
}

/// What shows on the glass while the app opens: its symbol, as in the game's crypto app.
pub fn paint_splash() -> Vec<Layer> {
    glass(|p| figures::coin(p, GLASS.0 / 2.0, GLASS.1 / 2.0, 168.0))
}

fn app(p: &mut Canvas, menu: &Menu, e: &State, screen: Screen) {
    p.figure(figure("background"), 0.0, 0.0, GLASS.0, GLASS.1, None, 1.0);
    let rows = menu.rows(e);
    // The tiles of the rigs and of the coins and the letters of the keyboard are buttons outside the stack; on the other
    // screens the stack has them all.
    let from = match screen {
        Screen::PhoneRigs => e.rigs.len(),
        Screen::PhoneCoins => market::COINS,
        Screen::PhoneMine(_) => rows.len() - 1,
        Screen::PhoneName(_) => KEY_SAVE,
        _ => 0,
    };
    let y = glass_buttons(p, &rows[from..], menu.cursor().checked_sub(from));
    match screen {
        Screen::PhoneCoins => coins(p, menu, e, &rows[..from], y),
        Screen::PhoneCoin(c) => one_coin(p, e, c as usize, y),
        Screen::PhoneBuy(c) | Screen::PhoneSell(c) => trade(p, menu, e, c as usize, &rows, y),
        Screen::PhoneRigs => rigs(p, menu, &rows[..from], y),
        Screen::PhoneRig(i) => one_rig(p, e, i, y),
        Screen::PhoneMine(i) => coins_of_rig(p, menu, e, i, &rows[..from], y),
        Screen::PhoneName(i) => keyboard(p, menu, &e.name(i), &rows[..from], y),
        Screen::PhonePower => power(p, menu, e, y),
        _ => home_page(p, e, y),
    }
    if let Some(r) = &menu.message {
        notice(p, r);
    }
}

/// The buttons stacked up to 40 from the end. Only the selected one is filled and has a ring. Returns where the stack
/// starts.
fn glass_buttons(p: &mut Canvas, rows: &[Row], picked: Option<usize>) -> f32 {
    let height = |l: &Row| if l.can { 111.2 } else { 128.0 };
    let start = GLASS.1 - 40.0 - rows.iter().map(height).sum::<f32>() - 8.0 * (rows.len() - 1) as f32;
    let mut y = start;
    for (n, l) in rows.iter().enumerate() {
        let h = height(l);
        let here = picked == Some(n);
        if here {
            p.frame_box(40.0, y, 784.0, h, 24.0, 4.0, LILAC);
            p.rounded(48.0, y + 8.0, 768.0, h - 16.0, 16.0, PINK);
        }
        let e = strong(LABEL, match (here, l.can) {
            (true, true) => DARK,
            (true, false) => strength(DARK, 0.7),
            (false, true) => LILAC,
            (false, false) => strength(LILAC, 0.6),
        });
        let side = if l.can { 0.0 } else { 80.0 };
        let (text, e) = e.fit(&l.text, 704.0 - side);
        let x = (GLASS.0 - e.width(&text) - side) / 2.0;
        if !l.can {
            p.figure(figure("padlock"), x, y + h / 2.0 - 32.0, 64.0, 64.0, Some(rgb(e.color)), e.color.3);
        }
        centered(p, &text, x + side, y + h / 2.0, e);
        y += h + 8.0;
    }
    start
}

/// The notice at the top of the glass: a light card with the app symbol (000384@92-186).
fn notice(p: &mut Canvas, r: &Message) {
    let e = style(52.0, Face::Normal, 0.0, DARK);
    let l = wrap(&r.text, e.size, e.face, 668.0);
    let height_px = 84.6 + (l.len() - 1) as f32 * 67.6;
    p.rounded(48.0, 48.0, 768.0, height_px, 16.0, LIGHT);
    figures::coin(p, 90.0, 48.0 + height_px / 2.0, 26.0);
    for (i, l) in l.iter().enumerate() {
        write_text(p, l, 134.0, 109.04 + i as f32 * 67.6, e);
    }
}

fn app_header(p: &mut Canvas, title: &str) {
    p.rect(0.0, 0.0, GLASS.0, 128.0, PURPLE);
    p.figure(figure("back"), 32.0, 40.0, 48.0, 48.0, Some(rgb(LILAC)), 1.0);
    let e = strong(LABEL, LILAC).middle();
    let (title, e) = e.fit(title, 620.0);
    centered(p, &title, 419.0, 64.0, e);
    // The brand, in the place of the one in the game's app: 58 by 80, at 48 from the edge.
    let badge = strong(80.0 / 0.93, LILAC);
    write_text(p, "₿", 787.0, 94.0, badge.middle());
}

fn tile(p: &mut Canvas, y: f32, h: f32) {
    // The image of the glass has two pixels for every 3: the bottom edge lands on a whole pixel, or it blurs.
    let h = ((y + h) / 3.0).round() * 3.0 - y;
    p.rounded(48.0, y, 768.0, h, 16.0, strength(PURPLE, 0.6));
    p.frame_box(48.0, y, 768.0, h, 16.0, 3.0, EDGE);
}

/// +4.2%
fn signed(v: f64) -> String {
    format!("{}{:.1}%", if v < 0.0 { "-" } else { "+" }, v.abs() * 100.0)
}

/// How much it went up or down, in green or red with a triangle in front, from `x` on or up to it.
fn moved(p: &mut Canvas, up: bool, text: &str, x: f32, y: f32, size: f32, side: Align) {
    let (k, m, color) = (size / COINS, if up { 1.0 } else { -1.0 }, if up { ROSE } else { DROPPED });
    let e = strong(size, color);
    let w = 76.0 * k + e.width(text);
    let x = match side {
        Align::Left => x,
        Align::Middle => x - w / 2.0,
        Align::Right => x - w,
    };
    let c = y - 19.1 * k;
    p.polygon(&[(x, c + 26.0 * k * m), (x + 30.0 * k, c - 26.0 * k * m), (x + 60.0 * k, c + 26.0 * k * m)], color);
    write_text(p, text, x + 76.0 * k, y, e);
}

const COIN_TILE: f32 = 593.2;

/// The coin card: symbol, name, price and how much it moved in a day.
fn coin_tile(p: &mut Canvas, e: &State, coin: usize, y: f32) {
    let (middle, change) = (GLASS.0 / 2.0, e.market.quotes[coin].change());
    tile(p, y, COIN_TILE);
    figures::crypto(p, coin, middle, y + 128.0, 72.0);
    write_text(p, market::LIST[coin].name, middle, y + 285.6, robin(LABEL, PINK).middle());
    write_text(p, &price(e.price(coin)), middle, y + 414.2, strong(NUMBER, TEXT).middle());
    moved(p, change >= 0.0, &signed(change), middle, y + 525.9, COINS, Align::Middle);
}

/// Label, number and divider: the piece of the app for any measure.
struct Measure {
    name: String,
    value: String,
    e: Text,
}

/// The measures spread evenly between `y0` and `y1`, with a divider between them.
fn measures(p: &mut Canvas, list: &[Measure], y0: f32, y1: f32) {
    let occupies: f32 = list.iter().map(|m| height_px(LABEL, 24.0) + height_px(m.e.size, 24.0)).sum::<f32>() + 2.0 * (list.len() - 1) as f32;
    let gap = ((y1 - y0 - occupies) / (3 * list.len() - 2) as f32).max(0.0);
    let mut y = y0;
    for (i, m) in list.iter().enumerate() {
        if i > 0 {
            // The image of the glass has two pixels for every 3: the line lands on whole pixels, or it blurs.
            let (point, rest) = ((y / 3.0).floor() * 3.0, y.rem_euclid(3.0));
            p.rect(72.0, if rest < 2.0 { point + rest.min(1.0) } else { point + 3.0 }, 720.0, 2.0, strength(LILAC, 0.4));
            y += 2.0 + gap;
        }
        for (text, e) in [(&m.name, robin(LABEL, LILAC)), (&m.value, m.e)] {
            write_within(p, text, 74.0, y - 10.0 + 0.99 * e.size, e, 716.0);
            y += height_px(e.size, 24.0) + gap;
        }
    }
}

fn home_page(p: &mut Canvas, e: &State, buttons: f32) {
    let w = 104.0 + measure("BitVice", LABEL, Face::Robin, 0.0) + 4.0 + 32.0;
    p.rounded(72.0, 64.0, w, 96.0, 48.0, PURPLE);
    figures::coin(p, 120.0, 112.0, 40.0);
    write_text(p, "BitVice", 178.0, 127.0, robin(LABEL, LILAC));
    let (now, yesterday) = e.total();
    let total = dollars(now as i64);
    write_text(p, &total, 74.0, 297.0, that_fits(&total, &[NUMBER, TRADE], 716.0));
    if yesterday > 0.0 {
        moved(p, now >= yesterday, &format!("{} · {}", gain(now - yesterday), signed(now / yesterday - 1.0)), 74.0, 384.6, COINS, Align::Left);
    }
    coin_tile(p, e, e.main_coin(), 396.0 + (buttons - 396.0 - COIN_TILE) / 2.0);
}

/// +$312
fn gain(v: f64) -> String {
    format!("{}{}", if v < 0.0 { "" } else { "+" }, dollars(v as i64))
}

/// One coin per line: its price, how much it moved in a day and what the player has of it.
fn coins(p: &mut Canvas, menu: &Menu, e: &State, rows: &[Row], buttons: f32) {
    app_header(p, t("Coins"));
    const BETWEEN: f32 = 18.0;
    let h = ((buttons - 24.0 - 144.0 + BETWEEN) / rows.len() as f32 / 3.0).floor() * 3.0 - BETWEEN;
    for (c, l) in rows.iter().enumerate() {
        let (y, change) = (144.0 + c as f32 * (h + BETWEEN), e.market.quotes[c].change());
        tile(p, y, h);
        if c == menu.cursor() {
            p.frame_box(40.0, y - 8.0, 784.0, h + 16.0, 24.0, 4.0, LILAC);
        }
        figures::crypto(p, c, 124.0, y + h / 2.0, 44.0);
        let (first, second) = (y + h / 2.0 - 10.0, y + h / 2.0 + 44.0);
        write_text(p, &l.text, 190.0, first, robin(LABEL, TEXT));
        write_text(p, &l.value, 782.0, first, strong(LABEL, TEXT).right());
        let has = if e.coins[c] > 0 { amount(c, e.coins[c]) } else { market::LIST[c].ticker.into() };
        write_within(p, &has, 190.0, second, robin(38.0, LILAC), 390.0);
        moved(p, change >= 0.0, &signed(change), 782.0, second, 38.0, Align::Right);
    }
}

/// The page of a coin: the chart of the week, and what the player has, paid and made with it.
fn one_coin(p: &mut Canvas, e: &State, coin: usize, buttons: f32) {
    app_header(p, market::LIST[coin].name);
    const TALL: f32 = 475.0;
    let q = &e.market.quotes[coin];
    tile(p, 152.0, TALL);
    figures::crypto(p, coin, 134.0, 234.0, 52.0);
    write_text(p, &price(q.price()), 210.0, 268.0, strong(NUMBER, TEXT));
    moved(p, q.change() >= 0.0, &signed(q.change()), 84.0, 352.0, COINS, Align::Left);
    write_text(p, t("in 24 h"), 782.0, 352.0, robin(LABEL, LILAC).right());
    chart(p, q, [84.0, 400.0, 540.0, 180.0]);

    let (has, paid, profit) = (e.coins[coin], e.paid[coin], e.profit(coin));
    let own = if has > 0 { format!("{} · {}", amount(coin, has), dollars(e.in_dollars(coin, has) as i64)) } else { amount(coin, 0) };
    // What was mined cost nothing: there is no percentage of nothing.
    let made = if paid >= 1.0 { format!("{} · {}", gain(profit), signed(profit / paid)) } else { gain(profit) };
    let measure = |name: &str, value: String, color: Color| Measure { name: name.into(), e: Text { color, ..that_fits(&value, &[TRADE, COINS, LABEL, 36.0], 716.0) }, value };
    let list = [
        measure(t("You own"), own, PINK),
        measure(t("You paid"), dollars(paid as i64), TEXT),
        if profit < 0.0 { measure(t("Loss"), made, DROPPED) } else { measure(t("Profit"), if has > 0 { made } else { dollars(0) }, if has > 0 { ROSE } else { TEXT }) },
    ];
    let (y, excess) = (152.0 + TALL, (buttons - 152.0 - TALL) / 14.0);
    measures(p, &list, y + excess, buttons - excess);
}

/// The prices of the week, from the oldest to now, with the highest and the lowest on the side.
fn chart(p: &mut Canvas, q: &market::Quote, [x, y, w, h]: [f32; 4]) {
    let prices: Vec<f64> = q.past.iter().copied().chain([q.price()]).collect();
    let (low, high) = prices.iter().fold((f64::MAX, 0.0f64), |(a, b), v| (a.min(*v), b.max(*v)));
    let height = |v: f64| y + h - if high > low { ((v - low) / (high - low)) as f32 } else { 0.5 } * h;
    let step = w / (prices.len() - 1).max(1) as f32;
    let line: Vec<(f32, f32)> = prices.iter().enumerate().map(|(i, v)| (x + i as f32 * step, height(*v))).collect();
    let floor = y + h + 24.0;
    let under: Vec<(f32, f32)> = line.iter().copied().chain([(x + w, floor), (x, floor)]).collect();
    p.polygon(&under, strength(PINK, 0.18));
    p.risk(&line, 6.0, PINK);
    // A disc on each corner, or the line shows a notch where it turns.
    line.iter().for_each(|(x, y)| p.circle(*x, *y, 3.0, PINK));
    p.circle(x + w, line[line.len() - 1].1, 9.0, TEXT);
    let small = robin(36.0, LILAC).right();
    write_text(p, &price(high), 782.0, y + 12.0, small);
    write_text(p, &plural("{n} day|{n} days", 7), 782.0, y + h / 2.0 + 12.0, Text { color: strength(LILAC, 0.6), ..small });
    write_text(p, &price(low), 782.0, y + h + 12.0, small);
}

/// How much to buy or to sell, with the count of the selected button.
fn trade(p: &mut Canvas, menu: &Menu, e: &State, coin: usize, rows: &[Row], buttons: f32) {
    let (name, change) = (market::LIST[coin].name, e.market.quotes[coin].change());
    let buying = matches!(menu.screen(), Some(Screen::PhoneBuy(_)));
    app_header(p, &if buying { tf!("Buy {coin}", coin = name) } else { tf!("Sell {coin}", coin = name) });
    const TALL: f32 = 184.0;
    tile(p, 152.0, TALL);
    figures::crypto(p, coin, 138.0, 244.0, 56.0);
    write_text(p, name, 222.0, 224.0, robin(LABEL, PINK));
    write_text(p, &price(e.price(coin)), 222.0, 298.0, strong(TRADE, TEXT));
    moved(p, change >= 0.0, &signed(change), 782.0, 298.0, LABEL, Align::Right);
    let (goes, comes) = match rows.get(menu.cursor()).map(|l| l.action) {
        Some(Action::BuyCoin(_, v)) => (dollars(v), amount(coin, e.bought_with(coin, v))),
        Some(Action::SellCoin(_, q)) => (amount(coin, e.portion(coin, q)), dollars(e.sale_value(coin, e.portion(coin, q)))),
        _ if buying => (dollars(0), amount(coin, 0)),
        _ => (amount(coin, 0), dollars(0)),
    };
    let measure = |name: &str, value: String, color: Color| Measure { name: name.into(), e: Text { color, ..that_fits(&value, &[TRADE, COINS, LABEL, 36.0], 716.0) }, value };
    let list = if buying {
        [measure(t("Available"), dollars(menu.balances.most()), PINK), measure(t("You pay"), goes, TEXT), measure(t("You get, minus the 1% fee"), comes, TEXT)]
    } else {
        [measure(t("You own"), amount(coin, e.coins[coin]), PINK), measure(t("You sell"), goes, TEXT), measure(t("You get, minus the 1% fee"), comes, TEXT)]
    };
    let (y, excess) = (152.0 + TALL, (buttons - 152.0 - TALL) / 10.0);
    measures(p, &list, y + excess, buttons - excess);
}

/// One rig per card: its name, status and measures.
fn rigs(p: &mut Canvas, menu: &Menu, rows: &[Row], buttons: f32) {
    app_header(p, t("Rigs"));
    let text = robin(LABEL, LILAC);
    if rows.is_empty() {
        let l = wrap(t("You have no rig yet. Buy your first at an electronics shop: its description on the map says which ones sell them."), LABEL, Face::Robin, 704.0);
        for (i, l) in l.iter().enumerate() {
            write_text(p, l, GLASS.0 / 2.0, 152.0 + 56.0 + 45.6 + i as f32 * 61.2, text.middle());
        }
        return;
    }
    // The place and the measures get one line each; the message of a boxed rig takes as many as it needs.
    let note = |l: &Row| match l.note.split_once('\n') {
        Some((spot, bill)) => vec![spot.into(), bill.into()],
        None => wrap(&l.note, LABEL, Face::Robin, 696.0),
    };
    let notes: Vec<Vec<String>> = rows.iter().map(note).collect();
    let fixed: f32 = notes.iter().map(|n| height_px(LABEL, 24.0) + height_px(COINS, 24.0) + n.len() as f32 * 61.2 - 24.0).sum();
    // Margins and gaps of the game's card, tightened in the same proportion when there are too many rigs.
    let k = ((buttons - 24.0 - 152.0 - fixed) / (rows.len() as f32 * (112.0 + 96.0 + 24.0) - 24.0)).min(1.0);
    let (margin, gap, between) = (56.0 * k, 48.0 * k, (24.0 * k).max(18.0));
    let mut y = 152.0;
    for (n, (l, note)) in rows.iter().zip(&notes).enumerate() {
        let h = 2.0 * margin + 2.0 * gap + height_px(LABEL, 24.0) + height_px(COINS, 24.0) + note.len() as f32 * 61.2 - 24.0;
        tile(p, y, h);
        if n == menu.cursor() {
            p.frame_box(40.0, y - 8.0, 784.0, h + 16.0, 24.0, 4.0, LILAC);
        }
        let mut ty = y + margin;
        write_within(p, &l.text, 82.0, ty - 10.0 + 0.99 * LABEL, text, 696.0);
        ty += height_px(LABEL, 24.0) + gap;
        write_within(p, &l.value, 82.0, ty - 10.0 + 0.99 * COINS, strong(COINS, PINK), 696.0);
        ty += height_px(COINS, 24.0) + gap;
        for (i, s) in note.iter().enumerate() {
            write_within(p, s, 82.0, ty - 10.0 + 0.99 * LABEL + i as f32 * 61.2, text, 696.0);
        }
        y += h + between;
    }
}

/// The page of a rig: its status and measures, with the buttons below.
fn one_rig(p: &mut Canvas, e: &State, i: usize, buttons: f32) {
    app_header(p, &e.name(i));
    let Some(s) = e.rigs.get(i) else { return };
    let (status, number) = (e.status(i), strong(TRADE, TEXT));
    let mh = if status == Status::Mining { s.mh() } else { 0.0 };
    let list = [
        Measure { name: t("Status").into(), value: match e.outage(i) {
            Some(q) => tf!("No power for {hours} h", hours = (q.minutes + 59) / 60),
            None => status.name().into(),
        }, e: strong(TRADE, if status.trouble() { DROPPED } else { PINK }) },
        Measure { name: t("Hash rate").into(), value: format!("{mh:.0} MH/s"), e: number },
        Measure { name: t("Income per day").into(), value: dollars(e.income_per_day(s.coin as usize, mh) as i64), e: number },
    ];
    // The load comes after the status: it is what trips the breaker.
    let wattage = s.spot.map(|_| {
        let (wattage, limit) = (e.wattage(i), e.limit(i));
        Measure { name: t("Property load").into(), value: tf!("{load} of {limit} W", load = wattage.round(), limit = limit), e: strong(TRADE, if wattage > limit { DROPPED } else { TEXT }) }
    });
    let local = s.pos().map(|(property, district)| {
        let district = place(district);
        let e = that_fits(&district, &[TRADE, COINS, LABEL, 38.0], 716.0);
        Measure { name: if property.is_empty() { t("Location").into() } else { t(property).into() }, value: district, e }
    });
    let mut list: Vec<Measure> = local.into_iter().chain(list).collect();
    let after = list.len() - 2;
    list.splice(after..after, wattage);
    measures(p, &list, 128.0 + 40.0, buttons - 40.0);
}

/// The coins this rig can mine, one per card: what each makes in a day and how hard it is today.
fn coins_of_rig(p: &mut Canvas, menu: &Menu, e: &State, i: usize, rows: &[Row], buttons: f32) {
    app_header(p, t("Coin to mine"));
    let Some(s) = e.rigs.get(i) else { return };
    const BETWEEN: f32 = 24.0;
    let warning = wrap(t("Changing coins loses the block in progress"), LABEL, Face::Robin, 704.0);
    let foot = buttons - 40.0 - warning.len() as f32 * 61.2;
    for (n, l) in warning.iter().enumerate() {
        write_text(p, l, GLASS.0 / 2.0, foot + 45.6 + n as f32 * 61.2, robin(LABEL, LILAC).middle());
    }
    let h = ((foot - 40.0 - 152.0 + BETWEEN) / rows.len() as f32 / 3.0).floor() * 3.0 - BETWEEN;
    for (n, l) in rows.iter().enumerate() {
        let Action::Mine(_, coin) = l.action else { continue };
        let (y, chosen) = (152.0 + n as f32 * (h + BETWEEN), s.coin == coin);
        tile(p, y, h);
        if n == menu.cursor() {
            p.frame_box(40.0, y - 8.0, 784.0, h + 16.0, 24.0, 4.0, LILAC);
        }
        figures::crypto(p, coin as usize, 138.0, y + h / 2.0, 56.0);
        let (first, second) = (y + h / 2.0 - 16.0, y + h / 2.0 + 54.0);
        let name = robin(LABEL, if chosen { PINK } else { TEXT });
        // Without cards the value is of each 100 MH/s, and that goes below it.
        let (money, each) = l.value.split_once(" · ").unwrap_or((&l.value, t("in 24 h")));
        write_text(p, &l.text, 222.0, first, name);
        write_text(p, money, 782.0, first, that_fits(money, &[COINS, LABEL, 36.0], 520.0 - name.width(&l.text)).right());
        let (side, color) = if chosen { (t("Chosen"), PINK) } else { (each, LILAC) };
        let right = robin(38.0, color).right();
        write_text(p, side, 782.0, second, right);
        write_within(p, &difficulty(e, coin as usize), 222.0, second, robin(38.0, LILAC), 536.0 - right.width(side));
    }
}

/// The page of the name: the field on top, the letters in the middle.
fn keyboard(p: &mut Canvas, menu: &Menu, today: &str, rows: &[Row], buttons: f32) {
    app_header(p, t("Rename"));
    let text = robin(LABEL, LILAC);
    tile(p, 152.0, 184.0);
    write_within(p, t("Name"), 82.0, 209.0, text, 500.0);
    write_text(p, &format!("{}/{NAME_MAX}", menu.draft.chars().count()), 782.0, 209.0, text.right());
    let name = that_fits(&menu.draft, &[COINS, LABEL, 36.0], 690.0);
    // When empty, the name in use today shows dimmed.
    let x = 82.0 + write_text(p, &menu.draft, 82.0, 294.0, name);
    if menu.draft.is_empty() {
        write_text(p, today, 96.0, 294.0, Text { color: strength(TEXT, 0.35), ..name });
    }
    p.rect(((x + 4.0) / 3.0).round() * 3.0, 246.0, 3.0, 60.0, PINK);
    const STEP: f32 = 78.0;
    const KEY_WIDTH: f32 = 66.0;
    const TALL: f32 = 96.0;
    let header = 336.0 + ((buttons - 336.0 - (5.0 * 108.0 + TALL)) / 6.0).round() * 3.0;
    for (n, l) in rows.iter().enumerate() {
        let (x, scanline, w) = match n {
            KEY_SPACE => (48.0, 5, 7.0 * STEP - 12.0),
            KEY_ERASE => (48.0 + 7.0 * STEP, 5, 3.0 * STEP - 12.0),
            _ => (48.0 + (n % 10) as f32 * STEP, n / 10, KEY_WIDTH),
        };
        let y = header + scanline as f32 * 108.0;
        let here = n == menu.cursor();
        if here {
            p.rounded(x, y, w, TALL, 16.0, PINK);
            p.frame_box(x - 6.0, y - 6.0, w + 12.0, TALL + 12.0, 20.0, 4.0, LILAC);
        } else {
            p.rounded(x, y, w, TALL, 16.0, strength(PURPLE, 0.6));
            p.frame_box(x, y, w, TALL, 16.0, 3.0, EDGE);
        }
        let (text, e) = strong(LABEL, if here { DARK } else { LILAC }).middle().fit(&l.text, w - 16.0);
        centered(p, &text, x + w / 2.0, y + TALL / 2.0, e);
    }
}

fn power(p: &mut Canvas, menu: &Menu, e: &State, buttons: f32) {
    app_header(p, t("Power"));
    let due_text = match e.days_overdue {
        0 => (t("Closes in"), tf!("{hours} game h", hours = (DAY_MINUTES - e.bill_minutes + 59) / 60)),
        d if d >= DAYS_UNTIL_CUT => (t("Status"), t("Power cut off").into()),
        d => (t("Power cut in"), plural("{n} day|{n} days", (DAYS_UNTIL_CUT - d) as usize)),
    };
    let number = strong(TRADE, TEXT);
    let overdue = if e.days_overdue > 0 { strong(TRADE, DROPPED) } else { number };
    let list = [
        Measure { name: t("To pay").into(), value: dollars(e.bill()), e: overdue },
        Measure { name: due_text.0.into(), value: due_text.1, e: overdue },
        Measure { name: t("Cost per day").into(), value: dollars(e.power_per_day() as i64), e: number },
        Measure { name: t("Income per day").into(), value: dollars(e.income() as i64), e: number },
    ];
    // What the power is like where the player is: this is what one checks before placing a rig there.
    let here = menu.here.map(|district| {
        let name = tf!("Power here: {district}", district = place(district));
        match e.blackout_left(district) {
            Some(q) => Measure { name, value: tf!("No power for {hours} h", hours = (q.minutes + 59) / 60), e: strong(TRADE, DROPPED) },
            None => Measure { name, value: format!("{} · {:.0} W", capitalized(t(grid(district).name)), grid(district).limit), e: number },
        }
    });
    let list: Vec<Measure> = here.into_iter().chain(list).collect();
    measures(p, &list, 128.0 + 56.0, buttons - 56.0);
}

// Placing the rig --------------------------------------------------------------------------------------------------------

/// The hints while the player is choosing the rig's place, at the foot of the screen, like the game's.
pub fn paint_moving(hints: &Hints, viewport: Viewport) -> Vec<Layer> {
    let groups = [
        (t("CANCEL"), vec![hints.back], true),
        (t("PLACE"), vec![hints.accept], true),
        (t("HEIGHT"), vec![hints.tab_left, hints.tab_right], true),
        (t("ROTATE"), vec![hints.turn_left, hints.turn_right], true),
        (t("MOVE"), vec![hints.up, hints.down, hints.left, hints.right], true),
    ];
    let mut f = Sheet { scale: viewport.scale(), ready: Vec::new() };
    let (w, h) = viewport.units();
    let wide: f32 = groups.iter().map(|g| heavy(LIGHT).width(g.0) + 28.5 + g.1.len() as f32 * 30.0).sum::<f32>();
    f.layer([Part::Move; 2], w - MARGIN - 6.5 - wide, h - 1080.0 + 1012.0, wide, 50.0, |p| footer_hints(p, &groups, wide, 25.0));
    f.ready
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{fill, speak, Lang};
    use crate::letter::CUTS;

    const SCREEN: Viewport = Viewport { w: 1920.0, h: 1080.0 };
    const RICH: Balances = Balances { wallet: Some(1_234_567), buckme: Some(98_765_432) };
    const NOTHING: Balances = Balances { wallet: None, buckme: None };

    struct Nothing;
    impl Wallet for Nothing {
        fn balance(&mut self) -> Option<i64> { None }
        fn charge(&mut self, _: i64) -> Result<(), Refusal> { Err(Refusal::Busy) }
        fn receive(&mut self, _: i64) -> Result<(), Refusal> { Err(Refusal::Busy) }
    }

    fn hints() -> Hints {
        let d = Hint::Key(0x0D);
        Hints { accept: d, back: d, tab_left: d, tab_right: d, turn_left: d, turn_right: d, up: d, down: d, left: d, right: d }
    }

    fn full() -> State {
        let mut e = State::new(5);
        for i in 0..4 {
            let slots = std::array::from_fn(|v| (v != 5).then(|| Card { model: (v % 4) as u8, state: [1.0, 0.6, 0.3, 0.1, 0.0, 1.0][v] }));
            e.rigs.push(Rig { on: i < 3, slots, spot: (i < 3).then(Spot::default), ..Default::default() });
        }
        e.stored = (0..20).map(|i| Card { model: i % 4, state: 1.0 - i as f32 * 0.04 }).collect();
        e.skip_ahead(3 * DAY_MINUTES);
        // All the money the game can hold, in each coin, and one that lost half of it.
        for c in 0..market::COINS {
            e.buy(c, 999_999_999);
        }
        e.paid[3] *= 2.0;
        e
    }

    fn opened(screen: Screen) -> Menu {
        let mut m = Menu::default();
        m.open(screen);
        m.balances = RICH;
        m
    }

    const IN_GAME: [Screen; 9] = [Screen::Shop(0), Screen::ShopCards, Screen::ShopRigs, Screen::ShopSell, Screen::ShopRepair, Screen::Rig(0), Screen::Mine(0), Screen::Slot(0, 5), Screen::Slot(0, 0)];
    const ON_GLASS: [Screen; 16] = [Screen::Phone, Screen::PhoneCoins, Screen::PhoneCoin(0), Screen::PhoneCoin(3), Screen::PhoneCoin(4), Screen::PhoneBuy(4), Screen::PhoneBuy(6), Screen::PhoneSell(0), Screen::PhoneSell(4), Screen::PhoneRigs, Screen::PhoneRig(0), Screen::PhoneRig(3), Screen::PhoneMine(0), Screen::PhoneMine(3), Screen::PhoneName(0), Screen::PhonePower];

    #[test]
    fn every_layer_fits_the_screen_and_the_game_on_any_monitor() {
        let checks = |w: f32, h: f32| {
            let viewport = Viewport { w, h };
            let mut tables = vec![paint_moving(&hints(), viewport)];
            for e in [full(), State::new(1)] {
                for screen in IN_GAME {
                    if matches!(screen, Screen::Rig(_) | Screen::Mine(_)) && e.rigs.is_empty() {
                        continue;
                    }
                    let mut m = opened(screen);
                    for good in [true, false] {
                        m.say("Payment in progress. Try again", good);
                        tables.push(paint(&m, &e, RICH, &hints(), viewport));
                    }
                }
            }
            for layers in tables {
                // The plugin has few images for everything, and the same part twice would be the same image.
                assert!(layers.len() <= 10, "{} layers at {w}x{h}", layers.len());
                for (i, c) in layers.iter().enumerate() {
                    let [x, y, cw, ch] = c.pos;
                    assert!(x >= 0.0 && y >= 0.0 && x + cw <= w + 1.0 && y + ch <= h + 1.0, "{:?} at {w}x{h}: {:?}", c.part, c.pos);
                    assert!(layers[..i].iter().all(|o| o.part != c.part), "{:?} repeated", c.part);
                    // The panel and the foot go out whole, up to 1.3 MB at 1440; the photo too, up to 2 MB on any
                    // monitor.
                    let maximum = match c.part {
                        Part::Photo => PHOTO_MAX + (1 << 14),
                        Part::Panel | Part::Buttons => MAXIMUM * 13 / 10,
                        _ => MAXIMUM,
                    };
                    assert!((h > 1440.0 && c.part != Part::Photo) || c.canvas.px.len() <= maximum, "{:?} at {w}x{h} has {} KB", c.part, c.canvas.px.len() / 1024);
                }
            }
        };
        // One monitor at a time would take five times longer.
        std::thread::scope(|s| {
            for (w, h) in [(1920.0, 1080.0), (1280.0, 720.0), (2560.0, 1440.0), (3440.0, 1440.0), (1024.0, 768.0), (3840.0, 2160.0)] {
                s.spawn(move || checks(w, h));
            }
        });
    }

    /// What is seen when the game draws the layers over a plain background. The first and the last row of each image
    /// come out blended with black, half and half, in color and in alpha: in a photo of the game (2026-12-25) the row
    /// of the seam had 0.877 of the brightness of its neighbors, which is 0.75 of the light. `k` is the height of one
    /// row.
    fn in_game(c: &[Layer], scanlines: usize, k: f32, background: f32) -> Vec<f32> {
        let w = c[0].canvas.w;
        let mut q = vec![background; w * scanlines * 3];
        for c in c {
            let from = (c.pos[1] / k).round() as usize;
            for y in 0..c.canvas.h {
                let whole = if y == 0 || y + 1 == c.canvas.h { 0.5 } else { 1.0 };
                for x in 0..w {
                    let p = &c.canvas.px[(y * w + x) * 4..][..4];
                    let a = p[3] as f32 / 255.0 * whole;
                    for i in 0..3 {
                        let v = &mut q[((from + y) * w + x) * 3 + i];
                        *v += (p[i] as f32 * whole - *v) * a;
                    }
                }
            }
        }
        q
    }

    /// The biggest difference between the halves and the whole image, over black and over white, not counting the
    /// outer edges.
    fn seam(c: &[Layer], whole: Canvas, k: f32) -> f32 {
        let (w, h) = (whole.w, whole.h);
        let only = [Layer { part: Part::Photo, pos: [0.0; 4], checksum: 0, canvas: whole }];
        let mut worst = 0.0f32;
        for background in [0.0, 255.0] {
            let (a, b) = (in_game(c, h, k, background), in_game(&only, h, k, background));
            let inside = w * 3..(h - 1) * w * 3;
            worst = a[inside.clone()].iter().zip(&b[inside]).map(|(a, b)| (a - b).abs()).fold(worst, f32::max);
        }
        worst
    }

    #[test]
    fn the_seam_between_halves_is_invisible() {
        let mut draws = Vec::new();
        for name in CARDS.into_iter().chain(["rig"]) {
            // The whole card, with its soft edge, and a translucent gradient like the one of the highlighted row.
            let mut t = Canvas::new(880.0, 560.0, 1.0);
            t.figure(figure(name), 0.0, 0.0, 880.0, 560.0, None, 1.0);
            draws.push((name, t));
        }
        let mut t = Canvas::new(880.0, 560.0, 1.0);
        t.per_pixel(0.0, 200.0, 880.0, 160.0, |u, v| strength(LIGHT, row_gradient(u, v)));
        draws.push(("translucent", t));
        for (name, t) in draws {
            // Without two parts the image goes out whole: it is the reference.
            let mut f = Sheet { scale: 1.0, ready: Vec::new() };
            let backup = t.band(0, t.h);
            f.put([Part::List, Part::ListBottom], [0.0, 0.0, 880.0, 560.0], t);
            assert_eq!(f.ready.len(), 2, "{name}");
            let worst = seam(&f.ready, backup, 1.0);
            assert!(worst <= 3.0, "{name}: the seam differs by {worst}");
        }
        let c = paint(&opened(Screen::Phone), &full(), NOTHING, &hints(), SCREEN);
        // The whole image is the top half down to the first row of the bottom one, which does not show, and the rest
        // of the bottom one.
        let mut whole = Canvas::new(576.0, 1024.0, 1.0);
        let (up, down) = (&c[0].canvas.px, &c[1].canvas.px);
        whole.px = up[..576 * 513 * 4].iter().chain(&down[576 * 4..]).copied().collect();
        let worst = seam(&c, whole, 1.0 / 1024.0);
        assert!(worst <= 3.0, "phone: the seam differs by {worst}");
    }

    #[test]
    fn the_halves_are_still_a_pair_for_the_plugin() {
        // The plugin only joins the two when one ends where the other starts, with a tolerance of 0.4% of the width.
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (1280.0, 720.0), (2560.0, 1440.0), (3440.0, 1440.0), (3840.0, 2160.0)] {
            for screen in [Screen::Shop(0), Screen::Rig(0), Screen::Phone] {
                let c = paint(&opened(screen), &full(), RICH, &hints(), Viewport { w, h });
                for (a, b) in [(Part::List, Part::ListBottom), (Part::GlassTop, Part::GlassBottom)] {
                    let finds = |p: Part| c.iter().position(|c| c.part == p);
                    if let (Some(a), Some(b)) = (finds(a), finds(b)) {
                        assert_eq!(b, a + 1, "the bottom one comes right after, on top");
                        let (p, q) = (c[a].pos, c[b].pos);
                        assert!(p[0] == q[0] && p[2] == q[2], "{screen:?} at {w}x{h}: {p:?} and {q:?}");
                        let enters = p[1] + p[3] - q[1];
                        assert!(enters > 0.0 && enters <= p[2] * 0.004, "{screen:?} at {w}x{h}: {enters} goes into {}", p[2]);
                    }
                }
            }
        }
    }

    /// The states that show every text of the screens.
    fn states() -> [State; 7] {
        let mut none_stored = full();
        none_stored.stored.clear();
        let mut fresh = full();
        fresh.rigs.iter_mut().flat_map(|s| s.slots.iter_mut().flatten()).for_each(|p| p.state = 1.0);
        let [mut dropped, mut blackout] = [full(), full()];
        dropped.days_overdue = 0;
        dropped.rigs[0].tripped = true;
        blackout.days_overdue = 0;
        blackout.outages = vec![Outage { district: "Downtown", minutes: 200 }];
        assert_eq!((dropped.status(0), blackout.status(0)), (Status::Breaker, Status::Blackout));
        let mut light = dropped.clone();
        light.rigs.iter_mut().skip(1).for_each(|s| s.on = false);
        // The three ways the prices can be: live, turned off, and without internet in the others.
        (light.market.live, dropped.market.online) = (true, false);
        // The rigs on the coins with the longest names, and the shop far from its usual prices.
        (light.rigs[0].coin, fresh.rigs[0].coin) = (6, 4);
        light.market.quotes.iter_mut().for_each(|q| q.real = q.average * 1.2);
        [full(), none_stored, fresh, dropped, light, blackout, State::new(1)]
    }

    /// Runs the check in every language, each one in its thread.
    fn in_every_language(check: impl Fn(Lang) + Sync) {
        let check = &check;
        std::thread::scope(|s| {
            let all: Vec<_> = Lang::ALL.map(|l| s.spawn(move || { speak(l); check(l) })).into();
            all.into_iter().for_each(|t| t.join().unwrap());
        });
    }

    #[test]
    fn no_text_is_cut_in_any_language() {
        in_every_language(|lang| {
            let mut screens: Vec<(Menu, State)> = Vec::new();
            for mut e in states() {
                let has = !e.rigs.is_empty();
                e.repairs = vec![RepairJob { model: 0, shop: has as u8, minutes: 1_440 }];
                for screen in IN_GAME.into_iter().chain(ON_GLASS).filter(|t| has || !matches!(t, Screen::Rig(_) | Screen::Mine(_) | Screen::Slot(..) | Screen::PhoneRig(_) | Screen::PhoneMine(_) | Screen::PhoneName(_))) {
                    for tab in 0..3 {
                        let mut m = opened(screen);
                        m.here = Some("Downtown");
                        (0..tab).for_each(|_| { m.press(Button::TabRight, &mut e, &mut Nothing); });
                        if tab == 0 || m.tab() == tab {
                            screens.push((m, e.clone()));
                        }
                    }
                }
            }
            for (m, e) in screens {
                paint(&m, &e, RICH, &hints(), Viewport { w: 640.0, h: 360.0 });
            }
            let cuts = CUTS.with(|c| c.borrow().clone());
            assert!(cuts.is_empty(), "{}: {cuts:#?}", lang.code());
            // The hints for moving the rig fit the narrowest screen.
            let moving = &paint_moving(&hints(), Viewport { w: 1280.0, h: 1080.0 })[0];
            assert!(moving.pos[0] >= MARGIN, "{}: the hints start at {}", lang.code(), moving.pos[0]);
        });
    }

    #[test]
    fn the_messages_fit_in_every_language() {
        let code = include_str!("menu.rs");
        let code = &code[..code.find("mod tests").unwrap()];
        let (code, reasons) = code.split_at(code.find("fn why_not").unwrap());
        let texts: Vec<&str> = code.lines().filter(|l| l.contains("say(")).chain(reasons.lines())
            .flat_map(|l| ["t(\"", "tf!(\"", "plural(\""].into_iter().flat_map(move |c| l.split(c).skip(1))).map(|p| &p[..p.find('"').unwrap()]).collect();
        assert!(texts.len() > 40, "{}", texts.len());
        in_every_language(|lang| {
            for text in &texts {
                let text = Box::leak(text.to_string().into_boxed_str());
                for form in t(text).split('|') {
                    let shown = fill(form, &[("card", &"Tarragon X16"), ("name", &"Mining rig 4"), ("n", &6), ("hours", &24), ("value", &"$1,234,567"), ("coin", &"Ethereum Classic")]);
                    let wide = normal(TEXT).width(&shown);
                    assert!(wide * 0.8 <= FOOTER_END - SLACK - 41.0, "{}: {shown}: {wide}", lang.code());
                }
            }
        });
    }

    #[test]
    fn no_list_or_footer_text_is_cut() {
        for mut e in states() {
            let has = !e.rigs.is_empty();
            e.repairs = vec![RepairJob { model: 0, shop: has as u8, minutes: 1_440 }];
            for screen in IN_GAME.into_iter().filter(|t| has || !matches!(t, Screen::Rig(_) | Screen::Mine(_) | Screen::Slot(..))) {
                for tab in 0..3 {
                    let mut m = opened(screen);
                    (0..tab).for_each(|_| { m.press(Button::TabRight, &mut e, &mut Nothing); });
                    for l in m.rows(&e) {
                        let wide = |t: &str| normal(TEXT).width(t);
                        if m.strip(&e) {
                            assert!(wide(&l.footer) <= FOOTER_END - SLACK - 41.0, "{screen:?}: the foot cuts \"{}\"", l.footer);
                            continue;
                        }
                        let footer = if l.about.is_empty() { &l.footer } else { l.about };
                        assert!(wide(footer) <= FOOTER_END - SLACK - 1.0, "{screen:?}: the foot cuts \"{footer}\", with {}", wide(footer));
                        let value = if l.value.is_empty() { 0.0 } else { wide(&l.value) + 16.0 };
                        assert!(wide(&l.text) + value <= LINE_WIDTH, "{screen:?}: the list cuts \"{}\" with \"{}\"", l.text, l.value);
                    }
                }
            }
        }
    }

    /// How far the darkest text gets from the background, at the end of the highlighted row, where the value is.
    #[test]
    fn the_value_of_the_selected_row_is_readable_when_disabled_too() {
        // "Used cards" with none stored: the highlighted row, disabled.
        let mut m = opened(Screen::Shop(0));
        m.press(Button::TabRight, &mut State::new(1), &mut Nothing);
        let of_shop = m.rows(&State::new(1)).remove(0);
        assert!(!of_shop.can);
        let l = |value: &str| vec![Row { value: value.into(), ..of_shop.clone() }];
        let painted = |value: &str| {
            let mut p = Canvas::new(488.0, 66.0, 1.0);
            p.rect(0.0, 0.0, 488.0, 66.0, (0, 0, 0, 1.0));
            list(&mut p, &l(value), 0);
            p.px
        };
        let (without, with) = (painted(""), painted("0"));
        let changes = without.iter().zip(&with).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(changes > 50, "the value only changes the background by {changes}");
    }

    #[test]
    fn the_widest_name_fits_where_it_shows() {
        let name = "W".repeat(NAME_MAX);
        assert!(that_fits(&name, &[COINS, LABEL, 36.0], 690.0).width(&name) <= 690.0);
        // Every district fits whole on the page of the rig.
        for b in crate::districts::NAMES {
            assert!(that_fits(b, &[TRADE, COINS, LABEL, 38.0], 716.0).width(b) <= 716.0, "{b}");
        }
    }

    #[test]
    fn the_name_of_a_coin_never_touches_what_it_makes() {
        // Six of the strongest card, with the price at its highest and the easiest day.
        let mut e = full();
        e.rigs[0].slots = [Some(Card::new(3)); SLOTS];
        e.market.quotes.iter_mut().for_each(|q| (q.real, q.difficulty) = (q.average * 1.9, 0.8));
        for l in opened(Screen::PhoneMine(0)).rows(&e).iter().filter(|l| l.action != Action::Back) {
            let room = 520.0 - robin(LABEL, TEXT).width(&l.text);
            let wide = that_fits(&l.value, &[COINS, LABEL, 36.0], room).width(&l.value);
            assert!(wide <= room, "{}: {} takes {wide} of {room}", l.text, l.value);
        }
    }

    #[test]
    fn texts_do_not_overlap() {
        let e = full();
        for screen in IN_GAME {
            let mut m = opened(screen);
            m.say("Paid. The power is back", true);
            let c = paint(&m, &e, RICH, &hints(), SCREEN);
            // The big product stays behind everything, as in the game; the rest does not overlap.
            let text: Vec<_> = c.iter().filter(|c| !matches!(c.part, Part::Background | Part::Photo)).collect();
            for (i, a) in text.iter().enumerate() {
                for b in &text[..i] {
                    let (p, q) = (a.pos, b.pos);
                    let crosses = p[0] < q[0] + q[2] && q[0] < p[0] + p[2] && p[1] < q[1] + q[3] && q[1] < p[1] + p[3];
                    assert!(!crosses, "{screen:?}: {:?} {p:?} covers {:?} {q:?}", a.part, b.part);
                }
            }
        }
    }

    #[test]
    fn moving_the_cursor_changes_only_what_it_must() {
        let mut e = full();
        for (screen, b) in [(Screen::ShopCards, Button::Right), (Screen::Rig(0), Button::Down)] {
            let mut m = opened(screen);
            let before = paint(&m, &e, NOTHING, &hints(), SCREEN);
            m.press(b, &mut e, &mut Nothing);
            for c in paint(&m, &e, NOTHING, &hints(), SCREEN) {
                let a = before.iter().find(|a| a.part == c.part).unwrap();
                match c.part {
                    Part::Background | Part::Header => assert!(a.checksum == c.checksum, "{screen:?}: {:?} was painted again", c.part),
                    Part::List | Part::Product | Part::Photo => assert!(a.checksum != c.checksum, "{screen:?}: {:?} stayed the same", c.part),
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn money_comes_from_the_wallet_then_from_buckme() {
        let s = |c, b| Balances { wallet: c, buckme: b };
        assert!(pocket(s(Some(600), Some(9_000)), 600) == Some(Pocket::Wallet));
        assert!(pocket(s(Some(599), Some(9_000)), 600) == Some(Pocket::BuckMe));
        assert!(pocket(s(Some(599), Some(1)), 600).is_none() && pocket(NOTHING, 600).is_none());
    }

    #[test]
    fn no_card_fills_the_bar() {
        assert!(MODELS.iter().all(|m| m.mh < MH_FULL * 0.95 && m.watts < WATTS_FULL * 0.95));
    }

    #[test]
    fn the_rotated_gradient_matches_the_games() {
        // On the highlighted row, the filled part ends near x 295 at the top and 260 at the bottom (capture 130s).
        let end = |v: f32| (0..488).find(|x| row_gradient(*x as f32 / 488.0, v) >= 0.5).unwrap() as f32 + 32.0;
        assert!((end(0.0) - 296.0).abs() < 4.0 && (end(1.0) - 256.0).abs() < 6.0, "{} and {}", end(0.0), end(1.0));
        assert!((row_gradient(1.0, 1.0) - 1.0).abs() < 0.001 && row_gradient(0.0, 0.0).abs() < 0.001);
        // The veil of the list fades near x 860 at the top of the screen, and the one of the strip leaves the middle
        // of the left side dark.
        assert!(veil(Style::List, 860.0 / 1920.0, 0.03) < 0.05 && veil(Style::List, 0.0, 0.5) == 1.0);
        assert!(veil(Style::Strip, 0.0, 0.5) < 0.15 && veil(Style::Strip, 0.0, 0.0) == 1.0 && veil(Style::Strip, 0.0, 1.0) == 1.0);
    }

    #[test]
    fn the_phone_glass_is_fully_opaque_and_covers_everything() {
        let checks = |c: Vec<Layer>, name: &str| {
            assert_eq!(c.iter().map(|c| (c.part, c.pos, c.canvas.w, c.canvas.h)).collect::<Vec<_>>(),
                [(Part::GlassTop, [0.0, 0.0, 1.0, 516.0 / 1024.0], 576, 516), (Part::GlassBottom, [0.0, 0.5, 1.0, 0.5], 576, 512)]);
            assert!(c[0].canvas.px.chunks(4).all(|p| p[3] == 255), "{name} lets what is underneath show");
            let (edge, rest) = c[1].canvas.px.split_at(576 * 4);
            assert!(edge.chunks(4).all(|p| p[3] == 0) && rest.chunks(4).all(|p| p[3] == 255), "{name}: only the edge of the seam hides");
        };
        for e in [full(), State::new(1)] {
            for screen in ON_GLASS {
                let mut m = opened(screen);
                m.say("Payment in progress. Try again", false);
                checks(paint(&m, &e, NOTHING, &hints(), SCREEN), &format!("{screen:?}"));
            }
        }
        checks(paint_splash(), "opening");
    }
}
