//! Anchor-optimized IDA-style signature scanner with /proc/self/maps parsing and caching.

use std::collections::HashMap;
use std::ffi::CString;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::sync::{Mutex, Once};

use crate::ffi;

const MAX_EXACT_ANCHOR_SIZE: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatternByte {
    pub value: u8,
    pub mask: u8,
}

impl PatternByte {
    #[inline]
    pub fn matches(self, byte: u8) -> bool {
        (byte & self.mask) == self.value
    }

    #[inline]
    pub fn is_exact(self) -> bool {
        self.mask == 0xFF
    }
}

#[derive(Clone, Debug)]
pub struct ParsedPattern {
    pub bytes: Vec<PatternByte>,
    pub check_indices: Vec<usize>,
    pub anchor_index: usize,
    pub anchor_size: usize,
}

#[derive(Clone, Copy, Debug)]
struct MemoryRegion {
    start: usize,
    end: usize,
}

#[derive(Clone)]
struct ModuleInfo {
    regions: Vec<MemoryRegion>,
    handle: usize,
}

struct SigCache {
    modules: HashMap<String, ModuleInfo>,
    resolved: HashMap<String, usize>,
}

static CACHE_ONCE: Once = Once::new();
static mut CACHE: Option<Mutex<SigCache>> = None;

fn cache() -> &'static Mutex<SigCache> {
    CACHE_ONCE.call_once(|| unsafe {
        CACHE = Some(Mutex::new(SigCache {
            modules: HashMap::new(),
            resolved: HashMap::new(),
        }));
    });
    unsafe { CACHE.as_ref().unwrap() }
}

