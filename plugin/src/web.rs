//! The real prices, asked on a thread of their own: no frame of the game ever waits for the internet.
//!
//! What goes out is the ticker of each coin and the name of the mod, and nothing else. What comes back is only data:
//! `market::read` refuses whatever is not a list of believable prices.

use crate::bridge::Bridge;
use bitvice_core::market::{self, Feed, Market, BTC, COINS};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Seconds between one request and the next, and after one that failed.
const EACH: f64 = 300.0;
const AGAIN: f64 = 60.0;
/// The longest answer accepted. The real ones have some 8 KB.
const LARGEST: usize = 256 * 1024;
/// Milliseconds for each step of a request, and the time for the whole of it.
const STEP: i32 = 5_000;
const WHOLE: Duration = Duration::from_secs(10);

/// What gets the prices. It gives up as soon as it is told to stop.
pub type Download = fn(stop: &AtomicBool) -> Feed;

#[derive(Default)]
pub struct Web {
    /// Without it nothing goes online: that is how the tests run.
    pub download: Option<Download>,
    asked: Option<(Receiver<Feed>, Arc<AtomicBool>, Instant)>,
    due: f64,
    /// The last good answer: a save loaded later gets it too.
    last: Option<Feed>,
    failed: bool,
}

impl Web {
    /// Returns true when the prices change.
    pub fn tend(&mut self, p: &Bridge, now: f64, market: &mut Market) -> bool {
        let Some(download) = self.download else { return false };
        if !market.online {
            self.forget();
            self.due = now;
            return false;
        }
        if let Some((inbox, _, since)) = &self.asked {
            let feed = match inbox.try_recv() {
                Ok(feed) => feed,
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => Feed::default(),
            };
            let took = since.elapsed().as_secs_f64();
            self.asked = None;
            return self.arrived(p, now, market, feed, took);
        }
        // A save that has just been loaded, or a payment that did not go through and took the state back.
        if let (false, Some(feed)) = (market.live, &self.last) {
            market.receive(feed);
            return true;
        }
        if now >= self.due {
            let (outbox, inbox) = channel();
            let stop = Arc::new(AtomicBool::new(false));
            self.due = now + AGAIN;
            if start(Job { download, outbox, stop: stop.clone() }) {
                self.asked = Some((inbox, stop, Instant::now()));
            } else {
                p.log_once(0x500, "market: Windows did not give a thread; last prices kept");
            }
        }
        false
    }

    fn arrived(&mut self, p: &Bridge, now: f64, market: &mut Market, feed: Feed, took: f64) -> bool {
        let (n, was_live) = (feed.count(), market.live);
        if n == 0 {
            if !self.failed {
                p.log_line(&format!("market: offline, last prices kept ({took:.1} s)"));
            }
            (self.failed, self.last, self.due, market.live) = (true, None, now + AGAIN, false);
            return was_live;
        }
        market.receive(&feed);
        if !was_live {
            let q = &market.quotes[BTC];
            p.log_line(&format!("market: {n} coins from the internet in {took:.1} s; bitcoin at {:.0}, in the game {:.0}", q.real, q.price()));
        }
        (self.failed, self.last, self.due) = (false, Some(feed), now + if n == COINS { EACH } else { AGAIN });
        true
    }

    fn forget(&mut self) {
        if let Some((_, stop, _)) = self.asked.take() {
            stop.store(true, Relaxed);
        }
        (self.last, self.failed) = (None, false);
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        self.forget();
    }
}

// The thread --------------------------------------------------------------------------------------------------------------

struct Job {
    download: Download,
    outbox: Sender<Feed>,
    stop: Arc<AtomicBool>,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateThread(security: *const c_void, stack: usize, start: extern "system" fn(*mut c_void) -> u32, with: *mut c_void, flags: u32, id: *mut u32) -> *mut c_void;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn GetModuleHandleExW(flags: u32, name: *const c_void, module: *mut *mut c_void) -> i32;
    fn FreeLibraryAndExitThread(module: *mut c_void, code: u32) -> !;
}

/// The module this code is in, held so that it is not unloaded while a request is on its way.
fn hold() -> Option<*mut c_void> {
    const FROM_ADDRESS: u32 = 4;
    let mut module = null_mut();
    let held = unsafe { GetModuleHandleExW(FROM_ADDRESS, work as *const c_void, &mut module) } != 0;
    (held && !module.is_null()).then_some(module)
}

fn start(job: Job) -> bool {
    let Some(module) = hold() else { return false };
    let with = Box::into_raw(Box::new((job, module)));
    unsafe {
        let thread = CreateThread(null(), 0, work, with.cast(), 0, null_mut());
        if thread.is_null() {
            drop(Box::from_raw(with));
            // The module stays held: harmless, and nothing else can let go of it from here.
            return false;
        }
        CloseHandle(thread);
    }
    true
}

