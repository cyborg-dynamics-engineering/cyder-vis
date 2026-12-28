#!/bin/bash
# Build an ad-hoc signed universal application for local use and CI testing.
set -euo pipefail
cd "$(dirname "$0")/.."
host=$(rustc -vV | awk '/^host:/ {print $2}')
case "$host" in
  aarch64-apple-darwin) other=x86_64-apple-darwin ;;
  x86_64-apple-darwin) other=aarch64-apple-darwin ;;
  *) echo "Build the macOS app on a Mac with Rust and Xcode Command Line Tools." >&2; exit 1 ;;
esac

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}"
cargo build --locked --release --bin cydervis
cargo build --locked --release --bin cydervis --target "$other"
binary="$CARGO_TARGET_DIR/release/cydervis"
version=$("$binary" --version | awk '/^CyderVis / {print $2}')
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]

mkdir -p dist
stage=$(mktemp -d "dist/.macos.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/CyderVis.app"
resources="$app/Contents/Resources"
icons="$stage/CyderVis.iconset"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers" "$resources" "$icons"
python3 packaging/build-canserver.py "$app/Contents/Helpers/canserver"
exe="$app/Contents/MacOS/cydervis"
lipo -create "$binary" "$CARGO_TARGET_DIR/$other/release/cydervis" -output "$exe"
lipo "$exe" -verify_arch arm64 x86_64

for size in 16 32 128 256 512; do
  sips -z "$size" "$size" assets/icon.png --out "$icons/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" assets/icon.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns -o "$resources/CyderVis.icns" "$icons"
cp -R LICENSE-APACHE LICENSE-MIT NOTICE ATTRIBUTION.md licenses "$resources/"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>CyderVis</string>
  <key>CFBundleIdentifier</key><string>com.cyborgdynamics.CyderVis</string>
  <key>CFBundleExecutable</key><string>cydervis</string>
  <key>CFBundleIconFile</key><string>CyderVis.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --deep --strict --verbose=2 "$app"
unset CYDERVIS_CANSERVER
test "$("$exe" canserver --version)" = "canserver $(tail -1 packaging/cyder-can-utils-versions.txt)"
test "$("$exe" --version)" = "CyderVis $version"
archive="cydervis-$version-macos-universal.zip"
ditto -c -k --keepParent "$app" "$stage/$archive"
mv "$stage/$archive" "dist/$archive"
echo "Built dist/$archive"
