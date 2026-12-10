#ifndef PRELOADER_C_H
#define PRELOADER_C_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define PL_ABI_VERSION 1u

#if defined(__GNUC__) || defined(__clang__)
#define PL_EXPORT __attribute__((visibility("default")))
#else
#define PL_EXPORT
#endif

/* --------------------------------------------------------------------------
 * Status & Logging
 * -------------------------------------------------------------------------- */

typedef enum PlStatus {
    PL_OK = 0,
    PL_ERR_INVALID_ARG = -1,
    PL_ERR_NOT_FOUND = -2,
    PL_ERR_ALREADY_EXISTS = -3,
    PL_ERR_IO = -4,
    PL_ERR_UNSUPPORTED = -5,
    PL_ERR_INTERNAL = -6
} PlStatus;

typedef enum PlLogLevel {
    PL_LOG_VERBOSE = 2,
    PL_LOG_DEBUG = 3,
    PL_LOG_INFO = 4,
    PL_LOG_WARN = 5,
    PL_LOG_ERROR = 6
} PlLogLevel;

/* --------------------------------------------------------------------------
 * Mod Metadata & Lifecycle (Versioned Struct)
 * -------------------------------------------------------------------------- */

typedef struct PlModInfoV1 {
    uint32_t struct_size;
    uint32_t abi_version;
    const char *mod_id;
    const char *display_name;
    const char *author;
    const char *version;
    const char *entry_path;
    const char *entry_file_name;
    const char *library_path;
    const char *icon_path;
    const char *manifest_path;
    const char *mod_root_path;
} PlModInfoV1;

/*
 * Symbols a native mod may export:
 *   PL_EXPORT uint32_t PLMod_GetAbiVersion(void);              // optional, defaults to 1
 *   PL_EXPORT bool     PLMod_Load(void *java_vm, const PlModInfoV1 *info);
 *   PL_EXPORT bool     PLMod_Enable(void);                     // optional
 *   PL_EXPORT bool     PLMod_Disable(void);                    // optional
 *   PL_EXPORT bool     PLMod_Unload(void);                     // optional
 */

/* --------------------------------------------------------------------------
 * Core API
 * -------------------------------------------------------------------------- */

PL_EXPORT uint32_t pl_get_abi_version(void);
PL_EXPORT void pl_log(int32_t level, const char *tag, const char *message);

/* --------------------------------------------------------------------------
 * Memory: Signature Scanning
 * -------------------------------------------------------------------------- */

PL_EXPORT uintptr_t pl_sig_resolve(const char *module_name, const char *signature);
PL_EXPORT void pl_sig_clear_cache(void);

/* --------------------------------------------------------------------------
 * Memory: Patching
 * -------------------------------------------------------------------------- */

PL_EXPORT int32_t pl_patch_write_bytes(
    uintptr_t address,
    const uint8_t *bytes,
    size_t len,
    const char *patch_name
);

PL_EXPORT int32_t pl_patch_write_hex(
    uintptr_t address,
    const char *hex_bytes,
    const char *patch_name
);

PL_EXPORT size_t pl_patch_read_bytes(
    uintptr_t address,
    uint8_t *out_buf,
    size_t len
);

PL_EXPORT bool pl_patch_revert(const char *patch_name);
PL_EXPORT void pl_patch_revert_all(void);

/* --------------------------------------------------------------------------
 * Memory: Priority-Ordered Inline Hooking
 * -------------------------------------------------------------------------- */

typedef enum PlHookPriority {
    PL_HOOK_PRIORITY_HIGHEST = 0,
    PL_HOOK_PRIORITY_HIGH = 100,
    PL_HOOK_PRIORITY_NORMAL = 200,
    PL_HOOK_PRIORITY_LOW = 300,
    PL_HOOK_PRIORITY_LOWEST = 400
} PlHookPriority;

PL_EXPORT int32_t pl_hook_install(
    void *target,
    void *detour,
    void **out_original,
    int32_t priority
);

PL_EXPORT bool pl_hook_uninstall(void *target, void *detour);

/* --------------------------------------------------------------------------
 * Memory: Itanium RTTI Vtable Resolution
 * -------------------------------------------------------------------------- */

