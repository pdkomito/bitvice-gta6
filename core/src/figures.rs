//! The figures of the screens: the 3D photos of the cards and the rig (rendered for the mod), the icons, the coin and
//! the keys.

use crate::letter::{cap_height, Face, Align, Text};
use crate::canvas::{Color, Figure, Canvas, Paint};
use std::collections::HashMap;
use std::sync::OnceLock;

pub const ORANGE: Color = (247, 147, 26, 1.0);

/// A centered letter with this cap height.
fn letter(height_px: f32, face: Face, color: Color) -> Text {
    Text { size: height_px / cap_height(face), face, color, side: Align::Middle, gap: 0.0, outline: 0.0, edge: (0, 0, 0) }
}

/// The figures in core/assets/figures.bin (tools/free_art.py), by name.
pub fn figure(name: &str) -> &'static Figure {
    static FIGURES: OnceLock<HashMap<String, Figure>> = OnceLock::new();
    let f = FIGURES.get_or_init(|| {
        let d = crate::art::read_from("figures", include_bytes!("../assets/figures.bin"));
        let n = |p: usize, q: usize| d[p..p + q].iter().rev().fold(0usize, |v, b| v << 8 | *b as usize);
        let (mut map, mut p) = (HashMap::new(), 2);
        for _ in 0..n(0, 2) {
            let q = d[p] as usize;
            let name = String::from_utf8_lossy(&d[p + 1..p + 1 + q]).into_owned();
            p += 1 + q;
            let (w, h, size) = (n(p, 2), n(p + 2, 2), n(p + 4, 4));
            map.insert(name, Figure { w, h, px: open(&d[p + 8..p + 8 + size], w * h) });
            p += 8 + size;
        }
        map
    });
    f.get(name).unwrap_or_else(|| panic!("figure {name}"))
}

/// Unpacks the pixels stored in QOI format, without the header.
fn open(d: &[u8], how_many: usize) -> Vec<u8> {
    let mut px = Vec::with_capacity(how_many * 4);
    let (mut seen, mut c) = ([[0u8; 4]; 64], [0u8, 0, 0, 255]);
    let mut p = 0;
    while px.len() < how_many * 4 {
        let b = d[p];
        p += 1;
        let mut times = 1;
        match b {
            0xFE => {
                c[..3].copy_from_slice(&d[p..p + 3]);
                p += 3;
            }
            0xFF => {
                c.copy_from_slice(&d[p..p + 4]);
                p += 4;
            }
            _ => match b >> 6 {
                0 => c = seen[b as usize],
                1 => {
                    for (i, v) in c[..3].iter_mut().enumerate() {
                        *v = v.wrapping_add(b >> (4 - 2 * i) & 3).wrapping_sub(2);
                    }
                }
                2 => {
                    let (g, o) = ((b & 63).wrapping_sub(32), d[p]);
                    p += 1;
                    c[0] = c[0].wrapping_add(g).wrapping_sub(8).wrapping_add(o >> 4);
                    c[1] = c[1].wrapping_add(g);
                    c[2] = c[2].wrapping_add(g).wrapping_sub(8).wrapping_add(o & 15);
                }
                _ => times = (b & 63) as usize + 1,
            },
        }
        seen[(c[0] as usize * 3 + c[1] as usize * 5 + c[2] as usize * 7 + c[3] as usize * 11) % 64] = c;
        for _ in 0..times {
            px.extend(c);
        }
    }
    px
}

pub const CARDS: [&str; 4] = ["card0", "card1", "card2", "card3"];
pub const CARDS_ON_TILE: [&str; 4] = ["card0_tile", "card1_tile", "card2_tile", "card3_tile"];

/// The same figure without color and dimmed: a burned card.
pub fn dimmed(f: &Figure) -> Figure {
    let px = f.px.chunks(4).flat_map(|p| {
        let c = ((p[0] as f32 * 0.21 + p[1] as f32 * 0.72 + p[2] as f32 * 0.07) * 0.45) as u8;
        [c, c, c, p[3]]
    });
    Figure { w: f.w, h: f.h, px: px.collect() }
}

