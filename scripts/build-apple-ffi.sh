#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET_FILTER="${1:-all}" # macos | ios | all
OUT_DIR="$ROOT_DIR/dist/apple-ffi"
HEADER_DIR="$ROOT_DIR/crates/autodub-ffi/include"

export PATH="$HOME/.cargo/bin:$PATH"
mkdir -p "$OUT_DIR"

build_macos() {
  echo "==> Building autodub-ffi static libraries for macOS (arm64 + x86_64)..."
  cargo build --release -p autodub-ffi --target aarch64-apple-darwin
  cargo build --release -p autodub-ffi --target x86_64-apple-darwin

  mkdir -p "$OUT_DIR/macos-universal"
  lipo -create \
    "$ROOT_DIR/target/aarch64-apple-darwin/release/libautodub_ffi.a" \
    "$ROOT_DIR/target/x86_64-apple-darwin/release/libautodub_ffi.a" \
    -output "$OUT_DIR/macos-universal/libautodub_ffi.a"

  rm -rf "$OUT_DIR/AutodubFFI-macOS.xcframework"
  xcodebuild -create-xcframework \
    -library "$OUT_DIR/macos-universal/libautodub_ffi.a" -headers "$HEADER_DIR" \
    -output "$OUT_DIR/AutodubFFI-macOS.xcframework"
  echo "==> Created $OUT_DIR/AutodubFFI-macOS.xcframework"
}

build_ios() {
  echo "==> Building autodub-ffi static libraries for iOS (device + simulator)..."
  cargo build --release -p autodub-ffi --target aarch64-apple-ios
  cargo build --release -p autodub-ffi --target aarch64-apple-ios-sim

  rm -rf "$OUT_DIR/AutodubFFI-iOS.xcframework"
  xcodebuild -create-xcframework \
    -library "$ROOT_DIR/target/aarch64-apple-ios/release/libautodub_ffi.a" -headers "$HEADER_DIR" \
    -library "$ROOT_DIR/target/aarch64-apple-ios-sim/release/libautodub_ffi.a" -headers "$HEADER_DIR" \
    -output "$OUT_DIR/AutodubFFI-iOS.xcframework"
  echo "==> Created $OUT_DIR/AutodubFFI-iOS.xcframework"
}

case "$TARGET_FILTER" in
  macos)
    build_macos
    ;;
  ios)
    build_ios
    ;;
  all)
    build_macos
    build_ios
    ;;
  *)
    echo "Usage: $0 [macos|ios|all]" >&2
    exit 1
    ;;
esac
