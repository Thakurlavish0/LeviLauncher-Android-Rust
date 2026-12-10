#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PRELOADER_DIR="${ROOT_DIR}/app/src/main/cpp/preloader"
OUT_JNI="${ROOT_DIR}/app/src/main/jniLibs"
GLOSSHOOK_ARM64="${PRELOADER_DIR}/lib/ARM64/libGlossHook.a"
GLOSSHOOK_ARM64_URL="https://raw.githubusercontent.com/LiteLDev/preloader-android/main/lib/ARM64/libGlossHook.a"
GLOSSHOOK_ARM64_SHA256="5645d406d1ce25ba3997acc077be3a93c18028ae8d4d152be0eeb67f8fb57801"

mkdir -p "${OUT_JNI}" "${PRELOADER_DIR}/lib/ARM64"

if [ ! -f "${GLOSSHOOK_ARM64}" ]; then
  echo "Fetching libGlossHook.a (ARM64) from LiteLDev/preloader-android..."
  curl -fsSL "${GLOSSHOOK_ARM64_URL}" -o "${GLOSSHOOK_ARM64}"
  echo "${GLOSSHOOK_ARM64_SHA256}  ${GLOSSHOOK_ARM64}" | sha256sum -c -
fi

cargo ndk -t arm64-v8a -o "${OUT_JNI}" \
  build --manifest-path "${PRELOADER_DIR}/Cargo.toml" \
  --release --features glosshook

ls -lh "${OUT_JNI}/arm64-v8a/libpreloader.so"
