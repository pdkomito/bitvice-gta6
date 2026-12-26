//! The power of each district: how much a property can take, what it costs and how often it fails.

use crate::lang::n;

pub struct Grid {
    pub name: &'static str,
    /// How many watts a property draws before the breaker trips.
    pub limit: f64,
    /// How many times the normal price.
    pub price: f64,
    /// Outages per game day, and from how many to how many hours each one lasts.
    pub outages: f64,
    pub hours: (f64, f64),
    /// How many times the normal risk of a card burning.
    pub risk: f64,
}

pub static GOOD: Grid = Grid { name: n("good"), limit: 3_200.0, price: 1.25, outages: 0.1, hours: (1.0, 2.0), risk: 0.6 };
pub static AVERAGE: Grid = Grid { name: n("average"), limit: 2_000.0, price: 1.0, outages: 0.3, hours: (2.0, 4.0), risk: 1.0 };
pub static WEAK: Grid = Grid { name: n("weak"), limit: 1_200.0, price: 0.7, outages: 0.6, hours: (3.0, 6.0), risk: 1.6 };

/// The game's texts speak of mansions, luxury homes, gated communities or resorts in these places.
const RICH_AREAS: [&str; 14] = [
    "Capri", "Mount Hailes Club", "Tequesta Retreat", "Dalton Island", "Leaf Links", "Peacock Bay", "Peacock Estates", "Rialto Islands",
    "Starfish Island", "Tallaloko", "Tequesta", "Vespucci Island", "Vinewood Beach", "Washington Beach",
];
/// And here, of gangs, chop shops, trailers, neglect or swamp.
const POOR_AREAS: [&str; 19] = [
    "Ambrosia", "Balsero", "Bonanza", "Frogswater", "Gellhorn", "Grassrivers", "Hamlet", "La Perle", "Southside", "Millport",
    "Mount Kalaga National Park", "Gellhorn Raceway", "Port Gellhorn", "Buckskin Swamp", "Rockridge", "Salton", "Shoeless Keys",
    "Pelican Valley", "Watson Bay",
];

pub fn grid(district: &str) -> &'static Grid {
    if RICH_AREAS.contains(&district) {
        &GOOD
    } else if POOR_AREAS.contains(&district) {
        &WEAK
    } else {
        &AVERAGE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::districts::NAMES;

    #[test]
    fn every_listed_district_exists_and_is_in_only_one_list() {
        for b in RICH_AREAS.iter().chain(&POOR_AREAS) {
            assert!(NAMES.contains(b), "{b}");
            assert!(!(RICH_AREAS.contains(b) && POOR_AREAS.contains(b)), "{b}");
        }
        assert_eq!([grid("Starfish Island").name, grid("Crosstown").name, grid("Hamlet").name, grid("").name], ["good", "average", "weak", "average"]);
    }

    #[test]
    fn a_better_grid_holds_more_fails_less_and_costs_more() {
        for (a, b) in [(&GOOD, &AVERAGE), (&AVERAGE, &WEAK)] {
            assert!(a.limit > b.limit && a.price > b.price && a.outages < b.outages && a.hours.1 < b.hours.1 && a.risk < b.risk);
        }
    }
}
