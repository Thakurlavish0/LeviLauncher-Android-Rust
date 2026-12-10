//! Mod manifest.json parser and path-traversal validator.

use std::ffi::CString;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::json;
use crate::logger;
use crate::PL_ABI_VERSION;

const MANIFEST_FILE_NAME: &str = "manifest.json";
const PRELOAD_NATIVE_TYPE: &str = "preload-native";

#[repr(C)]
pub struct PlModInfoV1 {
    pub struct_size: u32,
    pub abi_version: u32,
    pub mod_id: *const std::os::raw::c_char,
    pub display_name: *const std::os::raw::c_char,
    pub author: *const std::os::raw::c_char,
    pub version: *const std::os::raw::c_char,
    pub entry_path: *const std::os::raw::c_char,
    pub entry_file_name: *const std::os::raw::c_char,
    pub library_path: *const std::os::raw::c_char,
    pub icon_path: *const std::os::raw::c_char,
    pub manifest_path: *const std::os::raw::c_char,
    pub mod_root_path: *const std::os::raw::c_char,
}

pub struct RuntimeModInfo {
    pub mod_id: String,
    pub display_name: String,
    pub author: String,
    pub version: String,
    pub entry_path: String,
    pub entry_file_name: String,
    pub library_path: String,
    pub icon_path: String,
    pub manifest_path: String,
    pub mod_root_path: String,
    // Backing CStrings kept alive for the lifetime of RuntimeModInfo
    c_mod_id: CString,
    c_display_name: CString,
    c_author: CString,
    c_version: CString,
    c_entry_path: CString,
    c_entry_file_name: CString,
    c_library_path: CString,
    c_icon_path: CString,
    c_manifest_path: CString,
    c_mod_root_path: CString,
}

impl RuntimeModInfo {
    pub fn as_c_info(&self) -> PlModInfoV1 {
        PlModInfoV1 {
            struct_size: std::mem::size_of::<PlModInfoV1>() as u32,
            abi_version: PL_ABI_VERSION,
            mod_id: self.c_mod_id.as_ptr(),
            display_name: self.c_display_name.as_ptr(),
            author: self.c_author.as_ptr(),
            version: self.c_version.as_ptr(),
            entry_path: self.c_entry_path.as_ptr(),
            entry_file_name: self.c_entry_file_name.as_ptr(),
            library_path: self.c_library_path.as_ptr(),
            icon_path: self.c_icon_path.as_ptr(),
            manifest_path: self.c_manifest_path.as_ptr(),
            mod_root_path: self.c_mod_root_path.as_ptr(),
        }
    }
}

fn cstr(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap()
}

pub fn is_safe_relative_path(path: &Path) -> bool {
    if path.as_os_str().is_empty() || path.is_absolute() {
        return false;
    }
    let mut has_component = false;
    for comp in path.components() {
        match comp {
            Component::Normal(seg) if !seg.is_empty() => has_component = true,
            _ => return false,
        }
    }
    has_component
}

fn ends_with_so(name: &str) -> bool {
    name.len() > 3 && name.ends_with(".so")
}

pub fn normalize_library_path(path: &Path) -> String {
    if let Ok(canon) = fs::canonicalize(path) {
        return canon.to_string_lossy().into_owned();
    }
    path.to_string_lossy().into_owned()
}

