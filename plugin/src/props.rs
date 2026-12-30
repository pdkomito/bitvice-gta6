//! The objects of each rig in the world. The rules were learned the hard way: the game creates the object when it
//! wants and does not say which one it is; the handle of a deleted object crashes the game. So nothing is kept: every
//! use searches again, by model and place. To avoid mixing up two equal ones, there is no other of the same model
//! where a prop is about to be born, and none comes in until it appears; a request nobody wants anymore is followed
//! until it is born, and then the prop leaves.

use crate::prompts::distance;
use crate::bridge::{mm3_64, Bridge, Id, V3};
use crate::shops::Shops;
use bitvice_core::economy::{Card, Rig, Spot};
use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

pub const SERVER: &str = "prop_am_server_small_01a";
pub const FAN: &str = "prop_am_fan_desk_02a";
/// The models of the cards, which vise-vfs delivers to the game: they come ready in the release ZIP, in
/// mods/stream/addon. The origin is the bottom tip; the front, the fans.
pub const CARDS: [&str; 4] = ["bitvice_card_0", "bitvice_card_1", "bitvice_card_2", "bitvice_card_3"];
pub const HEIGHT: f32 = 1.033;
/// Half the length of a card, and half its thickness.
const HALF: f32 = 0.185;
const THICK: f32 = 0.037;
/// Lying on its back, with the fans up.
const LYING: f32 = -FRAC_PI_2;
/// Before these numbers in the keys come the rigs.
const BENCH: usize = 8;
/// From the center to the front face of the server.
const FRONT: f32 = 0.298;

const NEAR: f32 = 0.12;
const FREE: f32 = 0.45;
/// Two props of the same model farther apart than this are never mixed up: neither is within the radius in which the
/// other is searched for.
const FAR: f32 = 0.7;
/// Seconds until asking again for a prop that did not appear. In the game the first one took 1.0 s.
const WAIT: f64 = 30.0;
/// How long to wait for the birth of a prop nobody wants anymore.
const GIVES_UP: f64 = 60.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    /// Rig and number of the prop in it.
    pub key_hash: (usize, u8),
    pub model: &'static str,
    pub pos: V3,
    pub heading: f32,
    pub tilt: f32,
}

/// From the rig's place to the map: x to its right, y to its back.
pub fn on_map(l: Spot, x: f32, y: f32, z: f32) -> V3 {
    let (s, c) = l.heading.sin_cos();
    [l.x + x * c - y * s, l.y + x * s + y * c, l.z + z]
}

/// The props of a rig: more servers and fans as it grows.
pub fn of_rig(i: usize, e: &Rig, l: Spot) -> Vec<Prop> {
    let prop = |n: u8, model, x, y, z| Prop { key_hash: (i, n), model, pos: on_map(l, x, y, z), heading: l.heading, tilt: 0.0 };
    let mut v = vec![prop(0, SERVER, 0.0, 0.0, 0.0)];
    let mut header = HEIGHT;
    if e.cards() > 3 {
        v.push(prop(1, SERVER, 0.0, 0.0, HEIGHT));
        header += HEIGHT;
    }
    if e.cooling >= 2 {
        v.push(prop(2, FAN, 0.0, 0.0, header));
    }
    if e.cooling >= 3 {
        // Next to it, far enough from the other for one not to be taken for the other.
        v.push(prop(3, FAN, 0.52, 0.0, 0.0));
    }
    v
}

/// The cards of the rig, standing side by side in the gap at the front of the server, under the cables: three in each.
/// The gap starts 8 cm above the floor, is 49 cm wide and its back is 22 cm from the center.
pub fn card_props(i: usize, e: &Rig, l: Spot) -> Vec<Prop> {
    e.slots.iter().flatten().enumerate().map(|(k, p)| {
        let (column, step_frame) = ((k % 3) as f32 - 1.0, (k / 3) as f32);
        Prop { key_hash: (i, 10 + k as u8), model: CARDS[p.model as usize % CARDS.len()], pos: on_map(l, column * 0.155, -0.257, step_frame * HEIGHT + 0.085), heading: l.heading, tilt: 0.0 }
    }).collect()
}

