//! The coins and their prices. The game's price follows the real one with its moves made five times larger: what is
//! multiplied is the distance from the average of the last seven days, so the price always comes back to the real one.
//! Adding up multiplied moves would lose it for good: in a month of real data, bitcoin ended at a quarter of its price.
//!
//! Nothing here touches the internet: `path` says what to ask and `read` understands the answer; the plugin asks.

pub const COINS: usize = 7;
pub const BTC: usize = 0;

pub struct Coin {
    pub name: &'static str,
    pub ticker: &'static str,
    /// Around the real price when this version came out: what counts until the first answer from the internet.
    pub base: f64,
    /// What each closed block pays, in hundred-millionths of the coin. The ones with 0 are not mined, as in real life.
    pub block: u64,
}

pub const LIST: [Coin; COINS] = [
    Coin { name: "Bitcoin", ticker: "BTC", base: 49_000.0, block: 250_000 },
    Coin { name: "Ethereum", ticker: "ETH", base: 1_600.0, block: 0 },
    Coin { name: "Solana", ticker: "SOL", base: 60.0, block: 0 },
    Coin { name: "XRP", ticker: "XRP", base: 0.8, block: 0 },
    Coin { name: "Dogecoin", ticker: "DOGE", base: 0.05, block: 250_000_000_000 },
    Coin { name: "Litecoin", ticker: "LTC", base: 42.0, block: 300_000_000 },
    Coin { name: "Ethereum Classic", ticker: "ETC", base: 4.9, block: 2_500_000_000 },
];

/// The coins a rig can mine, as numbers in the list.
pub fn mined() -> impl Iterator<Item = usize> {
    (0..COINS).filter(|c| LIST[*c].block > 0)
}

/// How many times larger the moves are in the game.
const TIMES: i32 = 5;
/// The game's price never goes below half of the real one, nor above twice it.
const LIMIT: f64 = 2.0;
/// One real price every six hours: a week of them makes the average, and it is what the chart shows.
pub const WEEK: usize = 28;
const HOURS: u32 = 6;
const DAY: usize = 24 / HOURS as usize;
/// The prices to ask for: a week to show, and the one before it for the averages.
const ASKED: usize = 2 * WEEK;
/// The hardest day to mine a coin takes this many times the work of an ordinary one, and the easiest, as many times less.
pub const HARDEST: f64 = 1.25;
/// The most the graphics cards go up or down with the market, in percent.
const CARDS_LIMIT: f64 = 20.0;

/// The real price with its distance from the average multiplied.
fn amplified(real: f64, average: f64) -> f64 {
    (average * (real / average).powi(TIMES)).clamp(real / LIMIT, real * LIMIT)
}

/// The average that treats going up and going down alike.
fn average(prices: &[f64]) -> f64 {
    (prices.iter().map(|p| p.ln()).sum::<f64>() / prices.len() as f64).exp()
}

/// A draw from almost a normal curve, of width 1: the sum of three even ones.
fn normal(chance: &mut impl FnMut() -> f64) -> f64 {
    (chance() + chance() + chance() - 1.5) * 2.0
}

#[derive(Clone, Debug, PartialEq)]
pub struct Quote {
    /// The last real price known, and the average of the seven days before it.
    pub real: f64,
    pub average: f64,
    /// The game's own small move on top of the real one, as a logarithm: it always fades.
    pub sway: f64,
    /// The game's prices of the last week, one every six hours; the last is the newest.
    pub past: Vec<f64>,
    /// How hard the coin is to mine today: 1 is an ordinary day.
    pub difficulty: f64,
}

impl Quote {
    fn new(coin: &Coin) -> Self {
        Quote { real: coin.base, average: coin.base, sway: 0.0, past: Vec::new(), difficulty: 1.0 }
    }

    pub fn price(&self) -> f64 {
        amplified(self.real, self.average) * self.sway.exp()
    }

    /// The price of a day ago, or the oldest one there is.
    pub fn yesterday(&self) -> f64 {
        let n = self.past.len();
        if n == 0 { self.price() } else { self.past[n.saturating_sub(1 + DAY)] }
    }

    /// How much it moved in one day, as a fraction.
    pub fn change(&self) -> f64 {
        self.price() / self.yesterday() - 1.0
    }

