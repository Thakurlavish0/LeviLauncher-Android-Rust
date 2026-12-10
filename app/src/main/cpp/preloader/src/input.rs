//! Touch, keyboard, and mouse input listener dispatch.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, Once};

pub type TouchCallback = extern "C" fn(i32, i32, f32, f32, *mut c_void) -> bool;
pub type KeyCallback = extern "C" fn(i32, u32, bool, *mut c_void) -> bool;
pub type MouseCallback = extern "C" fn(i32, bool, *mut c_void) -> bool;

struct Listener<F> {
    id: u64,
    cb: F,
    user_data: usize,
}

struct InputState {
    touch: Vec<Listener<TouchCallback>>,
    key: Vec<Listener<KeyCallback>>,
    mouse: Vec<Listener<MouseCallback>>,
}

static INPUT_ONCE: Once = Once::new();
static mut INPUT: Option<Mutex<InputState>> = None;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn input_state() -> &'static Mutex<InputState> {
    INPUT_ONCE.call_once(|| unsafe {
        INPUT = Some(Mutex::new(InputState {
            touch: Vec::new(),
            key: Vec::new(),
            mouse: Vec::new(),
        }));
    });
    unsafe { INPUT.as_ref().unwrap() }
}

pub fn add_touch_listener(cb: TouchCallback, user_data: *mut c_void) -> u64 {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut g) = input_state().lock() {
        g.touch.push(Listener {
            id,
            cb,
            user_data: user_data as usize,
        });
    }
    id
}

pub fn remove_touch_listener(id: u64) -> bool {
    if let Ok(mut g) = input_state().lock() {
        let before = g.touch.len();
        g.touch.retain(|l| l.id != id);
        return g.touch.len() != before;
    }
    false
}

pub fn add_key_listener(cb: KeyCallback, user_data: *mut c_void) -> u64 {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut g) = input_state().lock() {
        g.key.push(Listener {
            id,
            cb,
            user_data: user_data as usize,
        });
    }
    id
}

pub fn remove_key_listener(id: u64) -> bool {
    if let Ok(mut g) = input_state().lock() {
        let before = g.key.len();
        g.key.retain(|l| l.id != id);
        return g.key.len() != before;
    }
    false
}

pub fn add_mouse_listener(cb: MouseCallback, user_data: *mut c_void) -> u64 {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut g) = input_state().lock() {
        g.mouse.push(Listener {
            id,
            cb,
            user_data: user_data as usize,
        });
    }
    id
}

pub fn remove_mouse_listener(id: u64) -> bool {
    if let Ok(mut g) = input_state().lock() {
        let before = g.mouse.len();
        g.mouse.retain(|l| l.id != id);
        return g.mouse.len() != before;
    }
    false
}

pub fn dispatch_touch(action: i32, pointer_id: i32, x: f32, y: f32) -> bool {
    let snapshot: Vec<(TouchCallback, usize)> = input_state()
        .lock()
        .map(|g| g.touch.iter().map(|l| (l.cb, l.user_data)).collect())
        .unwrap_or_default();
    let mut consumed = false;
    for (cb, ud) in snapshot {
        if cb(action, pointer_id, x, y, ud as *mut c_void) {
            consumed = true;
        }
    }
    consumed
}

pub fn dispatch_key(key_code: i32, unicode_char: u32, is_down: bool) -> bool {
    let snapshot: Vec<(KeyCallback, usize)> = input_state()
        .lock()
        .map(|g| g.key.iter().map(|l| (l.cb, l.user_data)).collect())
        .unwrap_or_default();
    let mut consumed = false;
    for (cb, ud) in snapshot {
        if cb(key_code, unicode_char, is_down, ud as *mut c_void) {
            consumed = true;
        }
    }
    consumed
}

pub fn dispatch_mouse(button: i32, is_down: bool) -> bool {
    let snapshot: Vec<(MouseCallback, usize)> = input_state()
        .lock()
        .map(|g| g.mouse.iter().map(|l| (l.cb, l.user_data)).collect())
        .unwrap_or_default();
    let mut consumed = false;
    for (cb, ud) in snapshot {
        if cb(button, is_down, ud as *mut c_void) {
            consumed = true;
        }
    }
    consumed
}