/// The card at the back of a shop, while there is one, and the server that holds it where there is no table: that one
/// stays, or it would vanish in front of whoever took the card.
pub fn on_bench(shop: usize, card: Option<Card>, shops: &Shops) -> Vec<Prop> {
    let ([x, y, z], heading) = shops.bench(shop);
    // It turns around the tip it stands on, which goes half a card back.
    let tip = on_map(Spot { x, y, z, heading }, 0.0, -HALF, THICK);
    let mut v: Vec<Prop> = card.iter().map(|c| Prop { key_hash: bench_key(shop), model: CARDS[c.model as usize % CARDS.len()], pos: tip, heading, tilt: LYING }).collect();
    v.extend(shops.bench_server(shop).map(|(pos, heading)| Prop { key_hash: (BENCH + shop, 1), model: SERVER, pos, heading, tilt: 0.0 }));
    v
}
fn bench_key(shop: usize) -> (usize, u8) {
    (BENCH + shop, 0)
}

/// Where the button of a rig goes. The game draws the text inside the world and hides it where something covers it:
/// that is why it stays in the open. With one server, right above the top and in front of the fan; with two, the upper
/// one would cover it, so it goes close to the front.
pub fn of_button(e: &Rig, l: Spot) -> V3 {
    let y = if e.cards() > 3 { FRONT + 0.1 } else { FRONT - 0.05 };
    on_map(l, 0.0, -y, HEIGHT + 0.17)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    New,
    Requested,
    Ready,
    Failed,
}

struct Placed {
    wanted: Prop,
    /// Where it really is, or where it was requested.
    placed_at: (V3, f32),
    phase: Phase,
    at: f64,
    times: u32,
    /// Where it was already checked that none was left from before: the creation goes in another frame.
    looked_at: Option<V3>,
}

struct Removal {
    model: &'static str,
    pos: V3,
    /// It was requested from the game and has not appeared yet.
    spawns: bool,
    until: f64,
}

#[derive(Default)]
pub struct Props {
    placed: Vec<Placed>,
    erase: Vec<Removal>,
    turn: usize,
    /// After deletion, the object can still be found for a few frames: nothing is searched for until it is gone.
    rest_until: f64,
    proved: bool,
    /// Does the game have this model? Asked only once.
    exists: HashMap<u64, bool>,
}

impl Props {
    pub fn is_blank(&self) -> bool {
        self.placed.is_empty() && self.erase.is_empty()
    }
    /// The card of this shop is where it can be seen.
    pub fn on_bench(&self, shop: usize) -> bool {
        self.placed.iter().any(|p| p.phase == Phase::Ready && p.wanted.key_hash == bench_key(shop))
    }
    /// The card of this shop goes to the player's hand: from here on it is not a prop anymore.
    pub fn hand_over(&mut self, p: &Bridge, shop: usize) -> Option<Id> {
        let i = self.placed.iter().position(|x| x.phase == Phase::Ready && x.wanted.key_hash == bench_key(shop))?;
        let h = p.find_first(mm3_64(self.placed[i].wanted.model), self.placed[i].placed_at.0, NEAR)?;
        self.placed.remove(i);
        Some(h)
    }
    pub fn ready(&self) -> usize {
        self.placed.iter().filter(|p| p.phase == Phase::Ready).count()
    }

    /// The props that must exist now. The extra ones leave; the same prop at another place is only moved.
    pub fn want(&mut self, now: f64, wanted: Vec<Prop>) {
        let erase = &mut self.erase;
        self.placed.retain(|p| {
            let stays = wanted.iter().any(|q| q.key_hash == p.wanted.key_hash && q.model == p.wanted.model);
            if !stays {
                match p.phase {
                    // The requested one may not have appeared yet.
                    Phase::Requested => erase.push(Removal { model: p.wanted.model, pos: p.placed_at.0, spawns: true, until: now + GIVES_UP }),
                    Phase::Ready => erase.push(Removal { model: p.wanted.model, pos: p.placed_at.0, spawns: false, until: now + 1.0 }),
                    _ => {}
                }
            }
            stays
        });
        for q in wanted {
            match self.placed.iter_mut().find(|p| p.wanted.key_hash == q.key_hash) {
                Some(p) => p.wanted = q,
                None => self.placed.push(Placed { placed_at: (q.pos, q.heading), wanted: q, phase: Phase::New, at: now, times: 0, looked_at: None }),
            }
        }
    }

    pub fn forget(&mut self) {
        self.placed.clear();
        self.erase.clear();
    }

    /// A prop of this model is about to be born or to leave from here: another equal one at the same place would be
    /// taken for it.
    fn is_waiting(&self, me: usize, model: &str, pos: V3) -> bool {
        self.placed.iter().enumerate().any(|(i, x)| i != me && x.phase == Phase::Requested && x.wanted.model == model && distance(x.placed_at.0, pos) < FAR)
            || self.erase.iter().any(|a| a.model == model && distance(a.pos, pos) < FAR)
    }

