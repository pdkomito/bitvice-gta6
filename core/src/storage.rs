//! What goes into the game's save: hexadecimal numbers, with a version and a checksum. It fits in 4096 characters.

use crate::districts::NAMES;
use crate::economy::*;
use crate::market::{mined, Quote, BTC, HARDEST, LIST, WEEK};

pub const LIMIT: usize = 4096;
/// Version 2 added the property and the name of the rigs; version 3, the breaker, the outages and the cards in repair;
/// version 4, the other coins and their prices; version 5, the coin of each rig and the difficulties; version 6, the
/// workbenches of the shops. All are read.
const VERSION: u8 = 6;

struct Typing(Vec<u8>);

impl Typing {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend(v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend(v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend(v.to_le_bytes());
    }
    fn card(&mut self, p: &Card) {
        self.u8(p.model);
        // Rounded up: a card that is still alive must not come back burned.
        self.u16((p.state.clamp(0.0, 1.0) * 60_000.0).ceil() as u16);
    }
    fn quote(&mut self, q: &Quote) {
        let real = q.real as f32;
        self.f32(real);
        self.f32(q.average as f32);
        self.f32(q.sway as f32);
        self.u8(q.past.len() as u8);
        // The chart goes as the distance from the real price, from 20 times below to 20 times above, in two bytes.
        for v in &q.past {
            self.u16((((v / real as f64).ln() + 3.0) / 6.0 * 65_535.0).round().clamp(0.0, 65_535.0) as u16);
        }
    }
}

struct Reading<'a>(&'a [u8]);

impl Reading<'_> {
    fn take_text<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (a, b) = self.0.split_at_checked(N)?;
        self.0 = b;
        a.try_into().ok()
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take_text::<1>()?[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take_text().map(u16::from_le_bytes)
    }
    fn u64(&mut self) -> Option<u64> {
        self.take_text().map(u64::from_le_bytes)
    }
    fn f32(&mut self) -> Option<f32> {
        self.take_text().map(f32::from_le_bytes).filter(|v| v.is_finite())
    }
    fn name(&mut self) -> Option<&str> {
        let n = self.u8()? as usize;
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        std::str::from_utf8(a).ok()
    }
    fn card(&mut self) -> Option<Card> {
        let model = self.u8()?;
        let state = (self.u16()? as f32 / 60_000.0).min(1.0);
        ((model as usize) < MODELS.len()).then_some(Card { model, state })
    }
    fn price(&mut self) -> Option<f64> {
        self.f32().map(f64::from).filter(|v| *v > 0.0)
    }
    fn quote(&mut self) -> Option<Quote> {
        let (real, average, sway) = (self.price()?, self.price()?, self.f32()? as f64);
        let past = (0..self.u8()?).map(|_| Some(real * (self.u16()? as f64 / 65_535.0 * 6.0 - 3.0).exp())).collect::<Option<Vec<_>>>()?;
        (past.len() <= WEEK).then_some(Quote { real, average, sway, past, difficulty: 1.0 })
    }
}

fn checksum(data: &[u8]) -> u32 {
    data.iter().fold(0x811C_9DC5, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193))
}

