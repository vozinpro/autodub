#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
export MACOSX_DEPLOYMENT_TARGET="13.0"

ARCH="${1:-arm64}" # arm64 | universal
OUT_DIR="$ROOT_DIR/dist"
APP_BUNDLE="$OUT_DIR/AutoDubTranslate.app"
CONTENTS="$APP_BUNDLE/Contents"
MACOS_BIN="$CONTENTS/MacOS/AutoDubTranslate"

mkdir -p "$OUT_DIR"

echo "==> Building autodub-ffi staticlib for macOS..."
if [ "$ARCH" = "universal" ]; then
  cargo build --release -p autodub-ffi --target aarch64-apple-darwin
  cargo build --release -p autodub-ffi --target x86_64-apple-darwin
  FFI_LIB="$OUT_DIR/libautodub_ffi-universal.a"
  lipo -create \
    "$ROOT_DIR/target/aarch64-apple-darwin/release/libautodub_ffi.a" \
    "$ROOT_DIR/target/x86_64-apple-darwin/release/libautodub_ffi.a" \
    -output "$FFI_LIB"
  SWIFT_TARGET="arm64-apple-macosx13.0"
else
  cargo build --release -p autodub-ffi --target aarch64-apple-darwin
  FFI_LIB="$ROOT_DIR/target/aarch64-apple-darwin/release/libautodub_ffi.a"
  SWIFT_TARGET="arm64-apple-macosx13.0"
fi

echo "==> Compiling native SwiftUI macOS app..."
rm -rf "$APP_BUNDLE"
mkdir -p "$CONTENTS/MacOS" "$CONTENTS/Resources"
cp "$ROOT_DIR/apps/autodub-macos/Info.plist" "$CONTENTS/Info.plist"
printf "APPL????" > "$CONTENTS/PkgInfo"

if [ -f "$ROOT_DIR/apps/autodub-tauri/src-tauri/icons/icon.icns" ]; then
  cp "$ROOT_DIR/apps/autodub-tauri/src-tauri/icons/icon.icns" "$CONTENTS/Resources/AppIcon.icns"
elif [ -f "$ROOT_DIR/apps/autodub-tauri/src-tauri/icons/128x128.png" ]; then
  ICONSET="/tmp/autodub_appicon.iconset"
  rm -rf "$ICONSET" && mkdir -p "$ICONSET"
  SRC_PNG="$ROOT_DIR/apps/autodub-tauri/src-tauri/icons/128x128.png"
  sips -z 16 16 "$SRC_PNG" --out "$ICONSET/icon_16x16.png" >/dev/null 2>&1 || true
  sips -z 32 32 "$SRC_PNG" --out "$ICONSET/icon_16x16@2x.png" >/dev/null 2>&1 || true
  sips -z 32 32 "$SRC_PNG" --out "$ICONSET/icon_32x32.png" >/dev/null 2>&1 || true
  sips -z 128 128 "$SRC_PNG" --out "$ICONSET/icon_128x128.png" >/dev/null 2>&1 || true
  iconutil -c icns "$ICONSET" -o "$CONTENTS/Resources/AppIcon.icns" >/dev/null 2>&1 || true
  rm -rf "$ICONSET"
fi

swiftc \
  -O \
  -parse-as-library \
  -target "$SWIFT_TARGET" \
  -I "$ROOT_DIR/crates/autodub-ffi/include" \
  -Xcc "-fmodule-map-file=$ROOT_DIR/crates/autodub-ffi/include/module.modulemap" \
  "$ROOT_DIR/crates/autodub-ffi/swift/AutoDubCoreBridge.swift" \
  "$ROOT_DIR/crates/autodub-ffi/swift/SharedSpeechEngine.swift" \
  "$ROOT_DIR/apps/autodub-macos/Sources/MacBrowserMonitor.swift" \
  "$ROOT_DIR/apps/autodub-macos/Sources/SubtitleOverlayPanel.swift" \
  "$ROOT_DIR/apps/autodub-macos/Sources/AutoDubMacApp.swift" \
  "$FFI_LIB" \
  -framework AppKit \
  -framework SwiftUI \
  -framework AVFoundation \
  -framework ApplicationServices \
  -framework IOKit \
  -framework Security \
  -framework SystemConfiguration \
  -o "$MACOS_BIN"

chmod +x "$MACOS_BIN"
echo "==> Ad-hoc code signing AutoDubTranslate.app..."
codesign --force --deep --sign - "$APP_BUNDLE"

echo "==> Built macOS app bundle: $APP_BUNDLE"
