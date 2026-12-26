//! The description of the electronics shops on the game's map says where there are graphics cards. There is no icon of
//! ours: the shop's own is used.

use crate::bridge::Bridge;
use bitvice_core::lang::{place, t};
use bitvice_core::menu::SHOPS;
use bitvice_core::tf;

/// The electronics shop descriptions. The game does not say which belongs to which shop: the sentence has to be true
/// in all of them.
const DESCRIPTIONS: [u32; 15] = [
    0xBEE1_7E6B, 0xBBE1_D446, 0x20AA_450A, 0x8DB2_6D1C, 0x434A_C227, 0x1D6D_30A7, 0xA335_4796, 0xA765_A508, 0x46F6_4CFB, 0x7A57_0A75,
    0x9337_54CF, 0xB1A7_725E, 0xA2D7_B0CE, 0x1D5F_CB8C, 0x6787_F6D3,
];
/// VISE accepts up to 255 bytes.
const FITS: usize = 255;

/// What is added to the description, from the longest to the shortest, in the player's language.
fn sentences() -> [String; 3] {
    let [a, b, c, d] = SHOPS.map(place);
    [
        tf!("Graphics cards and mining rigs at {a}, {b}, {c} and {d}.", a = a, b = b, c = c, d = d.trim_end_matches('.')),
        tf!("Graphics cards: {a}, {b}, {c}, {d}.", a = a, b = b, c = c, d = d.trim_end_matches('.')),
        t("Some electronics shops sell graphics cards.").into(),
    ]
}

/// The new text made from what the game returned, which may already be one of ours.
fn with_the_sentence(read_text: &str, sentences: &[String; 3]) -> Option<String> {
    let original = sentences.iter().fold(read_text, |r, s| r.split(s.as_str()).next().unwrap_or(r)).trim_end();
    let cleaned: String = original.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    sentences.iter().map(|f| format!("{cleaned} {f}")).find(|t| t.len() <= FITS && !cleaned.is_empty())
}

#[derive(Default)]
pub struct Map {
    swapped: [bool; DESCRIPTIONS.len()],
    turn: usize,
    next_at: f64,
}

impl Map {
    /// One description per frame; the whole round starts again every 5 s until the game has returned them all.
    pub fn tend(&mut self, p: &Bridge, now: f64) {
        if now < self.next_at || self.swapped.iter().all(|t| *t) {
            return;
        }
        let (i, key_hash) = (self.turn, DESCRIPTIONS[self.turn]);
        if !self.swapped[i] {
            if let Some(read_text) = p.game_text(key_hash) {
                match with_the_sentence(&read_text, &sentences()) {
                    Some(t) => {
                        self.swapped[i] = p.override_text(key_hash, &t);
                        p.log_once(0x600, &format!("map: the description \"{read_text}\" now has {} bytes", t.len()));
                    }
                    None => p.log_once(0x610 + i as u64, &format!("map: the description {key_hash:08X} does not fit with the sentence ({} bytes)", read_text.len())),
                }
            }
        }
        self.turn = (i + 1) % DESCRIPTIONS.len();
        if self.turn == 0 {
            self.next_at = now + 5.0;
            let n = self.swapped.iter().filter(|t| **t).count();
            p.log_once(0x620 + n as u64, &format!("map: {n} of {} electronics shop descriptions changed", DESCRIPTIONS.len()));
        }
    }

    /// Each text goes back to the game's own.
    pub fn release(&mut self, p: &Bridge) {
        for (swapped, key_hash) in self.swapped.iter_mut().zip(DESCRIPTIONS) {
            if std::mem::take(swapped) {
                p.restore_text(key_hash);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sentence_is_added_once_and_always_fits() {
        let sentences = sentences();
        let with_the_sentence = |s: &str| super::with_the_sentence(s, &sentences);
        let original = "Electronics store. Sells headphones, earphones, and phone cases.";
        let new = with_the_sentence(original).unwrap();
        assert!(new.starts_with(original) && new.ends_with("ACPC and Simply Sound."), "{new}");
        assert_eq!(with_the_sentence(&new).as_deref(), Some(new.as_str()), "the changed text does not get the sentence again");
        let long = "л".repeat(85);
        let new = with_the_sentence(&long).unwrap();
        assert!(new.ends_with(&sentences[1]) && new.len() <= FITS, "{new}");
        assert_eq!(with_the_sentence(&new), Some(new.clone()));
        assert!(with_the_sentence(&"л".repeat(100)).unwrap().ends_with(&sentences[2]));
        assert_eq!(with_the_sentence(&"л".repeat(120)), None);
        assert_eq!(with_the_sentence(""), None);
        assert!(!with_the_sentence("a\nline").unwrap().contains('\n'), "VISE refuses control characters");
    }
}