pub fn write_text(e: &State) -> String {
    let mut w = Typing(vec![VERSION]);
    w.u64(e.sat_total);
    w.u64(e.sold as u64);
    w.u64(e.open_bill.to_bits());
    w.u64(e.overdue_bill as u64);
    w.u8(e.days_overdue);
    w.u16(e.bill_minutes as u16);
    w.u8(e.hour_minutes as u8);
    w.u64(e.rng);
    w.u8(e.market.online as u8);
    for (i, q) in e.market.quotes.iter().enumerate() {
        w.u64(e.coins[i]);
        w.u64(e.paid[i].to_bits());
        w.quote(q);
    }
    w.u8(e.day_hours);
    for c in mined() {
        w.f32(e.market.quotes[c].difficulty as f32);
    }
    w.u8(e.stored.len() as u8);
    for p in &e.stored {
        w.card(p);
    }
    w.u8(e.rigs.len() as u8);
    for s in &e.rigs {
        w.u8(s.on as u8 | (s.spot.is_some() as u8) << 1 | (s.tripped as u8) << 2);
        w.u8(s.cooling);
        w.u8(s.coin);
        w.f32(s.temperature);
        w.u64(s.block.to_bits());
        if let Some(l) = s.spot {
            for v in [l.x, l.y, l.z, l.heading] {
                w.f32(v);
            }
        }
        for v in &s.slots {
            match v {
                Some(p) => w.card(p),
                None => w.u8(255),
            }
        }
        w.u8(s.property);
        w.u8(s.name.len() as u8);
        w.0.extend(s.name.bytes());
    }
    // The district goes as its number: if the list changes in a new version, the worst case is a few hours of outage
    // in the wrong district.
    let outages: Vec<(usize, i64)> = e.outages.iter().filter_map(|q| Some((NAMES.iter().position(|n| *n == q.district)?, q.minutes))).collect();
    w.u8(outages.len() as u8);
    for (district, minutes) in outages {
        w.u8(district as u8);
        w.u16(minutes as u16);
    }
    w.u8(e.repairs.len() as u8);
    for c in &e.repairs {
        w.u8(c.model);
        w.u8(c.shop);
        w.u16(c.minutes as u16);
    }
    for b in &e.benches {
        match &b.card {
            Some(p) => w.card(p),
            None => w.u8(255),
        }
        w.u16(b.minutes as u16);
    }
    let s = checksum(&w.0);
    w.0.extend(s.to_le_bytes());
    w.0.iter().map(|b| format!("{b:02X}")).collect()
}

