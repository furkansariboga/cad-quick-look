#!/bin/bash
# Builds the Rust core for one architecture: build-core.sh <target> <target dir>
# CMake calls this. No path of the build machine may end up in the library.
set -euo pipefail
cd "$(dirname "$0")/../core"
root=$(cd .. && pwd)
sysroot=$(rustc --print sysroot)
export CARGO_ENCODED_RUSTFLAGS
CARGO_ENCODED_RUSTFLAGS=$(printf '%s\x1f%s\x1f%s' \
    "--remap-path-prefix=$root/=" \
    "--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}/registry/src/=crates/" \
    "--remap-path-prefix=$sysroot/=rust/")
exec "${CARGO:-cargo}" build --quiet --release --locked --features brep --target "$1" --target-dir "$2"
