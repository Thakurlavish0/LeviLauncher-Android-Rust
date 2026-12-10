//! Pure-Rust ModMenu registry: modules, configs, buttons, floating button visibility, and HUD draw commands.

use std::collections::{BTreeMap, HashSet};
use std::ffi::{c_void, CString};
use std::os::raw::c_char;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, Once};

use crate::json::JsonValue;

pub type ToggleCallback = extern "C" fn(*const c_char, bool, *mut c_void);
pub type ConfigChangedCallback = extern "C" fn(*const c_char, *const c_char, *const c_char, *mut c_void);
pub type ButtonEventCallback = extern "C" fn(*const c_char, i32, f32, *mut c_void);

#[derive(Clone)]
pub struct ConfigItem {
    pub key: String,
    pub display_name: String,
    pub config_type: i32,
    pub default_value: String,
    pub min_value: f64,
    pub max_value: f64,
    pub current_value: String,
    pub depends_on: String,
}

#[derive(Clone)]
pub struct RegisteredModule {
    pub module_id: String,
    pub display_name: String,
    pub description: String,
    pub mod_id: String,
    pub enabled: bool,
    pub hide_in_hud_editor: bool,
    pub config_schema_revision: u64,
    pub configs: Vec<ConfigItem>,
    pub on_toggle: Option<ToggleCallback>,
    pub on_config_changed: Option<ConfigChangedCallback>,
    pub user_data: usize,
}

#[derive(Clone)]
pub struct RegisteredButton {
    pub button_id: String,
    pub module_id: String,
    pub display_name: String,
    pub mod_id: String,
    pub label: String,
    pub android_key_code: i32,
    pub behavior: i32,
    pub default_visible: bool,
    pub on_event: Option<ButtonEventCallback>,
    pub user_data: usize,
}

#[derive(Clone)]
pub struct DrawCommand {
    pub cmd_type: i32, // 0 = rect, 1 = text
    pub module_id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: u32,
    pub size: f32,
    pub text: String,
}

struct ModMenuState {
    modules: Vec<RegisteredModule>,
    buttons: Vec<RegisteredButton>,
    hidden_floating_mods: HashSet<String>,
    draw_commands: Vec<DrawCommand>,
    hud_surface_size: (f32, f32),
}

static STATE_ONCE: Once = Once::new();
static mut STATE: Option<Mutex<ModMenuState>> = None;
static DRAW_REV: AtomicU64 = AtomicU64::new(0);

fn state() -> &'static Mutex<ModMenuState> {
    STATE_ONCE.call_once(|| unsafe {
        STATE = Some(Mutex::new(ModMenuState {
            modules: Vec::new(),
            buttons: Vec::new(),
            hidden_floating_mods: HashSet::new(),
            draw_commands: Vec::new(),
            hud_surface_size: (0.0, 0.0),
        }));
    });
    unsafe { STATE.as_ref().unwrap() }
}

pub fn register_module(module: RegisteredModule) -> i32 {
    if module.module_id.is_empty() {
        return -1;
    }
    let mut guard = match state().lock() {
        Ok(g) => g,
        Err(_) => return -6,
    };
    if let Some(existing) = guard
        .modules
        .iter_mut()
        .find(|m| m.module_id == module.module_id)
    {
        *existing = module;
    } else {
        guard.modules.push(module);
    }
    0
}

