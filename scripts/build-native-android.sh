#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
export RUST_MIN_STACK="${RUST_MIN_STACK:-16777216}"

rm -rf "$ROOT_DIR/src/androidMain/jniLibs/x86_64"
cd "$ROOT_DIR/rust"

# 1. Host release library (used by JVM androidHostTest)
cargo build --release -p doc-engine-ffi

# 2. Android JNI library (arm64-v8a only) rebuilt with minimal std & panic=immediate-abort
if rustc --version | grep -q nightly; then
  cargo ndk -t arm64-v8a -P 29 -o "$ROOT_DIR/src/androidMain/jniLibs" \
    build --release -p doc-engine-ffi \
    -Z build-std=std,panic_abort -Z build-std-features=optimize_for_size
else
  cargo +nightly ndk -t arm64-v8a -P 29 -o "$ROOT_DIR/src/androidMain/jniLibs" \
    build --release -p doc-engine-ffi \
    -Z build-std=std,panic_abort -Z build-std-features=optimize_for_size
fi

echo "Native libraries built successfully."
