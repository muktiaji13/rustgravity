#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
CRATE_DIR="${ROOT_DIR}/daemon/termux-agy-bridge"
OUT_DIR="${ROOT_DIR}/app/src/main/assets/bin/arm64-v8a"

NDK_HOME="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-${HOME}/.android-sdk/ndk/26.1.10909125}}"
LLVM_BIN="${NDK_HOME}/toolchains/llvm/prebuilt/linux-x86_64/bin"
CLANG_BIN="${LLVM_BIN}/aarch64-linux-android24-clang"
REMAP_FLAGS="--remap-path-prefix=${ROOT_DIR}=/src --remap-path-prefix=${HOME}/.cargo=/cargo --remap-path-prefix=${HOME}/.rustup=/rustup --remap-path-prefix=${HOME}=/home/builder"

HAS_ANDROID_TARGET=0
if rustup target list --installed 2>/dev/null | grep -qx "aarch64-linux-android"; then
  HAS_ANDROID_TARGET=1
fi

if [[ -x "${CLANG_BIN}" && "${HAS_ANDROID_TARGET}" == "1" ]]; then
  echo "==> Building termux-agy-bridge (aarch64-linux-android via NDK)..."
  TARGET="aarch64-linux-android"
  (
    cd "${CRATE_DIR}"
    export CC_aarch64_linux_android="${CLANG_BIN}"
    export AR_aarch64_linux_android="${LLVM_BIN}/llvm-ar"
    export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="${CLANG_BIN}"
    export CARGO_TARGET_AARCH64_LINUX_ANDROID_AR="${LLVM_BIN}/llvm-ar"
    export RUSTFLAGS="${REMAP_FLAGS}"
    cargo build --release --target "${TARGET}"
  )
  BIN_SRC="${CRATE_DIR}/target/${TARGET}/release/termux-agy-bridge"
else
  echo "==> Building termux-agy-bridge (aarch64-unknown-linux-musl static via rust-lld)..."
  TARGET="aarch64-unknown-linux-musl"
  SYSROOT="$(rustc --print sysroot)"
  LLD_BIN="$(find "${SYSROOT}/lib/rustlib" -maxdepth 3 -name rust-lld -type f 2>/dev/null | head -n1 || true)"
  if [[ -z "${LLD_BIN}" ]]; then
    if command -v rust-lld >/dev/null 2>&1; then
      LLD_BIN="$(command -v rust-lld)"
    elif command -v ld.lld >/dev/null 2>&1; then
      LLD_BIN="$(command -v ld.lld)"
    else
      echo "Error: rust-lld or ld.lld not found (checked sysroot=${SYSROOT} and PATH)." >&2
      exit 1
    fi
  fi
  (
    cd "${CRATE_DIR}"
    export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="${LLD_BIN}"
    export RUSTFLAGS="${REMAP_FLAGS} -C target-feature=+crt-static -C strip=symbols"
    cargo build --release --target "${TARGET}"
  )
  BIN_SRC="${CRATE_DIR}/target/${TARGET}/release/termux-agy-bridge"
fi

mkdir -p "${OUT_DIR}"
cp "${BIN_SRC}" "${OUT_DIR}/termux-agy-bridge"
STRIP_BIN="${LLVM_BIN}/llvm-strip"
if [[ -x "${STRIP_BIN}" ]]; then
  "${STRIP_BIN}" --strip-unneeded "${OUT_DIR}/termux-agy-bridge"
elif command -v strip >/dev/null 2>&1; then
  strip "${OUT_DIR}/termux-agy-bridge" || true
fi
chmod 755 "${OUT_DIR}/termux-agy-bridge"

file "${OUT_DIR}/termux-agy-bridge"
ls -lh "${OUT_DIR}/termux-agy-bridge"
