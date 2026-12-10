#include "preloader_c.h"

#include <stdio.h>

static void on_toggle(const char *module_id, bool enabled, void *user_data) {
    (void)user_data;
    pl_log(PL_LOG_INFO, "ExampleCMod",
           enabled ? "Module enabled" : "Module disabled");
    (void)module_id;
}

PL_EXPORT uint32_t PLMod_GetAbiVersion(void) {
    return PL_ABI_VERSION;
}

PL_EXPORT bool PLMod_Load(void *java_vm, const PlModInfoV1 *info) {
    (void)java_vm;
    if (!info || info->struct_size < sizeof(PlModInfoV1)) {
        return false;
    }

    pl_log(PL_LOG_INFO, "ExampleCMod", "Loaded via Pure Rust preloader C ABI v1");

    PlModuleDescV1 mod = {0};
    mod.struct_size = sizeof(PlModuleDescV1);
    mod.module_id = "example_c_mod";
    mod.display_name = "Example C Mod";
    mod.description = "Sample mod using preloader_c.h (ABI v1)";
    mod.mod_id = info->mod_id;
    mod.default_enabled = true;
    mod.hide_in_hud_editor = false;
    mod.on_toggle = on_toggle;
    mod.on_config_changed = NULL;
    mod.user_data = NULL;

    return pl_modmenu_register_module(&mod) == PL_OK;
}

PL_EXPORT bool PLMod_Enable(void) {
    pl_log(PL_LOG_INFO, "ExampleCMod", "PLMod_Enable called");
    return true;
}

PL_EXPORT bool PLMod_Disable(void) {
    pl_log(PL_LOG_INFO, "ExampleCMod", "PLMod_Disable called");
    return true;
}

PL_EXPORT bool PLMod_Unload(void) {
    pl_modmenu_unregister_module("example_c_mod");
    return true;
}
