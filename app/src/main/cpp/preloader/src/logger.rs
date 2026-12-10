//! Logging backend: routes to Android logcat on Android and stderr on host.

use std::ffi::CString;

pub const LOG_VERBOSE: i32 = 2;
pub const LOG_DEBUG: i32 = 3;
pub const LOG_INFO: i32 = 4;
pub const LOG_WARN: i32 = 5;
pub const LOG_ERROR: i32 = 6;

pub const DEFAULT_TAG: &str = "PreLoader";

pub fn log_msg(level: i32, tag: &str, message: &str) {
    #[cfg(target_os = "android")]
    {
        let c_tag = CString::new(tag).unwrap_or_else(|_| CString::new(DEFAULT_TAG).unwrap());
        let c_msg = CString::new(message.replace('\0', " ")).unwrap();
        unsafe {
            crate::ffi::__android_log_write(level, c_tag.as_ptr(), c_msg.as_ptr());
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = CString::new(tag);
        let lvl = match level {
            LOG_VERBOSE => "V",
            LOG_DEBUG => "D",
            LOG_INFO => "I",
            LOG_WARN => "W",
            LOG_ERROR => "E",
            _ => "I",
        };
        eprintln!("[{}/{}] {}", lvl, tag, message);
    }
}

pub fn debug(msg: &str) {
    log_msg(LOG_DEBUG, DEFAULT_TAG, msg);
}

pub fn info(msg: &str) {
    log_msg(LOG_INFO, DEFAULT_TAG, msg);
}

pub fn warn(msg: &str) {
    log_msg(LOG_WARN, DEFAULT_TAG, msg);
}

pub fn error(msg: &str) {
    log_msg(LOG_ERROR, DEFAULT_TAG, msg);
}
