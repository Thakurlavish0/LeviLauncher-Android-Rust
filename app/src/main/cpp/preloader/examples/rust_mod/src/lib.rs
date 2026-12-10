use std::ffi::c_void;
use std::os::raw::c_char;

const PL_ABI_VERSION: u32 = 1;
const PL_LOG_INFO: i32 = 4;

#[repr(C)]
pub struct PlModInfoV1 {
    pub struct_size: u32,
    pub abi_version: u32,
    pub mod_id: *const c_char,
    pub display_name: *const c_char,
    pub author: *const c_char,
    pub version: *const c_char,
    pub entry_path: *const c_char,
    pub entry_file_name: *const c_char,
    pub library_path: *const c_char,
    pub icon_path: *const c_char,
    pub manifest_path: *const c_char,
    pub mod_root_path: *const c_char,
}

extern "C" {
    fn pl_log(level: i32, tag: *const c_char, message: *const c_char);
}

#[no_mangle]
pub extern "C" fn PLMod_GetAbiVersion() -> u32 {
    PL_ABI_VERSION
}

#[no_mangle]
pub unsafe extern "C" fn PLMod_Load(_java_vm: *mut c_void, info: *const PlModInfoV1) -> bool {
    if info.is_null() || ((*info).struct_size as usize) < std::mem::size_of::<PlModInfoV1>() {
        return false;
    }
    pl_log(
        PL_LOG_INFO,
        b"ExampleRustMod\0".as_ptr() as *const c_char,
        b"Loaded Rust native mod via C ABI v1\0".as_ptr() as *const c_char,
    );
    true
}

#[no_mangle]
pub extern "C" fn PLMod_Enable() -> bool {
    true
}

#[no_mangle]
pub extern "C" fn PLMod_Disable() -> bool {
    true
}

#[no_mangle]
pub extern "C" fn PLMod_Unload() -> bool {
    true
}
