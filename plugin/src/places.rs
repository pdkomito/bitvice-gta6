//! Where a rig can be: garage, apartment or house. The game says which it is by the name of the interior. The homes
//! the player buys also count by their place on the map, whatever the name of the room.

use crate::prompts::distance;
use crate::homes::{APARTMENTS, HOUSES, GARAGES};
use crate::bridge::{Bridge, V3};
use bitvice_core::economy::PROPERTIES;

/// Meters up to which an interior still belongs to the home. In the large ones, doors and rooms are far from the point
/// of the home: 41 m at Watson Lake House, 67 at the Star Island one and 83 at the Leaf Links one.
const HOUSE: f32 = 25.0;
const MANSION: f32 = 90.0;
const PURCHASABLE: [(&str, V3, f32); 14] = [
    ("10th Ave Apartment", [-1001.5, 1070.5, 6.1], HOUSE),
    ("9th Ave House", [-778.7, 1470.7, 4.0], HOUSE),
    ("Belville House", [-1444.0, 2986.4, 15.2], HOUSE),
    ("Lake Bonner House", [-15.9, 3507.9, 3.7], HOUSE),
    ("Salton House", [-1355.2, -727.7, 3.6], HOUSE),
    ("Hamlet Cottage", [-2668.8, -3226.7, 6.7], HOUSE),
    ("Lake Tallaloko Cabin", [-1958.5, 7047.4, 44.8], HOUSE),
    ("Watson Lake House", [-4578.9, -2939.8, 6.3], 45.0),
    ("Kelly County House", [-2585.3, 4244.0, 23.2], HOUSE),
    ("Southside House", [-1874.5, -2074.7, 5.8], HOUSE),
    // Mansions.
    ("Capri", [-6661.0, -263.7, 5.7], MANSION),
    ("Star Island", [595.1, 378.9, 4.8], MANSION),
    ("Leaf Links", [537.4, 2288.2, 4.3], MANSION),
    ("Vespucci", [497.0, 1214.0, 2.9], MANSION),
];

/// An interior the game has loaded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interior {
    pub name: u64,
    pub pos: V3,
}

impl Interior {
    pub fn read_from(p: &Bridge, interior: i32) -> Option<Self> {
        if interior == 0 {
            return None;
        }
        p.interior_record(interior).map(|(name, pos)| Interior { name, pos })
    }

    /// The number of the property in `PROPERTIES`, which is what goes into the save; 0 where a rig cannot be.
    pub fn property(&self) -> u8 {
        self.of_player().and_then(|n| PROPERTIES.iter().position(|i| i.eq_ignore_ascii_case(n))).unwrap_or(0) as u8
    }

    /// Which garage or home it is; empty where a rig cannot be.
    pub fn of_player(&self) -> Option<&'static str> {
        for (names, which) in [(&GARAGES[..], "garage"), (&APARTMENTS, "apartment"), (&HOUSES, "house")] {
            if names.contains(&self.name) {
                return Some(which);
            }
        }
        PURCHASABLE.iter().find(|(_, pos, radius)| distance(*pos, self.pos) <= *radius).map(|(name, ..)| *name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shops::Shops;

    #[test]
    fn homes_by_name_bought_houses_by_place_and_never_shops() {
        let e = |name, pos| Interior { name, pos }.of_player();
        assert_eq!(e(0x6F88_FAD2_9161_0126, [0.0; 3]), Some("garage"));
        // An apartment version 0.2.2 refused: nm16_apt_1_gfa_bespoke.
        assert_eq!(e(0x790A_C523_0AD6_F1F3, [-475.0, 1232.1, 11.1]), Some("apartment"));
        for (i, list) in [&GARAGES[..], &APARTMENTS, &HOUSES].into_iter().enumerate() {
            assert!(list.iter().all(|n| e(*n, [0.0; 3]) == Some(["garage", "apartment", "house"][i])), "name in two lists");
        }
        assert_eq!(e(1, [-778.7, 1470.7 + 24.0, 4.0]), Some("9th Ave House"));
        assert_eq!(e(1, [-778.7, 1470.7 + 26.0, 4.0]), None);
        assert_eq!(e(1, [595.1, 378.9 - 89.0, 4.8]), Some("Star Island"));
        assert_eq!(e(1, [595.1, 378.9 - 91.0, 4.8]), None);
        assert_eq!(e(1, [537.4, 2288.2 + 83.0, 4.3]), Some("Leaf Links"));
        assert_eq!(e(1, [-4578.9 + 41.0, -2939.8, 6.3]), Some("Watson Lake House"));
        assert_eq!(e(1, [-4578.9 + 46.0, -2939.8, 6.3]), None);
        // Every property that counts has a number, and the number leads to the right name.
        for (name, pos, _) in PURCHASABLE {
            assert_eq!(PROPERTIES[Interior { name: 1, pos }.property() as usize], name);
        }
        let n = [GARAGES[0], APARTMENTS[0], HOUSES[0], 1].map(|name| Interior { name, pos: [0.0; 3] }.property());
        assert_eq!(n, [1, 2, 3, 0]);
        // Next to the apartment, in an interior that is not a home.
        assert_eq!(e(1, [-469.54, 1244.19, 7.09]), None);
        for s in Shops::default().0 {
            assert_eq!(e(1, s.origin), None, "{:?} is too close to a home", s.origin);
        }
    }
}
