//! Bitcoin mining for GTA VI: a VISE plugin.

pub mod prompts;
pub mod pocket;
pub mod phone;
pub mod controls;
pub mod typing;
pub mod thread;
pub mod web;
pub mod icons;
pub mod window;
pub mod game;
pub mod shops;
pub mod places;
pub mod map;
pub mod homes;
pub mod props;
pub mod bridge;
pub mod keys;
pub mod language;
pub mod screen;
pub mod glass;
pub mod gesture;

use game::Mod;
use bridge::{Handle, PluginInfo, Host, Bridge, View};
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;

static MOD: Mutex<Option<(Mod, Handle)>> = Mutex::new(None);

const VERSION: &str = env!("CARGO_PKG_VERSION");

extern "C" fn tick(_: *mut c_void, dt: f64) {
    // A call from inside another does not wait: that frame is already being taken care of.
    let Ok(mut keeps) = MOD.try_lock() else { return };
    let Some((m, _)) = keeps.as_mut() else { return };
    if let Err(error) = catch_unwind(AssertUnwindSafe(|| m.update(dt))) {
        let text = error.downcast_ref::<String>().cloned().or_else(|| error.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
        m.bridge().log_line(&format!("error, the mod was turned off: {text}"));
        // The game goes on without the mod. What it held is released.
        let _ = catch_unwind(AssertUnwindSafe(|| m.shut_down(true)));
        *keeps = None;
    }
}

/// # Safety
/// Called by VISE with its table and descriptor.
#[no_mangle]
pub unsafe extern "C" fn vise_plugin_init(h: *const Host, f: *mut PluginInfo) -> i32 {
    const ARGUMENT: i32 = 1;
    const OTHER_VERSION: i32 = 2;
    if h.is_null() || f.is_null() {
        return ARGUMENT;
    }
    if (*h).largest != 1 || ((*h).size as usize) < std::mem::size_of::<Host>() {
        return OTHER_VERSION;
    }
    let mut handle = Handle::default();
    let r = ((*h).register_tick)((*h).ctx, tick, std::ptr::null_mut(), &mut handle);
    if r != 0 {
        return r;
    }
    *f = PluginInfo {
        size: std::mem::size_of::<PluginInfo>() as u32,
        largest: 1,
        smallest: 1,
        name: View::from("bitvice"),
        version: View::from(VERSION),
        author: View::from("pdkomito"),
    };
    let p = Bridge::new(h, window::ACTUAL);
    p.log_line(&format!("version {VERSION} loaded; VISE {}.{}", (*h).largest, (*h).smallest));
    // Next to the executable, like every VISE plugin.
    let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("plugins").join("bitvice")));
    let found = beside.map(|a| bitvice_core::art::look_in(&a)).unwrap_or_default();
    if !found.is_empty() {
        p.log_line(&format!("art from the folder plugins/bitvice: {}", found.join(", ")));
    }
    let mut m = Mod::new(p);
    m.web.download = Some(web::download);
    if !m.work_apart() {
        m.bridge().log_line("Windows did not give a thread: the keys and the pad are read in the frame");
    }
    if let Ok(mut keeps) = MOD.lock() {
        *keeps = Some((m, handle));
    }
    0
}

/// # Safety
/// Called by VISE on exit.
#[no_mangle]
pub unsafe extern "C" fn vise_plugin_shutdown(h: *const Host) {
    let Ok(mut keeps) = MOD.lock() else { return };
    if let Some((mut m, handle)) = keeps.take() {
        if !h.is_null() {
            ((*h).unregister_tick)((*h).ctx, handle);
        }
        m.shut_down(false);
    }
}
