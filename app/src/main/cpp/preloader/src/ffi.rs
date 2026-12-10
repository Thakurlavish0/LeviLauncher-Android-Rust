//! Zero-dependency POSIX, Android, JNI, and GlossHook FFI declarations.

use std::ffi::c_void;
use std::os::raw::{c_char, c_int, c_long, c_uint, c_ulong};

// ---------------------------------------------------------------------------
// POSIX dlfcn / mman / unistd
// ---------------------------------------------------------------------------

pub const RTLD_LAZY: c_int = 0x00001;
pub const RTLD_NOW: c_int = 0x00002;
pub const RTLD_NOLOAD: c_int = 0x00004;
pub const RTLD_GLOBAL: c_int = 0x00100;

pub const PROT_READ: c_int = 0x1;
pub const PROT_WRITE: c_int = 0x2;
pub const PROT_EXEC: c_int = 0x4;

#[cfg(target_os = "android")]
pub const SC_PAGESIZE: c_int = 39;
#[cfg(not(target_os = "android"))]
pub const SC_PAGESIZE: c_int = 30;

extern "C" {
    pub fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    pub fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    pub fn dlclose(handle: *mut c_void) -> c_int;
    pub fn dlerror() -> *const c_char;

    pub fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
    pub fn sysconf(name: c_int) -> c_long;
}

#[cfg(target_os = "android")]
extern "C" {
    pub fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

/// Flush instruction cache after writing self-modifying code / patches.
#[inline]
pub unsafe fn clear_instruction_cache(start: *mut u8, end: *mut u8) {
    #[cfg(any(target_arch = "aarch64", target_arch = "arm"))]
    {
        extern "C" {
            fn __clear_cache(beg: *mut c_void, end: *mut c_void);
        }
        __clear_cache(start as *mut c_void, end as *mut c_void);
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "arm")))]
    {
        let _ = (start, end);
    }
}

// ---------------------------------------------------------------------------
// GlossHook C FFI (linked on Android when feature "glosshook" is enabled)
// ---------------------------------------------------------------------------

#[cfg(all(target_os = "android", feature = "glosshook"))]
extern "C" {
    pub fn GlossInit(is_init_linker: bool);
    pub fn GlossHook(
        sym_addr: *mut c_void,
        new_func: *mut c_void,
        old_func: *mut *mut c_void,
    ) -> *mut c_void;
    pub fn GlossHookDelete(hook: *mut c_void);
    pub fn GlossHookReplaceNewFunc(hook: *mut c_void, new_func: *mut c_void) -> bool;
    pub fn GlossGetLibSection(
        lib_name: *const c_char,
        sec_name: *const c_char,
        sec_size: *mut usize,
    ) -> usize;
}

// ---------------------------------------------------------------------------
// Minimal JNI ABI types & function table layout (JNI 1.4+)
// ---------------------------------------------------------------------------

pub type Jint = i32;
pub type Jlong = i64;
pub type Jfloat = f32;
pub type Jboolean = u8;
pub type Jsize = i32;
pub type Jchar = u16;
pub type Jobject = *mut c_void;
pub type Jclass = Jobject;
pub type Jstring = Jobject;
pub type JbyteArray = Jobject;
pub type JobjectArray = Jobject;

pub const JNI_FALSE: Jboolean = 0;
pub const JNI_TRUE: Jboolean = 1;
pub const JNI_VERSION_1_4: Jint = 0x0001_0004;

pub type JavaVM = *mut c_void;

/// Raw pointer to JNIEnv (pointer to pointer to JNINativeInterface function table).
pub type JNIEnvPtr = *mut *const *const c_void;

// Standard JNIEnv JNINativeInterface table indices (guaranteed by JNI spec)
const IDX_NEW_GLOBAL_REF: usize = 21;
const IDX_DELETE_GLOBAL_REF: usize = 22;
const IDX_NEW_STRING_UTF: usize = 167;
const IDX_GET_STRING_CHARS: usize = 165;
const IDX_RELEASE_STRING_CHARS: usize = 166;
const IDX_GET_STRING_LENGTH: usize = 164;
const IDX_GET_STRING_UTF_CHARS: usize = 169;
const IDX_RELEASE_STRING_UTF_CHARS: usize = 170;

