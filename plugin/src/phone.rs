//! The game's phone while the mod's app is open: the button presses it must not receive, and how to put it away.

use crate::bridge::{Id, Bridge};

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
}

impl Locks {
    pub fn hold(&mut self, p: &Bridge) {
        self.release_at = None;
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
        self.release_at = None;
        self.release_one(p, OPEN);
        self.release_one(p, BACK);
        self.release_one(p, REMINDERS);
    }
    /// How many Back presses VISE took from the phone since the last question.
    pub fn back_presses_held(&self, p: &Bridge) -> Option<u32> {
        self.held[BACK].then(|| p.held_presses(PRESSES[BACK])).flatten()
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