/// The bitcoin coin.
pub fn coin(t: &mut Canvas, cx: f32, cy: f32, r: f32) {
    t.circle(cx, cy, r, (205, 113, 12, 1.0));
    t.circle(cx, cy, r * 0.92, ORANGE);
    let height_px = r * 0.95;
    t.text("₿", cx, cy - height_px / 2.0, letter(height_px, Face::RobinStrong, (255, 255, 255, 1.0)));
}

const WHITE: Color = (255, 255, 255, 1.0);

/// The symbol of each coin of `market::LIST`, drawn for the mod: a disc in the color of the coin and a simple shape.
pub fn crypto(t: &mut Canvas, coin_number: usize, cx: f32, cy: f32, r: f32) {
    let at = |(x, y): (f32, f32)| (cx + x * r, cy + y * r);
    let mut disc = |edge: Color, inside: Color| {
        t.circle(cx, cy, r, edge);
        t.circle(cx, cy, r * 0.92, inside);
    };
    match coin_number {
        0 => coin(t, cx, cy, r),
        1 => {
            disc((62, 86, 190, 1.0), (98, 126, 234, 1.0));
            // A cut stone: the light side and the shadow one, above and below the waist.
            for (points, alpha) in [
                ([(0.0, -0.66), (0.40, 0.0), (0.0, 0.24)], 0.75),
                ([(0.0, -0.66), (-0.40, 0.0), (0.0, 0.24)], 1.0),
                ([(0.40, 0.12), (0.0, 0.68), (0.0, 0.36)], 0.75),
                ([(-0.40, 0.12), (0.0, 0.68), (0.0, 0.36)], 1.0),
            ] {
                t.polygon(&points.map(at), (255, 255, 255, alpha));
            }
        }
        2 => {
            disc((40, 34, 62, 1.0), (20, 16, 34, 1.0));
            // Three slanted bars; the middle one leans the other way.
            for (y, lean, color) in [(-0.36, 1.0, (25, 251, 155, 1.0)), (0.0, -1.0, (100, 160, 215, 1.0)), (0.36, 1.0, (153, 69, 255, 1.0))] {
                let bar = [(-0.50, 0.13), (-0.26, -0.13), (0.50, -0.13), (0.26, 0.13)];
                t.polygon(&bar.map(|(x, dy)| at((x * lean, y + dy))), color);
            }
        }
        3 => {
            disc((20, 26, 32, 1.0), (44, 54, 64, 1.0));
            for side in [-1.0, 1.0] {
                let arm = [(-0.52, 0.50), (-0.20, 0.20), (0.0, 0.12), (0.20, 0.20), (0.52, 0.50)];
                t.risk(&arm.map(|(x, y)| at((x, y * side))), r * 0.17, WHITE);
            }
        }
        4 => {
            disc((158, 128, 38, 1.0), (203, 169, 62, 1.0));
            let height_px = r * 0.95;
            t.text("Ð", cx, cy - height_px / 2.0, letter(height_px, Face::RobinStrong, WHITE));
        }
        5 => {
            disc((34, 66, 122, 1.0), (56, 101, 172, 1.0));
            let height_px = r * 0.95;
            t.text("Ł", cx, cy - height_px / 2.0, letter(height_px, Face::RobinStrong, WHITE));
        }
        _ => {
            disc((30, 104, 66, 1.0), (52, 158, 104, 1.0));
            for (points, alpha) in [
                (vec![(0.0, -0.68), (0.40, -0.08), (0.0, -0.22), (-0.40, -0.08)], 1.0),
                (vec![(-0.40, 0.06), (0.0, -0.08), (0.40, 0.06), (0.0, 0.20)], 0.75),
                (vec![(-0.36, 0.22), (0.0, 0.36), (0.36, 0.22), (0.0, 0.70)], 1.0),
            ] {
                t.polygon(&points.into_iter().map(at).collect::<Vec<_>>(), (255, 255, 255, alpha));
            }
        }
    }
}

struct Key {
    gray: Vec<u8>,
    alpha: Vec<u8>,
}

const SIDE: usize = 64;

