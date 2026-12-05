#!/usr/bin/env python3
"""Write the social preview card for westering as SVG, light and dark,
and the square icon of the Claude Code plugin.

The card shows the description, the ladder, and the real output of
one detect run, read from the committed detections document, so the
card never shows output the binary does not print. Render the SVG to
PNG with scripts/media/render.sh.
"""

import html
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
WIDTH, HEIGHT = 1280, 640

THEMES = {
    "light": {
        "bg": "#f7f5f0", "ink": "#1d1f24", "muted": "#5d6470", "accent": "#b4532a",
        "card": "#ffffff", "card_edge": "#ddd8cc", "code": "#24292f", "key": "#8a4b14",
        "string": "#1f6f43", "rail": "#9aa1ab", "rung": "#1d1f24", "off": "#b9bec6",
    },
    "dark": {
        "bg": "#111318", "ink": "#eceae4", "muted": "#9aa1ab", "accent": "#f08a5d",
        "card": "#1a1d24", "card_edge": "#2c313b", "code": "#d6d3cb", "key": "#f0b37e",
        "string": "#8fd19e", "rail": "#5d6470", "rung": "#eceae4", "off": "#4a505b",
    },
}


def package_description():
    """The description field of Cargo.toml, the one the README opens with."""
    with open(os.path.join(ROOT, "Cargo.toml"), encoding="utf-8") as handle:
        for line in handle:
            if line.startswith("description = "):
                return line.split("=", 1)[1].strip().strip('"')
    raise SystemExit("Cargo.toml carries no description")


DESCRIPTION = package_description()
COMMAND = "$ westering detect --trace examples/looping_trace.json"
RUNGS = ["nudge", "sharper prompt", "smaller subtask", "fork"]
SANS = "-apple-system, 'SF Pro Text', 'Helvetica Neue', Helvetica, Arial, sans-serif"
MONO = "'SF Mono', Menlo, Consolas, 'DejaVu Sans Mono', monospace"


def wrap(text, width):
    lines, line = [], ""
    for word in text.split():
        candidate = (line + " " + word).strip()
        if len(candidate) > width and line:
            lines.append(line)
            line = word
        else:
            line = candidate
    lines.append(line)
    return lines


def colored(line, t):
    """One output line as tspans, keys and strings in their colors."""
    out = []
    i = 0
    while i < len(line):
        if line[i] == '"':
            j = line.index('"', i + 1) + 1
            token = line[i:j]
            is_key = line[j:j + 1] == ":"
            out.append(f'<tspan fill="{t["key"] if is_key else t["string"]}">{html.escape(token)}</tspan>')
            i = j
        else:
            j = i
            while j < len(line) and line[j] != '"':
                j += 1
            out.append(html.escape(line[i:j]).replace(" ", "&#160;"))
            i = j
    return "".join(out)


