//! Priority-ordered hook chaining (backed by GlossHook on Android, testable backend on host).

use std::collections::{BTreeSet, HashMap};
use std::ffi::c_void;
use std::sync::{Mutex, Once};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct HookElement {
    priority: i32,
    id: u64,
    detour: usize,
    original_slot: usize,
}

struct HookEntry {
    origin: usize,
    start: usize,
    #[allow(dead_code)]
    backend_handle: usize,
    counter: u64,
    chain: BTreeSet<HookElement>,
}

impl HookEntry {
    fn next_id(&mut self) -> u64 {
        self.counter += 1;
        self.counter
    }

    fn rebuild_chain(&mut self) {
        let mut prev_slot: Option<*mut *mut c_void> = None;
        for elem in &self.chain {
            let slot = elem.original_slot as *mut *mut c_void;
            if let Some(prev) = prev_slot {
                unsafe {
                    *prev = elem.detour as *mut c_void;
                }
            } else {
                self.start = elem.detour;
            }
            prev_slot = Some(slot);
        }

        if let Some(last_slot) = prev_slot {
            unsafe {
                *last_slot = self.origin as *mut c_void;
            }
        } else {
            self.start = self.origin;
        }

        #[cfg(all(target_os = "android", feature = "glosshook"))]
        if self.backend_handle != 0 {
            unsafe {
                crate::ffi::GlossHookReplaceNewFunc(
                    self.backend_handle as *mut c_void,
                    self.start as *mut c_void,
                );
            }
        }
    }
}

impl Drop for HookEntry {
    fn drop(&mut self) {
        #[cfg(all(target_os = "android", feature = "glosshook"))]
        if self.backend_handle != 0 {
            unsafe {
                crate::ffi::GlossHookDelete(self.backend_handle as *mut c_void);
            }
        }
    }
}

static HOOK_ONCE: Once = Once::new();
static mut HOOKS: Option<Mutex<HashMap<usize, HookEntry>>> = None;

#[cfg(all(target_os = "android", feature = "glosshook"))]
static GLOSS_INIT: Once = Once::new();

fn hooks() -> &'static Mutex<HashMap<usize, HookEntry>> {
    HOOK_ONCE.call_once(|| unsafe {
        HOOKS = Some(Mutex::new(HashMap::new()));
    });
    unsafe { HOOKS.as_ref().unwrap() }
}

pub fn install(
    target: *mut c_void,
    detour: *mut c_void,
    out_original: *mut *mut c_void,
    priority: i32,
) -> i32 {
    if target.is_null() || detour.is_null() || out_original.is_null() {
        return -1;
    }

    #[cfg(all(target_os = "android", feature = "glosshook"))]
    GLOSS_INIT.call_once(|| unsafe {
        crate::ffi::GlossInit(true);
    });

    let target_addr = target as usize;
    let detour_addr = detour as usize;
    let slot_addr = out_original as usize;

    let mut map = match hooks().lock() {
        Ok(m) => m,
        Err(_) => return -6,
    };

    if let Some(entry) = map.get_mut(&target_addr) {
        let id = entry.next_id();
        entry.chain.insert(HookElement {
            priority,
            id,
            detour: detour_addr,
            original_slot: slot_addr,
        });
        entry.rebuild_chain();
        return 0;
    }

    #[allow(unused_mut)]
    let mut origin_ptr: *mut c_void = target;
    #[cfg(all(target_os = "android", feature = "glosshook"))]
    let backend_handle = {
        let h = unsafe { crate::ffi::GlossHook(target, detour, &mut origin_ptr) };
        if h.is_null() {
            return -1;
        }
        h as usize
    };
    #[cfg(not(all(target_os = "android", feature = "glosshook")))]
    let backend_handle: usize = 0;

    let mut entry = HookEntry {
        origin: origin_ptr as usize,
        start: detour_addr,
        backend_handle,
        counter: 0,
        chain: BTreeSet::new(),
    };
    let id = entry.next_id();
    entry.chain.insert(HookElement {
        priority,
        id,
        detour: detour_addr,
        original_slot: slot_addr,
    });
    entry.rebuild_chain();
    map.insert(target_addr, entry);
    0
}

pub fn uninstall(target: *mut c_void, detour: *mut c_void) -> bool {
    if target.is_null() || detour.is_null() {
        return false;
    }
    let target_addr = target as usize;
    let detour_addr = detour as usize;

    let mut map = match hooks().lock() {
        Ok(m) => m,
        Err(_) => return false,
    };

    let remove_entry = {
        let entry = match map.get_mut(&target_addr) {
            Some(e) => e,
            None => return false,
        };
        let to_remove = entry
            .chain
            .iter()
            .find(|e| e.detour == detour_addr)
            .copied();
        match to_remove {
            Some(elem) => {
                entry.chain.remove(&elem);
                if entry.chain.is_empty() {
                    true
                } else {
                    entry.rebuild_chain();
                    false
                }
            }
            None => return false,
        }
    };

    if remove_entry {
        map.remove(&target_addr);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_chain_orders_detours_and_unhooks_cleanly() {
        let target = 0x1000 as *mut c_void;
        let detour_low = 0x2000 as *mut c_void;
        let detour_high = 0x3000 as *mut c_void;
        let mut orig_low: *mut c_void = std::ptr::null_mut();
        let mut orig_high: *mut c_void = std::ptr::null_mut();

        assert_eq!(install(target, detour_low, &mut orig_low, 300), 0);
        assert_eq!(orig_low, target);

        assert_eq!(install(target, detour_high, &mut orig_high, 100), 0);
        // High priority runs first -> calls low priority -> calls target
        assert_eq!(orig_high, detour_low);
        assert_eq!(orig_low, target);

        assert!(uninstall(target, detour_high));
        assert_eq!(orig_low, target);
        assert!(uninstall(target, detour_low));
    }
}