    /// Takes the real prices, the oldest first.
    fn take(&mut self, prices: &[f64]) {
        let at = |i: usize| (prices[i], average(&prices[i - WEEK..i]));
        self.past = (WEEK..prices.len()).map(at).map(|(real, average)| amplified(real, average)).collect();
        self.past.drain(..self.past.len().saturating_sub(WEEK));
        (self.real, self.average) = at(prices.len() - 1);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Market {
    pub quotes: [Quote; COINS],
    /// The player lets the mod read the prices on the internet.
    pub online: bool,
    /// The real prices are recent. It does not go into the save.
    pub live: bool,
    /// Game hours since the last price of the chart, when it is the game that makes it.
    hours: u32,
}

impl Default for Market {
    fn default() -> Self {
        Market { quotes: LIST.each_ref().map(Quote::new), online: true, live: false, hours: 0 }
    }
}

impl Market {
    /// One game hour goes by. With live prices the game only trembles around them, less than the fees of buying and
    /// selling; without them it walks on its own around the last real price, and draws its own chart.
    pub fn hour(&mut self, mut chance: impl FnMut() -> f64) {
        let (stays, shake) = if self.live { (0.9, 0.0035) } else { (0.98, 0.012) };
        self.hours = if self.live { 0 } else { self.hours + 1 };
        for q in &mut self.quotes {
            q.sway = q.sway * stays + normal(&mut chance) * shake;
            if self.hours == HOURS {
                q.past.push(q.price());
                q.past.drain(..q.past.len().saturating_sub(WEEK));
            }
        }
        self.hours %= HOURS;
    }

    /// One game day goes by, and each coin gets easier or harder to mine: the one that pays the most today may not be
    /// the one of tomorrow.
    pub fn day(&mut self, mut chance: impl FnMut() -> f64) {
        for c in mined() {
            let q = &mut self.quotes[c];
            let next = q.difficulty.ln() * 0.6 + normal(&mut chance) * 0.12;
            q.difficulty = next.exp().clamp(1.0 / HARDEST, HARDEST);
        }
    }

    /// How much more, or less, a graphics card costs today, in percent: when mining pays well everyone wants one. Only
    /// the real market counts, not the game's own tremble: the shop does not change its prices every hour.
    pub fn cards(&self) -> i64 {
        let above = |c: usize| (amplified(self.quotes[c].real, self.quotes[c].average) / self.quotes[c].average).ln();
        let heat = mined().map(above).sum::<f64>() / mined().count() as f64;
        (((heat / 2.0).exp() - 1.0) * 100.0).clamp(-CARDS_LIMIT, CARDS_LIMIT).round() as i64
    }

    /// The real prices arrived.
    pub fn receive(&mut self, feed: &Feed) {
        for (q, prices) in self.quotes.iter_mut().zip(&feed.prices) {
            if let Some(prices) = prices {
                q.take(prices);
            }
        }
        self.live = true;
    }
}

/// What the internet answered: the real prices of each coin, the oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feed {
    pub prices: [Option<Vec<f64>>; COINS],
}

impl Feed {
    pub fn count(&self) -> usize {
        self.prices.iter().flatten().count()
    }
}

/// Binance's public market data: open to anyone, without an account, for uses that make no money.
pub const HOST: &str = "data-api.binance.vision";

/// Only the coin goes in the request: nothing about the player or the game.
pub fn path(coin: usize) -> String {
    format!("/api/v3/klines?symbol={}USDT&interval={HOURS}h&limit={ASKED}", LIST[coin].ticker)
}

/// The closing prices, the oldest first. Whatever is cut, strange or out of proportion is refused whole.
pub fn read(coin: usize, answer: &str) -> Option<Vec<f64>> {
    let text: String = answer.chars().filter(|c| !c.is_whitespace()).collect();
    let lines = text.strip_prefix("[[")?.strip_suffix("]]")?;
    // The closing price is the fifth value of each line.
    let price = |line: &str| line.split(',').nth(4)?.trim_matches('"').parse::<f64>().ok();
    let mut prices = lines.split("],[").map(price).collect::<Option<Vec<f64>>>()?;
    prices.drain(..prices.len().saturating_sub(ASKED));
    let base = LIST[coin].base;
    let sane = prices.iter().all(|p| (base / 1000.0..base * 1000.0).contains(p)) && prices.windows(2).all(|p| (0.2..5.0).contains(&(p[1] / p[0])));
    (sane && prices.len() > WEEK + DAY).then_some(prices)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luck(mut seed: u64) -> impl FnMut() -> f64 {
        move || {
            seed ^= seed >> 12;
            seed ^= seed << 25;
            seed ^= seed >> 27;
            (seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// Forty days that move like the real bitcoin did in the end of 2026: some 2% in an ordinary day.
    fn month() -> Vec<f64> {
        let (mut chance, mut price) = (luck(2026), 60_000.0f64);
        (0..160).map(|_| {
            price *= ((chance() + chance() + chance() - 1.5) * 2.0 * 0.013 - 0.001).exp();
            price
        }).collect()
    }

    fn candles(prices: &[f64]) -> String {
        let lines: Vec<String> = prices.iter().enumerate().map(|(i, p)| format!("[{i},\"1.0\",\"1.0\",\"1.0\",\"{p}\",\"5.5\",{i},\"0\",1,\"0\",\"0\",\"0\"]")).collect();
        format!("[{}]", lines.join(","))
    }

    #[test]
    fn a_real_move_of_one_percent_becomes_five() {
        let mut q = Quote::new(&LIST[BTC]);
        q.take(&[vec![50_000.0; 40], vec![50_500.0]].concat());
        assert!((q.price() / 50_000.0 - 1.051).abs() < 0.001, "{}", q.price());
        assert!((q.change() - 0.051).abs() < 0.001, "{}", q.change());
        q.take(&[vec![50_000.0; 40], vec![49_500.0]].concat());
        assert!((q.change() + 0.049).abs() < 0.001, "{}", q.change());
    }

    #[test]
    fn the_price_never_leaves_half_to_twice_the_real_one() {
        for (now, wanted) in [(30_000.0, 15_000.0), (90_000.0, 180_000.0)] {
            let mut q = Quote::new(&LIST[BTC]);
            q.take(&[vec![50_000.0; 40], vec![now]].concat());
            assert_eq!(q.price(), wanted);
        }
    }

    #[test]
    fn a_month_of_prices_moves_more_and_does_not_get_lost() {
        let real = month();
        let (mut q, mut days, mut last) = (Quote::new(&LIST[BTC]), Vec::new(), 0.0);
        for until in WEEK + DAY + 1..=real.len() {
            q.take(&real[..until]);
            days.push(q.change().abs());
            last = q.price() / real[until - 1];
            assert_eq!(*q.past.last().unwrap(), q.price(), "the chart ends at the price");
        }
        days.sort_by(f64::total_cmp);
        let middle = days[days.len() / 2];
        assert!((0.05..0.2).contains(&middle), "an ordinary day moves {middle}");
        assert!((0.7..1.4).contains(&last), "it ended at {last} of the real price");
    }

    #[test]
    fn the_last_two_weeks_come_out_of_the_answer() {
        let real = month();
        let expected = &real[real.len() - ASKED..];
        assert_eq!(read(BTC, &candles(&real)).as_deref(), Some(expected));
        // With spaces and line breaks too.
        assert!(read(BTC, &candles(&real).replace(',', ",\n ")).is_some());
        assert_eq!(path(4), "/api/v3/klines?symbol=DOGEUSDT&interval=6h&limit=56");
    }

    #[test]
    fn a_cut_strange_or_absurd_answer_is_refused() {
        let good = vec![50_000.0; ASKED];
        let whole = candles(&good);
        assert!(read(BTC, &whole).is_some());
        for n in 0..whole.len() {
            assert!(read(BTC, &whole[..n]).is_none(), "cut at {n}");
        }
        for p in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e12, 5_000.0, 400_000.0] {
            assert!(read(BTC, &candles(&[good.clone(), vec![p]].concat())).is_none(), "took {p}");
        }
        assert!(read(BTC, &candles(&good[..WEEK])).is_none(), "too few to have an average");
        for text in ["", "[]", "[[]]", "null", "{\"code\":-1121,\"msg\":\"Invalid symbol.\"}", "<html>[[1,2,3,4,5]]</html>", "[[1,2,3,4,\"x\"]]"] {
            assert!(read(BTC, text).is_none(), "{text}");
        }
    }

    #[test]
    fn losing_the_internet_does_not_make_the_price_jump() {
        let mut m = Market::default();
        let mut feed = Feed::default();
        feed.prices[BTC] = Some(month());
        m.receive(&feed);
        // The one without an answer keeps what it had.
        assert_eq!((feed.count(), m.quotes[1].real), (1, LIST[1].base));
        let mut chance = luck(9);
        let mut before = m.quotes[BTC].price();
        let mut check = |m: &mut Market, hours: usize, most: f64| for _ in 0..hours {
            m.hour(&mut chance);
            let now = m.quotes[BTC].price();
            assert!((now / before - 1.0).abs() < most, "from {before} to {now}");
            before = now;
        };
        check(&mut m, 200, 0.02);
        m.live = false;
        check(&mut m, 2_000, 0.045);
        m.receive(&feed);
        check(&mut m, 200, 0.045);
        let q = &m.quotes[BTC];
        assert!((q.price() / amplified(q.real, q.average) - 1.0).abs() < 0.05, "it is back at the live price");
    }

    /// Whoever sleeps to sell a little higher pays more in fees than the tremble gives.
    #[test]
    fn with_live_prices_sleeping_and_selling_is_no_money_machine() {
        let mut m = Market { live: true, ..Default::default() };
        let mut chance = luck(77);
        let middle = m.quotes[BTC].price();
        let (mut money, mut coins, mut trades) = (1.0, 0.0, 0);
        for _ in 0..24 * 365 {
            m.hour(&mut chance);
            let p = m.quotes[BTC].price() / middle;
            if coins == 0.0 && p < 0.99 {
                (coins, money, trades) = (money * 0.99 / p, 0.0, trades + 1);
            } else if coins > 0.0 && p > 1.01 {
                (money, coins) = (coins * p * 0.99, 0.0);
            }
        }
        let end = money + coins * 0.99;
        assert!(trades > 10 && end < 1.5, "{trades} trades in a game year made {end}");
    }

    #[test]
    fn four_coins_are_mined_and_their_blocks_are_worth_about_the_same() {
        assert_eq!(mined().map(|c| LIST[c].ticker).collect::<Vec<_>>(), ["BTC", "DOGE", "LTC", "ETC"]);
        for c in mined() {
            let worth = LIST[c].block as f64 / 1e8 * LIST[c].base;
            assert!((115.0..135.0).contains(&worth), "{}: {worth}", LIST[c].name);
        }
    }

    #[test]
    fn the_difficulty_wanders_inside_its_limits_and_the_best_coin_changes() {
        let (mut m, mut chance) = (Market::default(), luck(31));
        let (mut sum, mut changes, mut best) = (0.0, 0, 0);
        for _ in 0..5_000 {
            m.day(&mut chance);
            assert!(m.quotes.iter().all(|q| (0.8..=1.25).contains(&q.difficulty)));
            assert!([1, 2, 3].iter().all(|c| m.quotes[*c].difficulty == 1.0), "nobody mines these");
            sum += m.quotes[BTC].difficulty.ln();
            let easiest = mined().min_by(|a, b| m.quotes[*a].difficulty.total_cmp(&m.quotes[*b].difficulty)).unwrap();
            changes += (easiest != best) as usize;
            best = easiest;
        }
        assert!((sum / 5_000.0).abs() < 0.02, "on average it is an ordinary day: {}", sum / 5_000.0);
        assert!((1_500..3_500).contains(&changes), "the easiest changed {changes} times");
    }

    #[test]
    fn cards_follow_the_real_market_up_to_a_fifth() {
        let mut m = Market::default();
        assert_eq!(m.cards(), 0);
        // The game's own tremble does not reach the shop.
        let mut chance = luck(3);
        (0..500).for_each(|_| m.hour(&mut chance));
        assert_eq!(m.cards(), 0);
        // Everything 3% above the average of the week is 16% above in the game, and half of that at the shop.
        for (times, percent) in [(1.03, 8), (0.97, -7), (1.2, 20), (0.8, -20)] {
            m.quotes.iter_mut().for_each(|q| q.real = q.average * times);
            assert_eq!(m.cards(), percent, "with the market at {times}");
        }
        // The ones nobody mines do not count.
        let mut m = Market::default();
        m.quotes[1].real *= 1.5;
        assert_eq!(m.cards(), 0);
    }

    #[test]
    fn without_internet_the_game_draws_its_own_chart() {
        let mut m = Market::default();
        let mut chance = luck(5);
        let mut largest: f64 = 0.0;
        for _ in 0..24 * 30 {
            m.hour(&mut chance);
            largest = m.quotes.iter().map(|q| q.change().abs()).fold(largest, f64::max);
        }
        assert!(m.quotes.iter().all(|q| q.past.len() == WEEK));
        assert!((0.05..0.5).contains(&largest), "the biggest change in one day: {largest}");
        // With live prices the chart is the real one: the game does not add to it.
        m.live = true;
        let before = m.quotes[2].past.clone();
        (0..50).for_each(|_| m.hour(&mut chance));
        assert_eq!(m.quotes[2].past, before);
    }
}