pub unsafe fn jni_get_string(env: JNIEnvPtr, s: Jstring) -> Option<String> {
    if env.is_null() || s.is_null() {
        return None;
    }
    let vtable = *env;
    let get_utf: extern "C" fn(JNIEnvPtr, Jstring, *mut Jboolean) -> *const c_char =
        std::mem::transmute(*vtable.add(IDX_GET_STRING_UTF_CHARS));
    let release_utf: extern "C" fn(JNIEnvPtr, Jstring, *const c_char) =
        std::mem::transmute(*vtable.add(IDX_RELEASE_STRING_UTF_CHARS));

    let chars = get_utf(env, s, std::ptr::null_mut());
    if chars.is_null() {
        return None;
    }
    let out = std::ffi::CStr::from_ptr(chars).to_string_lossy().into_owned();
    release_utf(env, s, chars);
    Some(out)
}

pub unsafe fn jni_new_string_utf(env: JNIEnvPtr, text: &str) -> Jstring {
    if env.is_null() {
        return std::ptr::null_mut();
    }
    let vtable = *env;
    let new_utf: extern "C" fn(JNIEnvPtr, *const c_char) -> Jstring =
        std::mem::transmute(*vtable.add(IDX_NEW_STRING_UTF));
    match std::ffi::CString::new(text) {
        Ok(cstr) => new_utf(env, cstr.as_ptr()),
        Err(_) => {
            let sanitized: String = text.chars().filter(|&c| c != '\0').collect();
            let cstr = std::ffi::CString::new(sanitized).unwrap();
            new_utf(env, cstr.as_ptr())
        }
    }
}

pub unsafe fn jni_decode_utf16(env: JNIEnvPtr, s: Jstring) -> (String, Vec<u32>) {
    if env.is_null() || s.is_null() {
        return (String::new(), Vec::new());
    }
    let vtable = *env;
    let get_len: extern "C" fn(JNIEnvPtr, Jstring) -> Jsize =
        std::mem::transmute(*vtable.add(IDX_GET_STRING_LENGTH));
    let get_chars: extern "C" fn(JNIEnvPtr, Jstring, *mut Jboolean) -> *const Jchar =
        std::mem::transmute(*vtable.add(IDX_GET_STRING_CHARS));
    let release_chars: extern "C" fn(JNIEnvPtr, Jstring, *const Jchar) =
        std::mem::transmute(*vtable.add(IDX_RELEASE_STRING_CHARS));

    let len = get_len(env, s);
    if len <= 0 {
        return (String::new(), Vec::new());
    }
    let ptr = get_chars(env, s, std::ptr::null_mut());
    if ptr.is_null() {
        return (String::new(), Vec::new());
    }
    let slice = std::slice::from_raw_parts(ptr, len as usize);
    let mut utf8 = String::with_capacity(slice.len() * 2);
    let mut codepoints = Vec::with_capacity(slice.len());
    for ch in std::char::decode_utf16(slice.iter().copied()) {
        let c = ch.unwrap_or('\u{FFFD}');
        utf8.push(c);
        codepoints.push(c as u32);
    }
    release_chars(env, s, ptr);
    (utf8, codepoints)
}

pub unsafe fn jni_new_global_ref(env: JNIEnvPtr, obj: Jobject) -> Jobject {
    if env.is_null() || obj.is_null() {
        return std::ptr::null_mut();
    }
    let vtable = *env;
    let func: extern "C" fn(JNIEnvPtr, Jobject) -> Jobject =
        std::mem::transmute(*vtable.add(IDX_NEW_GLOBAL_REF));
    func(env, obj)
}

pub unsafe fn jni_delete_global_ref(env: JNIEnvPtr, obj: Jobject) {
    if env.is_null() || obj.is_null() {
        return;
    }
    let vtable = *env;
    let func: extern "C" fn(JNIEnvPtr, Jobject) =
        std::mem::transmute(*vtable.add(IDX_DELETE_GLOBAL_REF));
    func(env, obj)
}

#[allow(dead_code)]
pub fn _suppress_unused_types(_: c_uint, _: c_ulong) {}
