#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
CORE="$ROOT/crates/unison-core"
OUT="$ROOT/apps/ios/Frameworks/UnisonCore.xcframework"

echo "Building unison-core for iOS device (aarch64-apple-ios)..."
(cd "$CORE" && cargo build --release --target aarch64-apple-ios)

echo "Building unison-core for iOS simulator (aarch64-apple-ios-sim)..."
(cd "$CORE" && cargo build --release --target aarch64-apple-ios-sim)

echo "Creating UnisonCore.xcframework..."
rm -rf "$OUT"
mkdir -p "$(dirname "$OUT")"
xcodebuild -create-xcframework \
  -library "$CORE/target/aarch64-apple-ios/release/libunison_core.a" \
  -headers "$CORE/include" \
  -library "$CORE/target/aarch64-apple-ios-sim/release/libunison_core.a" \
  -headers "$CORE/include" \
  -output "$OUT"

echo "Done: $OUT"
