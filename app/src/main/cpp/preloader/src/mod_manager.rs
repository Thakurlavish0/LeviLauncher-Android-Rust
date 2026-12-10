//! Mod dynamic loader (`dlopen`/`dlsym`), ABI v1 validation, and lifecycle management.

use std::collections::HashMap;
use std::ffi::{c_void, CStr, CString};
use std::path::Path;
use std::sync::{Mutex, Once};

use crate::ffi;
use crate::logger;
use crate::manifest::{self, PlModInfoV1, RuntimeModInfo};
use crate::mod_menu;
use crate::PL_ABI_VERSION;

type AbiVersionFn = extern "C" fn() -> u32;
type ModLoadFn = extern "C" fn(*mut c_void, *const PlModInfoV1) -> bool;
type ModLifecycleFn = extern "C" fn() -> bool;
type LegacyLoadFn = extern "C" fn(*mut c_void, *const PlModInfoV1);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModState {
    Loaded,
    Enabled,
    Unloaded,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ModKind {
    CAbiV1,
    Legacy,
    NoEntry,
}

struct LoadedMod {
    _key: String,
    mod_id: String,
    _info: RuntimeModInfo,
    kind: ModKind,
    state: ModState,
    enable_fn: Option<ModLifecycleFn>,
    disable_fn: Option<ModLifecycleFn>,
    unload_fn: Option<ModLifecycleFn>,
}

struct Registry {
    order: Vec<String>,
    mods: HashMap<String, LoadedMod>,
}

static REG_ONCE: Once = Once::new();
static mut REGISTRY: Option<Mutex<Registry>> = None;

fn registry() -> &'static Mutex<Registry> {
    REG_ONCE.call_once(|| unsafe {
        REGISTRY = Some(Mutex::new(Registry {
            order: Vec::new(),
            mods: HashMap::new(),
        }));
    });
    unsafe { REGISTRY.as_ref().unwrap() }
}

unsafe fn acquire_handle(path: &str) -> *mut c_void {
    let c_path = match CString::new(path) {
        Ok(c) => c,
        Err(_) => return std::ptr::null_mut(),
    };
    let existing = ffi::dlopen(c_path.as_ptr(), ffi::RTLD_NOLOAD | ffi::RTLD_NOW);
    if !existing.is_null() {
        return existing;
    }
    ffi::dlopen(c_path.as_ptr(), ffi::RTLD_NOW | ffi::RTLD_GLOBAL)
}

unsafe fn resolve_sym(handle: *mut c_void, name: &str) -> *mut c_void {
    let c_name = CString::new(name).unwrap();
    ffi::dlsym(handle, c_name.as_ptr())
}

