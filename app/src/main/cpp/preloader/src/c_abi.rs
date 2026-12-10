//! Versioned C ABI exports (`pl_*`) matching `include/preloader_c.h`.

use std::ffi::{c_void, CStr};
use std::os::raw::c_char;

use crate::input::{self, KeyCallback, MouseCallback, TouchCallback};
use crate::logger;
use crate::memory::{hook, patch, signature, vtable};
use crate::mod_menu::{
    self, ButtonEventCallback, ConfigChangedCallback, ConfigItem, DrawCommand, RegisteredButton,
    RegisteredModule, ToggleCallback,
};
use crate::PL_ABI_VERSION;

unsafe fn cstr_to_str<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    CStr::from_ptr(ptr).to_str().ok()
}

unsafe fn cstr_to_string(ptr: *const c_char) -> String {
    cstr_to_str(ptr).unwrap_or("").to_string()
}

#[repr(C)]
pub struct PlModuleDescV1 {
    pub struct_size: u32,
    pub module_id: *const c_char,
    pub display_name: *const c_char,
    pub description: *const c_char,
    pub mod_id: *const c_char,
    pub default_enabled: bool,
    pub hide_in_hud_editor: bool,
    pub on_toggle: Option<ToggleCallback>,
    pub on_config_changed: Option<ConfigChangedCallback>,
    pub user_data: *mut c_void,
}

#[repr(C)]
pub struct PlConfigDescV1 {
    pub struct_size: u32,
    pub key: *const c_char,
    pub display_name: *const c_char,
    pub config_type: i32,
    pub default_value: *const c_char,
    pub min_value: f64,
    pub max_value: f64,
    pub depends_on: *const c_char,
}

#[repr(C)]
pub struct PlButtonDescV1 {
    pub struct_size: u32,
    pub button_id: *const c_char,
    pub module_id: *const c_char,
    pub display_name: *const c_char,
    pub mod_id: *const c_char,
    pub label: *const c_char,
    pub android_key_code: i32,
    pub behavior: i32,
    pub default_visible: bool,
    pub on_event: Option<ButtonEventCallback>,
    pub user_data: *mut c_void,
}

// ---------------------------------------------------------------------------
// Core
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn pl_get_abi_version() -> u32 {
    PL_ABI_VERSION
}

#[no_mangle]
pub unsafe extern "C" fn pl_log(level: i32, tag: *const c_char, message: *const c_char) {
    let tag_s = cstr_to_str(tag).unwrap_or(logger::DEFAULT_TAG);
    if let Some(msg_s) = cstr_to_str(message) {
        logger::log_msg(level, tag_s, msg_s);
    }
}

// ---------------------------------------------------------------------------
// Memory: Signature
// ---------------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn pl_sig_resolve(
    module_name: *const c_char,
    sig: *const c_char,
) -> usize {
    let module = match cstr_to_str(module_name) {
        Some(s) => s,
        None => return 0,
    };
    let pattern = match cstr_to_str(sig) {
        Some(s) => s,
        None => return 0,
    };
    signature::resolve_signature(module, pattern)
}

#[no_mangle]
pub extern "C" fn pl_sig_clear_cache() {
    signature::clear_cache();
}

