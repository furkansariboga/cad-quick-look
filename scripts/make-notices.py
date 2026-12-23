#!/usr/bin/env python3
"""Writes third_party/NOTICES.md from the license files of what is linked in:
Open CASCADE with the code of others in it, the crates in core/Cargo.lock, and
the Rust standard library with its parts.

Needs the source that scripts/build-occt.sh downloads, Rust with its
documentation (component rust-docs) and downloaded crates. Run it again when a
version changes, with the Rust that builds the release.
"""
import html
import json
import re
import subprocess
import tarfile
from pathlib import Path

root = Path(__file__).resolve().parent.parent
# What the standard library uses on macOS, mostly to describe a panic. Its own
# list of notices leaves some out; their crates are read from cargo's cache.
# To find the versions: strings on the libraries in the Rust toolchain.
STANDARD_PARTS = {"addr2line": "0.27.1", "cfg-if": "1.0.4", "gimli": "0.34.0", "hashbrown": "0.17.1", "libc": "0.2.189",
                  "memchr": "2.8.3", "object": "0.39.1", "rustc-demangle": "0.1.28"}


def run(*command):
    return subprocess.run(command, check=True, capture_output=True, text=True, cwd=root / "core").stdout


def block(text):
    return "```text\n" + "\n".join(line.rstrip() for line in text.strip().splitlines()) + "\n```\n"


# Files of Open CASCADE that are linked in and have a notice of someone else:
# file, what it is, and the first and last words of the notice.
OCCT = root / "build/occt/OCCT-7_9_3/src"
OCCT_PARTS = [
    ("BRepMesh/delabella.cpp", "Delabella, for triangles", "MIT License", "SOFTWARE."),
    ("Standard/Standard_Strtod.cxx", "strtod, for reading numbers", "The author of this software", "ANY PARTICULAR PURPOSE."),
    ("FlexLexer/FlexLexer.h", "The interface of flex, for reading STEP files", "Copyright (c) 1993", "PURPOSE."),
    ("StepFile/step.tab.cxx", "A parser made by GNU Bison, for reading STEP files", "Copyright (C) 2002", "version 2.2 of Bison."),
    ("NCollection/NCollection_UtfIterator.lxx", "Conversion of Unicode text", "Portions of code are copyrighted", "remains attached."),
]


def occt_notice(name, first, last):
    text = (OCCT / name).read_text()
    start = text.index(first)
    lines = text[text.rindex("\n", 0, start) + 1:text.index(last, start) + len(last)].splitlines()
    return "\n".join(re.sub(r"^\s*(//|\*)? ?", "", line) for line in lines)


out = ["""# Third-party software

CAD Quick Look itself is under the MIT License; see `LICENSE`. The app also
contains the software below. `scripts/make-notices.py` writes this file.

Names of file formats, programs and companies are only used to say what the app
can read. They belong to their owners, who have no part in this project.

## Open CASCADE Technology 7.9.3

Reads STEP, IGES and BREP files. Copyright (c) OPEN CASCADE SAS, and Matra
Datavision for older parts. The original implementation of its `Message` classes
is copyright (c) RINA S.p.A. Licensed under the GNU Lesser General Public License
2.1 with an additional exception; see `OCCT-LGPL-2.1.txt` and
`OCCT-LGPL-EXCEPTION.txt`.

The library is not modified. It is a part of `libCADReader.dylib` in the app. Its
complete source code is `occt-7.9.3.tar.gz`, which is attached to the releases at
<https://github.com/furkansariboga/cad-quick-look/releases>. The SHA-256 is
`5ecf094ec6b12d5413dfb851d8c3590c354058aee556e32e408bdfbf8c357d57`. It is the same
file as at <https://github.com/Open-Cascade-SAS/OCCT/tree/V7_9_3>.

To use your own changed version, change what `scripts/build-occt.sh` compiles and
run `scripts/build.sh`: the complete source code of this app, and everything that
is needed to link it again, is at <https://github.com/furkansariboga/cad-quick-look>.
"""]
for name, title, first, last in OCCT_PARTS:
    out += [f"### {title}, a part of Open CASCADE\n", f"`src/{name}`:\n", block(occt_notice(name, first, last))]
out.append("## Rust crates\n")
for package in json.loads(run("cargo", "metadata", "--format-version", "1", "--locked"))["packages"]:
    if package["source"] is None:
        continue
    folder = Path(package["manifest_path"]).parent
    out += [f"### {package['name']} {package['version']}\n", f"License: {package['license']}. Source: <{package['repository']}>\n"]
    files = sorted(f for f in folder.iterdir() if f.name.upper().startswith(("LICENSE", "COPYING", "NOTICE")))
    chosen = [f for f in files if "APACHE" not in f.name.upper()]  # the texts of the other choices are complete
    assert chosen, package["name"]
    for f in chosen:
        out += [f"`{f.name}`:\n", block(f.read_text())]

documents = Path(run("rustc", "--print", "sysroot").strip()) / "share/doc/rust"
version = run("rustc", "--version").split()[1]
page = (documents / "COPYRIGHT-library.html").read_text()
page = html.unescape(re.sub(r"<[^>]+>", "", re.sub(r"<(h\d|p|li|br|pre)[^>]*>", "\n", page)))
out += [f"## The Rust standard library {version}\n",
        "Copyright: The Rust Project Developers (see <https://thanks.rust-lang.org>). License:",
        "Apache-2.0 OR MIT. The Unicode tables in it are Copyright 1991-2024 Unicode, Inc., under",
        "the license Unicode-3.0. `compiler_builtins` in it has parts of LLVM, Copyright 2003-2019",
        "University of Illinois at Urbana-Champaign, under Apache-2.0 WITH LLVM-exception.",
        "Source: <https://github.com/rust-lang/rust>\n"]
for name in ("MIT", "Unicode-3.0", "Apache-2.0", "LLVM-exception"):
    out += [f"`{name}`:\n", block((documents / f"licenses/{name}.txt").read_text())]
parts = re.split(r"📦\s*", page)[1:]
for name, number in STANDARD_PARTS.items():
    found = [p for p in parts if p.startswith(f"{name}-{number}\n")]
    texts = []
    if found:
        license_line = re.search(r"License:\s*(.+)", found[0])[1].strip()
        notices = "\n" + found[0].split("Notices:", 1)[1]
        pieces = re.split(r"\n\s*((?:LICENSE|COPYING|COPYRIGHT|NOTICE|UNLICENSE)[\w.\-/]*)\s*\n", notices, flags=re.I)
        texts = list(zip(pieces[1::2], pieces[2::2]))
    else:
        crate = next((Path.home() / ".cargo/registry/cache").glob(f"*/{name}-{number}.crate"))
        with tarfile.open(crate) as archive:
            def read(member):
                return archive.extractfile(member).read().decode()
            license_line = re.search(r'^license = "(.+)"', read(f"{name}-{number}/Cargo.toml"), re.M)[1]
            texts = [(m.name.split("/")[1], read(m)) for m in archive.getmembers()
                     if m.name.count("/") == 1 and m.name.split("/")[1].upper().startswith(("LICENSE", "COPYING", "NOTICE"))]
    out += [f"### {name} {number}, a part of the standard library\n", f"License: {license_line}\n"]
    # The Apache license is above, so its copies are left out.
    chosen = [(file, text) for file, text in texts if "APACHE" not in file.upper() and text.strip()]
    assert chosen, name
    for file, text in chosen:
        out += [f"`{file}`:\n", block(text)]
out.append("adler2 and miniz_oxide, which are above, are parts of the standard library too.\n")
(root / "third_party/NOTICES.md").write_text("\n".join(out))
