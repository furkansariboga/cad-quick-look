#!/usr/bin/env python3
"""Writes AppIcon.svg, and AppIcon-small.svg for the images of 16 and 32 pixels.

scripts/make-icon.sh runs this and makes the other icon files from them.
"""
import math
from pathlib import Path

YELLOW = "#ffd23c"


def polygon(points):
    return "M" + "L".join(f"{x:.2f},{y:.2f}" for x, y in points) + "Z"


def tile():
    """A superellipse with exponent 5."""
    def axis(value):
        return 512 + 412 * math.copysign(abs(value) ** 0.4, value)
    angles = [2 * math.pi * i / 200 for i in range(200)]
    return polygon([(axis(math.cos(t)), axis(math.sin(t))) for t in angles])


def rounded(points, radius):
    """A convex polygon, clockwise on the screen, with round corners."""
    path = ""
    for i, (x, y) in enumerate(points):
        ends = []
        for other in (points[i - 1], points[(i + 1) % len(points)]):
            length = math.dist((x, y), other)
            ends.append(((other[0] - x) / length, (other[1] - y) / length))
        (ax, ay), (bx, by) = ends
        cut = radius / math.tan(math.acos(ax * bx + ay * by) / 2)
        path += (f"{'L' if path else 'M'}{x + ax * cut:.2f},{y + ay * cut:.2f}"
                 f"A{radius},{radius} 0 0 1 {x + bx * cut:.2f},{y + by * cut:.2f}")
    return path + "Z"


def icon(floor_shadow, orbit, stroke, cube, arrow, arrow_at):
    rx, ry = orbit
    top, right_top, center, left_top, left_bottom, bottom, right_bottom = cube
    faces = [
        ("#ffffff", [top, right_top, center, left_top]),
        ("#cfe1ff", [left_top, center, bottom, left_bottom]),
        ("#8fb6f7", [right_top, right_bottom, bottom, center]),
    ]
    end = math.radians(35.53)
    end = f"{rx * math.cos(end):.2f},{ry * math.sin(end):.2f}"
    line = f'fill="none" stroke="{YELLOW}" stroke-width="{stroke}" stroke-linecap="round"'
    place = 'transform="translate(512 520) rotate(-18)"'
    parts = [
        '<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">',
        "<defs>",
        f'<path id="tile" d="{tile()}"/>',
        '<clipPath id="in-tile"><use href="#tile"/></clipPath>',
        f'<clipPath id="in-cube"><path d="{rounded([top, right_top, right_bottom, bottom, left_bottom, left_top], 26)}"/></clipPath>',
        '<linearGradient id="blue" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3f9bff"/><stop offset="1" stop-color="#0a46d8"/></linearGradient>',
        '<linearGradient id="shine" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".55"/><stop offset=".5" stop-color="#fff" stop-opacity="0"/></linearGradient>',
        '<filter id="blur-12" x="-20%" y="-20%" width="140%" height="140%" color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="12"/></filter>',
        '<filter id="blur-16" x="-50%" y="-150%" width="200%" height="400%" color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="16"/></filter>',
        "</defs>",
        '<use href="#tile" y="12" fill="#000" fill-opacity=".28" filter="url(#blur-12)"/>',
        '<use href="#tile" fill="url(#blue)"/>',
        '<g clip-path="url(#in-tile)">',
    ]
    if floor_shadow:
        parts.append('<ellipse cx="512" cy="800" rx="210" ry="38" fill="#04237e" fill-opacity=".45" filter="url(#blur-16)"/>')
    parts.append(f'<path {place} d="M{-rx},0A{rx},{ry} 0 0 1 {rx},0" {line} opacity=".75"/>')
    parts.append('<g clip-path="url(#in-cube)">')
    parts += [f'<path d="{polygon(points)}" fill="{color}" stroke="{color}"/>' for color, points in faces]
    parts.append("</g>")
    parts.append(f"<g {place}>")
    parts.append(f'<path d="M{-rx},0A{rx},{ry} 0 0 0 {end}" {line}/>')
    parts.append(f'<path transform="translate({arrow_at[0]} {arrow_at[1]}) rotate(-24)" d="{polygon(arrow)}" '
                 f'fill="{YELLOW}" stroke="{YELLOW}" stroke-width="18" stroke-linejoin="round"/>')
    parts += ["</g>", "</g>", '<use href="#tile" fill="none" stroke="url(#shine)" stroke-width="4"/>', "</svg>"]
    return "\n".join(parts) + "\n"


folder = Path(__file__).parent
(folder / "AppIcon.svg").write_text(icon(
    floor_shadow=True, orbit=(318, 118), stroke=40,
    cube=[(512, 286), (704.3, 397), (512, 508), (319.7, 397), (319.7, 619), (512, 730), (704.3, 619)],
    arrow=[(-6, -62), (78, 0), (-6, 62)], arrow_at=(252.8, 68.6)))
(folder / "AppIcon-small.svg").write_text(icon(
    floor_shadow=False, orbit=(335, 130), stroke=64,
    cube=[(512, 246), (738.9, 377), (512, 508), (285.1, 377), (285.1, 639), (512, 770), (738.9, 639)],
    arrow=[(-10, -92), (98, 0), (-10, 92)], arrow_at=(266.6, 75.5)))
