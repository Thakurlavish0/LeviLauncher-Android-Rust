use std::env;
use std::path::PathBuf;

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();

    if target_os == "android" {
        println!("cargo:rustc-link-lib=log");
        println!("cargo:rustc-link-lib=android");
        println!("cargo:rustc-link-lib=dl");

        if env::var_os("CARGO_FEATURE_GLOSSHOOK").is_some() {
            let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
            let abi_dir = match target_arch.as_str() {
                "aarch64" => "ARM64",
                "arm" => "ARM",
                other => panic!("Unsupported Android arch for GlossHook: {}", other),
            };
            let lib_dir = manifest_dir.join("lib").join(abi_dir);
            println!("cargo:rustc-link-search=native={}", lib_dir.display());
            println!("cargo:rustc-link-lib=static=GlossHook");
            // libGlossHook.a uses NDK libc++ internals (std::__ndk1), already packaged by Gradle.
            println!("cargo:rustc-link-lib=c++_shared");
            println!("cargo:rerun-if-changed={}", lib_dir.join("libGlossHook.a").display());
        }
    }
}
