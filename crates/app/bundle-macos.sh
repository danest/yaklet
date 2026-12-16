#!/bin/sh
# Builds yaklet.app, a double-clickable macOS app with its icon, into
# target/release/yaklet.app.
#
# Bake in your server by setting YAKLET_SERVER as you run it:
#
#     YAKLET_SERVER=https://chat.example.com crates/app/bundle-macos.sh
#
# Opened from Finder, the app connects to that server. Started from a
# terminal, YAKLET_SERVER set then wins. Without it, the app looks for a
# development server on localhost:8787.
#
# `bundle-macos.sh debug` builds a development build into
# target/debug/yaklet.app instead, quietly: script/app runs it that way so it
# can post notifications.
set -eu

root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"

if [ "${1:-}" = "debug" ]; then
  profile="debug"
  name="yaklet dev"
  identifier="dev.yaklet.desktop.dev"
  cargo build -p yaklet
else
  profile="release"
  name="yaklet"
  identifier="dev.yaklet.desktop"
  if [ -z "${YAKLET_SERVER:-}" ]; then
    echo "note: YAKLET_SERVER isn't set, so this app will look for a server on localhost:8787." >&2
  fi
  cargo build --release -p yaklet
fi

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
app="target/$profile/yaklet.app"

# Start from a clean bundle each time. `cp -c` clones the file rather than
# copying it, which is instant for a large development build.
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp -c "target/$profile/yaklet" "$app/Contents/MacOS/yaklet" 2>/dev/null ||
  cp "target/$profile/yaklet" "$app/Contents/MacOS/yaklet"
cp crates/app/assets/yaklet.icns "$app/Contents/Resources/yaklet.icns"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>$name</string>
  <key>CFBundleDisplayName</key>
  <string>$name</string>
  <key>CFBundleIdentifier</key>
  <string>$identifier</string>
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
  <key>NSMicrophoneUsageDescription</key>
  <string>For voice calls, recordings you choose to send, and local dictation.</string>
  <key>NSCameraUsageDescription</key>
  <string>Record a video clip to review before sharing it in chat.</string>
</dict>
</plist>
EOF

# Sign it as a whole, ad hoc, so macOS knows it by its bundle identifier.
# Unsigned, it refuses the app notifications, and remembers refusing.
codesign --force --sign - "$app"

[ "$profile" = "debug" ] || echo "built $root/$app"
