#!/usr/bin/env python3
"""Checks the installed extension in the system's Quick Look.

With CQL_SELF_TEST: zoom, move and rotate. Without: that the picture stays still.

usage: verify_quicklook.py <quicklook-host> <file> <directory for pictures>

Needs an installed build with CQL_DIAGNOSTICS. Reads the extension's log
messages, so it needs no permission for screen recording or accessibility.
"""
import base64
import json
import os
import re
import subprocess
import sys
import time

host, path, output = sys.argv[1:]
predicate = 'subsystem == "io.github.furkansariboga.CADQuickLook"'
start = time.strftime("%Y-%m-%d %H:%M:%S")
result = subprocess.run([host, path, "9"], capture_output=True, text=True, timeout=60)
print(result.stdout, end="")
time.sleep(1)
lines = subprocess.run(["/usr/bin/log", "show", "--start", start, "--style", "compact", "--predicate", predicate],
                       capture_output=True, text=True).stdout.splitlines()

states, images, expected = {}, {}, []
for line in lines:
    if m := re.search(r"\] state (\d+) (\{.*\})", line):
        states[int(m[1])] = json.loads(m[2])
    elif m := re.search(r"\] image (\d+) (\d+) (\S+)", line):
        images.setdefault(int(m[1]), {})[int(m[2])] = m[3]
    elif m := re.search(r"\] expect (\w+) (.*)", line):
        expected.append((m[1], m[2]))
    elif "preview]" in line:
        print(line[line.index("preview]") + 9:])
os.makedirs(output, exist_ok=True)
name = os.path.basename(path).replace(".", "-")
for n, chunks in images.items():
    if sorted(chunks) == list(range(len(chunks))):
        with open(f"{output}/{name}-{n}.jpg", "wb") as f:
            f.write(base64.b64decode("".join(chunks[i] for i in sorted(chunks))))


def change(a, b):
    kinds = []
    if abs(sum(a[k] * b[k] for k in ("qx", "qy", "qz", "qw"))) < 0.9999:
        kinds.append("rotated")
    elif sum(abs(a[k] - b[k]) for k in "xyz") > 0.1:
        kinds.append("moved")
    if abs(a["halfHeight"] / b["halfHeight"] - 1) > 0.001:
        kinds.append("zoomed")
    return "+".join(kinds) or "nothing"


frames = [states[n] for n in sorted(states)]
changes = [change(a, b) for a, b in zip(frames, frames[1:])]
if not expected:
    # Pictures were taken 1, 3 and 6 seconds after opening. Only the window may
    # have changed the scale before, while it grew.
    last = frames[-3:]
    starts = sum("Preparing a preview" in line for line in lines)
    ok = len(frames) >= 3 and starts == 1 and all(state == last[0] for state in last)
    ok = ok and not any("rotated" in c for c in changes)
    ok = ok and abs(last[0]["magnification"] / frames[0]["magnification"] - 1) < 0.01
    pictures = {"".join(images[n][i] for i in sorted(images[n])) for n in sorted(states)[-3:]}
    ok = ok and len(pictures) == 1
    print(f"{'ok  ' if ok else 'FAIL'} still: {len(frames)} frames, {len(pictures)} different pictures at 1, 3 and 6 s, opened {starts} time(s), changes: {changes}")
    sys.exit(0 if ok else 1)
ok = len(expected) == 5 and len(changes) == 5
for (kind, how), got in zip(expected, changes):
    ok = ok and kind in got
    print(f"{'ok  ' if kind in got else 'FAIL'} {kind} {how}: {got}")
print(f"{len(frames)} frames, {len(expected)} steps")
sys.exit(0 if ok else 1)
