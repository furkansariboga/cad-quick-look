#!/bin/bash
# Checks the scripts that pack and install the app: scripts_test.sh <build directory>
# Uses its own home folder and stands in for the tools that would change this Mac.
set -euo pipefail
build=$1
scripts=$(cd "$(dirname "$0")/../scripts" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail() { echo "failed: $1" >&2; exit 1; }

mkdir "$work/bin" "$work/home"
for tool in pluginkit qlmanage pkill lsregister; do
    printf '#!/bin/bash\necho "%s $*" >>"%s/calls"\n' "$tool" "$work" >"$work/bin/$tool"
done
printf '#!/bin/bash\necho "${TEST_HOST:-mac}"\n' >"$work/bin/hostname"
chmod +x "$work"/bin/*
export PATH="$work/bin:$PATH" LSREGISTER="$work/bin/lsregister"

# No path of the build machine stays in the programs, not even one with a space.
mkdir "$work/build"
for part in CADQuickLook.app Preview.appex Thumbnail.appex services libCADCore.dylib libCADReader.dylib; do
    cp -Rc "$build/$part" "$work/build/$part"
done
install_name_tool -add_rpath "$work/some folder/lib" "$work/build/CADQuickLook.app/Contents/MacOS/CADQuickLook" 2>/dev/null
"$scripts/package.sh" "$work/build" "$work/dist" >"$work/log" 2>&1 || { cat "$work/log"; fail "package.sh"; }
app="$work/dist/CAD Quick Look.app"
find "$app" -type f -perm +111 | while read -r program; do
    if otool -l "$program" | grep -A2 LC_RPATH | grep "path /"; then fail "rpath in $program"; fi
    [[ "$(lipo -archs "$program")" == "$(lipo -archs "$build/libCADCore.dylib")" ]] || fail "architectures of $program"
done

# The app has every license and notice that it needs.
licenses="$app/Contents/Resources/Licenses"
cmp -s "$scripts/../LICENSE" "$licenses/LICENSE.txt" || fail "our license"
grep -q "Version 2.1, February 1999" "$licenses/OCCT-LGPL-2.1.txt" || fail "the LGPL"
grep -q "END OF TERMS AND CONDITIONS" "$licenses/OCCT-LGPL-2.1.txt" || fail "the LGPL is not complete"
grep -qi "exception" "$licenses/OCCT-LGPL-EXCEPTION.txt" || fail "the exception of Open CASCADE"
while IFS= read -r text; do
    grep -qF -- "$text" "$licenses/NOTICES.md" || fail "no notice with: $text"
done <<'END'
Copyright (c) OPEN CASCADE SAS
occt-7.9.3.tar.gz
Copyright (C) 2018 GUMIX - Marcin Sokalski
Copyright (c) 1991, 2000, 2001 by Lucent Technologies.
Copyright (c) 1993 The Regents of the University of California.
Free Software Foundation, Inc.
As a special exception, you may create a larger work
Copyright (c) 2001-2004 Unicode, Inc.
The Rust standard library
UNICODE LICENSE V3
LLVM Exceptions to the Apache 2.0 License
### addr2line
### cfg-if
### gimli
### hashbrown
### libc
### memchr
### object
### rustc-demangle
END
awk -F'"' '/^name/ { name = $2 } /^version/ { version = $2 } /^source/ { print "### " name " " version }' "$scripts/../core/Cargo.lock" |
    while IFS= read -r text; do grep -qxF -- "$text" "$licenses/NOTICES.md" || fail "no notice for the crate ${text#\#\#\# }"; done
grep -qaF "OPEN CASCADE SAS, under the GNU LGPL 2.1" "$app/Contents/MacOS/CADQuickLook" || fail "Open CASCADE in the About window"

# Installing, also over itself.
installed="$work/home/Applications/CAD Quick Look.app"
HOME="$work/home" "$scripts/install.sh" "$app" >/dev/null || fail "install.sh"
HOME="$work/home" "$scripts/install.sh" "$installed" >/dev/null || fail "install.sh with the installed app"
codesign --verify --deep --strict "$installed" || fail "the installed app"
if grep Hydra "$work/calls"; then fail "install.sh changed the switch for Apple's viewer"; fi
[[ $(ls "$work/home/Applications" | wc -l) -eq 1 ]] || fail "something else was left behind"
codesign --remove-signature "$app"
if HOME="$work/home" "$scripts/install.sh" "$app" >/dev/null 2>&1; then fail "an app without a signature was installed"; fi
[[ -d "$installed" ]] || fail "the installed app is gone"

# A computer called "Mac" is not a reason to complain about "MacOSX".
echo "MacOSX workstation7 " >"$work/text"
TEST_HOST=Mac "$scripts/check-privacy.sh" "$work/text" >/dev/null || fail "check-privacy.sh with a short name"
if TEST_HOST=workstation7 "$scripts/check-privacy.sh" "$work/text" >/dev/null 2>&1; then fail "check-privacy.sh missed the name"; fi
echo "/Users/somebody" >"$work/text"
if "$scripts/check-privacy.sh" "$work/text" >/dev/null 2>&1; then fail "check-privacy.sh missed a path"; fi
echo "all checks passed"
