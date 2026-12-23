#!/bin/bash
# Makes mac/app/AppIcon.icns and the picture for the README from mac/app/icon/AppIcon.iconset.
# Its pictures come from AppIcon.svg, and those of 16 and 32 points from AppIcon-small.svg.
# Only needed after a change to the icon; the results are in the repository.
set -euo pipefail
cd "$(dirname "$0")/.."
iconset=mac/app/icon/AppIcon.iconset
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        name="icon_${size}x$size$([[ $scale == 1 ]] || echo @2x).png"
        width=$(sips -g pixelWidth "$iconset/$name" | awk '/pixelWidth/ { print $2 }')
        [[ "$width" == $((size * scale)) ]] || { echo "$name is missing or has the wrong size" >&2; exit 1; }
    done
done
iconutil --convert icns --output mac/app/AppIcon.icns "$iconset"
cp "$iconset/icon_128x128@2x.png" docs/icon.png
