#!/bin/sh
# Builds "dist/SD Scope.app". Run on a Mac with Rust installed (https://rustup.rs).
set -e
cd "$(dirname "$0")/.."
cargo build --release --bin sdscope

app="dist/SD Scope.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/sdscope "$app/Contents/MacOS/sdscope"

icons=$(mktemp -d)/icon.iconset
mkdir -p "$icons"
for s in 16 32 128 256; do
  sips -z $s $s assets/logo.png --out "$icons/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) assets/logo.png --out "$icons/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/icon.icns"

cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>SD Scope</string>
  <key>CFBundleIdentifier</key><string>sdscope</string>
  <key>CFBundleExecutable</key><string>sdscope</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
echo "Built $app"