fn keys() -> &'static HashMap<u8, Key> {
    static KEYS: OnceLock<HashMap<u8, Key>> = OnceLock::new();
    KEYS.get_or_init(|| {
        let d = crate::art::read_from("keys", include_bytes!("../assets/keys.bin"));
        let mut map = HashMap::new();
        let mut p = 2;
        for _ in 0..u16::from_le_bytes([d[0], d[1]]) {
            let (number, n) = (d[p], u16::from_le_bytes([d[p + 1], d[p + 2]]) as usize);
            p += 3;
            let mut data = Vec::with_capacity(SIDE * SIDE * 2);
            for pair in d[p..p + n].chunks(2) {
                data.extend(std::iter::repeat(pair[1]).take(pair[0] as usize));
            }
            p += n;
            let alpha = data.split_off(SIDE * SIDE);
            map.insert(number, Key { gray: data, alpha });
        }
        map
    })
}

pub fn has_key(number: u8) -> bool {
    keys().contains_key(&number)
}

/// A button to press: the player's key or the one on the pad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hint {
    Key(u8),
    /// "A", "B", "LB"... and, on a PlayStation pad, "cross", "circle", "square" and "triangle".
    Pad(&'static str),
}

/// The lines of a PlayStation button, in parts of the button and from its center.
fn shape(name: &str) -> &'static [&'static [(f32, f32)]] {
    match name {
        "cross" => &[&[(-0.19, -0.19), (0.19, 0.19)], &[(0.19, -0.19), (-0.19, 0.19)]],
        "square" => &[&[(-0.19, -0.19), (0.19, -0.19), (0.19, 0.19), (-0.19, 0.19), (-0.19, -0.19)]],
        "triangle" => &[&[(0.0, -0.26), (0.24, 0.15), (-0.24, 0.15), (0.0, -0.26)]],
        _ => &[],
    }
}
/// How thick those lines are.
const STROKE: f32 = 0.085;

/// Draws the button in a square and returns the width used. What cannot be pressed now is dimmed.
pub fn button(t: &mut Canvas, d: Hint, x: f32, y: f32, side: f32, can: bool) -> f32 {
    let brightness = if can { 1.0 } else { 103.0 / 249.0 };
    match d {
        Hint::Key(n) => {
            if let Some(k) = keys().get(&n) {
                t.paste(&k.gray, &k.alpha, SIDE, x, y, side, brightness);
            }
            side
        }
        Hint::Pad(name) => {
            let tone = (249.0 * brightness) as u8;
            let (dark, light) = ((17, 17, 17, 1.0), (tone, tone, tone, 1.0));
            // The light part takes 28 of 30, as in the game's frames; the dark outline stays outside.
            let d = side * 28.0 / 30.0;
            let shape = shape(name);
            let is_word = shape.is_empty() && name != "circle" && name.chars().count() > 1;
            let (w, h) = (d, if is_word { d * 0.72 } else { d });
            let (bx, by) = (x + (side - w) / 2.0, y + (side - h) / 2.0);
            t.rounded(bx - 1.5, by - 1.5, w + 3.0, h + 3.0, h / 2.0 + 1.5, dark);
            t.rounded(bx, by, w, h, h / 2.0, light);
            let at = |(px, py): (f32, f32)| (bx + w / 2.0 + px * d, by + h / 2.0 + py * d);
            if name == "circle" {
                let r = d * 0.25;
                let [cx, cy] = [bx + w / 2.0, by + h / 2.0];
                t.frame_box(cx - r, cy - r, 2.0 * r, 2.0 * r, r, d * STROKE, dark);
            }
            for line in shape {
                t.risk(&line.iter().copied().map(at).collect::<Vec<_>>(), d * STROKE, dark);
                // The corners are round, like the ends of the lines.
                line.iter().for_each(|p| t.circle(at(*p).0, at(*p).1, d * STROKE / 2.0, dark));
            }
            if name == "circle" || !shape.is_empty() {
                return side;
            }
            let height_px = h * if is_word { 0.46 } else { 0.5 };
            t.text(name, x + side / 2.0, y + (side - height_px) / 2.0, letter(height_px, Face::Heavy, dark));
            side
        }
    }
}

