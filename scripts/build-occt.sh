#!/bin/bash
# Builds the static subset of Open CASCADE Technology that reads STEP, IGES and
# BREP files. Works on macOS and Linux.
#
#   scripts/build-occt.sh <install-prefix>
#
# macOS environment:
#   ARCHS              architectures, e.g. "arm64;x86_64" (default: host)
#   DEPLOYMENT_TARGET  oldest macOS to support (default: 10.15)
set -euo pipefail

version=7.9.3
sha256=5ecf094ec6b12d5413dfb851d8c3590c354058aee556e32e408bdfbf8c357d57

[[ $# -eq 1 ]] || { echo "usage: $0 <install-prefix>" >&2; exit 64; }
mkdir -p "$1"
prefix=$(cd "$1" && pwd)
root=$(cd "$(dirname "$0")/.." && pwd)
work="$root/build/occt"
archive="$work/occt-$version.tar.gz"
source="$work/OCCT-${version//./_}"

stamp="$version|${ARCHS:-host}|${DEPLOYMENT_TARGET:-10.15}|$(cksum < "$0")"
if [[ -f "$prefix/.stamp" && "$(cat "$prefix/.stamp")" == "$stamp" ]]; then
    echo "OCCT $version is already built in $prefix"
    exit 0
fi

sha256_of() {
    if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}

mkdir -p "$work"
if [[ ! -f "$archive" || "$(sha256_of "$archive")" != "$sha256" ]]; then
    curl --fail --location --retry 3 --silent --show-error -o "$archive" \
        "https://github.com/Open-Cascade-SAS/OCCT/archive/refs/tags/V${version//./_}.tar.gz"
fi
[[ "$(sha256_of "$archive")" == "$sha256" ]] || { echo "OCCT archive checksum mismatch" >&2; exit 1; }
[[ -f "$source/CMakeLists.txt" ]] || tar -xzf "$archive" -C "$work"

platform=()
if [[ "$(uname)" == Darwin ]]; then
    platform=(
        "-DCMAKE_OSX_ARCHITECTURES=${ARCHS:-$(uname -m)}"
        "-DCMAKE_OSX_DEPLOYMENT_TARGET=${DEPLOYMENT_TARGET:-10.15}"
    )
fi

toolkits="TKDESTEP TKDEIGES TKXCAF TKMesh"
modules=()
for module in FoundationClasses ModelingData ModelingAlgorithms Visualization \
              ApplicationFramework DataExchange DETools Draw; do
    modules+=("-DBUILD_MODULE_$module=OFF")
done

generator="Unix Makefiles"
command -v ninja >/dev/null && generator=Ninja
build="$work/build-$(echo "$stamp" | cksum | cut -d' ' -f1)"
cmake -S "$source" -B "$build" -G "$generator" \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
    -DCMAKE_INSTALL_PREFIX="$prefix" \
    -DCMAKE_CXX_FLAGS="-ffunction-sections -fdata-sections -w -ffile-prefix-map=$root/=" \
    -DCMAKE_C_FLAGS="-w -ffile-prefix-map=$root/=" \
    -DBUILD_LIBRARY_TYPE=Static \
    "${modules[@]}" \
    "-DBUILD_ADDITIONAL_TOOLKITS=$toolkits" \
    -DUSE_FREETYPE=OFF -DUSE_OPENGL=OFF -DUSE_GLES2=OFF -DUSE_XLIB=OFF -DUSE_TK=OFF -DUSE_TBB=OFF \
    -DUSE_RAPIDJSON=OFF -DUSE_DRACO=OFF -DUSE_VTK=OFF -DUSE_FREEIMAGE=OFF \
    -DBUILD_DOC_Overview=OFF -DINSTALL_DIR_LAYOUT=Unix \
    ${platform[@]+"${platform[@]}"}
cmake --build "$build" --parallel "$(getconf _NPROCESSORS_ONLN)"
cmake --install "$build" >/dev/null
cp "$source/LICENSE_LGPL_21.txt" "$source/OCCT_LGPL_EXCEPTION.txt" "$prefix/"
printf '%s' "$stamp" > "$prefix/.stamp"
echo "OCCT $version installed in $prefix"