pub fn read_from(text: &[u8]) -> Option<State> {
    if text.len() % 2 != 0 || text.len() < 10 {
        return None;
    }
    let data: Vec<u8> = text
        .chunks(2)
        .map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok())
        .collect::<Option<_>>()?;
    let (body, end) = data.split_at(data.len() - 4);
    if checksum(body).to_le_bytes() != end {
        return None;
    }
    let mut r = Reading(body);
    let version = r.u8()?;
    if !(1..=VERSION).contains(&version) {
        return None;
    }
    let number = |v: u64| Some(f64::from_bits(v)).filter(|v| v.is_finite());
    let mut e = State::new(checksum(body) as u64);
    if version < 4 {
        e.coins[BTC] = r.u64()?;
    }
    e.sat_total = r.u64()?;
    e.sold = r.u64()? as i64;
    e.open_bill = number(r.u64()?)?;
    e.overdue_bill = r.u64()? as i64;
    e.days_overdue = r.u8()?;
    e.bill_minutes = r.u16()? as i64;
    if version < 4 {
        // The exchange rate was made up by the game: it stays behind.
        r.take_text::<13>()?;
    }
    e.hour_minutes = r.u8()? as i64;
    e.rng = r.u64()?;
    if version < 4 {
        for _ in 0..r.u8()? {
            r.f32()?;
        }
    } else {
        e.market.online = r.u8()? != 0;
        for i in 0..e.coins.len() {
            e.coins[i] = r.u64()?;
            e.paid[i] = number(r.u64()?)?;
            e.market.quotes[i] = r.quote()?;
        }
    }
    if version < 5 {
        e.draw_difficulty();
    } else {
        e.day_hours = r.u8()?;
        for c in mined() {
            e.market.quotes[c].difficulty = r.price()?.clamp(1.0 / HARDEST, HARDEST);
        }
    }
    e.stored = (0..r.u8()?).map(|_| r.card()).collect::<Option<_>>()?;
    for _ in 0..r.u8()? {
        let marks = r.u8()?;
        let mut s = Rig { on: marks & 1 != 0, tripped: marks & 4 != 0, cooling: r.u8()?.clamp(1, 3), ..Default::default() };
        if version >= 5 {
            s.coin = r.u8()?;
            LIST.get(s.coin as usize).filter(|c| c.block > 0)?;
        }
        s.temperature = r.f32()?;
        s.block = number(r.u64()?)?;
        if marks & 2 != 0 {
            s.spot = Some(Spot { x: r.f32()?, y: r.f32()?, z: r.f32()?, heading: r.f32()? });
        }
        for v in s.slots.iter_mut() {
            if r.0.first() == Some(&255) {
                r.u8();
            } else {
                *v = Some(r.card()?);
            }
        }
        if version >= 2 {
            s.property = r.u8()?;
            let name = r.name()?;
            s.name = name.chars().filter(|c| name_letter(*c)).take(NAME_MAX).collect();
        }
        e.rigs.push(s);
    }
    if version >= 3 {
        for _ in 0..r.u8()? {
            let (district, minutes) = (r.u8()?, r.u16()? as i64);
            e.outages.extend(NAMES.get(district as usize).map(|district| Outage { district, minutes }));
        }
        for _ in 0..r.u8()? {
            let c = RepairJob { model: r.u8()?, shop: r.u8()?, minutes: r.u16()? as i64 };
            if c.model as usize >= MODELS.len() {
                return None;
            }
            e.repairs.push(c);
        }
    }
    if version >= 6 {
        for b in e.benches.iter_mut() {
            b.card = if r.0.first() == Some(&255) {
                r.u8();
                None
            } else {
                Some(r.card()?)
            };
            b.minutes = r.u16()? as i64;
        }
    }
    (r.0.is_empty() && e.rigs.len() <= MAX_RIGS && e.stored.len() <= MAX_STORED && e.repairs.len() <= MAX_REPAIRS).then_some(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> State {
        let mut e = State::new(42);
        for i in 0..MAX_RIGS {
            e.rigs.push(Rig {
                slots: std::array::from_fn(|v| Some(Card { model: ((i + v) % 4) as u8, state: 1.0 - v as f32 * 0.1 })),
                on: i % 2 == 0,
                cooling: 1 + (i % 3) as u8,
                temperature: 60.0 + i as f32,
                coin: mined().nth(i).unwrap() as u8,
                block: 1234.5,
                spot: Some(Spot { x: -6623.1, y: 3644.4, z: 5.2, heading: 1.5 }),
                name: "Ç".repeat(NAME_MAX),
                property: i as u8,
                tripped: i == 1,
            });
            e.outages.push(Outage { district: NAMES[90 - i], minutes: 360 });
        }
        e.repairs = (0..MAX_REPAIRS).map(|i| RepairJob { model: i as u8 % 4, shop: i as u8 % 3, minutes: 60 * i as i64 }).collect();
        e.stored = vec![Card::new(3); MAX_STORED];
        e.coins = std::array::from_fn(|i| 123_456_789 << (5 * i));
        e.paid = std::array::from_fn(|i| 1_000.5 * i as f64);
        e.market.online = false;
        e.day_hours = 17;
        e.benches[1] = Bench { card: None, minutes: 6 * DAY_MINUTES };
        e
    }

    #[test]
    fn round_trips_unchanged_and_fits_in_the_save() {
        let e = full();
        let t = write_text(&e);
        assert!(t.len() <= LIMIT, "{} characters", t.len());
        let v = read_from(t.as_bytes()).unwrap();
        assert_eq!(write_text(&v), t);
        assert_eq!((v.coins, v.paid, v.rigs.len(), v.stored.len()), (e.coins, e.paid, 4, MAX_STORED));
        assert!(!v.market.online && !v.market.live);
        for (a, b) in v.market.quotes.iter().zip(&e.market.quotes) {
            assert!((a.price() / b.price() - 1.0).abs() < 1e-5 && a.past.len() == WEEK);
            assert!((a.difficulty - b.difficulty).abs() < 1e-6);
            assert!(a.past.iter().zip(&b.past).all(|(a, b)| (a / b - 1.0).abs() < 1e-3));
        }
        assert_eq!(([0, 1, 2, 3].map(|i| v.rigs[i].coin), v.day_hours), ([0, 4, 5, 6], 17));
        assert_eq!(v.rigs[2].spot, e.rigs[2].spot);
        for (a, b) in v.benches.iter().zip(&e.benches) {
            assert_eq!((a.card.map(|c| c.model), a.minutes), (b.card.map(|c| c.model), b.minutes));
            assert!(a.card.zip(b.card).is_none_or(|(a, b)| (a.state - b.state).abs() < 1e-4));
        }
        assert_eq!((v.name(2), v.rigs[2].property), ("Ç".repeat(NAME_MAX), 2));
        assert!((v.rigs[0].slots[3].unwrap().state - 0.7).abs() < 0.001);
        assert_eq!((&v.outages, &v.repairs, v.rigs[1].tripped, v.rigs[2].tripped), (&e.outages, &e.repairs, true, false));
        assert_eq!(read_from(write_text(&State::new(9)).as_bytes()).unwrap().rigs.len(), 0);
    }

    #[test]
    fn damaged_cut_or_foreign_data_is_refused() {
        let t = write_text(&full());
        for n in 0..t.len() {
            assert!(read_from(&t.as_bytes()[..n]).is_none(), "cut at {n}");
        }
        let mut b = t.clone().into_bytes();
        b[40] = if b[40] == b'0' { b'1' } else { b'0' };
        assert!(read_from(&b).is_none());
        assert!(read_from(b"").is_none() && read_from(b"{\"a\":1}").is_none() && read_from("data from another mod".as_bytes()).is_none());
    }

    /// The first three written by the published 0.4.3: the third as it writes, the other two cut to what the first
    /// versions wrote. The fourth, by the published 0.5.0 from the third, with a block halfway.
    #[test]
    fn saves_from_versions_1_to_5_still_work() {
        for (n, line) in include_str!("../tests/old_saves.txt").lines().enumerate() {
            let e = read_from(line.as_bytes()).unwrap();
            assert_eq!((e.coins, e.paid), ([77_000_000, 0, 0, 0, 0, 0, 0], [0.0; 7]), "version {}", n + 1);
            assert_eq!((e.sat_total, e.sold, e.stored.len(), e.rigs[0].cards(), e.rigs[0].on), (99_000_000, 12_345, 2, 6, true));
            assert_eq!(e.rigs[0].spot, Some(Spot { x: -671.89, y: 1379.42, z: 2.1, heading: 0.4 }));
            let (name, trouble) = if n >= 2 { ("Garage", 1) } else { ("Rig 1", 0) };
            assert_eq!((e.name(0).as_str(), e.outages.len(), e.repairs.len()), (name, trouble, trouble));
            assert!(e.market.online && e.market.quotes.iter().all(|q| q.past.len() == WEEK));
            // The rigs go on with bitcoin, on the block they were in, and the coins do not start alike.
            assert_eq!((e.rigs[0].coin, e.rigs[0].block), (BTC as u8, if n >= 3 { 100_000.0 } else { 0.0 }));
            assert!(mined().all(|c| e.market.quotes[c].difficulty != 1.0));
            // The shops had no bench before version 6: they all get a card.
            assert!(e.benches.iter().all(|b| b.card.is_some()));
            // And from here on it is written in today's version.
            let again = read_from(write_text(&e).as_bytes()).unwrap();
            assert_eq!((again.coins, again.rigs[0].block), (e.coins, e.rigs[0].block));
        }
    }

    #[test]
    fn a_nearly_dead_card_does_not_burn_when_saving() {
        let mut e = State::new(1);
        e.stored.push(Card { model: 0, state: 0.000_001 });
        assert!(read_from(write_text(&e).as_bytes()).unwrap().stored[0].state > 0.0);
    }
}