pub fn unregister_module(module_id: &str) -> bool {
    let mut guard = match state().lock() {
        Ok(g) => g,
        Err(_) => return false,
    };
    let before = guard.modules.len();
    guard.modules.retain(|m| m.module_id != module_id);
    guard.buttons.retain(|b| b.module_id != module_id);
    guard.draw_commands.retain(|c| c.module_id != module_id);
    if guard.modules.len() != before {
        DRAW_REV.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

pub fn unregister_for_mod_id(mod_id: &str) {
    if let Ok(mut guard) = state().lock() {
        guard.modules.retain(|m| m.mod_id != mod_id);
        guard.buttons.retain(|b| b.mod_id != mod_id);
        guard.hidden_floating_mods.remove(mod_id);
        DRAW_REV.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn set_module_enabled(module_id: &str, enabled: bool) -> bool {
    let callback = {
        let mut guard = match state().lock() {
            Ok(g) => g,
            Err(_) => return false,
        };
        let module = match guard.modules.iter_mut().find(|m| m.module_id == module_id) {
            Some(m) => m,
            None => return false,
        };
        module.enabled = enabled;
        module.on_toggle.map(|cb| (cb, module.user_data))
    };

    if let Some((cb, user_data)) = callback {
        if let Ok(c_id) = CString::new(module_id) {
            cb(c_id.as_ptr(), enabled, user_data as *mut c_void);
        }
    }
    true
}

pub fn is_module_enabled(module_id: &str) -> bool {
    state()
        .lock()
        .ok()
        .and_then(|g| {
            g.modules
                .iter()
                .find(|m| m.module_id == module_id)
                .map(|m| m.enabled)
        })
        .unwrap_or(false)
}

pub fn add_config(module_id: &str, item: ConfigItem) -> i32 {
    if module_id.is_empty() || item.key.is_empty() {
        return -1;
    }
    let mut guard = match state().lock() {
        Ok(g) => g,
        Err(_) => return -6,
    };
    let module = match guard.modules.iter_mut().find(|m| m.module_id == module_id) {
        Some(m) => m,
        None => return -2,
    };
    if let Some(existing) = module.configs.iter_mut().find(|c| c.key == item.key) {
        *existing = item;
    } else {
        module.configs.push(item);
    }
    module.config_schema_revision += 1;
    0
}

pub fn set_config(module_id: &str, key: &str, value: &str) -> bool {
    let callback = {
        let mut guard = match state().lock() {
            Ok(g) => g,
            Err(_) => return false,
        };
        let module = match guard.modules.iter_mut().find(|m| m.module_id == module_id) {
            Some(m) => m,
            None => return false,
        };
        let cfg = match module.configs.iter_mut().find(|c| c.key == key) {
            Some(c) => c,
            None => return false,
        };
        cfg.current_value = value.to_string();
        module.on_config_changed.map(|cb| (cb, module.user_data))
    };

    if let Some((cb, user_data)) = callback {
        if let (Ok(c_id), Ok(c_key), Ok(c_val)) = (
            CString::new(module_id),
            CString::new(key),
            CString::new(value),
        ) {
            cb(
                c_id.as_ptr(),
                c_key.as_ptr(),
                c_val.as_ptr(),
                user_data as *mut c_void,
            );
        }
    }
    true
}

pub fn get_config(module_id: &str, key: &str) -> Option<String> {
    let guard = state().lock().ok()?;
    let module = guard.modules.iter().find(|m| m.module_id == module_id)?;
    module
        .configs
        .iter()
        .find(|c| c.key == key)
        .map(|c| c.current_value.clone())
}

pub fn set_floating_button_hidden(mod_id: &str, hidden: bool) {
    if let Ok(mut guard) = state().lock() {
        if hidden {
            guard.hidden_floating_mods.insert(mod_id.to_string());
        } else {
            guard.hidden_floating_mods.remove(mod_id);
        }
    }
}

pub fn is_floating_button_hidden() -> bool {
    state()
        .lock()
        .map(|g| !g.hidden_floating_mods.is_empty())
        .unwrap_or(false)
}

pub fn register_button(button: RegisteredButton) -> i32 {
    if button.button_id.is_empty() {
        return -1;
    }
    let mut guard = match state().lock() {
        Ok(g) => g,
        Err(_) => return -6,
    };
    if let Some(existing) = guard
        .buttons
        .iter_mut()
        .find(|b| b.button_id == button.button_id)
    {
        *existing = button;
    } else {
        guard.buttons.push(button);
    }
    0
}

pub fn dispatch_button_event(button_id: &str, event: i32, value: f32) {
    let callback = state().lock().ok().and_then(|g| {
        g.buttons
            .iter()
            .find(|b| b.button_id == button_id)
            .and_then(|b| b.on_event.map(|cb| (cb, b.user_data)))
    });
    if let Some((cb, user_data)) = callback {
        if let Ok(c_id) = CString::new(button_id) {
            cb(c_id.as_ptr(), event, value, user_data as *mut c_void);
        }
    }
}

pub fn submit_draw_command(cmd: DrawCommand) {
    if let Ok(mut guard) = state().lock() {
        guard.draw_commands.push(cmd);
        DRAW_REV.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn clear_draw_commands(module_id: &str) {
    if let Ok(mut guard) = state().lock() {
        if module_id.is_empty() {
            guard.draw_commands.clear();
        } else {
            guard.draw_commands.retain(|c| c.module_id != module_id);
        }
        DRAW_REV.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn draw_commands_revision() -> u64 {
    DRAW_REV.load(Ordering::Relaxed)
}

pub fn set_hud_surface_size(w: f32, h: f32) {
    if let Ok(mut guard) = state().lock() {
        guard.hud_surface_size = (w, h);
    }
}

// ---------------------------------------------------------------------------
// JSON serialization for LeviLauncher-Android ExternalModBridge JNI
// ---------------------------------------------------------------------------

pub fn module_count() -> usize {
    state().lock().map(|g| g.modules.len()).unwrap_or(0)
}

pub fn button_count() -> usize {
    state().lock().map(|g| g.buttons.len()).unwrap_or(0)
}

fn module_to_json(m: &RegisteredModule) -> JsonValue {
    let mut obj = BTreeMap::new();
    obj.insert("module_id".into(), JsonValue::String(m.module_id.clone()));
    obj.insert(
        "display_name".into(),
        JsonValue::String(m.display_name.clone()),
    );
    obj.insert(
        "description".into(),
        JsonValue::String(m.description.clone()),
    );
    obj.insert("mod_id".into(), JsonValue::String(m.mod_id.clone()));
    obj.insert("enabled".into(), JsonValue::Bool(m.enabled));
    obj.insert(
        "hide_in_hud_editor".into(),
        JsonValue::Bool(m.hide_in_hud_editor),
    );
    obj.insert(
        "config_schema_revision".into(),
        JsonValue::Number(m.config_schema_revision as f64),
    );

    let cfgs: Vec<JsonValue> = m
        .configs
        .iter()
        .map(|c| {
            let mut co = BTreeMap::new();
            co.insert("key".into(), JsonValue::String(c.key.clone()));
            co.insert(
                "display_name".into(),
                JsonValue::String(c.display_name.clone()),
            );
            co.insert("type".into(), JsonValue::Number(c.config_type as f64));
            co.insert(
                "default_value".into(),
                JsonValue::String(c.default_value.clone()),
            );
            co.insert("min_value".into(), JsonValue::Number(c.min_value));
            co.insert("max_value".into(), JsonValue::Number(c.max_value));
            co.insert(
                "current_value".into(),
                JsonValue::String(c.current_value.clone()),
            );
            co.insert(
                "depends_on".into(),
                JsonValue::String(c.depends_on.clone()),
            );
            JsonValue::Object(co)
        })
        .collect();
    obj.insert("configs".into(), JsonValue::Array(cfgs));
    JsonValue::Object(obj)
}

pub fn module_info_json(index: usize) -> String {
    state()
        .lock()
        .ok()
        .and_then(|g| g.modules.get(index).map(|m| module_to_json(m).to_json_string()))
        .unwrap_or_else(|| "{}".into())
}

pub fn all_modules_json() -> String {
    let items: Vec<JsonValue> = state()
        .lock()
        .map(|g| g.modules.iter().map(module_to_json).collect())
        .unwrap_or_default();
    JsonValue::Array(items).to_json_string()
}

pub fn config_schema_revision(module_id: &str) -> u64 {
    state()
        .lock()
        .ok()
        .and_then(|g| {
            g.modules
                .iter()
                .find(|m| m.module_id == module_id)
                .map(|m| m.config_schema_revision)
        })
        .unwrap_or(0)
}

pub fn button_info_json(index: usize) -> String {
    let guard = match state().lock() {
        Ok(g) => g,
        Err(_) => return "{}".into(),
    };
    let b = match guard.buttons.get(index) {
        Some(b) => b,
        None => return "{}".into(),
    };
    let module_enabled = guard
        .modules
        .iter()
        .find(|m| m.module_id == b.module_id)
        .map(|m| m.enabled)
        .unwrap_or(false);

    let mut obj = BTreeMap::new();
    obj.insert("button_id".into(), JsonValue::String(b.button_id.clone()));
    obj.insert("module_id".into(), JsonValue::String(b.module_id.clone()));
    obj.insert(
        "display_name".into(),
        JsonValue::String(b.display_name.clone()),
    );
    obj.insert("mod_id".into(), JsonValue::String(b.mod_id.clone()));
    obj.insert("label".into(), JsonValue::String(b.label.clone()));
    obj.insert(
        "android_key_code".into(),
        JsonValue::Number(b.android_key_code as f64),
    );
    obj.insert("behavior".into(), JsonValue::Number(b.behavior as f64));
    obj.insert("default_visible".into(), JsonValue::Bool(b.default_visible));
    obj.insert("module_enabled".into(), JsonValue::Bool(module_enabled));
    JsonValue::Object(obj).to_json_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    static TOGGLED: AtomicBool = AtomicBool::new(false);

    extern "C" fn on_toggle(_id: *const c_char, enabled: bool, _ud: *mut c_void) {
        TOGGLED.store(enabled, Ordering::SeqCst);
    }

    #[test]
    fn registers_module_toggles_and_updates_config() {
        let mod_def = RegisteredModule {
            module_id: "unit_test_mod".into(),
            display_name: "Unit Test".into(),
            description: "Desc".into(),
            mod_id: "unit_pkg".into(),
            enabled: false,
            hide_in_hud_editor: false,
            config_schema_revision: 0,
            configs: Vec::new(),
            on_toggle: Some(on_toggle),
            on_config_changed: None,
            user_data: 0,
        };
        assert_eq!(register_module(mod_def), 0);
        assert!(set_module_enabled("unit_test_mod", true));
        assert!(TOGGLED.load(Ordering::SeqCst));
        assert!(is_module_enabled("unit_test_mod"));

        assert_eq!(
            add_config(
                "unit_test_mod",
                ConfigItem {
                    key: "speed".into(),
                    display_name: "Speed".into(),
                    config_type: 2,
                    default_value: "1.0".into(),
                    min_value: 0.5,
                    max_value: 5.0,
                    current_value: "1.0".into(),
                    depends_on: String::new(),
                }
            ),
            0
        );
        assert!(set_config("unit_test_mod", "speed", "2.5"));
        assert_eq!(get_config("unit_test_mod", "speed").as_deref(), Some("2.5"));
        assert!(unregister_module("unit_test_mod"));
    }
}
