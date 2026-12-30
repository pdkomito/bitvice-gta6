//! Taking the card at the back of a shop moves the player the way the game does when something small is looted: the hand
//! goes to it, lifts it and puts it away. The animation is the game's own; the mod turns the player to the card, says when
//! to play it and keeps the card in the hand meanwhile. The game only does all this by itself for its own items.

use crate::bridge::{joaat, mm3_64, Bridge, Id, V3};
use crate::prompts::distance;
use crate::props::{Props, CARDS};
use bitvice_core::economy::Card;
use std::f32::consts::{PI, TAU};

const ANIMS: &str = "gameplay@interaction_prop@looting@generic@sml_item@stand@unarmed@pocket@front@rh@mid";
const CLIP: &str = "rf_base";
/// The seconds of the clip in which the hand is farthest ahead, and in which it is at the pocket.
const TAKES: f64 = 0.22;
const PUTS_AWAY: f64 = 0.74;
/// Radians per second at which the player turns to the card, and how much may be left to turn when the hand sets off.
const TURN: f32 = 6.0;
const FACING: f32 = 0.4;
/// A longer frame than this does not make the player turn more.
const LONG_FRAME: f32 = 0.05;
/// Where the card sits in the hand, and its turn, in the axes of the bone: measured in the game at the moment of taking,
/// so that the card on the table does not jump into the hand.
const HAND: &str = "PH_R_Hand";
const IN_HAND: (V3, V3) = ([-0.179, 0.172, 0.163], [1.075, -2.693, 3.139]);
/// The player may be this far from what is in the hand, or from the table at the moment of taking.
const REACH: f32 = 1.6;
/// How long to look for the card in the hand before giving up.
const GIVES_UP: f64 = 5.0;

struct Taking {
    shop: usize,
    card: Card,
    /// The last frame, for the pace of the turn.
    last: f64,
    /// When the hand set off.
    since: Option<f64>,
    held: bool,
    /// Another game was loaded: what is left is only to empty the hand.
    quiet: bool,
}

#[derive(Default)]
pub struct Gesture {
    asked: bool,
    ready: bool,
    taking: Option<Taking>,
}

/// Where the player looks, and how much is left to turn to this place: positive is to the left.
fn to_turn(p: &Bridge, who: Id, pos: V3, at: V3) -> Option<(f32, f32)> {
    let heading = p.heading(who)?;
    Some((heading, ((pos[0] - at[0]).atan2(at[1] - pos[1]) - heading + PI).rem_euclid(TAU) - PI))
}

fn model(card: Card) -> &'static str {
    CARDS[card.model as usize % CARDS.len()]
}

impl Gesture {
    /// The animations are in memory only while there is a card to take.
    pub fn prepare(&mut self, p: &Bridge, near: bool) {
        if near && !self.ready {
            if !self.asked {
                p.ask_for_anims(joaat(ANIMS));
            }
            self.asked = true;
            self.ready = p.anims_ready(joaat(ANIMS));
        } else if !near && self.asked && self.taking.is_none() {
            p.release_anims(joaat(ANIMS));
            (self.asked, self.ready) = (false, false);
        }
    }

    pub fn is_on(&self) -> bool {
        self.taking.is_some()
    }

    /// The card the hand did not reach yet: it is still on the table of this shop.
    pub fn on_the_table(&self, shop: usize) -> Option<Card> {
        self.taking.as_ref().filter(|t| t.shop == shop && !t.held && !t.quiet).map(|t| t.card)
    }

    /// Without the animations it answers false, and nothing moves.
    pub fn start(&mut self, p: &Bridge, now: f64, who: Id, pos: V3, shop: usize, card: Card, at: V3) -> bool {
        if !self.ready || self.is_on() {
            return false;
        }
        let left = to_turn(p, who, pos, at).map_or(0.0, |(_, left)| left);
        p.log_line(&format!("taking the card: {:.2} m away, {:.0} degrees to the left", distance(pos, at), left.to_degrees()));
        self.taking = Some(Taking { shop, card, last: now, since: None, held: false, quiet: false });
        true
    }

    /// The card that has just been put away, to say so.
    pub fn tend(&mut self, p: &Bridge, now: f64, who: Id, pos: V3, at: impl Fn(usize) -> V3, props: &mut Props) -> Option<Card> {
        let t = self.taking.as_mut()?;
        let dt = ((now - t.last) as f32).min(LONG_FRAME);
        t.last = now;
        if !t.held && !t.quiet {
            let mut left = 0.0;
            if let Some((heading, all)) = to_turn(p, who, pos, at(t.shop)) {
                let step = all.clamp(-TURN * dt, TURN * dt);
                p.set_heading(who, heading + step);
                left = all - step;
            }
            if t.since.is_none() && left.abs() < FACING {
                p.play(who, joaat(ANIMS), joaat(CLIP));
                t.since = Some(now);
            }
        }
        let elapsed = t.since.map_or(0.0, |s| now - s);
        if !t.held && !t.quiet && elapsed >= TAKES {
            // Its place in the hand is only known now: whoever was dragged away in the meantime takes nothing along.
            if distance(pos, at(t.shop)) < REACH {
                if let (Some(h), Some(bone)) = (props.hand_over(p, t.shop), p.bone(who, HAND)) {
                    p.unfreeze(h);
                    p.attach(h, who, bone, IN_HAND.0, IN_HAND.1);
                    t.held = true;
                }
            }
            if !t.held {
                return self.taking.take().map(|t| t.card);
            }
        }
        if !t.quiet && elapsed < PUTS_AWAY {
            return None;
        }
        if t.held {
            match p.find_first(mm3_64(model(t.card)), pos, REACH) {
                Some(h) => {
                    p.detach(h);
                    p.erase(h);
                }
                None if elapsed < PUTS_AWAY + GIVES_UP => return None,
                None => p.log_line("the card in the hand was gone"),
            }
        }
        self.taking.take().filter(|t| !t.quiet).map(|t| t.card)
    }

    /// Another game was loaded.
    pub fn cut(&mut self) {
        if let Some(t) = &mut self.taking {
            t.quiet = true;
        }
    }

    /// The mod leaves in the middle of it.
    pub fn drop_card(&mut self, p: &Bridge) {
        if let (Some(t), Some(pos)) = (self.taking.take().filter(|t| t.held), p.player_ped().and_then(|h| p.pos(h))) {
            if let Some(h) = p.find_first(mm3_64(model(t.card)), pos, REACH) {
                p.detach(h);
                p.erase(h);
            }
        }
    }
}
