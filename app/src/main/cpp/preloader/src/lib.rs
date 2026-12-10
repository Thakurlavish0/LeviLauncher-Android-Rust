#![allow(clippy::missing_safety_doc)]

pub mod c_abi;
pub mod ffi;
pub mod input;
pub mod jni_bridge;
pub mod json;
pub mod logger;
pub mod manifest;
pub mod memory;
pub mod mod_manager;
pub mod mod_menu;

pub const PL_ABI_VERSION: u32 = 1;
