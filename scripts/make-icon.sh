#!/bin/bash
# Draws mac/app/AppIcon.icns from the sample part: make-icon.sh <build dir>
# Only needed after a change to the picture; the result is in the repository.
set -euo pipefail
cd "$(dirname "$0")/.."
build=$(cd "$1" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/AppIcon.iconset"
"$build/make-icon" "$build/samples/bracket.step" "$work/AppIcon.iconset"
iconutil --convert icns --output mac/app/AppIcon.icns "$work/AppIcon.iconset"