pub fn parse_mod_directory(mod_dir: &Path) -> Option<RuntimeModInfo> {
    let manifest_path = mod_dir.join(MANIFEST_FILE_NAME);
    if !manifest_path.is_file() {
        return None;
    }

    let content = fs::read_to_string(&manifest_path).ok()?;
    let root = match json::parse(&content) {
        Ok(v) => v,
        Err(e) => {
            logger::warn(&format!(
                "Failed to parse manifest {}: {}",
                manifest_path.display(),
                e
            ));
            return None;
        }
    };

    if root.get_str("type") != Some(PRELOAD_NATIVE_TYPE) {
        return None;
    }

    let raw_entry = root.get_str("entry")?;
    if raw_entry.is_empty() {
        return None;
    }
    let entry_path = raw_entry.replace('\\', "/");
    let rel_entry = Path::new(&entry_path);
    if !is_safe_relative_path(rel_entry) {
        logger::warn(&format!(
            "Rejected unsafe mod entry path '{}' in {}",
            entry_path,
            manifest_path.display()
        ));
        return None;
    }

    let entry_file = mod_dir.join(rel_entry);
    if !entry_file.is_file() {
        logger::warn(&format!(
            "Mod entry {} declared in {} does not exist",
            entry_file.display(),
            manifest_path.display()
        ));
        return None;
    }

    let entry_file_name = entry_file
        .file_name()?
        .to_string_lossy()
        .into_owned();
    if !ends_with_so(&entry_file_name) {
        logger::warn(&format!(
            "Mod entry {} is not a .so file",
            entry_file.display()
        ));
        return None;
    }

    let mut icon_path = root.get_str("icon").unwrap_or("").replace('\\', "/");
    if !icon_path.is_empty() {
        let rel_icon = Path::new(&icon_path);
        if !is_safe_relative_path(rel_icon) || !mod_dir.join(rel_icon).is_file() {
            icon_path.clear();
        }
    }

    let mod_id = mod_dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "unknown".into());

    let display_name = root
        .get_str("name")
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| mod_id.clone());

    let author = root.get_str("author").unwrap_or("").to_string();
    let version = root.get_str("version").unwrap_or("").to_string();
    let library_path = entry_file.to_string_lossy().into_owned();
    let manifest_path_str = manifest_path.to_string_lossy().into_owned();
    let mod_root_path = mod_dir.to_string_lossy().into_owned();

    Some(RuntimeModInfo {
        c_mod_id: cstr(&mod_id),
        c_display_name: cstr(&display_name),
        c_author: cstr(&author),
        c_version: cstr(&version),
        c_entry_path: cstr(&entry_path),
        c_entry_file_name: cstr(&entry_file_name),
        c_library_path: cstr(&library_path),
        c_icon_path: cstr(&icon_path),
        c_manifest_path: cstr(&manifest_path_str),
        c_mod_root_path: cstr(&mod_root_path),
        mod_id,
        display_name,
        author,
        version,
        entry_path,
        entry_file_name,
        library_path,
        icon_path,
        manifest_path: manifest_path_str,
        mod_root_path,
    })
}

pub fn find_mod_root_for_library(library_path: &Path) -> Option<PathBuf> {
    if !library_path.is_file() {
        return None;
    }
    let mut current = library_path.parent()?;
    loop {
        if parse_mod_directory(current).is_some() {
            return Some(current.to_path_buf());
        }
        match current.parent() {
            Some(parent) if parent != current => current = parent,
            _ => return None,
        }
    }
}

pub fn create_runtime_mod_info(
    library_path: &Path,
    source_mod_dir: Option<&Path>,
) -> Option<RuntimeModInfo> {
    let mod_root = match source_mod_dir {
        Some(dir) => dir.to_path_buf(),
        None => find_mod_root_for_library(library_path)?,
    };
    parse_mod_directory(&mod_root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_path_traversal() {
        assert!(!is_safe_relative_path(Path::new("../evil.so")));
        assert!(!is_safe_relative_path(Path::new("/abs/evil.so")));
        assert!(!is_safe_relative_path(Path::new("./evil.so")));
        assert!(is_safe_relative_path(Path::new("libmod.so")));
        assert!(is_safe_relative_path(Path::new("libs/arm64-v8a/libmod.so")));
    }

    #[test]
    fn parses_valid_manifest_directory() {
        let dir = std::env::temp_dir().join("preloader_rs_manifest_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("libdemo.so"), b"ELF").unwrap();
        fs::write(
            dir.join("manifest.json"),
            r#"{"name":"Demo","type":"preload-native","entry":"libdemo.so","author":"Tester","version":"1.0.0"}"#,
        )
        .unwrap();

        let info = create_runtime_mod_info(&dir.join("libdemo.so"), None)
            .expect("should parse manifest");
        assert_eq!(info.display_name, "Demo");
        assert_eq!(info.author, "Tester");
        assert_eq!(info.version, "1.0.0");
        assert_eq!(info.entry_file_name, "libdemo.so");
        let _ = fs::remove_dir_all(&dir);
    }
}
