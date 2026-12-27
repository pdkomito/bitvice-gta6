//! The game's phone while the mod's app is open: the button presses it must not receive, and how to put it away.

use crate::bridge::{HomeScreen, Id, Bridge};
use crate::controls::PHONE;
use crate::glass::in_hand;
use crate::keys::{Key, Keys, COUNT};

/// What the phone's home screen (SCRN_HomeScreen) does with Accept, with Back and with the Reminders key:
/// LaunchFocusedApp, TEMP_EXIT_SCREEN and LaunchSuggestionsView.
const OPEN: usize = 0;
const BACK: usize = 1;
const REMINDERS: usize = 2;
const PRESSES: [u32; 3] = [0xE15D_E0A1, 0xDE4D_21CB, 0x42AB_4B87];
/// The game may handle the press a little after the mod sees it: the lock stays until then.
const SLACK: f64 = 0.25;

/// Without them, Accept would open another app underneath, the Reminders letter would open Reminders, and Back would
/// close the phone instead of changing the page.
#[derive(Default)]
pub struct Locks {
    held: [bool; 3],
    release_at: Option<f64>,
    /// Accept is locked because of the highlighted icon, with the app still closed.
    on_icon: bool,
}

impl Locks {
    pub fn hold(&mut self, p: &Bridge) {
        (self.release_at, self.on_icon) = (None, false);
        for (held, keypress) in self.held.iter_mut().zip(PRESSES) {
            *held = *held || p.phone_lock(keypress, true);
        }
    }
    pub fn held(&self) -> [bool; 3] {
        self.held
    }
    pub fn release_soon(&mut self, now: f64) {
        self.release_at = Some(now + SLACK);
    }
    /// Every frame. `pressing`: the player has not let go of the key that closed the screen.
    pub fn update(&mut self, p: &Bridge, now: f64, pressing: bool) {
        if self.release_at.is_some_and(|t| now >= t && (!pressing || now >= t + 1.0)) {
            self.release(p);
        }
    }
    /// With the app closed and its icon highlighted, Accept is already the mod's: VISE only opens the app while it
    /// knows which icon is highlighted, and the lock takes the press before it looks at that. True when the player
    /// pressed it.
    pub fn watch_icon(&mut self, p: &Bridge, is_highlighted: bool) -> bool {
        // What the app held goes first.
        if self.release_at.is_some() || self.held[OPEN] && !self.on_icon {
            return false;
        }
        if is_highlighted && !self.on_icon {
            self.held[OPEN] = p.phone_lock(PRESSES[OPEN], true);
            self.on_icon = self.held[OPEN];
            // What was counted before is not from now.
            p.held_presses(PRESSES[OPEN]);
            return false;
        }
        if !is_highlighted && std::mem::take(&mut self.on_icon) {
            self.release_one(p, OPEN);
        }
        self.on_icon && p.held_presses(PRESSES[OPEN]).is_some_and(|n| n > 0)
    }
    fn release_one(&mut self, p: &Bridge, which: usize) {
        if std::mem::take(&mut self.held[which]) {
            p.phone_lock(PRESSES[which], false);
        }
    }
    /// Back belongs to the phone again.
    pub fn release_back(&mut self, p: &Bridge) {
        self.release_one(p, BACK);
    }
    pub fn release(&mut self, p: &Bridge) {
        (self.release_at, self.on_icon) = (None, false);
        self.release_one(p, OPEN);
        self.release_one(p, BACK);
        self.release_one(p, REMINDERS);
    }
    /// How many Back presses VISE took from the phone since the last question.
    pub fn back_presses_held(&self, p: &Bridge) -> Option<u32> {
        self.held[BACK].then(|| p.held_presses(PRESSES[BACK])).flatten()
    }
}

/// The game tells that the old home screen is gone 1.4 to 2.9 s after the phone closes. From 1.0.0 to 1.1.0, if the
/// phone is already open again, VISE takes it for the new screen and forgets the phone: no app opens until it is put
/// away. This is how long the phone stays closed.
const LATE_NOTICE: f64 = 3.2;
/// During the first part of the gesture of putting the phone away, the game itself ignores its button.
const GESTURE: f64 = 0.5;

/// The phone does not open again before VISE can see it. A press during the wait opens it right after.
#[derive(Default)]
pub struct Reopening {
    was_open: bool,
    closed_at: Option<f64>,
    was_down: bool,
    wanted: bool,
    /// How many times its button was pressed for the player, and when the next one is.
    presses: u32,
    next_at: f64,
}

impl Reopening {
    /// Every frame. `is_free`: the mod is not in the middle of putting the phone away itself.
    pub fn tend(&mut self, p: &Bridge, keys: &mut Keys, now: f64, who: Id, is_open: bool, is_free: bool) {
        if std::mem::replace(&mut self.was_open, is_open) != is_open {
            *self = Reopening { was_open: is_open, closed_at: (!is_open).then_some(now), was_down: true, ..Default::default() };
            if !is_open && is_free {
                keys.verify(p, now);
            }
        }
        let Some(elapsed) = self.closed_at.map(|t| now - t) else { return };
        if !is_free {
            self.closed_at = None;
        } else if elapsed < LATE_NOTICE {
            p.disable_control(PHONE);
            let is_down = keys.phone_down(p, now);
            self.wanted |= is_down && !self.was_down && elapsed >= GESTURE;
            (self.was_down, self.next_at) = (is_down, now + 0.1);
        } else if !self.wanted || self.presses == 3 || in_hand(p, who) {
            // In hand without the home screen: the player is in one of the game's apps.
            self.closed_at = None;
        } else if now >= self.next_at {
            p.phone_on_pad();
            (self.presses, self.next_at) = (self.presses + 1, now + 0.5);
        }
    }
}