pub fn clear_cache() {
    if let Ok(mut guard) = cache().lock() {
        guard.modules.clear();
        guard.resolved.clear();
    }
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_token_pair(tok: &str) -> Option<PatternByte> {
    if tok == "?" || tok == "??" {
        return Some(PatternByte { value: 0, mask: 0 });
    }
    let bytes = tok.as_bytes();
    if bytes.len() != 2 {
        return None;
    }
    let mut value = 0u8;
    let mut mask = 0u8;
    for (i, &ch) in bytes.iter().enumerate() {
        let shift = (1 - i) * 4;
        if ch == b'?' {
            continue;
        }
        let digit = hex_nibble(ch)?;
        value |= digit << shift;
        mask |= 0x0F << shift;
    }
    Some(PatternByte { value, mask })
}

pub fn parse_pattern(signature: &str) -> Option<ParsedPattern> {
    let mut bytes = Vec::new();
    let mut check_indices = Vec::new();

    for token in signature.split_whitespace() {
        if let Some(pb) = parse_token_pair(token) {
            if pb.mask != 0 {
                check_indices.push(bytes.len());
            }
            bytes.push(pb);
        } else if token.len() % 2 == 0 {
            let mut idx = 0;
            while idx < token.len() {
                let pb = parse_token_pair(&token[idx..idx + 2])?;
                if pb.mask != 0 {
                    check_indices.push(bytes.len());
                }
                bytes.push(pb);
                idx += 2;
            }
        } else {
            return None;
        }
    }

    if bytes.is_empty() {
        return None;
    }

    let mut parsed = ParsedPattern {
        bytes,
        check_indices,
        anchor_index: 0,
        anchor_size: 1,
    };
    select_anchor(&mut parsed);
    Some(parsed)
}

fn select_anchor(pattern: &mut ParsedPattern) {
    if pattern.check_indices.is_empty() {
        return;
    }

    let mut best_start = 0usize;
    let mut best_size = 0usize;
    let mut i = 0usize;
    while i < pattern.bytes.len() {
        if !pattern.bytes[i].is_exact() {
            i += 1;
            continue;
        }
        let mut end = i + 1;
        while end < pattern.bytes.len() && pattern.bytes[end].is_exact() {
            end += 1;
        }
        let size = (end - i).min(MAX_EXACT_ANCHOR_SIZE);
        let start = end - size;
        if size > best_size || (size == best_size && start > best_start) {
            best_start = start;
            best_size = size;
        }
        i = end;
    }

    if best_size > 0 {
        pattern.anchor_index = best_start;
        pattern.anchor_size = best_size;
        return;
    }

    let mut best_idx = pattern.check_indices[0];
    let mut best_bits = pattern.bytes[best_idx].mask.count_ones();
    for &idx in &pattern.check_indices {
        let bits = pattern.bytes[idx].mask.count_ones();
        if bits > best_bits || (bits == best_bits && idx > best_idx) {
            best_idx = idx;
            best_bits = bits;
        }
    }
    pattern.anchor_index = best_idx;
    pattern.anchor_size = 1;
}

pub fn scan_slice(haystack: &[u8], pattern: &ParsedPattern) -> Option<usize> {
    let pat_len = pattern.bytes.len();
    if pat_len == 0 || haystack.len() < pat_len {
        return None;
    }
    if pattern.check_indices.is_empty() {
        return Some(0);
    }

    let last_anchor = haystack.len() - pat_len + pattern.anchor_index;
    let anchor_first = pattern.bytes[pattern.anchor_index];
    let mut cursor = pattern.anchor_index;

    while cursor <= last_anchor {
        if anchor_first.is_exact() {
            match haystack[cursor..=last_anchor]
                .iter()
                .position(|&b| b == anchor_first.value)
            {
                Some(rel) => cursor += rel,
                None => return None,
            }
        } else if !anchor_first.matches(haystack[cursor]) {
            cursor += 1;
            continue;
        }

        // Verify full anchor
        let mut anchor_ok = true;
        for k in 1..pattern.anchor_size {
            if !pattern.bytes[pattern.anchor_index + k].matches(haystack[cursor + k]) {
                anchor_ok = false;
                break;
            }
        }

        if anchor_ok {
            let candidate = cursor - pattern.anchor_index;
            let mut full_ok = true;
            for &idx in &pattern.check_indices {
                if idx >= pattern.anchor_index && idx < pattern.anchor_index + pattern.anchor_size {
                    continue;
                }
                if !pattern.bytes[idx].matches(haystack[candidate + idx]) {
                    full_ok = false;
                    break;
                }
            }
            if full_ok {
                return Some(candidate);
            }
        }
        cursor += 1;
    }

    None
}

fn load_module_info(module_name: &str) -> Option<ModuleInfo> {
    let file = File::open("/proc/self/maps").ok()?;
    let reader = BufReader::new(file);
    let mut regions: Vec<MemoryRegion> = Vec::new();

    for line in reader.lines().flatten() {
        if !line.contains(module_name) {
            continue;
        }
        let mut parts = line.split_whitespace();
        let range = match parts.next() {
            Some(r) => r,
            None => continue,
        };
        let perms = match parts.next() {
            Some(p) => p,
            None => continue,
        };
        if !perms.starts_with('r') {
            continue;
        }
        let mut bounds = range.split('-');
        let start = match bounds.next().and_then(|s| usize::from_str_radix(s, 16).ok()) {
            Some(v) => v,
            None => continue,
        };
        let end = match bounds.next().and_then(|s| usize::from_str_radix(s, 16).ok()) {
            Some(v) if v > start => v,
            _ => continue,
        };
        if let Some(last) = regions.last_mut() {
            if last.end == start {
                last.end = end;
                continue;
            }
        }
        regions.push(MemoryRegion { start, end });
    }

    if regions.is_empty() {
        return None;
    }

    let handle = CString::new(module_name)
        .ok()
        .map(|c| unsafe {
            let h = ffi::dlopen(c.as_ptr(), ffi::RTLD_LAZY | ffi::RTLD_NOLOAD);
            if !h.is_null() {
                h as usize
            } else {
                ffi::dlopen(c.as_ptr(), ffi::RTLD_LAZY) as usize
            }
        })
        .unwrap_or(0);

    Some(ModuleInfo { regions, handle })
}

pub fn resolve_signature(module_name: &str, signature: &str) -> usize {
    if module_name.is_empty() || signature.is_empty() {
        return 0;
    }

    let key = format!("{}::{}", module_name, signature);
    if let Ok(guard) = cache().lock() {
        if let Some(&addr) = guard.resolved.get(&key) {
            return addr;
        }
    }

    let module = {
        let cached = cache()
            .lock()
            .ok()
            .and_then(|g| g.modules.get(module_name).cloned());
        match cached {
            Some(m) => m,
            None => match load_module_info(module_name) {
                Some(m) => {
                    if let Ok(mut g) = cache().lock() {
                        g.modules.insert(module_name.to_string(), m.clone());
                    }
                    m
                }
                None => return 0,
            },
        }
    };

    // First try dlsym if signature is a symbol name
    if module.handle != 0 {
        if let Ok(c_sym) = CString::new(signature) {
            let sym = unsafe { ffi::dlsym(module.handle as *mut _, c_sym.as_ptr()) };
            if !sym.is_null() {
                let addr = sym as usize;
                if let Ok(mut g) = cache().lock() {
                    g.resolved.insert(key, addr);
                }
                return addr;
            }
        }
    }

    // Fall back to byte-pattern scanning across readable mapped regions
    let mut found = 0usize;
    if let Some(pattern) = parse_pattern(signature) {
        for region in &module.regions {
            let len = region.end.saturating_sub(region.start);
            if len < pattern.bytes.len() {
                continue;
            }
            let slice = unsafe { std::slice::from_raw_parts(region.start as *const u8, len) };
            if let Some(offset) = scan_slice(slice, &pattern) {
                found = region.start + offset;
                break;
            }
        }
    }

    if let Ok(mut g) = cache().lock() {
        g.resolved.insert(key, found);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_wildcard_and_nibble_patterns() {
        let hay: [u8; 16] = [
            0x00, 0xFD, 0x7B, 0xBA, 0xA9, 0xFC, 0x6F, 0x01, 0xA9, 0xF4, 0x4F, 0x02, 0xA9, 0x11,
            0x22, 0x33,
        ];
        let pat = parse_pattern("FD 7B ?? A9 FC 6? 01 A9").expect("valid pattern");
        assert_eq!(scan_slice(&hay, &pat), Some(1));

        let no_match = parse_pattern("FD 7B ?? AA FC 6F").expect("valid pattern");
        assert_eq!(scan_slice(&hay, &no_match), None);
    }
}