def card(theme):
    t = THEMES[theme]
    with open(os.path.join(ROOT, "examples", "looping_detections.json"), encoding="utf-8") as handle:
        output = handle.read().rstrip("\n").split("\n")
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}">',
        f'<title>westering, {html.escape(DESCRIPTION)}</title>',
        f'<rect width="{WIDTH}" height="{HEIGHT}" fill="{t["bg"]}"/>',
        f'<text x="64" y="100" font-family="{SANS}" font-size="60" font-weight="700" fill="{t["ink"]}">westering</text>',
    ]
    y = 142
    for line in wrap(DESCRIPTION, 58):
        parts.append(f'<text x="64" y="{y}" font-family="{SANS}" font-size="21" fill="{t["muted"]}">{html.escape(line)}</text>')
        y += 29
    # The terminal card with the real detect output.
    top = y + 6
    line_height = 16
    card_height = 22 + (len(output) + 1) * line_height
    parts.append(f'<rect x="64" y="{top}" width="680" height="{card_height}" rx="10" fill="{t["card"]}" stroke="{t["card_edge"]}"/>')
    ty = top + 26
    parts.append(f'<text x="84" y="{ty}" font-family="{MONO}" font-size="12.5" fill="{t["accent"]}">{html.escape(COMMAND)}</text>')
    for line in output:
        ty += line_height
        parts.append(f'<text x="84" y="{ty}" font-family="{MONO}" font-size="12.5" fill="{t["code"]}">{colored(line, t)}</text>')
    # The ladder, bottom rung first.
    rail_left, rail_right = 880, 1180
    bottom, step = 540, 92
    rail_top = bottom - step * len(RUNGS) - 40
    for x in (rail_left, rail_right):
        parts.append(f'<line x1="{x}" y1="{rail_top}" x2="{x}" y2="{bottom + 30}" stroke="{t["rail"]}" stroke-width="6" stroke-linecap="round"/>')
    for index, name in enumerate(RUNGS):
        ry = bottom - index * step
        parts.append(f'<line x1="{rail_left}" y1="{ry}" x2="{rail_right}" y2="{ry}" stroke="{t["rung"]}" stroke-width="6" stroke-linecap="round"/>')
        parts.append(f'<text x="{(rail_left + rail_right) // 2}" y="{ry - 14}" text-anchor="middle" font-family="{SANS}" font-size="22" font-weight="600" fill="{t["ink"]}">{index + 1}  {html.escape(name)}</text>')
    ky = bottom - len(RUNGS) * step
    parts.append(f'<line x1="{rail_left}" y1="{ky}" x2="{rail_right}" y2="{ky}" stroke="{t["off"]}" stroke-width="6" stroke-dasharray="10 10" stroke-linecap="round"/>')
    parts.append(f'<text x="{(rail_left + rail_right) // 2}" y="{ky - 14}" text-anchor="middle" font-family="{SANS}" font-size="20" fill="{t["off"]}">kill, owned by arvin</text>')
    parts.append(f'<text x="{(rail_left + rail_right) // 2}" y="{bottom + 66}" text-anchor="middle" font-family="{SANS}" font-size="18" fill="{t["muted"]}">each rung fires only after the one below it</text>')
    parts.append("</svg>")
    return "\n".join(parts) + "\n"


def icon():
    """The plugin icon, the ladder alone on the dark card. Four rungs
    stand under the dotted rung of the kill, which belongs to arvin."""
    t = THEMES["dark"]
    size, left, right = 512, 156, 356
    bottom, step = 404, 64
    top = bottom - step * len(RUNGS) - 36
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 {size} {size}">',
        "<title>westering</title>",
        f'<rect width="{size}" height="{size}" fill="{t["bg"]}"/>',
    ]
    for x in (left, right):
        parts.append(f'<line x1="{x}" y1="{top}" x2="{x}" y2="{bottom + 36}" stroke="{t["accent"]}" stroke-width="22" stroke-linecap="round"/>')
    for index in range(len(RUNGS)):
        y = bottom - index * step
        parts.append(f'<line x1="{left}" y1="{y}" x2="{right}" y2="{y}" stroke="{t["rung"]}" stroke-width="22" stroke-linecap="round"/>')
    y = bottom - len(RUNGS) * step
    parts.append(f'<line x1="{left + 36}" y1="{y}" x2="{right - 36}" y2="{y}" stroke="{t["off"]}" stroke-width="22" stroke-dasharray="1 40" stroke-linecap="round"/>')
    parts.append("</svg>")
    return "\n".join(parts) + "\n"


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "docs", "media")
    os.makedirs(out, exist_ok=True)
    for theme in THEMES:
        with open(os.path.join(out, f"social-card-{theme}.svg"), "w", encoding="utf-8") as handle:
            handle.write(card(theme))
    with open(os.path.join(out, "icon.svg"), "w", encoding="utf-8") as handle:
        handle.write(icon())
    return 0


if __name__ == "__main__":
    sys.exit(main())
