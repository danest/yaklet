#!/bin/sh
# Rebuilds yaklet.icns (the macOS app icon) from icon.svg.
#
# Needs resvg (`cargo install resvg`) and iconutil (part of macOS).
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
iconset="$work/yaklet.iconset"
mkdir "$iconset"

# Every size macOS asks for, as icon_<points>[@2x].png.
for points in 16 32 128 256 512; do
  resvg --width "$points" "$here/icon.svg" "$iconset/icon_${points}x${points}.png"
  resvg --width "$((points * 2))" "$here/icon.svg" "$iconset/icon_${points}x${points}@2x.png"
done

iconutil --convert icns --output "$here/yaklet.icns" "$iconset"
rm -r "$work"
echo "wrote $here/yaklet.icns"
