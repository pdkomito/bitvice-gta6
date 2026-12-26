//! The icon of the rigs on the minimap, for someone inside the property, like the ones of the bed, the shower and the
//! fridge.

use crate::bridge::{Bridge, V3};
use bitvice_core::figures::map_icon;
use bitvice_core::lang::t;

/// `blip_style_ambient_safehouse`, the one of the icons inside a home: white, only on the map, up to 30 to 35 m, never
/// in the world. The one of the bed (`blip_style_ambient_bed_poi`) is the opposite: it floats in the world 2 m from
/// the player and does not go to the map.
pub const INDOOR: u32 = 0xE9FD_C2EC;
/// Seconds between attempts to give the figure to the map, and how many there are.
const RETRY: f64 = 5.0;
const ATTEMPTS: u32 = 24;
/// Seconds between checks that the icon is still there.
const RECHECK: f64 = 1.0;
/// After putting back this many vanished icons, the mod stops checking: a game that does not say where they are would
/// fill the map.
const VANISHED: u32 = 40;

struct Posted {
    rig: usize,
    pos: V3,
    id: i32,
}

#[derive(Default)]
pub struct Icons {
    /// The mod's style, and the key of the name the map shows.
    style: Option<(u32, Option<u32>)>,
    attempts: u32,
    retry_at: f64,
    posted: Vec<Posted>,
    /// The ones the game has not removed yet: only the script that made them can.
    leaving: Vec<(i32, V3)>,
    verify_at: f64,
    vanished: u32,
}

/// The game gives the number of an icon that vanished to another one: only the one at the place where the mod put it
/// is the mod's.
fn ours(p: &Bridge, id: i32, pos: V3) -> bool {
    p.icon_where(id).is_some_and(|l| (l[0] - pos[0]).hypot(l[1] - pos[1]) < 0.5)
}

impl Icons {
    /// Gives the figure to the map, once per game session.
    pub fn prepare(&mut self, p: &Bridge, now: f64) {
        if self.style.is_some() || self.attempts >= ATTEMPTS || now < self.retry_at {
            return;
        }
        self.retry_at = now + RETRY;
        self.attempts += 1;
        let image = map_icon();
        let made = p.map_figure("bitvice_coin", image.w, &image.px).and_then(|f| Some((f, p.map_style("bitvice_rig", INDOOR, f)?)));
        match made {
            Some((figure, style)) => {
                p.log_line(&format!("map icon ready: figure {figure:08X}, style {style:08X}, on attempt {}", self.attempts));
                self.style = Some((style, p.text_key(t("Mining rig"))));
            }
            None if self.attempts == ATTEMPTS => p.log_line("the map did not accept the rig icon; the mod goes on without it"),
            None => {}
        }
    }

    /// Leaves on the map one icon per requested rig, and no other icon of the mod.
    pub fn sync(&mut self, p: &Bridge, now: f64, wanted: &[(usize, V3)]) {
        let Some((style, name)) = self.style else { return };
        let checks = now >= self.verify_at && self.vanished < VANISHED;
        if checks {
            self.verify_at = now + RECHECK;
        }
        for x in std::mem::take(&mut self.posted) {
            if !wanted.contains(&(x.rig, x.pos)) {
                self.leaving.push((x.id, x.pos));
            } else if !checks || ours(p, x.id, x.pos) {
                self.posted.push(x);
            } else {
                self.vanished += 1;
                if [1, VANISHED].contains(&self.vanished) {
                    p.log_line(&format!("the game removed the icon of rig {}, and the mod puts another: {} so far", x.rig + 1, self.vanished));
                }
            }
        }
        for (rig, pos) in wanted {
            if self.posted.iter().any(|x| x.rig == *rig) {
                continue;
            }
            let Some(id) = p.icon_new(style, *pos) else {
                p.log_once(0x800, "the game did not make a rig's icon");
                continue;
            };
            if let Some(n) = name {
                p.icon_name(id, n);
            }
            if p.first_time(0x810 + *rig as u64) {
                let [x, y, z] = *pos;
                p.log_line(&format!("icon of rig {} put on the map at {x:.1}, {y:.1}, {z:.1}; the game says {:?}", rig + 1, p.icon_where(id)));
            }
            // The game may give out again the number of one it removed by itself.
            self.leaving.retain(|s| s.0 != id);
            self.posted.push(Posted { rig: *rig, pos: *pos, id });
        }
    }

    /// The language changed: the ones already on the map get the new name.
    pub fn rename(&mut self, p: &Bridge) {
        let Some((_, name)) = &mut self.style else { return };
        *name = p.text_key(t("Mining rig"));
        if let Some(name) = *name {
            self.posted.iter().for_each(|x| p.icon_name(x.id, name));
        }
    }

    /// Every frame, tries to remove the ones left over.
    pub fn update(&mut self, p: &Bridge) {
        self.leaving.retain(|(id, pos)| ours(p, *id, *pos) && !p.icon_remove(*id));
    }

    pub fn remove_every(&mut self, p: &Bridge) {
        self.leaving.extend(self.posted.drain(..).map(|x| (x.id, x.pos)));
        self.update(p);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_style_is_the_one_of_indoor_icons() {
        assert_eq!(super::INDOOR, crate::bridge::joaat("blip_style_ambient_safehouse"));
    }
}
