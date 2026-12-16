#!/bin/bash
# Minimal Simulator build using the iOS SDK and Swift compiler. No signing team required.
set -euo pipefail
cd "$(dirname "$0")"
dev=$(xcode-select -p)
tools="$dev/Toolchains/XcodeDefault.xctoolchain/usr/bin"
sdk="$dev/Platforms/iPhoneSimulator.platform/Developer/SDKs/iPhoneSimulator.sdk"
app="$PWD/build/Yaklet.app"
mkdir -p "$app"
test_args=()
if [[ "${YAKLET_FIXTURE:-}" == 1 ]]; then
    test_args=(-D YAKLET_TEST Tests/Fixture.swift)
fi
cat > build/simulator.entitlements <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
    <key>application-identifier</key><string>SIMULATOR1.chat.yaklet.Yaklet.debug</string>
    <key>keychain-access-groups</key><array><string>SIMULATOR1.chat.yaklet.Yaklet.debug</string></array>
</dict></plist>
PLIST
"$tools/swiftc" -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __entitlements -Xlinker build/simulator.entitlements -sdk "$sdk" -target "$(uname -m)-apple-ios17.0-simulator" -swift-version 5 -D DEBUG -parse-as-library ${test_args[@]+"${test_args[@]}"} Yaklet/*.swift -o "$app/Yaklet"
cp Yaklet/Info.plist "$app/Info.plist"
info="$app/Info.plist"
if [[ "${YAKLET_GENERIC:-}" == 1 ]]; then
    plutil -replace YAKLET_API -string '' "$info"
    plutil -replace YAKLET_WEB -string '' "$info"
else
    plutil -replace YAKLET_API -string "${YAKLET_API:-http://localhost:8787}" "$info"
    plutil -replace YAKLET_WEB -string "${YAKLET_WEB:-http://localhost:3000}" "$info"
fi
for setting in YAKLET_RELAY_ORIGIN YAKLET_DELETE_URL YAKLET_PRIVACY_URL; do
    plutil -replace "$setting" -string "${!setting:-}" "$info"
done
cp Yaklet/PrivacyInfo.xcprivacy "$app/"
plutil -insert CFBundleExecutable -string Yaklet "$info"
plutil -insert CFBundleIdentifier -string chat.yaklet.Yaklet.debug "$info"
plutil -insert CFBundlePackageType -string APPL "$info"
plutil -insert CFBundleName -string Yaklet "$info"
plutil -insert CFBundleVersion -string 1 "$info"
plutil -insert CFBundleShortVersionString -string 0.1 "$info"
plutil -insert MinimumOSVersion -string 17.0 "$info"
plutil -insert CFBundleSupportedPlatforms -json '["iPhoneSimulator"]' "$info"
plutil -insert UIDeviceFamily -json '[1,2]' "$info"
sips -z 180 180 Yaklet/Assets.xcassets/AppIcon.appiconset/Yaklet.png --out "$app/Icon.png" >/dev/null
cp "$app/Icon.png" "$app/YakletMark.png"
plutil -insert CFBundleIconFiles -json '["Icon.png"]' "$info"
codesign --force --sign - "$app"
"${SIMCTL:-$dev/usr/bin/simctl}" install "${1:-booted}" "$app"