pub fn load_mod_library(
    library_path: &Path,
    source_mod_dir: Option<&Path>,
    java_vm: *mut c_void,
) -> bool {
    let mod_info = match manifest::create_runtime_mod_info(library_path, source_mod_dir) {
        Some(info) => info,
        None => {
            logger::error(&format!(
                "Failed to resolve manifest for mod library {}",
                library_path.display()
            ));
            return false;
        }
    };

    let normalized = manifest::normalize_library_path(library_path);
    if let Ok(reg) = registry().lock() {
        if reg.mods.contains_key(&normalized) {
            return true;
        }
    }

    let path_str = library_path.to_string_lossy().into_owned();
    let handle = unsafe { acquire_handle(&path_str) };
    if handle.is_null() {
        let err = unsafe {
            let ptr = ffi::dlerror();
            if ptr.is_null() {
                "unknown dlopen error".to_string()
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        };
        logger::error(&format!("Failed to dlopen {}: {}", path_str, err));
        return false;
    }

    // Optional ABI version gate
    let abi_sym = unsafe { resolve_sym(handle, "PLMod_GetAbiVersion") };
    if !abi_sym.is_null() {
        let get_abi: AbiVersionFn = unsafe { std::mem::transmute(abi_sym) };
        let mod_abi = get_abi();
        if mod_abi != PL_ABI_VERSION {
            logger::error(&format!(
                "Mod {} targets ABI v{}, but loader provides ABI v{}",
                mod_info.mod_id, mod_abi, PL_ABI_VERSION
            ));
            return false;
        }
    }

    let c_info = mod_info.as_c_info();
    let load_sym = unsafe { resolve_sym(handle, "PLMod_Load") };
    let (kind, enable_fn, disable_fn, unload_fn) = if !load_sym.is_null() {
        let load_fn: ModLoadFn = unsafe { std::mem::transmute(load_sym) };
        if !load_fn(java_vm, &c_info) {
            logger::error(&format!("PLMod_Load returned false for {}", mod_info.mod_id));
            return false;
        }
        let enable = unsafe {
            let s = resolve_sym(handle, "PLMod_Enable");
            if s.is_null() {
                None
            } else {
                Some(std::mem::transmute::<*mut c_void, ModLifecycleFn>(s))
            }
        };
        let disable = unsafe {
            let s = resolve_sym(handle, "PLMod_Disable");
            if s.is_null() {
                None
            } else {
                Some(std::mem::transmute::<*mut c_void, ModLifecycleFn>(s))
            }
        };
        let unload = unsafe {
            let s = resolve_sym(handle, "PLMod_Unload");
            if s.is_null() {
                None
            } else {
                Some(std::mem::transmute::<*mut c_void, ModLifecycleFn>(s))
            }
        };
        (ModKind::CAbiV1, enable, disable, unload)
    } else {
        let legacy_sym = unsafe { resolve_sym(handle, "LeviMod_Load") };
        if !legacy_sym.is_null() {
            let legacy_fn: LegacyLoadFn = unsafe { std::mem::transmute(legacy_sym) };
            legacy_fn(java_vm, &c_info);
            (ModKind::Legacy, None, None, None)
        } else {
            logger::warn(&format!(
                "Mod library {} exports neither PLMod_Load nor LeviMod_Load",
                normalized
            ));
            (ModKind::NoEntry, None, None, None)
        }
    };

    logger::info(&format!(
        "Loaded mod '{}' ({}) via {:?}",
        mod_info.display_name, mod_info.mod_id, kind
    ));

    if let Ok(mut reg) = registry().lock() {
        reg.order.push(normalized.clone());
        reg.mods.insert(
            normalized.clone(),
            LoadedMod {
                _key: normalized,
                mod_id: mod_info.mod_id.clone(),
                _info: mod_info,
                kind,
                state: ModState::Loaded,
                enable_fn,
                disable_fn,
                unload_fn,
            },
        );
    }

    true
}

pub fn enable_loaded_mods() {
    let keys: Vec<String> = registry()
        .lock()
        .map(|r| r.order.clone())
        .unwrap_or_default();

    for key in keys {
        let (mod_id, enable_fn) = {
            let reg = match registry().lock() {
                Ok(r) => r,
                Err(_) => continue,
            };
            match reg.mods.get(&key) {
                Some(m) if m.kind == ModKind::CAbiV1 && m.state == ModState::Loaded => {
                    (m.mod_id.clone(), m.enable_fn)
                }
                _ => continue,
            }
        };

        if let Some(f) = enable_fn {
            if f() {
                if let Ok(mut reg) = registry().lock() {
                    if let Some(m) = reg.mods.get_mut(&key) {
                        m.state = ModState::Enabled;
                    }
                }
            } else {
                logger::error(&format!("PLMod_Enable failed for {}", mod_id));
            }
        }
    }
}

pub fn disable_and_unload_loaded_mods() {
    let mut keys: Vec<String> = registry()
        .lock()
        .map(|r| r.order.clone())
        .unwrap_or_default();
    keys.reverse();

    for key in keys {
        let (mod_id, state, disable_fn, unload_fn) = {
            let reg = match registry().lock() {
                Ok(r) => r,
                Err(_) => continue,
            };
            match reg.mods.get(&key) {
                Some(m) if m.kind == ModKind::CAbiV1 && m.state != ModState::Unloaded => {
                    (m.mod_id.clone(), m.state, m.disable_fn, m.unload_fn)
                }
                _ => continue,
            }
        };

        if state == ModState::Enabled {
            if let Some(f) = disable_fn {
                let _ = f();
            }
            if let Ok(mut reg) = registry().lock() {
                if let Some(m) = reg.mods.get_mut(&key) {
                    m.state = ModState::Loaded;
                }
            }
        }

        if let Some(f) = unload_fn {
            let _ = f();
        }
        mod_menu::unregister_for_mod_id(&mod_id);

        if let Ok(mut reg) = registry().lock() {
            if let Some(m) = reg.mods.get_mut(&key) {
                m.state = ModState::Unloaded;
            }
        }
    }
}

pub fn loaded_mod_count() -> usize {
    registry().lock().map(|r| r.mods.len()).unwrap_or(0)
}
