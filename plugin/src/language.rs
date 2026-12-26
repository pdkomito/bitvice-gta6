//! Follows the language the game is set to, and asks the game for the names of its own places in it.

use crate::bridge::Bridge;
use bitvice_core::districts;
use bitvice_core::lang::{detect, Lang, Locale};
use bitvice_core::menu::{SHOPS, SHOP_KEYS};
use std::collections::HashMap;
use std::sync::Arc;

/// Seconds between looks at the language: the player can change it in the middle of the game.
const EACH: f64 = 3.0;
/// After this many looks without an answer, the mod goes on in English.
const ATTEMPTS: u32 = 5;
const PLACES: usize = districts::NAMES.len() + SHOPS.len();

#[derive(Default)]
pub struct Language {
    pub locale: Arc<Locale>,
    found: Option<Lang>,
    look_at: f64,
    attempts: u32,
    /// How many places were already asked about, one per frame.
    asked: usize,
    places: HashMap<&'static str, String>,
}

impl Language {
    /// Every frame. True when the texts on the screen have to change.
    pub fn tend(&mut self, p: &Bridge, now: f64) -> bool {
        if now >= self.look_at {
            self.look_at = now + EACH;
            self.attempts += 1;
            match detect(|key| p.game_text(key)) {
                Some(lang) if self.found != Some(lang) => {
                    p.log_line(&format!("language: {} (number {:08X} in the game)", lang.code(), p.language_number()));
                    self.found = Some(lang);
                    self.places.clear();
                    self.asked = if lang == Lang::English { PLACES } else { 0 };
                    self.locale = Arc::new(Locale { lang, ..Default::default() });
                    return true;
                }
                None if self.attempts == ATTEMPTS && self.found.is_none() => {
                    p.log_line(&format!("language: not recognized (number {:08X} in the game); the mod stays in English", p.language_number()));
                }
                _ => {}
            }
        }
        if self.found.is_none() || self.asked == PLACES {
            return false;
        }
        let i = self.asked;
        let (name, key) = match i.checked_sub(districts::NAMES.len()) {
            None => (districts::NAMES[i], districts::KEYS[i]),
            Some(i) => (SHOPS[i], SHOP_KEYS[i]),
        };
        // A name with formatting marks is not one to show.
        if let Some(text) = p.game_text(key).filter(|t| !t.contains(['~', '<', '\n'])) {
            self.places.insert(name, text);
        }
        self.asked += 1;
        if self.asked < PLACES {
            return false;
        }
        p.log_once(0x700, &format!("language: {} of {PLACES} places have a name from the game", self.places.len()));
        self.locale = Arc::new(Locale { lang: self.locale.lang, places: std::mem::take(&mut self.places) });
        true
    }

    /// The names are all here, or will not come.
    pub fn settled(&self) -> bool {
        if self.found.is_some() { self.asked == PLACES } else { self.attempts >= ATTEMPTS }
    }
}
