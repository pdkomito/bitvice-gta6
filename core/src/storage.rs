//! What goes into the game's save: hexadecimal numbers, with a version and a checksum. It fits in 4096 characters.

use crate::districts::NAMES;
use crate::economy::*;

pub const LIMIT: usize = 4096;
/// Version 2 added the property and the name of the rigs; version 3, the breaker, the outages and the cards in repair.
/// All are read.
const VERSION: u8 = 3;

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
}

fn checksum(data: &[u8]) -> u32 {
    data.iter().fold(0x811C_9DC5, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193))
}

pub fn write_text(e: &State) -> String {
    let mut w = Typing(vec![VERSION]);
    w.u64(e.sat);
    w.u64(e.sat_total);
    w.u64(e.sold as u64);
    w.u64(e.open_bill.to_bits());
    w.u64(e.overdue_bill as u64);
    w.u8(e.days_overdue);
    w.u16(e.bill_minutes as u16);
    w.u64(e.rate.to_bits());
    w.f32(e.wave.0);
    w.u8(e.wave.1);
    w.u8(e.rate_minutes as u8);
    w.u64(e.rng);
    w.u8(e.history.len() as u8);
    for v in &e.history {
        w.f32(*v as f32);
    }
    w.u8(e.stored.len() as u8);
    for p in &e.stored {
        w.card(p);
    }
    w.u8(e.rigs.len() as u8);
    for s in &e.rigs {
        w.u8(s.on as u8 | (s.spot.is_some() as u8) << 1 | (s.tripped as u8) << 2);
        w.u8(s.cooling);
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
    let mut e = State::new(1);
    e.sat = r.u64()?;
    e.sat_total = r.u64()?;
    e.sold = r.u64()? as i64;
    e.open_bill = number(r.u64()?)?;
    e.overdue_bill = r.u64()? as i64;
    e.days_overdue = r.u8()?;
    e.bill_minutes = r.u16()? as i64;
    e.rate = number(r.u64()?)?;
    e.wave = (r.f32()?, r.u8()?);
    e.rate_minutes = r.u8()? as i64;
    e.rng = r.u64()?;
    e.history = (0..r.u8()?).map(|_| r.f32().map(f64::from)).collect::<Option<_>>()?;
    e.stored = (0..r.u8()?).map(|_| r.card()).collect::<Option<_>>()?;
    for _ in 0..r.u8()? {
        let marks = r.u8()?;
        let mut s = Rig { on: marks & 1 != 0, tripped: marks & 4 != 0, cooling: r.u8()?.clamp(1, 3), ..Default::default() };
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
        e.sat = 123_456_789;
        e
    }

    #[test]
    fn round_trips_unchanged_and_fits_in_the_save() {
        let e = full();
        let t = write_text(&e);
        assert!(t.len() <= LIMIT, "{} characters", t.len());
        let v = read_from(t.as_bytes()).unwrap();
        assert_eq!(write_text(&v), t);
        assert_eq!((v.sat, v.rigs.len(), v.stored.len()), (e.sat, 4, MAX_STORED));
        assert_eq!(v.rigs[2].spot, e.rigs[2].spot);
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

    /// An older save may be version 1, without property and name, or 2, without the trouble: removing what came later
    /// gives the same thing.
    #[test]
    fn saves_from_versions_1_and_2_still_work() {
        let mut e = State::new(42);
        let spot = Some(Spot { x: -671.89, y: 1379.42, z: 2.1, heading: 0.4 });
        e.rigs = vec![Rig { slots: [Some(Card::new(1)); 6], on: true, spot, ..Default::default() }];
        e.sat = 77;
        let today = write_text(&e);
        for (version, excess) in [(2, 2), (1, 4)] {
            let mut old: Vec<u8> = (0..today.len() / 2 - 4).map(|i| u8::from_str_radix(&today[2 * i..][..2], 16).unwrap()).collect();
            assert_eq!(old.split_off(old.len() - excess), vec![0; excess]);
            old[0] = version;
            old.extend(checksum(&old).to_le_bytes());
            let v = read_from(old.iter().map(|b| format!("{b:02X}")).collect::<String>().as_bytes()).unwrap();
            assert_eq!((v.sat, &v.rigs, v.name(0).as_str(), v.outages.len(), v.repairs.len()), (77, &e.rigs, "Rig 1", 0, 0));
        }
    }

    #[test]
    fn a_nearly_dead_card_does_not_burn_when_saving() {
        let mut e = State::new(1);
        e.stored.push(Card { model: 0, state: 0.000_001 });
        assert!(read_from(write_text(&e).as_bytes()).unwrap().stored[0].state > 0.0);
    }
}
