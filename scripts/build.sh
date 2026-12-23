#!/bin/bash
# Builds everything from source and packs the app into dist/.
#
#   scripts/build.sh [--no-test]
#
# Needs Xcode (or its command line tools), CMake 3.20+, Python 3 and Rust with
# the targets aarch64-apple-darwin and x86_64-apple-darwin. The first build also
# compiles Open CASCADE, which takes 10 to 60 minutes.
#
# Environment: SIGN_IDENTITY  a "Developer ID Application" identity (default: ad hoc)
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD

ARCHS="arm64;x86_64" DEPLOYMENT_TARGET=10.15 scripts/build-occt.sh build/occt-universal

generator="Unix Makefiles"
command -v ninja >/dev/null && generator=Ninja
cmake -S . -B build/release -G "$generator" -DCMAKE_BUILD_TYPE=Release -DCMAKE_PREFIX_PATH="$root/build/occt-universal" >build/configure.log ||
    { cat build/configure.log; exit 1; }
cmake --build build/release --parallel "$(sysctl -n hw.ncpu)"
[[ "${1:-}" == --no-test ]] || ctest --test-dir build/release --output-on-failure --parallel 4

rust=$(rustc --version | cut -d' ' -f2)
grep -qxF "## The Rust standard library $rust" third_party/NOTICES.md ||
    echo "Before you publish this build, run scripts/make-notices.py: the notices are for another version than Rust $rust." >&2

rm -rf dist
scripts/package.sh build/release dist

app="dist/CAD Quick Look.app"
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
ditto -c -k --norsrc --noextattr --keepParent "$app" "dist/CADQuickLook-$version.zip"
(cd dist && shasum -a 256 "CADQuickLook-$version.zip" | tee SHA256SUMS)