// ---------------------------------------------------------------------------
// Memory: Patch
// ---------------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn pl_patch_write_bytes(
    address: usize,
    bytes: *const u8,
    len: usize,
    patch_name: *const c_char,
) -> i32 {
    if bytes.is_null() || len == 0 {
        return -1;
    }
    let name = match cstr_to_str(patch_name) {
        Some(s) if !s.is_empty() => s,
        _ => return -1,
    };
    let slice = std::slice::from_raw_parts(bytes, len);
    if patch::write_bytes(address, slice, name) {
        0
    } else {
        -4
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_patch_write_hex(
    address: usize,
    hex_bytes: *const c_char,
    patch_name: *const c_char,
) -> i32 {
    let hex = match cstr_to_str(hex_bytes) {
        Some(s) => s,
        None => return -1,
    };
    let name = match cstr_to_str(patch_name) {
        Some(s) if !s.is_empty() => s,
        _ => return -1,
    };
    if patch::write_hex(address, hex, name) {
        0
    } else {
        -4
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_patch_read_bytes(
    address: usize,
    out_buf: *mut u8,
    len: usize,
) -> usize {
    if out_buf.is_null() || len == 0 {
        return 0;
    }
    match patch::read_bytes(address, len) {
        Some(data) => {
            std::ptr::copy_nonoverlapping(data.as_ptr(), out_buf, data.len());
            data.len()
        }
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_patch_revert(patch_name: *const c_char) -> bool {
    match cstr_to_str(patch_name) {
        Some(name) => patch::revert(name),
        None => false,
    }
}

#[no_mangle]
pub extern "C" fn pl_patch_revert_all() {
    patch::revert_all();
}

// ---------------------------------------------------------------------------
// Memory: Hook & Vtable
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn pl_hook_install(
    target: *mut c_void,
    detour: *mut c_void,
    out_original: *mut *mut c_void,
    priority: i32,
) -> i32 {
    hook::install(target, detour, out_original, priority)
}

#[no_mangle]
pub extern "C" fn pl_hook_uninstall(target: *mut c_void, detour: *mut c_void) -> bool {
    hook::uninstall(target, detour)
}

#[no_mangle]
pub unsafe extern "C" fn pl_vtable_resolve(
    module_name: *const c_char,
    type_info_name: *const c_char,
    slot: usize,
) -> usize {
    let module = match cstr_to_str(module_name) {
        Some(s) => s,
        None => return 0,
    };
    let ti = match cstr_to_str(type_info_name) {
        Some(s) => s,
        None => return 0,
    };
    vtable::resolve_vtable_function(module, ti, slot)
}

// ---------------------------------------------------------------------------
// ModMenu
// ---------------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn pl_modmenu_register_module(desc: *const PlModuleDescV1) -> i32 {
    if desc.is_null() {
        return -1;
    }
    let d = &*desc;
    if (d.struct_size as usize) < std::mem::size_of::<PlModuleDescV1>() {
        return -1;
    }
    let module_id = cstr_to_string(d.module_id);
    if module_id.is_empty() {
        return -1;
    }
    mod_menu::register_module(RegisteredModule {
        module_id,
        display_name: cstr_to_string(d.display_name),
        description: cstr_to_string(d.description),
        mod_id: cstr_to_string(d.mod_id),
        enabled: d.default_enabled,
        hide_in_hud_editor: d.hide_in_hud_editor,
        config_schema_revision: 0,
        configs: Vec::new(),
        on_toggle: d.on_toggle,
        on_config_changed: d.on_config_changed,
        user_data: d.user_data as usize,
    })
}

#[no_mangle]
pub unsafe extern "C" fn pl_modmenu_unregister_module(module_id: *const c_char) -> bool {
    match cstr_to_str(module_id) {
        Some(id) => mod_menu::unregister_module(id),
        None => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_modmenu_set_module_enabled(
    module_id: *const c_char,
    enabled: bool,
) -> bool {
    match cstr_to_str(module_id) {
        Some(id) => mod_menu::set_module_enabled(id, enabled),
        None => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_modmenu_is_module_enabled(module_id: *const c_char) -> bool {
    match cstr_to_str(module_id) {
        Some(id) => mod_menu::is_module_enabled(id),
        None => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_modmenu_add_config(
    module_id: *const c_char,
    cfg: *const PlConfigDescV1,
) -> i32 {
    if cfg.is_null() {
        return -1;
    }
    let id = match cstr_to_str(module_id) {
        Some(s) => s,
        None => return -1,
    };
    let c = &*cfg;
    if (c.struct_size as usize) < std::mem::size_of::<PlConfigDescV1>() {
        return -1;
    }
    let default_val = cstr_to_string(c.default_value);
    mod_menu::add_config(
        id,
        ConfigItem {
            key: cstr_to_string(c.key),
            display_name: cstr_to_string(c.display_name),
            config_type: c.config_type,
            current_value: default_val.clone(),
            default_value: default_val,
            min_value: c.min_value,
            max_value: c.max_value,
            depends_on: cstr_to_string(c.depends_on),
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn pl_modmenu_get_config(
    module_id: *const c_char,
    key: *const c_char,
    out_buf: *mut c_char,
    out_buf_len: usize,
) -> usize {
    if out_buf.is_null() || out_buf_len == 0 {
        return 0;
    }
    let id = match cstr_to_str(module_id) {
        Some(s) => s,
        None => return 0,
    };
    let k = match cstr_to_str(key) {
        Some(s) => s,
        None => return 0,
    };
    let val = match mod_menu::get_config(id, k) {
        Some(v) => v,
        None => return 0,
    };
    let bytes = val.as_bytes();
    let copy_len = bytes.len().min(out_buf_len - 1);
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf as *mut u8, copy_len);
    *out_buf.add(copy_len) = 0;
    copy_len
}

#[no_mangle]
pub unsafe extern "C" fn pl_modmenu_set_floating_button_hidden(
    mod_id: *const c_char,
    hidden: bool,
) {
    if let Some(id) = cstr_to_str(mod_id) {
        mod_menu::set_floating_button_hidden(id, hidden);
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_modmenu_register_button(desc: *const PlButtonDescV1) -> i32 {
    if desc.is_null() {
        return -1;
    }
    let d = &*desc;
    if (d.struct_size as usize) < std::mem::size_of::<PlButtonDescV1>() {
        return -1;
    }
    mod_menu::register_button(RegisteredButton {
        button_id: cstr_to_string(d.button_id),
        module_id: cstr_to_string(d.module_id),
        display_name: cstr_to_string(d.display_name),
        mod_id: cstr_to_string(d.mod_id),
        label: cstr_to_string(d.label),
        android_key_code: d.android_key_code,
        behavior: d.behavior,
        default_visible: d.default_visible,
        on_event: d.on_event,
        user_data: d.user_data as usize,
    })
}

#[no_mangle]
pub unsafe extern "C" fn pl_modmenu_submit_draw_rect(
    module_id: *const c_char,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    argb_color: u32,
) {
    mod_menu::submit_draw_command(DrawCommand {
        cmd_type: 0,
        module_id: cstr_to_string(module_id),
        x,
        y,
        w,
        h,
        color: argb_color,
        size: 0.0,
        text: String::new(),
    });
}

#[no_mangle]
pub unsafe extern "C" fn pl_modmenu_submit_draw_text(
    module_id: *const c_char,
    x: f32,
    y: f32,
    font_size: f32,
    argb_color: u32,
    text: *const c_char,
) {
    mod_menu::submit_draw_command(DrawCommand {
        cmd_type: 1,
        module_id: cstr_to_string(module_id),
        x,
        y,
        w: 0.0,
        h: 0.0,
        color: argb_color,
        size: font_size,
        text: cstr_to_string(text),
    });
}

#[no_mangle]
pub unsafe extern "C" fn pl_modmenu_clear_draw_commands(module_id: *const c_char) {
    let id = cstr_to_str(module_id).unwrap_or("");
    mod_menu::clear_draw_commands(id);
}

// ---------------------------------------------------------------------------
// Input Listeners
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn pl_input_add_touch_listener(
    cb: TouchCallback,
    user_data: *mut c_void,
) -> u64 {
    input::add_touch_listener(cb, user_data)
}

#[no_mangle]
pub extern "C" fn pl_input_remove_touch_listener(listener_id: u64) -> bool {
    input::remove_touch_listener(listener_id)
}

#[no_mangle]
pub extern "C" fn pl_input_add_key_listener(cb: KeyCallback, user_data: *mut c_void) -> u64 {
    input::add_key_listener(cb, user_data)
}

#[no_mangle]
pub extern "C" fn pl_input_remove_key_listener(listener_id: u64) -> bool {
    input::remove_key_listener(listener_id)
}

#[no_mangle]
pub extern "C" fn pl_input_add_mouse_listener(
    cb: MouseCallback,
    user_data: *mut c_void,
) -> u64 {
    input::add_mouse_listener(cb, user_data)
}

#[no_mangle]
pub extern "C" fn pl_input_remove_mouse_listener(listener_id: u64) -> bool {
    input::remove_mouse_listener(listener_id)
}
