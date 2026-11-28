#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR/rust"

cargo build --release -p doc-engine-ffi --no-default-features --features "pdf,word" --target aarch64-apple-ios
cargo build --release -p doc-engine-ffi --no-default-features --features "pdf,word" --target aarch64-apple-ios-sim

OUT_DIR="$ROOT_DIR/build/ios-native"
rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"

xcodebuild -create-xcframework \
  -library "$ROOT_DIR/rust/target/aarch64-apple-ios/release/libdoc_engine.a" \
  -headers "$ROOT_DIR/rust/crates/doc-engine-ffi/include" \
  -library "$ROOT_DIR/rust/target/aarch64-apple-ios-sim/release/libdoc_engine.a" \
  -headers "$ROOT_DIR/rust/crates/doc-engine-ffi/include" \
  -output "$OUT_DIR/DocEngineNative.xcframework"

echo "Built $OUT_DIR/DocEngineNative.xcframework"
