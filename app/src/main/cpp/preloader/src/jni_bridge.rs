//! JNI entry points matching LeviLauncher-Android's Java native declarations.

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::ffi::{
    self, JNIEnvPtr, JavaVM, Jboolean, JbyteArray, Jclass, Jfloat, Jint, Jlong, Jobject,
    JobjectArray, Jstring, JNI_FALSE, JNI_TRUE, JNI_VERSION_1_4,
};
use crate::input;
use crate::logger;
use crate::mod_manager;
use crate::mod_menu;

static JAVA_VM: AtomicUsize = AtomicUsize::new(0);
static ACTIVITY_REF: AtomicUsize = AtomicUsize::new(0);

pub fn get_java_vm() -> JavaVM {
    JAVA_VM.load(Ordering::Acquire) as JavaVM
}

#[no_mangle]
pub extern "C" fn JNI_OnLoad(vm: JavaVM, _reserved: *mut c_void) -> Jint {
    JAVA_VM.store(vm as usize, Ordering::Release);
    logger::info("preloader-rs JNI_OnLoad initialized");
    JNI_VERSION_1_4
}

// ---------------------------------------------------------------------------
// org.levimc.launcher.core.mods.ModManager
// ---------------------------------------------------------------------------

unsafe fn load_mod_from_java(env: JNIEnvPtr, lib_path: Jstring, mod_root: Jstring) -> Jboolean {
    let vm = get_java_vm();
    if vm.is_null() {
        logger::error("JavaVM is not initialized");
        return JNI_FALSE;
    }
    let path = match ffi::jni_get_string(env, lib_path) {
        Some(p) => p,
        None => {
            logger::error("Failed to read mod library path from JNI");
            return JNI_FALSE;
        }
    };
    let root_opt = ffi::jni_get_string(env, mod_root);
    let ok = mod_manager::load_mod_library(
        Path::new(&path),
        root_opt.as_deref().map(Path::new),
        vm,
    );
    if ok {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_core_mods_ModManager_nativeLoadMod__Ljava_lang_String_2Lorg_levimc_launcher_core_mods_Mod_2(
    env: JNIEnvPtr,
    _clazz: Jclass,
    lib_path: Jstring,
    _mod_obj: Jobject,
) -> Jboolean {
    load_mod_from_java(env, lib_path, std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_core_mods_ModManager_nativeLoadMod__Ljava_lang_String_2Ljava_lang_String_2Lorg_levimc_launcher_core_mods_Mod_2(
    env: JNIEnvPtr,
    _clazz: Jclass,
    lib_path: Jstring,
    mod_root_path: Jstring,
    _mod_obj: Jobject,
) -> Jboolean {
    load_mod_from_java(env, lib_path, mod_root_path)
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_core_mods_ModManager_nativeEnableLoadedMods(
    _env: JNIEnvPtr,
    _clazz: Jclass,
) {
    mod_manager::enable_loaded_mods();
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_core_mods_ModManager_nativeDisableAndUnloadLoadedMods(
    _env: JNIEnvPtr,
    _clazz: Jclass,
) {
    mod_manager::disable_and_unload_loaded_mods();
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_core_minecraft_MinecraftRuntimePreparer_nativeSetupRuntime(
    env: JNIEnvPtr,
    _clazz: Jclass,
    mods_path: Jstring,
) {
    if let Some(p) = ffi::jni_get_string(env, mods_path) {
        logger::debug(&format!("Native runtime mod directory: {}", p));
    }
}

// ---------------------------------------------------------------------------
// org.levimc.launcher.core.mods.inbuilt.ExternalModBridge
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeGetExternalModCount(
    _env: JNIEnvPtr,
    _clazz: Jclass,
) -> Jint {
    mod_menu::module_count() as Jint
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeIsFloatingModMenuButtonHidden(
    _env: JNIEnvPtr,
    _clazz: Jclass,
) -> Jboolean {
    if mod_menu::is_floating_button_hidden() {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeGetExternalModInfo(
    env: JNIEnvPtr,
    _clazz: Jclass,
    index: Jint,
) -> Jstring {
    let json = if index >= 0 {
        mod_menu::module_info_json(index as usize)
    } else {
        "{}".into()
    };
    ffi::jni_new_string_utf(env, &json)
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeGetExternalModsInfo(
    env: JNIEnvPtr,
    _clazz: Jclass,
) -> Jstring {
    ffi::jni_new_string_utf(env, &mod_menu::all_modules_json())
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeGetExternalModConfigSchema(
    env: JNIEnvPtr,
    _clazz: Jclass,
    _module_id: Jstring,
) -> Jstring {
    ffi::jni_new_string_utf(env, "")
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeGetExternalModConfigSchemaRevision(
    env: JNIEnvPtr,
    _clazz: Jclass,
    module_id: Jstring,
) -> Jlong {
    match ffi::jni_get_string(env, module_id) {
        Some(id) => mod_menu::config_schema_revision(&id) as Jlong,
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeToggleExternalMod(
    env: JNIEnvPtr,
    _clazz: Jclass,
    module_id: Jstring,
    enabled: Jboolean,
) {
    if let Some(id) = ffi::jni_get_string(env, module_id) {
        mod_menu::set_module_enabled(&id, enabled == JNI_TRUE);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeSetExternalModConfig(
    env: JNIEnvPtr,
    _clazz: Jclass,
    module_id: Jstring,
    key: Jstring,
    value: Jstring,
) {
    if let (Some(id), Some(k)) = (
        ffi::jni_get_string(env, module_id),
        ffi::jni_get_string(env, key),
    ) {
        let v = ffi::jni_get_string(env, value).unwrap_or_default();
        mod_menu::set_config(&id, &k, &v);
    }
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeGetExternalButtonCount(
    _env: JNIEnvPtr,
    _clazz: Jclass,
) -> Jint {
    mod_menu::button_count() as Jint
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeGetExternalButtonInfo(
    env: JNIEnvPtr,
    _clazz: Jclass,
    index: Jint,
) -> Jstring {
    let json = if index >= 0 {
        mod_menu::button_info_json(index as usize)
    } else {
        "{}".into()
    };
    ffi::jni_new_string_utf(env, &json)
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeGetExternalButtonIconBytes(
    _env: JNIEnvPtr,
    _clazz: Jclass,
    _button_id: Jstring,
    _width: Jint,
    _height: Jint,
    _active: Jboolean,
) -> JbyteArray {
    std::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeDispatchExternalButtonEvent(
    env: JNIEnvPtr,
    _clazz: Jclass,
    button_id: Jstring,
    event: Jint,
    value: Jfloat,
) {
    if let Some(id) = ffi::jni_get_string(env, button_id) {
        mod_menu::dispatch_button_event(&id, event, value);
    }
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_MoreButtonsSvgBridge_nativeRenderSvgToPng(
    _env: JNIEnvPtr,
    _clazz: Jclass,
    _svg_data: JbyteArray,
    _width: Jint,
    _height: Jint,
) -> JbyteArray {
    std::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeGetHudEditorElementsInfo(
    env: JNIEnvPtr,
    _clazz: Jclass,
) -> Jstring {
    ffi::jni_new_string_utf(env, "[]")
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeSetHudSurfaceSize(
    _env: JNIEnvPtr,
    _clazz: Jclass,
    width: Jfloat,
    height: Jfloat,
) {
    mod_menu::set_hud_surface_size(width, height);
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeGetDrawCommandsRevision(
    _env: JNIEnvPtr,
    _clazz: Jclass,
) -> Jlong {
    mod_menu::draw_commands_revision() as Jlong
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeGetDrawCommands(
    _env: JNIEnvPtr,
    _clazz: Jclass,
) -> JobjectArray {
    std::ptr::null_mut()
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeGetRegisteredFontBytes(
    _env: JNIEnvPtr,
    _clazz: Jclass,
    _font_id: Jstring,
) -> JbyteArray {
    std::ptr::null_mut()
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_core_mods_inbuilt_ExternalModBridge_nativeGetRegisteredImage(
    _env: JNIEnvPtr,
    _clazz: Jclass,
    _image_id: Jstring,
) -> JobjectArray {
    std::ptr::null_mut()
}

// ---------------------------------------------------------------------------
// org.levimc.launcher.preloader.PreloaderInput
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_preloader_PreloaderInput_nativeOnTouch(
    _env: JNIEnvPtr,
    _clazz: Jclass,
    action: Jint,
    pointer_id: Jint,
    x: Jfloat,
    y: Jfloat,
) -> Jboolean {
    if input::dispatch_touch(action, pointer_id, x, y) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_preloader_PreloaderInput_nativeOnKeyEvent(
    _env: JNIEnvPtr,
    _clazz: Jclass,
    key_code: Jint,
    unicode_char: Jint,
    is_key_down: Jboolean,
) -> Jboolean {
    if input::dispatch_key(key_code, unicode_char as u32, is_key_down == JNI_TRUE) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_preloader_PreloaderInput_nativeOnTextInput(
    env: JNIEnvPtr,
    _clazz: Jclass,
    text: Jstring,
) -> Jboolean {
    let (_utf8, codepoints) = ffi::jni_decode_utf16(env, text);
    let mut consumed = false;
    for cp in codepoints {
        if input::dispatch_key(0, cp, true) {
            consumed = true;
        }
    }
    if consumed {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_preloader_PreloaderInput_nativeOnMouse(
    _env: JNIEnvPtr,
    _clazz: Jclass,
    button: Jint,
    is_down: Jboolean,
) -> Jboolean {
    if input::dispatch_mouse(button, is_down == JNI_TRUE) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_preloader_PreloaderInput_nativeOnDocumentResult(
    _env: JNIEnvPtr,
    _clazz: Jclass,
    _success: Jboolean,
    _path: Jstring,
    _display_name: Jstring,
    _error: Jstring,
) {
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_preloader_PreloaderInput_nativeSetActivity(
    env: JNIEnvPtr,
    _clazz: Jclass,
    activity: Jobject,
) {
    let prev = ACTIVITY_REF.swap(0, Ordering::AcqRel);
    if prev != 0 {
        ffi::jni_delete_global_ref(env, prev as Jobject);
    }
    if !activity.is_null() {
        let global = ffi::jni_new_global_ref(env, activity);
        ACTIVITY_REF.store(global as usize, Ordering::Release);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_preloader_PreloaderInput_nativeClearActivity(
    env: JNIEnvPtr,
    _clazz: Jclass,
) {
    let prev = ACTIVITY_REF.swap(0, Ordering::AcqRel);
    if prev != 0 {
        ffi::jni_delete_global_ref(env, prev as Jobject);
    }
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_preloader_PreloaderInput_nativeIsPauseMenuOpen(
    _env: JNIEnvPtr,
    _clazz: Jclass,
) -> Jboolean {
    JNI_FALSE
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_preloader_PreloaderInput_nativeIsHudScreenOpen(
    _env: JNIEnvPtr,
    _clazz: Jclass,
) -> Jboolean {
    JNI_TRUE
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_preloader_PreloaderInput_nativeIsShowingMenu(
    _env: JNIEnvPtr,
    _clazz: Jclass,
) -> Jboolean {
    JNI_FALSE
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_preloader_PreloaderInput_nativeShouldForceGlobalModMenu(
    _env: JNIEnvPtr,
    _clazz: Jclass,
) -> Jboolean {
    JNI_FALSE
}

#[no_mangle]
pub extern "C" fn Java_org_levimc_launcher_preloader_PreloaderInput_nativePrepareRuntime(
    _env: JNIEnvPtr,
    _clazz: Jclass,
) {
    logger::debug("PreloaderInput.nativePrepareRuntime invoked");
}

#[no_mangle]
pub unsafe extern "C" fn Java_org_levimc_launcher_preloader_PreloaderInput_nativeConfigureSignatureRules(
    env: JNIEnvPtr,
    _clazz: Jclass,
    rules_path: Jstring,
    mc_version: Jstring,
) {
    let rp = ffi::jni_get_string(env, rules_path).unwrap_or_default();
    let ver = ffi::jni_get_string(env, mc_version).unwrap_or_default();
    logger::debug(&format!(
        "Configured signature rules: path='{}', version='{}'",
        rp, ver
    ));
}