    /// Where to ask for the prop: at its place or, with another equal one nearby, above it.
    fn cradle(&self, me: usize) -> Option<V3> {
        let q = &self.placed[me].wanted;
        [0.0, 1.0, 2.0, 3.0, -1.0].map(|z| [q.pos[0], q.pos[1], q.pos[2] + z]).into_iter().find(|b| {
            let elapsed_since = self.placed.iter().enumerate().any(|(i, x)| i != me && x.phase == Phase::Ready && x.wanted.model == q.model && distance(x.placed_at.0, *b) < FAR);
            !elapsed_since && !self.is_waiting(me, q.model, *b)
        })
    }

    /// A little per frame: one prop to remove and one to settle. A new prop takes three: see if the model exists, see
    /// if one was left from before, and ask. The very first one froze the game for 20 ms when it all went together.
    pub fn tend(&mut self, p: &Bridge, now: f64, interior: i32, player: V3) {
        if now < self.rest_until {
            return;
        }
        if let Some(a) = self.erase.pop() {
            match p.find_first(mm3_64(a.model), a.pos, if a.spawns { FREE } else { NEAR }) {
                Some(h) => {
                    p.erase(h);
                    self.rest_until = now + 0.2;
                    return;
                }
                None if now < a.until => self.erase.insert(0, a),
                None => {}
            }
        }
        if self.placed.is_empty() {
            return;
        }
        let requested = self.placed.iter().filter(|p| p.phase == Phase::Requested).count();
        self.turn = (self.turn + 1) % self.placed.len();
        // A prop being moved goes first, if no equal one is about to be born where it will be.
        let moves = |i: usize| {
            let x = &self.placed[i];
            x.phase == Phase::Ready && x.placed_at != (x.wanted.pos, x.wanted.heading) && !self.is_waiting(i, x.wanted.model, x.wanted.pos)
        };
        let turn = (0..self.placed.len()).find(|i| moves(*i)).unwrap_or(self.turn);
        let (drift, fits) = (moves(turn), !self.is_waiting(turn, self.placed[turn].wanted.model, self.placed[turn].wanted.pos));
        let cradle = if self.placed[turn].phase == Phase::New { self.cradle(turn) } else { None };
        let x = &mut self.placed[turn];
        let model = mm3_64(x.wanted.model);
        // The player's interior only matters to what is in the same room.
        let interior = if distance(x.wanted.pos, player) < 8.0 { interior } else { 0 };
        match x.phase {
            Phase::New if now >= x.at && requested < 8 => {
                match self.exists.get(&model) {
                    None => {
                        self.exists.insert(model, p.model_exists(model));
                        return;
                    }
                    Some(false) => {
                        p.log_once(model, &format!("prop the game does not have: {}", x.wanted.model));
                        self.exists.remove(&model);
                        x.phase = Phase::Failed;
                        x.at = now;
                        return;
                    }
                    Some(true) => {}
                }
                let Some(cradle) = cradle else {
                    x.at = now + 0.5;
                    return;
                };
                // One may have been left from before: then that is the one.
                let looked_at = x.looked_at.take().is_some_and(|o| distance(o, cradle) < 0.3);
                let remained = !looked_at && p.find_first(model, cradle, FREE).is_some();
                if !looked_at && !remained {
                    x.looked_at = Some(cradle);
                    return;
                }
                x.times += 1;
                x.placed_at = (cradle, x.wanted.heading);
                if !remained && !p.create(model, cradle) {
                    x.at = now + 0.5;
                    if x.times > 20 {
                        p.log_line(&format!("prop refused by the game: {}", x.wanted.model));
                        x.phase = Phase::Failed;
                    }
                    return;
                }
                x.phase = Phase::Requested;
                x.at = now;
            }
            Phase::Requested => match p.find_first(model, x.placed_at.0, FREE) {
                Some(h) => {
                    x.placed_at = (if fits { x.wanted.pos } else { x.placed_at.0 }, x.wanted.heading);
                    p.set_position(h, x.placed_at.0);
                    p.turn(h, x.placed_at.1, x.wanted.tilt);
                    p.freeze(h);
                    let inside = p.interior_of(h);
                    if interior != 0 && inside != interior {
                        p.put_in_interior(h, interior);
                    }
                    if !self.proved {
                        self.proved = true;
                        p.log_line(&format!("first prop ready in {:.1} s, in interior {inside}, the player in {interior}", now - x.at));
                    }
                    x.phase = Phase::Ready;
                    x.at = now;
                }
                None if now - x.at > WAIT => {
                    p.log_line(&format!("prop that did not appear: {}", x.wanted.model));
                    // If it shows up late, it leaves.
                    self.erase.push(Removal { model: x.wanted.model, pos: x.placed_at.0, spawns: true, until: now + GIVES_UP });
                    x.phase = Phase::New;
                }
                None => {}
            },
            Phase::Ready if drift => match p.find_first(model, x.placed_at.0, NEAR) {
                Some(h) => {
                    p.set_position(h, x.wanted.pos);
                    p.turn(h, x.wanted.heading, x.wanted.tilt);
                    x.placed_at = (x.wanted.pos, x.wanted.heading);
                }
                None => {
                    x.phase = Phase::New;
                    x.at = now;
                    x.times = 0;
                }
            },
            // Now and then, checks if it is still there: the game takes away what is in an interior it unloaded.
            Phase::Ready if now - x.at > 3.0 => {
                x.at = now;
                match p.find_first(model, x.placed_at.0, NEAR) {
                    Some(h) => {
                        if interior != 0 && p.interior_of(h) == 0 {
                            p.put_in_interior(h, interior);
                        }
                    }
                    None => {
                        // If there is none here, the equal ones at this point are gone too.
                        let (model, pos) = (x.wanted.model, x.placed_at.0);
                        for x in self.placed.iter_mut().filter(|x| x.phase == Phase::Ready && x.wanted.model == model && distance(x.placed_at.0, pos) < NEAR) {
                            (x.phase, x.at, x.times) = (Phase::New, now, 0);
                        }
                    }
                }
            }
            Phase::Failed if now - x.at > 30.0 => {
                x.phase = Phase::New;
                x.times = 0;
            }
            _ => {}
        }
    }
}

