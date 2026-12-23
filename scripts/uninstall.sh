#!/bin/bash
# Removes the app, its extensions, and what they changed.
set -euo pipefail
target="$HOME/Applications/CAD Quick Look.app"
id=io.github.furkansariboga.CADQuickLook
lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

pkill -x CADQuickLook || true
# Give STL, OBJ and PLY back to Apple's viewer, in case the switch was on.
pluginkit -e default -i com.apple.HydraQLPreviewExtension 2>/dev/null || true
if [[ -d "$target" ]]; then
    for extension in Preview Thumbnail; do
        pluginkit -r "$target/Contents/PlugIns/$extension.appex" 2>/dev/null || true
    done
    "$lsregister" -u "$target" || true
    rm -rf "$target"
fi
qlmanage -r >/dev/null 2>&1
echo "CAD Quick Look is removed."
