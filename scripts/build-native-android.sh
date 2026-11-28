#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
export RUST_MIN_STACK="${RUST_MIN_STACK:-16777216}"

cd "$ROOT_DIR/rust"

# 1. Host release library (used by JVM androidHostTest)
cargo build --release -p doc-engine-ffi

# 2. Android JNI libraries (arm64-v8a, x86_64)
cargo ndk -t arm64-v8a -t x86_64 -P 29 -o "$ROOT_DIR/src/androidMain/jniLibs" build --release -p doc-engine-ffi

echo "Native libraries built successfully."