/// It leaves by the door that also lets go of the module: returning would run code that may no longer be there.
extern "system" fn work(with: *mut c_void) -> u32 {
    let (job, module) = *unsafe { Box::from_raw(with.cast::<(Job, *mut c_void)>()) };
    let feed = std::panic::catch_unwind(|| (job.download)(&job.stop)).unwrap_or_default();
    // Nobody may be listening anymore.
    let _ = job.outbox.send(feed);
    drop(job);
    unsafe { FreeLibraryAndExitThread(module, 0) }
}

// The requests ------------------------------------------------------------------------------------------------------------

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> *mut c_void;
    fn WinHttpSetTimeouts(handle: *mut c_void, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpConnect(session: *mut c_void, server: *const u16, port: u16, reserved: u32) -> *mut c_void;
    fn WinHttpOpenRequest(connection: *mut c_void, verb: *const u16, path: *const u16, version: *const u16, referrer: *const u16, types: *const *const u16, flags: u32) -> *mut c_void;
    fn WinHttpSendRequest(request: *mut c_void, headers: *const u16, headers_size: u32, optional: *const c_void, optional_size: u32, total: u32, context: usize) -> i32;
    fn WinHttpReceiveResponse(request: *mut c_void, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(request: *mut c_void, which: u32, name: *const u16, to: *mut c_void, size: *mut u32, index: *mut u32) -> i32;
    fn WinHttpReadData(request: *mut c_void, to: *mut c_void, size: u32, read_count: *mut u32) -> i32;
    fn WinHttpCloseHandle(handle: *mut c_void) -> i32;
}

/// A WinHTTP handle that closes itself.
struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void) -> Option<Self> {
        (!h.is_null()).then_some(Handle(h))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// One GET over HTTPS, with the certificate checked by Windows. The text of the answer, if it was a good one.
fn get(connection: &Handle, path: &str) -> Option<String> {
    const SECURE: u32 = 0x0080_0000;
    const STATUS_AS_NUMBER: u32 = 19 | 0x2000_0000;
    let since = Instant::now();
    unsafe {
        let request = Handle::new(WinHttpOpenRequest(connection.0, wide("GET").as_ptr(), wide(path).as_ptr(), null(), null(), null(), SECURE))?;
        if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(request.0, null_mut()) == 0 {
            return None;
        }
        let (mut status, mut size) = (0u32, 4u32);
        if WinHttpQueryHeaders(request.0, STATUS_AS_NUMBER, null(), (&raw mut status).cast(), &mut size, null_mut()) == 0 || status != 200 {
            return None;
        }
        let (mut answer, mut piece) = (Vec::new(), [0u8; 8192]);
        loop {
            let mut read_count = 0;
            if WinHttpReadData(request.0, piece.as_mut_ptr().cast(), piece.len() as u32, &mut read_count) == 0 || since.elapsed() > WHOLE {
                return None;
            }
            if read_count == 0 {
                return String::from_utf8(answer).ok();
            }
            answer.extend_from_slice(&piece[..read_count as usize]);
            if answer.len() > LARGEST {
                return None;
            }
        }
    }
}

/// The coins that answered.
pub fn download(stop: &AtomicBool) -> Feed {
    let mut feed = Feed::default();
    let Some((_session, connection)) = connect(market::HOST) else { return feed };
    let mut refusals = 0;
    for coin in 0..COINS {
        // Two in a row without an answer: there is no internet, and insisting would only take time.
        if refusals == 2 || stop.load(Relaxed) {
            break;
        }
        feed.prices[coin] = get(&connection, &market::path(coin)).and_then(|answer| market::read(coin, &answer));
        refusals = if feed.prices[coin].is_some() { 0 } else { refusals + 1 };
    }
    feed
}

/// The session has to outlive the connection.
fn connect(host: &str) -> Option<(Handle, Handle)> {
    const AUTOMATIC_PROXY: u32 = 4;
    const HTTPS: u16 = 443;
    unsafe {
        let session = Handle::new(WinHttpOpen(wide("BitVice").as_ptr(), AUTOMATIC_PROXY, null(), null(), 0))?;
        WinHttpSetTimeouts(session.0, STEP, STEP, STEP, STEP);
        let connection = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), HTTPS, 0))?;
        Some((session, connection))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the real internet: `cargo test -p bitvice --lib -- --ignored`.
    #[test]
    #[ignore = "goes online"]
    fn the_real_prices_arrive() {
        let since = Instant::now();
        let feed = download(&AtomicBool::new(false));
        println!("{} coins in {:.2} s", feed.count(), since.elapsed().as_secs_f64());
        for (coin, prices) in feed.prices.iter().enumerate() {
            println!("{}: {}", market::LIST[coin].ticker, prices.as_ref().unwrap().last().unwrap());
        }
        // A coin that does not exist, a host that does not exist and a wrong certificate give nothing.
        let nothing = |host: &str, path: &str| connect(host).is_none_or(|(_session, c)| get(&c, path).is_none());
        assert!(nothing(market::HOST, "/api/v3/klines?symbol=NOTHINGUSDT&interval=6h&limit=56"));
        assert!(nothing("no-such-host.invalid", "/") && nothing("wrong.host.badssl.com", "/"));
        // Told to stop, it asks for nothing.
        assert_eq!(download(&AtomicBool::new(true)).count(), 0);
    }
}
