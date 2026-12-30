//! The game's electronics shops that have a computer shelf. Place, rotation and measures came from the map; with the
//! player inside the shop, the mod measures the real interior and corrects the numbers.

use crate::prompts::distance;
use crate::bridge::{Bridge, V3};
use crate::props::HEIGHT as SERVER_TOP;
use bitvice_core::menu::SHOPS as NAMES;

/// In the order of `menu::SHOPS`, which gives the name.
struct Shop {
    origin: V3,
    degrees: f32,
    /// In the shop's axes: the computers, and where the player stands in front of them.
    shelf: V3,
    standing: [f32; 2],
    bench: Bench,
}

/// The back of the shop, in its axes: the middle of the card, on the surface that holds it; the way it points; and,
/// where no table has room for it, how the server under it is turned.
struct Bench {
    card: V3,
    degrees: f32,
    server: Option<f32>,
}
const fn table(x: f32, y: f32) -> Bench {
    Bench { card: [x, y, 0.9], degrees: -90.0, server: None }
}
const fn server(x: f32, y: f32, card: f32, server: f32) -> Bench {
    Bench { card: [x, y, SERVER_TOP], degrees: card, server: Some(server) }
}

const SHOPS: [Shop; NAMES.len()] = [
    // Electric Boulevard
    Shop { origin: [-388.48273, 1567.2877, 2.108], degrees: 60.0, shelf: [-3.45, -5.5, 1.2], standing: [-2.7, -5.5], bench: table(-0.075, 1.785) },
    // Super Friki Inc.
    Shop { origin: [-1249.5043, 283.62613, -0.005625], degrees: 100.0, shelf: [2.05, 0.5, 1.25], standing: [1.5, 0.6], bench: server(0.42, 7.05, 0.0, 90.0) },
    // ACPC
    Shop { origin: [1775.9073, 904.56116, 3.21324], degrees: 265.761, shelf: [-1.65, -0.17, 1.35], standing: [-0.9, -0.2], bench: table(1.02, 4.825) },
    // Simply Sound
    Shop { origin: [-857.406, 105.99223, 2.0], degrees: 0.0, shelf: [-3.95, -0.3, 1.2], standing: [-3.3, -0.3], bench: server(1.75, 3.25, -90.0, 180.0) },
];

#[derive(Clone, Copy)]
pub struct Located {
    pub origin: V3,
    pub heading: f32,
    measured: bool,
    next_at: f64,
}

impl Located {
    fn on_map(&self, l: V3) -> V3 {
        let (s, c) = self.heading.sin_cos();
        [self.origin[0] + l[0] * c - l[1] * s, self.origin[1] + l[0] * s + l[1] * c, self.origin[2] + l[2]]
    }
}

pub struct Shops(pub [Located; SHOPS.len()]);

impl Default for Shops {
    fn default() -> Self {
        Shops(std::array::from_fn(|i| Located { origin: SHOPS[i].origin, heading: SHOPS[i].degrees.to_radians(), measured: false, next_at: 0.0 }))
    }
}

impl Shops {
    pub fn shelf(&self, i: usize) -> V3 {
        self.0[i].on_map(SHOPS[i].shelf)
    }
    /// Where the player stands, at waist height.
    pub fn standing(&self, i: usize) -> V3 {
        let [x, y] = SHOPS[i].standing;
        self.0[i].on_map([x, y, 1.0])
    }

    /// The card at the back: its middle on the map, and its heading.
    pub fn bench(&self, i: usize) -> (V3, f32) {
        let b = &SHOPS[i].bench;
        (self.0[i].on_map(b.card), self.0[i].heading + b.degrees.to_radians())
    }
    /// The server under it, if it needs one.
    pub fn bench_server(&self, i: usize) -> Option<(V3, f32)> {
        let b = &SHOPS[i].bench;
        b.server.map(|degrees| (self.0[i].on_map([b.card[0], b.card[1], 0.0]), self.0[i].heading + degrees.to_radians()))
    }

    /// With the player inside a shop, measures its place and rotation once. True if something changed.
    pub fn measure(&mut self, p: &Bridge, now: f64, player: V3, interior: i32) -> bool {
        if interior == 0 {
            return false;
        }
        for (i, s) in self.0.iter_mut().enumerate() {
            if s.measured || now < s.next_at || distance(s.origin, player) > 25.0 {
                continue;
            }
            s.next_at = now + 2.0;
            let Some((pos, heading)) = measure_interior(p, interior) else {
                p.log_once(0x200 + i as u64, &format!("shop {}: could not measure interior {interior}; using the map", NAMES[i]));
                continue;
            };
            if distance(pos, SHOPS[i].origin) > 1.5 {
                p.log_once(0x300 + interior as u32 as u64, &format!("interior {interior} is at {:.2}, {:.2}, {:.2}: it is not shop {}", pos[0], pos[1], pos[2], NAMES[i]));
                continue;
            }
            let diff = (heading.to_degrees() - SHOPS[i].degrees + 540.0).rem_euclid(360.0) - 180.0;
            p.log_line(&format!("shop {} measured: rotation {:.1} degrees, {diff:.1} off the map, at {:.2} m", NAMES[i], heading.to_degrees(), distance(pos, SHOPS[i].origin)));
            (s.origin, s.heading, s.measured) = (pos, heading, true);
            return true;
        }
        false
    }
}

/// Place and rotation of an interior, from the record the game keeps of it. Read only.
fn measure_interior(p: &Bridge, interior: i32) -> Option<(V3, f32)> {
    const RECORDS: u64 = 0x09E5_76C8;
    let read_from = |pos: u64, to: &mut [u8]| (p.outside.memory)(pos, to).then_some(());
    let mut d = [0u8; 8];
    read_from(p.game_base() + RECORDS, &mut d)?;
    let list = u64::from_le_bytes(d);
    let mut d = [0u8; 12];
    read_from(list, &mut d)?;
    let (first_time, step) = (u64::from_le_bytes(d[..8].try_into().ok()?), u32::from_le_bytes(d[8..].try_into().ok()?));
    let record = first_time + (interior as u32 >> 8) as u64 * step as u64;
    let mut d = [0u8; 28];
    read_from(record + 0x10, &mut d)?;
    let n: [f32; 7] = std::array::from_fn(|i| f32::from_le_bytes([d[4 * i], d[4 * i + 1], d[4 * i + 2], d[4 * i + 3]]));
    let correct = n.iter().all(|v| v.is_finite()) && (n[2] * n[2] + n[3] * n[3] - 1.0).abs() < 0.01;
    correct.then(|| ([n[4], n[5], n[6]], 2.0 * n[2].atan2(n[3])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shelf_is_within_reach() {
        let l = Shops::default();
        // Math done separately, with the origin and the degrees of the map.
        for (i, b) in [[-385.44459, 1561.54991, 3.308], [-1250.35268, 285.55816, 1.244375], [1775.85973, 906.21921, 4.56324], [-861.356, 105.69223, 3.2]].into_iter().enumerate() {
            assert!(distance(l.shelf(i), b) < 0.002, "{}: {:?}", NAMES[i], l.shelf(i));
            let (a, d) = (l.shelf(i), l.standing(i));
            assert!((0.5..0.8).contains(&(a[0] - d[0]).hypot(a[1] - d[1])), "{}", NAMES[i]);
        }
    }
}
