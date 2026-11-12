#!/bin/sh
# Builds yaklet.app, a double-clickable macOS app with its icon, into
# target/release/yaklet.app.
#
# The app connects to $YAKLET_SERVER when started from a terminal; opened
# from Finder it uses the default server baked into the build.
set -eu

root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"

cargo build --release -p yaklet

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
app="target/release/yaklet.app"

# Start from a clean bundle each time.
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/yaklet "$app/Contents/MacOS/yaklet"
cp crates/app/assets/yaklet.icns "$app/Contents/Resources/yaklet.icns"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>yaklet</string>
  <key>CFBundleDisplayName</key>
  <string>yaklet</string>
  <key>CFBundleIdentifier</key>
  <string>dev.yaklet.desktop</string>
  <key>CFBundleExecutable</key>
  <string>yaklet</string>
  <key>CFBundleIconFile</key>
  <string>yaklet</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>$version</string>
  <key>CFBundleVersion</key>
  <string>$version</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.business</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

echo "built $root/$app"
