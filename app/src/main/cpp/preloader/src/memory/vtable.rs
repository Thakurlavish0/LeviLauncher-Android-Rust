//! Itanium C++ ABI RTTI vtable slot resolution (.rodata _ZTS -> .data.rel.ro typeinfo -> vtable).

use std::mem::size_of;

fn normalize_typeinfo_name(name: &str) -> &str {
    name.strip_prefix("_ZTS").unwrap_or(name)
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn read_usize(slice: &[u8], offset: usize) -> Option<usize> {
    let end = offset.checked_add(size_of::<usize>())?;
    if end > slice.len() {
        return None;
    }
    let mut bytes = [0u8; size_of::<usize>()];
    bytes.copy_from_slice(&slice[offset..end]);
    Some(usize::from_ne_bytes(bytes))
}

/// Core pure-Rust RTTI vtable lookup over raw `.rodata` and `.data.rel.ro` slices.
pub fn resolve_vtable_in_sections(
    rodata_base: usize,
    rodata: &[u8],
    relro_base: usize,
    relro: &[u8],
    type_info_name: &str,
    slot: usize,
) -> usize {
    let normalized = normalize_typeinfo_name(type_info_name);
    if normalized.is_empty() {
        return 0;
    }

    let mut needle = Vec::with_capacity(normalized.len() + 1);
    needle.extend_from_slice(normalized.as_bytes());
    needle.push(0);

    let name_offset = match find_bytes(rodata, &needle) {
        Some(off) => off,
        None => return 0,
    };
    let type_name_addr = rodata_base + name_offset;

    // 1. Locate typeinfo struct in .data.rel.ro: [vtable_ptr, type_name_ptr]
    let ptr_sz = size_of::<usize>();
    let mut type_info_addr = 0usize;
    let mut off = ptr_sz;
    while off + ptr_sz <= relro.len() {
        if read_usize(relro, off) == Some(type_name_addr) {
            type_info_addr = relro_base + off - ptr_sz;
            break;
        }
        off += ptr_sz;
    }
    if type_info_addr == 0 {
        return 0;
    }

    // 2. Locate primary vtable: [offset_to_top == 0, type_info_ptr, slot_0, slot_1, ...]
    let mut off = ptr_sz;
    while off + ptr_sz <= relro.len() {
        if read_usize(relro, off) == Some(type_info_addr)
            && read_usize(relro, off - ptr_sz) == Some(0)
        {
            let addr_point = off + ptr_sz;
            if let Some(slot_bytes) = slot.checked_mul(ptr_sz) {
                if let Some(slot_off) = addr_point.checked_add(slot_bytes) {
                    if let Some(val) = read_usize(relro, slot_off) {
                        if val != 0 {
                            return val;
                        }
                    }
                }
            }
        }
        off += ptr_sz;
    }

    0
}

pub fn resolve_vtable_function(module_name: &str, type_info_name: &str, slot: usize) -> usize {
    if module_name.is_empty() || type_info_name.is_empty() {
        return 0;
    }

    #[cfg(all(target_os = "android", feature = "glosshook"))]
    {
        use std::ffi::CString;
        let c_mod = match CString::new(module_name) {
            Ok(c) => c,
            Err(_) => return 0,
        };
        let c_rodata = CString::new(".rodata").unwrap();
        let c_relro = CString::new(".data.rel.ro").unwrap();

        let mut rodata_sz = 0usize;
        let rodata_addr =
            unsafe { crate::ffi::GlossGetLibSection(c_mod.as_ptr(), c_rodata.as_ptr(), &mut rodata_sz) };
        if rodata_addr == 0 || rodata_sz == 0 {
            return 0;
        }

        let mut relro_sz = 0usize;
        let relro_addr =
            unsafe { crate::ffi::GlossGetLibSection(c_mod.as_ptr(), c_relro.as_ptr(), &mut relro_sz) };
        if relro_addr == 0 || relro_sz == 0 {
            return 0;
        }

        let rodata = unsafe { std::slice::from_raw_parts(rodata_addr as *const u8, rodata_sz) };
        let relro = unsafe { std::slice::from_raw_parts(relro_addr as *const u8, relro_sz) };
        resolve_vtable_in_sections(rodata_addr, rodata, relro_addr, relro, type_info_name, slot)
    }

    #[cfg(not(all(target_os = "android", feature = "glosshook")))]
    {
        let _ = (module_name, type_info_name, slot);
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_synthetic_itanium_vtable() {
        let rodata = b"\x00\x006Player\x00";
        let rodata_base = 0x10000usize;
        let type_name_addr = rodata_base + 2;

        let relro_base = 0x20000usize;
        let type_info_addr = relro_base; // offset 0

        // Layout in relro:
        // [0]: typeinfo vptr (0x9999)
        // [1]: typeinfo name ptr (type_name_addr)
        // [2]: vtable offset_to_top (0)
        // [3]: vtable typeinfo ptr (type_info_addr)
        // [4]: slot 0 = 0xDEAD0000
        // [5]: slot 1 = 0xDEAD0004
        let words: [usize; 6] = [
            0x9999,
            type_name_addr,
            0,
            type_info_addr,
            0xDEAD_0000,
            0xDEAD_0004,
        ];
        let mut relro = Vec::new();
        for w in words {
            relro.extend_from_slice(&w.to_ne_bytes());
        }

        assert_eq!(
            resolve_vtable_in_sections(rodata_base, rodata, relro_base, &relro, "_ZTS6Player", 1),
            0xDEAD_0004
        );
    }
}
