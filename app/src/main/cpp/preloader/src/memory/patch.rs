//! Runtime memory patching with /proc/self/maps bounds checking, mprotect, icache flush, and revert.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::sync::{Mutex, Once};

use crate::ffi;

struct PatchRecord {
    address: usize,
    original_bytes: Vec<u8>,
}

static PATCH_ONCE: Once = Once::new();
static mut PATCHES: Option<Mutex<HashMap<String, PatchRecord>>> = None;

fn patches() -> &'static Mutex<HashMap<String, PatchRecord>> {
    PATCH_ONCE.call_once(|| unsafe {
        PATCHES = Some(Mutex::new(HashMap::new()));
    });
    unsafe { PATCHES.as_ref().unwrap() }
}

fn page_size() -> usize {
    let sz = unsafe { ffi::sysconf(ffi::SC_PAGESIZE) };
    if sz > 0 {
        sz as usize
    } else {
        4096
    }
}

fn page_start(addr: usize) -> usize {
    let ps = page_size();
    addr & !(ps - 1)
}

fn checked_range(addr: usize, len: usize) -> Option<usize> {
    if addr == 0 || len == 0 {
        return None;
    }
    addr.checked_add(len)
}

fn has_readable_mapped_range(addr: usize, len: usize) -> bool {
    let end = match checked_range(addr, len) {
        Some(e) => e,
        None => return false,
    };
    let file = match File::open("/proc/self/maps") {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut covered = addr;
    for line in BufReader::new(file).lines().flatten() {
        let mut parts = line.split_whitespace();
        let range = match parts.next() {
            Some(r) => r,
            None => continue,
        };
        let perms = match parts.next() {
            Some(p) => p,
            None => continue,
        };
        let mut bounds = range.split('-');
        let start = match bounds.next().and_then(|s| usize::from_str_radix(s, 16).ok()) {
            Some(v) => v,
            None => continue,
        };
        let region_end = match bounds.next().and_then(|s| usize::from_str_radix(s, 16).ok()) {
            Some(v) => v,
            None => continue,
        };
        if region_end <= covered || start > covered {
            continue;
        }
        if !perms.starts_with('r') {
            break;
        }
        covered = region_end.min(end);
        if covered == end {
            return true;
        }
    }
    false
}

fn set_mem_rwx(addr: usize, len: usize) -> bool {
    let end = match checked_range(addr, len) {
        Some(e) => e,
        None => return false,
    };
    let start = page_start(addr);
    let ps = page_size();
    let span = end - start;
    let aligned_len = match span.checked_add(ps - 1) {
        Some(v) => (v / ps) * ps,
        None => return false,
    };
    unsafe {
        ffi::mprotect(
            start as *mut _,
            aligned_len,
            ffi::PROT_READ | ffi::PROT_WRITE | ffi::PROT_EXEC,
        ) == 0
    }
}

pub fn parse_hex_bytes(hex: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for token in hex.split_whitespace() {
        if token.len() > 2 || token.is_empty() {
            return None;
        }
        let byte = u8::from_str_radix(token, 16).ok()?;
        out.push(byte);
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

pub fn read_bytes(addr: usize, len: usize) -> Option<Vec<u8>> {
    if !has_readable_mapped_range(addr, len) {
        return None;
    }
    let mut out = vec![0u8; len];
    unsafe {
        std::ptr::copy_nonoverlapping(addr as *const u8, out.as_mut_ptr(), len);
    }
    Some(out)
}

pub fn write_bytes(addr: usize, bytes: &[u8], name: &str) -> bool {
    if bytes.is_empty() || name.is_empty() || !has_readable_mapped_range(addr, bytes.len()) {
        return false;
    }
    let original = match read_bytes(addr, bytes.len()) {
        Some(v) => v,
        None => return false,
    };
    if !set_mem_rwx(addr, bytes.len()) {
        return false;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), addr as *mut u8, bytes.len());
        ffi::clear_instruction_cache(page_start(addr) as *mut u8, (addr + bytes.len()) as *mut u8);
    }
    if let Ok(mut map) = patches().lock() {
        map.entry(name.to_string()).or_insert(PatchRecord {
            address: addr,
            original_bytes: original,
        });
    }
    true
}

pub fn write_hex(addr: usize, hex_str: &str, name: &str) -> bool {
    match parse_hex_bytes(hex_str) {
        Some(bytes) => write_bytes(addr, &bytes, name),
        None => false,
    }
}

pub fn revert(name: &str) -> bool {
    let record = match patches().lock().ok().and_then(|mut m| m.remove(name)) {
        Some(r) => r,
        None => return false,
    };
    if record.original_bytes.is_empty()
        || !has_readable_mapped_range(record.address, record.original_bytes.len())
        || !set_mem_rwx(record.address, record.original_bytes.len())
    {
        return false;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(
            record.original_bytes.as_ptr(),
            record.address as *mut u8,
            record.original_bytes.len(),
        );
        ffi::clear_instruction_cache(
            page_start(record.address) as *mut u8,
            (record.address + record.original_bytes.len()) as *mut u8,
        );
    }
    true
}

pub fn revert_all() {
    let all: Vec<PatchRecord> = match patches().lock() {
        Ok(mut m) => m.drain().map(|(_, v)| v).collect(),
        Err(_) => return,
    };
    for record in all {
        if !record.original_bytes.is_empty()
            && has_readable_mapped_range(record.address, record.original_bytes.len())
            && set_mem_rwx(record.address, record.original_bytes.len())
        {
            unsafe {
                std::ptr::copy_nonoverlapping(
                    record.original_bytes.as_ptr(),
                    record.address as *mut u8,
                    record.original_bytes.len(),
                );
                ffi::clear_instruction_cache(
                    page_start(record.address) as *mut u8,
                    (record.address + record.original_bytes.len()) as *mut u8,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_and_revert_heap_memory() {
        let mut buf: Vec<u8> = vec![0x1F, 0x20, 0x03, 0xD5, 0xAA, 0xBB];
        let addr = buf.as_mut_ptr() as usize;
        assert!(write_hex(addr, "00 00 80 D2", "test_patch_1"));
        assert_eq!(&buf[..4], &[0x00, 0x00, 0x80, 0xD2]);
        assert!(revert("test_patch_1"));
        assert_eq!(&buf[..4], &[0x1F, 0x20, 0x03, 0xD5]);
    }
}