PL_EXPORT uintptr_t pl_vtable_resolve(
    const char *module_name,
    const char *type_info_name,
    size_t slot
);

/* --------------------------------------------------------------------------
 * ModMenu Bridge (Pure C ABI)
 * -------------------------------------------------------------------------- */

typedef enum PlConfigType {
    PL_CONFIG_BOOL = 0,
    PL_CONFIG_INT = 1,
    PL_CONFIG_FLOAT = 2,
    PL_CONFIG_STRING = 3
} PlConfigType;

typedef void (*PlModuleToggleCallback)(const char *module_id, bool enabled, void *user_data);
typedef void (*PlConfigChangedCallback)(
    const char *module_id,
    const char *key,
    const char *value,
    void *user_data
);
typedef void (*PlButtonEventCallback)(
    const char *button_id,
    int32_t event_type,
    float value,
    void *user_data
);

typedef struct PlModuleDescV1 {
    uint32_t struct_size;
    const char *module_id;
    const char *display_name;
    const char *description;
    const char *mod_id;
    bool default_enabled;
    bool hide_in_hud_editor;
    PlModuleToggleCallback on_toggle;
    PlConfigChangedCallback on_config_changed;
    void *user_data;
} PlModuleDescV1;

typedef struct PlConfigDescV1 {
    uint32_t struct_size;
    const char *key;
    const char *display_name;
    int32_t config_type;
    const char *default_value;
    double min_value;
    double max_value;
    const char *depends_on;
} PlConfigDescV1;

typedef struct PlButtonDescV1 {
    uint32_t struct_size;
    const char *button_id;
    const char *module_id;
    const char *display_name;
    const char *mod_id;
    const char *label;
    int32_t android_key_code;
    int32_t behavior;
    bool default_visible;
    PlButtonEventCallback on_event;
    void *user_data;
} PlButtonDescV1;

PL_EXPORT int32_t pl_modmenu_register_module(const PlModuleDescV1 *desc);
PL_EXPORT bool pl_modmenu_unregister_module(const char *module_id);
PL_EXPORT bool pl_modmenu_set_module_enabled(const char *module_id, bool enabled);
PL_EXPORT bool pl_modmenu_is_module_enabled(const char *module_id);

PL_EXPORT int32_t pl_modmenu_add_config(const char *module_id, const PlConfigDescV1 *cfg);
PL_EXPORT size_t pl_modmenu_get_config(
    const char *module_id,
    const char *key,
    char *out_buf,
    size_t out_buf_len
);

PL_EXPORT void pl_modmenu_set_floating_button_hidden(const char *mod_id, bool hidden);
PL_EXPORT int32_t pl_modmenu_register_button(const PlButtonDescV1 *desc);

PL_EXPORT void pl_modmenu_submit_draw_rect(
    const char *module_id,
    float x,
    float y,
    float w,
    float h,
    uint32_t argb_color
);
PL_EXPORT void pl_modmenu_submit_draw_text(
    const char *module_id,
    float x,
    float y,
    float font_size,
    uint32_t argb_color,
    const char *text
);
PL_EXPORT void pl_modmenu_clear_draw_commands(const char *module_id);

/* --------------------------------------------------------------------------
 * Input Listeners
 * -------------------------------------------------------------------------- */

typedef bool (*PlTouchCallback)(int32_t action, int32_t pointer_id, float x, float y, void *user_data);
typedef bool (*PlKeyCallback)(int32_t key_code, uint32_t unicode_char, bool is_down, void *user_data);
typedef bool (*PlMouseCallback)(int32_t button, bool is_down, void *user_data);

PL_EXPORT uint64_t pl_input_add_touch_listener(PlTouchCallback cb, void *user_data);
PL_EXPORT bool pl_input_remove_touch_listener(uint64_t listener_id);

PL_EXPORT uint64_t pl_input_add_key_listener(PlKeyCallback cb, void *user_data);
PL_EXPORT bool pl_input_remove_key_listener(uint64_t listener_id);

PL_EXPORT uint64_t pl_input_add_mouse_listener(PlMouseCallback cb, void *user_data);
PL_EXPORT bool pl_input_remove_mouse_listener(uint64_t listener_id);

#ifdef __cplusplus
}
#endif

#endif /* PRELOADER_C_H */