/// Lines about the home screen in the log, in a whole session.
const LINES: u32 = 80;

/// The app's icon on the phone's home screen. VISE says which icon is highlighted, but it forgets it without the
/// highlight having moved: then the icon stays highlighted for the player and Accept does nothing. The mod remembers
/// the last answer until another icon comes, or until the player leaves the home screen.
#[derive(Default)]
pub struct HomeIcon {
    is_ours: bool,
    /// Icon, place and fillings of the last answer.
    seen: Option<(u32, i32, u64)>,
    /// Back or Reminders was pressed: the home screen may not be there anymore.
    has_left: bool,
    was_down: bool,
    lines: u32,
}

impl HomeIcon {
    pub fn is_ours(&self) -> bool {
        self.is_ours
    }

    /// Every frame with the phone open and, with it closed, only to forget. True while the icon is highlighted.
    pub fn look(&mut self, p: &Bridge, screen: Option<&HomeScreen>, app: u32) -> bool {
        let answer = screen.map(|s| (s.tile, s.slot, s.fills));
        if answer != self.seen {
            if self.lines < LINES {
                self.lines += 1;
                p.log_line(&match answer {
                    Some((tile, slot, fills)) => format!("phone: home screen {fills}, icon {tile:08X} highlighted at {slot}{}", if tile == app { ", BitVice" } else { "" }),
                    None => "phone: no home screen".into(),
                });
            }
            let is_same_screen = matches!((answer, self.seen), (Some(a), Some(b)) if a.2 == b.2);
            self.is_ours &= is_same_screen;
            if let Some((tile, ..)) = answer.filter(|a| a.0 != 0) {
                (self.is_ours, self.has_left) = (tile == app, false);
            }
            self.seen = answer;
        }
        self.is_ours
    }

    /// With the app closed, what the keys say: true for an Accept that will reach nobody, because VISE has forgotten
    /// the icon and with that it takes the phone's Select away.
    pub fn is_pressed(&mut self, down: [bool; COUNT]) -> bool {
        self.has_left |= down[Key::Back as usize] || down[Key::Alt as usize];
        let accept = down[Key::Accept as usize];
        let was_down = std::mem::replace(&mut self.was_down, accept);
        accept && !was_down && self.is_ours && !self.has_left && self.seen.is_some_and(|s| s.0 == 0)
    }

    /// The app opened: the keys pressed from here on are not for the home screen.
    pub fn did_open(&mut self) {
        (self.has_left, self.was_down) = (false, true);
    }
}

/// The ways to put the phone away, from the one closest to what the player does to the roughest.
const PHASES: [&str; 4] = ["Back through the game's control", "the player's Back key", "phone state", "delete the phone"];
const EACH: f64 = 0.6;
/// Frames with Back pressed, and seconds with the player's key.
const FRAMES: u32 = 2;
const TAP: f64 = 0.06;

/// Puts the phone away before a rig is placed: `move_rig` disables controls and would leave it in the middle of the
/// screen.
pub struct Lowering {
    pub rig: usize,
    since: f64,
    phase: usize,
    frames: u32,
    key: Option<(u8, f64)>,
}

impl Lowering {
    pub fn new(rig: usize, now: f64) -> Self {
        Lowering { rig, since: now, phase: 0, frames: 0, key: None }
    }

    /// Every frame. True when the phone went down, or when there is nothing left to try.
    pub fn update(&mut self, p: &Bridge, now: f64, who: Id, back: u8) -> bool {
        let passed = now - self.since;
        if !p.phone_open() {
            self.release(p);
            p.log_line(&format!("phone put away in {passed:.2} s, in stage {}: {}", self.phase + 1, PHASES[self.phase]));
            return true;
        }
        if self.key.is_some_and(|(_, at)| now - at >= TAP && self.frames >= FRAMES) {
            self.release(p);
        }
        if passed >= EACH * PHASES.len() as f64 {
            self.release(p);
            p.log_line(&format!("the phone did not go away in {passed:.1} s: the rig goes with it in hand"));
            return true;
        }
        let phase = ((passed / EACH) as usize).min(PHASES.len() - 1);
        if phase != self.phase {
            (self.phase, self.frames) = (phase, 0);
        }
        self.frames += 1;
        match (phase, self.frames) {
            (0, 1..=FRAMES) => p.back_on_pad(),
            (1, 1) => {
                // With another window in front, the key would go to that one; when the player is already pressing it,
                // there is nothing to imitate.
                if (p.outside.in_front)() && !(p.outside.key)(back) {
                    (p.outside.tap)(back, true);
                    self.key = Some((back, now));
                } else {
                    p.log_line("phone: no Back key press (the game is not in front, or the key is already down)");
                }
            }
            (2, 1) => p.put_phone_away(who),
            (3, 1) => p.close_phone(who),
            _ => {}
        }
        false
    }

    /// No key is left pressed by the mod.
    pub fn release(&mut self, p: &Bridge) {
        if let Some((t, _)) = self.key.take() {
            (p.outside.tap)(t, false);
        }
    }
}
