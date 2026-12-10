# preloader-rs

Pure Rust rewrite of [LiteLDev/preloader-android](https://github.com/LiteLDev/preloader-android) exposing a **versioned, ABI-stable C ABI (`PL_ABI_VERSION = 1`)** with zero external Cargo dependencies.

## Architecture

- **Zero external crates**: Uses only Rust `std` and minimal POSIX/Android/JNI/GlossHook FFI declarations (`src/ffi.rs`) so builds work offline and stay small.
- **Versioned C ABI (`include/preloader_c.h`, `src/c_abi.rs`)**: All public structs carry `struct_size` (and `abi_version` on `PlModInfoV1`). Mods can be written in Rust, C, or C++ without `libc++` STL coupling.
- **LeviLauncher-Android JNI compatibility (`src/jni_bridge.rs`)**: Exports `JNI_OnLoad` plus the `ModManager`, `ExternalModBridge`, `MinecraftRuntimePreparer`, and `PreloaderInput` native JNI entry points.
- **Core subsystems**:
  - `src/manifest.rs` — `manifest.json` parser (`type == "preload-native"`) with path-traversal rejection.
  - `src/mod_manager.rs` — `dlopen`/`dlsym` loader, `PLMod_GetAbiVersion` gate, `PLMod_Load`/`Enable`/`Disable`/`Unload` lifecycle (plus legacy `LeviMod_Load`).
  - `src/memory/signature.rs` — Anchor-optimized IDA-style pattern scanner with `/proc/self/maps` parsing, `dlsym` fast-path, and caching.
  - `src/memory/patch.rs` — `/proc/self/maps` readability verification, `mprotect` RWX, instruction-cache flush, and named patch revert.
  - `src/memory/hook.rs` — Priority-ordered hook chain manager (links `libGlossHook.a` when `--features glosshook` is enabled on Android).
  - `src/memory/vtable.rs` — Itanium C++ RTTI vtable slot resolver (`.rodata` `_ZTS` -> `.data.rel.ro` `typeinfo` -> primary vtable slot).
  - `src/mod_menu.rs` & `src/input.rs` — ModMenu modules/configs/buttons/HUD draw commands and touch/key/mouse input listeners.

## Building for Android (ARM64)

1. Run `./scripts/build_rust_preloader.sh` (automatically fetches & verifies `libGlossHook.a` for ARM64 and builds `app/src/main/jniLibs/arm64-v8a/libpreloader.so`).
2. Or manually:
   ```bash
   rustup target add aarch64-linux-android
   cargo install cargo-ndk
   cargo ndk -t arm64-v8a -o ./jniLibs build --release --features glosshook
   ```

## Running Host Unit Tests

```bash
cargo test
```