/// The distance from a player to a rig.
pub fn until(l: Spot, p: V3) -> f32 {
    distance([l.x, l.y, l.z], p)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The button text fades where a prop covers it, and far from the rig it seems to belong to something else. The
    /// boxes are the ones of the game's models.
    #[test]
    fn the_button_stays_on_the_rig_with_nothing_over_it() {
        let l = Spot { x: 100.0, y: -50.0, z: 7.0, heading: 0.0 };
        for (cards, cooling) in [(0, 1), (3, 2), (3, 3), (4, 1), (6, 3)] {
            let mut e = Rig { cooling, ..Default::default() };
            e.slots.iter_mut().take(cards).for_each(|v| *v = Some(Card::new(0)));
            let b = of_button(&e, l);
            for p in of_rig(0, &e, l).into_iter().chain(card_props(0, &e, l)) {
                let (x, y, z) = match p.model { SERVER => (0.306, 0.305, 1.033), FAN => (0.189, 0.127, 0.492), _ => (0.092, 0.037, 0.371) };
                let slack = [(b[0] - p.pos[0]).abs() - x, (b[1] - p.pos[1]).abs() - y, (b[2] - p.pos[2] - z / 2.0).abs() - z / 2.0];
                assert!(slack.into_iter().fold(f32::MIN, f32::max) > 0.08, "{cards} cards: inside {} {slack:?}", p.model);
            }
            assert!((b[0] - l.x).abs() < 0.01 && (0.1..0.45).contains(&(l.y - b[1])), "outside the rig: {b:?}");
            // From the chest of someone standing in front of it, the hand reaches: shop shelves are at 0.75 m.
            assert!(distance(b, [l.x, l.y - 0.8, l.z + 1.0]) < 0.75, "far from the player: {b:?}");
        }
    }

    /// The cards stay in the gap of the server, without going through the frame or touching the screen, and far enough
    /// from each other to never be mixed up. The measures are the ones of the models in the release ZIP.
    #[test]
    fn the_cards_fit_in_the_server_gap() {
        let l = Spot { x: 100.0, y: -50.0, z: 7.0, heading: 0.0 };
        for model in 0..4 {
            let e = Rig { slots: [Some(Card::new(model)); 6], ..Default::default() };
            let v = card_props(0, &e, l);
            assert_eq!(v.len(), 6);
            for (k, p) in v.iter().enumerate() {
                let (x, y, z) = (p.pos[0] - l.x, p.pos[1] - l.y, p.pos[2] - l.z - (k / 3) as f32 * HEIGHT);
                assert!(x.abs() + 0.092 < 0.248 && y - 0.037 > -0.298 && y + 0.036 < -0.219 && z >= 0.08 && z + 0.371 < 0.66, "{x} {y} {z}");
                assert!(v[..k].iter().all(|q| distance(q.pos, p.pos) > NEAR), "{v:?}");
            }
        }
    }
}