/// The app icon on the phone's home screen, round like the game's crypto app: 128 x 128.
pub fn app_icon() -> Canvas {
    let mut t = Canvas::new(128.0, 128.0, 1.0);
    t.circle(64.0, 64.0, 64.0, (214, 112, 10, 1.0));
    t.tone(3.0, 3.0, 122.0, 122.0, 61.0, &Paint::Across((255, 166, 46, 1.0), (238, 124, 14, 1.0)));
    t.text("₿", 64.0, 23.0, letter(82.0, Face::RobinStrong, (0, 0, 0, 1.0)));
    t
}

/// The rig icon on the minimap: the bitcoin coin in the stroke of the icons the game shows indoors, measured on its
/// figures. White with a black outline of 3.5 in 64, 52 tall and with no plate behind.
pub fn map_icon() -> Canvas {
    const BLACK: Color = (0, 0, 0, 1.0);
    let mut t = Canvas::new(128.0, 128.0, 1.0);
    t.circle(64.0, 64.0, 52.0, BLACK);
    t.circle(64.0, 64.0, 45.0, (255, 255, 255, 1.0));
    t.sign('₿', Face::RobinStrong, [65.0, 64.0], 70.0, 14.0, BLACK);
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_icon_has_the_stroke_of_the_games_icons() {
        let t = map_icon();
        let p = |x: usize, y: usize| <[u8; 4]>::try_from(&t.px[(y * 128 + x) * 4..][..4]).unwrap();
        // VISE fills what is missing with the corner pixel: it has to be empty.
        assert_eq!((t.w, t.h, p(0, 0)), (128, 128, [0; 4]));
        assert!(t.px.chunks(4).all(|c| c[0] == c[1] && c[1] == c[2]), "only black and white");
        let full = |x: usize, y: usize| p(x, y)[3] > 128;
        let (from, until) = ((0..128).find(|x| full(*x, 64)).unwrap(), (0..128).rfind(|x| full(*x, 64)).unwrap());
        assert_eq!((from, until), (12, 115), "52 of 64, centered");
        let outline = (12..64).take_while(|x| p(*x, 64)[0] < 128).count();
        assert_eq!(outline, 7, "3.5 of 64");
        // The black sign stays inside the coin, without touching the outline.
        let black = |x: usize, y: usize| full(x, y) && p(x, y)[0] < 128;
        let sign = (0..128usize).flat_map(|y| (0..128usize).map(move |x| (x, y)))
            .filter(|(x, y)| black(*x, *y) && (*x as f32 - 63.5).hypot(*y as f32 - 63.5) < 44.0).collect::<Vec<_>>();
        let distance = sign.iter().map(|(x, y)| (*x as f32 - 63.5).hypot(*y as f32 - 63.5)).fold(0.0, f32::max);
        assert!(sign.len() > 1000 && distance < 41.0, "{} points, up to {distance}", sign.len());
    }

    #[test]
    fn every_figure_opens_whole() {
        let others = ["rig", "rig_tile", "background", "back", "padlock", "buckme", "wallet", "price_buckme", "price_wallet", "goes_up", "goes_down", "owned", "done",
            "locked", "no_money", "arrow"];
        for n in CARDS.into_iter().chain(CARDS_ON_TILE).chain(others) {
            let f = figure(n);
            assert_eq!(f.px.len(), f.w * f.h * 4, "{n}");
            assert!(f.px.chunks(4).any(|p| p[3] > 240), "{n} is empty");
        }
        // The photo has a transparent background and the card almost fills the frame (the short one, in height),
        // without touching the edge.
        for n in CARDS {
            let f = figure(n);
            let has = |x: usize, y: usize| f.px[(y * f.w + x) * 4 + 3] > 40;
            let edge = (0..f.w).any(|x| has(x, 0) || has(x, f.h - 1)) || (0..f.h).any(|y| has(0, y) || has(f.w - 1, y));
            let wide = (0..f.w).filter(|x| (0..f.h).any(|y| has(*x, y))).count();
            let tall = (0..f.h).filter(|y| (0..f.w).any(|x| has(x, *y))).count();
            assert!(!edge && (wide * 10 > f.w * 6 || tall * 10 > f.h * 8), "{n}: edge {edge}, {wide}x{tall} of {}x{}", f.w, f.h);
        }
    }
}
