#!/usr/bin/env python3
"""Write the figures of the README and the docs as SVG under docs/media.

Every figure that shows data draws it from a committed file, the
example traces and their detections, the OpenTelemetry example and
the stall request detect writes for it, the six scenario records,
and the results table of docs/performance.md, so a figure never
shows a value the tree does not hold. Each mark carries the values
it stands for as data attributes, which tests/diagrams.rs reads back
against the same files.

Run it from any directory with python3 and nothing else. With
--check it writes nothing and exits 1 when a committed figure
differs from the one it would write.
"""

import html
import json
import math
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
MEDIA = os.path.join(ROOT, "docs", "media")

SANS = "-apple-system, 'SF Pro Text', 'Helvetica Neue', Helvetica, Arial, sans-serif"
MONO = "'SF Mono', Menlo, Consolas, 'DejaVu Sans Mono', monospace"

# The light and dark values of every role a figure paints. The tool
# and series slots are the first three categorical slots of the
# dataviz reference palette, validated on these card surfaces, and
# the rung ramp is its blue ordinal ramp, light to dark on the light
# theme and dim to bright on the dark one, each step with the text
# ink that clears 4.5 to 1 on it. A stall and a failed call wear the
# critical status red, since each is an error status.
ROLES = [
    ("bg", "#f7f5f0", "#111318"),
    ("card", "#ffffff", "#1a1d24"),
    ("edge", "#ddd8cc", "#2c313b"),
    ("ink", "#1d1f24", "#eceae4"),
    ("muted", "#5d6470", "#9aa1ab"),
    ("grid", "#ebe7de", "#262a33"),
    ("axis", "#b9b3a6", "#4a505b"),
    ("accent", "#b4532a", "#f08a5d"),
    ("s1", "#257de0", "#338ced"),
    ("s2", "#f47230", "#e76624"),
    ("s3", "#00b894", "#00a888"),
    ("root", "#9aa1ab", "#5d6470"),
    ("good", "#0aac23", "#0aac23"),
    ("bad", "#dc3c3d", "#eb6263"),
    ("badtext", "#b3261e", "#ff8a80"),
    ("idle", "#e4e0d6", "#2f343e"),
    ("r1", "#84b9f3", "#1757ac"),
    ("r2", "#338ced", "#2370cd"),
    ("r3", "#1b64be", "#6aabf1"),
    ("r4", "#0e3d7e", "#b6d5f8"),
    ("onr1", "#0b0b0b", "#ffffff"),
    ("onr2", "#0b0b0b", "#ffffff"),
    ("onr3", "#ffffff", "#0b0b0b"),
    ("onr4", "#ffffff", "#0b0b0b"),
]


def style():
    def block(index):
        lines = []
        for name, light, dark in ROLES:
            value = light if index == 0 else dark
            lines.append(f".f-{name}{{fill:{value}}}.s-{name}{{stroke:{value}}}")
        return "".join(lines)

    return (
        "<style>"
        f"svg{{font-family:{SANS}}}.mono{{font-family:{MONO}}}"
        f"{block(0)}"
        f"@media (prefers-color-scheme: dark){{{block(1)}}}"
        "</style>"
    )


def esc(text):
    return html.escape(str(text), quote=True)


def num(value):
    """A coordinate with at most one decimal, so output is stable."""
    text = f"{value:.1f}"
    return text[:-2] if text.endswith(".0") else text


def attrs(pairs):
    return "".join(f' {key}="{esc(value)}"' for key, value in pairs if value is not None)


def text(x, y, body, size=13, role="ink", weight=None, anchor=None, mono=False, extra=()):
    classes = f"f-{role}" + (" mono" if mono else "")
    return (
        f'<text x="{num(x)}" y="{num(y)}" font-size="{size}" class="{classes}"'
        f'{attrs([("font-weight", weight), ("text-anchor", anchor)] + list(extra))}>'
        f"{esc(body)}</text>"
    )


def rect(x, y, w, h, role, rx=0, stroke=None, extra=(), dash=None, stroke_width=1):
    classes = f"f-{role}" + (f" s-{stroke}" if stroke else "")
    pairs = [("rx", num(rx) if rx else None)]
    if stroke:
        pairs.append(("stroke-width", num(stroke_width)))
    if dash:
        pairs.append(("stroke-dasharray", dash))
    return (
        f'<rect x="{num(x)}" y="{num(y)}" width="{num(w)}" height="{num(h)}" class="{classes}"'
        f"{attrs(pairs + list(extra))}/>"
    )


def line(x1, y1, x2, y2, role, width=1, dash=None, extra=()):
    pairs = [("stroke-width", num(width)), ("stroke-dasharray", dash)] + list(extra)
    return (
        f'<line x1="{num(x1)}" y1="{num(y1)}" x2="{num(x2)}" y2="{num(y2)}" class="s-{role}"'
        f"{attrs(pairs)}/>"
    )


def svg(name, width, height, title, desc, body):
    head = (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
        f'viewBox="0 0 {width} {height}" role="img" '
        f'aria-labelledby="{name}-title {name}-desc">\n'
        f'<title id="{name}-title">{esc(title)}</title>\n'
        f'<desc id="{name}-desc">{esc(desc)}</desc>\n'
        f"{style()}\n"
        f"{rect(0, 0, width, height, 'bg')}\n"
    )
    return head + "\n".join(body) + "\n</svg>\n"


def heading(title, subtitle, y=40):
    out = [text(32, y, title, size=21, weight="700")]
    for place, part in enumerate(subtitle):
        out.append(text(32, y + 24 + place * 18, part, size=13, role="muted"))
    return out


def load(relative):
    with open(os.path.join(ROOT, relative), encoding="utf-8") as handle:
        return json.load(handle)


def arrow(x1, y1, x2, y2, role="muted"):
    """A line with a filled head at its end."""
    angle = math.atan2(y2 - y1, x2 - x1)
    size = 7
    left = (x2 - size * math.cos(angle - 0.45), y2 - size * math.sin(angle - 0.45))
    right = (x2 - size * math.cos(angle + 0.45), y2 - size * math.sin(angle + 0.45))
    shaft_end = (x2 - size * 0.8 * math.cos(angle), y2 - size * 0.8 * math.sin(angle))
    return (
        line(x1, y1, shaft_end[0], shaft_end[1], role, width=1.5)
        + f'<path d="M{num(x2)},{num(y2)} L{num(left[0])},{num(left[1])} '
        f'L{num(right[0])},{num(right[1])} Z" class="f-{role}"/>'
    )


# How it works ------------------------------------------------------

RUNG_NAMES = ["nudge", "sharper prompt", "smaller subtask", "fork"]
RUNG_KEYS = ["nudge", "sharper_prompt", "smaller_subtask", "fork"]


def how_it_works():
    width, height = 960, 516
    body = heading(
        "How westering works",
        [
            "It reads a recorded run, finds where the agent stalled, and writes the stalls back.",
            "It works offline on the files you give it, and never calls a model or touches a live agent.",
        ],
    )
    # The surfaces, right aligned on the title row.
    x = width - 32
    for label in reversed(["CLI", "MCP server", "Claude Code plugin"]):
        w = 14 + len(label) * 7.2
        x -= w
        body.append(rect(x, 24, w, 24, "card", rx=12, stroke="edge"))
        body.append(text(x + w / 2, 40, label, size=12, anchor="middle"))
        x -= 8

    columns = [32, 350, 668]
    col_w = 260
    top = 120
    for x, label in zip(columns, ["READ", "DETECT", "WRITE"]):
        body.append(text(x, top - 12, label, size=11, role="muted", weight="700",
                         extra=[("letter-spacing", "1.2")]))

    inputs = [
        ("westering trace", "trace"),
        ("OpenAI tool call log", "openai"),
        ("Anthropic or Claude Code log", "anthropic"),
        ("OpenTelemetry trace export", "otel"),
    ]
    card_h, gap = 50, 10
    bus_x = columns[0] + col_w + 22
    for place, (name, value) in enumerate(inputs):
        y = top + place * (card_h + gap)
        body.append(f'<g data-input="{value}">')
        body.append(rect(columns[0], y, col_w, card_h, "card", rx=8, stroke="edge"))
        body.append(text(columns[0] + 14, y + 21, name, size=13, weight="600"))
        body.append(text(columns[0] + 14, y + 38, f"--format {value}", size=11, role="muted",
                         mono=True))
        body.append("</g>")
        body.append(line(columns[0] + col_w, y + card_h / 2, bus_x, y + card_h / 2, "muted",
                         width=1.5))
    first_mid = top + card_h / 2
    last_mid = top + 3 * (card_h + gap) + card_h / 2
    body.append(line(bus_x, first_mid, bus_x, last_mid, "muted", width=1.5))
    body.append(arrow(bus_x, top + 115, columns[1] - 4, top + 115))
    body.append(f'<text x="{columns[0]}" y="{top + 4 * (card_h + gap) + 10}" font-size="11" '
                'class="f-muted"><tspan class="mono">--format auto</tspan> picks one from the '
                "file</text>")

    # The detect card with its two detectors.
    det_h = 230
    body.append(rect(columns[1], top, col_w, det_h, "card", rx=10, stroke="edge"))
    body.append(text(columns[1] + 16, top + 28, "westering detect", size=14, weight="700",
                     mono=True))
    body.append(text(columns[1] + 16, top + 48, "looks inside each stall window,",
                     size=11, role="muted"))
    body.append(text(columns[1] + 16, top + 63, "a run of calls with no progress",
                     size=11, role="muted"))
    detectors = [
        ("Looping", "looping", ["the same calls repeat", "and none makes progress"]),
        ("Tool fixation", "tool_fixation",
         ["one tool called again and again", "with varying calls, others unused"]),
    ]
    for place, (name, key, lines) in enumerate(detectors):
        y = top + 80 + place * 72
        body.append(f'<g data-detector="{key}">')
        body.append(rect(columns[1] + 14, y, col_w - 28, 62, "bg", rx=6))
        body.append(rect(columns[1] + 14, y, 4, 62, "accent", rx=2))
        body.append(text(columns[1] + 28, y + 20, name, size=13, weight="700"))
        for row, part in enumerate(lines):
            body.append(text(columns[1] + 28, y + 37 + row * 15, part, size=11, role="muted"))
        body.append("</g>")

    outputs = [
        ("Detections JSON", "shape, steps and pattern"),
        ("OTLP stall spans", ("--output otlp", ", joined to the trace")),
    ]
    for place, (name, sub) in enumerate(outputs):
        y = top + 40 + place * 90
        body.append(rect(columns[2], y, col_w, 60, "card", rx=8, stroke="edge"))
        body.append(text(columns[2] + 14, y + 25, name, size=13, weight="600"))
        if isinstance(sub, tuple):
            flag, rest = sub
            body.append(f'<text x="{num(columns[2] + 14)}" y="{num(y + 43)}" font-size="11" '
                        f'class="f-muted"><tspan class="mono">{esc(flag)}</tspan>'
                        f"{esc(rest)}</text>")
        else:
            body.append(text(columns[2] + 14, y + 43, sub, size=11, role="muted"))
        body.append(arrow(columns[1] + col_w + 4, top + 115, columns[2] - 6, y + 30))

    # The ladder band, below a rule that ends the detect pipeline.
    band_y = 436
    body.append(line(32, band_y - 46, width - 32, band_y - 46, "edge"))
    body.append(text(32, band_y - 18, "RESCUE LADDER, westering intervene", size=11,
                     role="muted", weight="700", extra=[("letter-spacing", "1.2")]))
    x = 32
    chip_h = 40
    body.append(rect(x, band_y, 100, chip_h, "card", rx=8, stroke="edge"))
    body.append(text(x + 50, band_y + 25, "scenario", size=13, anchor="middle"))
    x += 100
    for place, name in enumerate(RUNG_NAMES):
        body.append(arrow(x + 4, band_y + chip_h / 2, x + 24, band_y + chip_h / 2))
        x += 28
        label = f"{place + 1}  {name}"
        chip_w = 36 + len(label) * 7.6
        body.append(f'<g data-rung="{RUNG_KEYS[place]}">')
        body.append(rect(x, band_y, chip_w, chip_h, f"r{place + 1}", rx=8))
        body.append(text(x + chip_w / 2, band_y + 25, label, size=13,
                         role=f"onr{place + 1}", anchor="middle", weight="600"))
        body.append("</g>")
        x += chip_w
    body.append(arrow(x + 4, band_y + chip_h / 2, x + 24, band_y + chip_h / 2))
    x += 28
    body.append(rect(x, band_y, width - 32 - x, chip_h, "bg", rx=8, stroke="axis",
                     dash="4 4"))
    body.append(text(x + (width - 32 - x) / 2, band_y + 25, "kill, owned by arvin",
                     size=12, role="muted", anchor="middle"))
    body.append(text(32, band_y + chip_h + 22,
                     "Each rung fires only after the one below it has been tried for that "
                     "stall, and the session record names the rung that cleared it.",
                     size=11, role="muted"))
    return svg(
        "how-it-works", width, height,
        "How westering works",
        "Four input formats feed westering detect, whose looping and tool fixation "
        "detectors look inside stall windows and write detections as JSON or as OTLP "
        "stall spans. westering intervene replays a scenario up a ladder of four rungs, "
        "nudge, sharper prompt, smaller subtask and fork, and the last rung, kill, "
        "belongs to arvin.",
        body,
    )


# Detectors ---------------------------------------------------------

TILE_X0, TILE_W, TILE_PITCH, TILE_H = 32, 168, 182, 86


def detectors():
    width, height = 960, 520
    tools_order = []
    panels = []
    for name, stem in [("Looping", "looping"), ("Tool fixation", "fixation")]:
        trace = load(f"examples/{stem}_trace.json")
        found = load(f"examples/{stem}_detections.json")["detections"]
        for tool in trace["tools_available"]:
            if tool not in tools_order:
                tools_order.append(tool)
        panels.append((name, stem, trace, found[0]))
    body = heading(
        "What the two detectors catch",
        [
            "Each tile is one tool call of an example trace. The bracket and the outlined tiles mark",
            "the evidence span detect reports, and the faded tiles fall outside it.",
        ],
    )
    used = []
    for _, _, trace, _ in panels:
        for event in trace["events"]:
            if event["tool"] not in used:
                used.append(event["tool"])
    used.sort(key=tools_order.index)
    lx = width - 32
    for tool in reversed(used):
        slot = tools_order.index(tool) + 1
        w = 28 + len(tool) * 7.5
        lx -= w
        body.append(f'<g data-legend="{esc(tool)}">')
        body.append(rect(lx, 30, 12, 12, f"s{slot}", rx=3))
        body.append(text(lx + 18, 41, tool, size=12, mono=True))
        body.append("</g>")
        lx -= 10

    body.append(f'<g data-x0="{TILE_X0}" data-pitch="{TILE_PITCH}" data-width="{TILE_W}">')
    y = 110
    for name, stem, trace, detection in panels:
        body.append(f'<g data-trace="{esc(trace["trace_id"])}">')
        body.append(text(32, y, name, size=16, weight="700"))
        body.append(text(162, y, f"examples/{stem}_trace.json", size=12, role="muted",
                         mono=True))
        span = detection["evidence_span"]
        first, last = span["start_step"], span["end_step"]
        steps = [event["step"] for event in trace["events"]]
        bx1 = TILE_X0 + steps.index(first) * TILE_PITCH
        bx2 = TILE_X0 + steps.index(last) * TILE_PITCH + TILE_W
        by = y + 34
        label = f"{detection['shape'].replace('_', ' ')}, steps {first} to {last}"
        body.append(
            f'<g data-evidence="{first} {last}" data-shape="{esc(detection["shape"])}">'
            + line(bx1, by, bx2, by, "accent", width=2.5)
            + line(bx1, by - 1, bx1, by + 9, "accent", width=2.5)
            + line(bx2, by - 1, bx2, by + 9, "accent", width=2.5)
            + rect((bx1 + bx2) / 2 - len(label) * 3.6 - 10, by - 11, len(label) * 7.2 + 20,
                   22, "bg")
            + text((bx1 + bx2) / 2, by + 4, label, size=12, weight="700", anchor="middle")
            + "</g>"
        )
        ty = by + 18
        for place, event in enumerate(trace["events"]):
            x = TILE_X0 + place * TILE_PITCH
            slot = tools_order.index(event["tool"]) + 1
            progress = "true" if event["progress"] else "false"
            inside = first <= event["step"] <= last
            fade = "" if inside else ' opacity="0.5"'
            body.append(
                f'<g data-step="{event["step"]}" data-tool="{esc(event["tool"])}" '
                f'data-progress="{progress}" data-in-span="{str(inside).lower()}"{fade}>'
            )
            body.append(rect(x, ty, TILE_W, TILE_H, "card", rx=8,
                             stroke="accent" if inside else "edge",
                             stroke_width=1.5 if inside else 1))
            body.append(rect(x + 1, ty + 1, TILE_W - 2, 4, f"s{slot}", rx=2))
            body.append(text(x + 12, ty + 24, f"step {event['step']}", size=11, role="muted"))
            if event["progress"]:
                body.append(f'<circle cx="{num(x + TILE_W - 72)}" cy="{num(ty + 20)}" r="4" '
                            'class="f-good"/>')
                body.append(text(x + TILE_W - 62, ty + 24, "progress", size=11))
            else:
                body.append(f'<circle cx="{num(x + TILE_W - 88)}" cy="{num(ty + 20)}" r="3.5" '
                            'class="f-card s-muted" stroke-width="1.2"/>')
                body.append(text(x + TILE_W - 78, ty + 24, "no progress", size=11,
                                 role="muted"))
            body.append(text(x + 12, ty + 46, event["tool"], size=15, weight="700", mono=True))
            arguments = event["call"][len(event["tool"]) + 1:-1].split(", ")
            for row, part in enumerate(arguments[:2]):
                body.append(text(x + 12, ty + 64 + row * 14, part, size=11, role="muted",
                                 mono=True))
            body.append("</g>")
        body.append(text(32, ty + TILE_H + 26, "detail", size=11, role="muted",
                         weight="700"))
        body.append(text(80, ty + TILE_H + 26, detection["detail"], size=12, mono=True))
        body.append("</g>")
        y += 200
    body.append("</g>")
    found = " ".join(
        f"In {trace['trace_id']}, detect reports {detection['shape'].replace('_', ' ')} "
        f"over steps {detection['evidence_span']['start_step']} to "
        f"{detection['evidence_span']['end_step']}, {detection['detail']}."
        for _, _, trace, detection in panels
    )
    return svg(
        "detectors", width, height,
        "What the two detectors catch",
        "Two example traces, each drawn as its tool calls in order with the progress "
        f"each made. {found}",
        body,
    )


# OpenTelemetry trace -----------------------------------------------

def attribute(span, key):
    for item in span.get("attributes", []):
        if item["key"] == key:
            return next(iter(item["value"].values()))
    return None


def otel_trace():
    width, height = 960, 518
    source = load("examples/otel/genai.json")
    stalls = load("examples/otel/genai_stalls.json")
    spans = [span for rs in source["resourceSpans"] for ss in rs["scopeSpans"]
             for span in ss["spans"]]
    written = [span for rs in stalls["resourceSpans"] for ss in rs["scopeSpans"]
               for span in ss["spans"]]
    spans.sort(key=lambda span: int(span["startTimeUnixNano"]))
    root = spans[0]
    origin = int(root["startTimeUnixNano"])

    def ms(value):
        return (int(value) - origin) / 1e6

    total_ms = max(ms(span["endTimeUnixNano"]) for span in spans + written)
    step_ms = 50
    axis_ms = math.ceil(total_ms / step_ms) * step_ms
    body = heading(
        "An OpenTelemetry trace in, a stall span out",
        [
            "examples/otel/genai.json holds one agent run as GenAI spans, and detect --format otel",
            "--output otlp writes the stall it finds as a span of the same trace, linked to its calls.",
        ],
    )
    tools = []
    for span in spans[1:]:
        tool = attribute(span, "gen_ai.tool.name")
        if tool not in tools:
            tools.append(tool)
    lx = 32
    legend = [(tool, f"s{place + 1}") for place, tool in enumerate(tools)]
    legend.append(("stall", "bad"))
    for label, role in legend:
        body.append(f'<g data-legend="{esc(label)}">')
        body.append(rect(lx, 98, 12, 12, role, rx=3))
        body.append(text(lx + 18, 109, label, size=12, mono=True))
        body.append("</g>")
        lx += 28 + len(label) * 7.5 + 14

    plot_x, plot_w = 300, 625
    scale = plot_w / axis_ms
    top = 146
    row_h = 30
    rows = len(spans) + len(written)
    axis_y = top + rows * row_h + 26
    # The scale is stated exactly, so a tick placed from it lands where
    # its line stands on any axis, 6.25 as well as 2.5.
    stated = f"{scale:.9f}".rstrip("0").rstrip(".")
    body.append(f'<g data-scale="{stated}" data-plot-x="{plot_x}">')
    for tick in range(0, axis_ms + 1, step_ms):
        x = plot_x + tick * scale
        body.append(f'<g data-tick-ms="{tick}">')
        body.append(line(x, top - 8, x, axis_y - 12, "grid"))
        body.append(text(x, axis_y + 4, f"{tick} ms", size=11, role="muted", anchor="middle"))
        body.append("</g>")
    body.append("</g>")

    bars = {}
    failure = None
    for place, span in enumerate(spans):
        y = top + place * row_h
        tool = attribute(span, "gen_ai.tool.name")
        failed = span.get("status", {}).get("code") == 2
        start, end = ms(span["startTimeUnixNano"]), ms(span["endTimeUnixNano"])
        role = "root" if tool is None else f"s{tools.index(tool) + 1}"
        body.append(f'<g data-row="{span["spanId"]}">')
        body.append(text(32 + (0 if tool is None else 14), y + 15, span["name"], size=12,
                         mono=True))
        bars[span["spanId"]] = (plot_x + start * scale, plot_x + end * scale, y)
        body.append(rect(plot_x + start * scale, y + 2, (end - start) * scale, 16, role, rx=4,
                         extra=[("data-span", span["spanId"]), ("data-start-ms", num(start)),
                                ("data-end-ms", num(end)),
                                ("data-failed", "true" if failed else None)]))
        if failed:
            failure = span["status"].get("message", "")
            body.append(text(plot_x + start * scale - 8, y + 15, "error", size=11,
                             role="badtext", anchor="end", weight="700"))
        body.append("</g>")

    # The written stalls.
    sep_y = top + len(spans) * row_h + 2
    body.append(line(32, sep_y, width - 32, sep_y, "edge", dash="3 4"))
    for place, span in enumerate(written):
        y = sep_y + 8 + place * row_h
        start, end = ms(span["startTimeUnixNano"]), ms(span["endTimeUnixNano"])
        links = [link["spanId"] for link in span.get("links", [])]
        body.append(f'<g data-row="{span["spanId"]}">')
        body.append(text(32, y + 15, span["name"], size=12, mono=True, weight="700"))
        body.append(text(32 + len(span["name"]) * 7.4 + 10, y + 15,
                         "written by westering", size=11, role="muted"))
        body.append(rect(plot_x + start * scale, y + 2, (end - start) * scale, 16, "bad",
                         rx=4, extra=[("data-span", span["spanId"]),
                                      ("data-start-ms", num(start)),
                                      ("data-end-ms", num(end)),
                                      ("data-links", " ".join(links))]))
        body.append("</g>")
        for link in links:
            x1, x2, ly = bars[link]
            body.append(rect(x1 - 2, ly, x2 - x1 + 4, 20, "card", rx=5, stroke="bad",
                             extra=[("fill-opacity", "0"), ("data-ring", link)],
                             stroke_width=2))
            body.append(line((x1 + x2) / 2, ly + 21, (x1 + x2) / 2, y + 1, "bad",
                             width=1.2, dash="2 3", extra=[("data-link", link)]))
    body.append(text(plot_x, axis_y + 30,
                     f"Times from the start of the root span, {num(ms(root['endTimeUnixNano']))} "
                     "ms in all. The ringed calls are the evidence the stall links to.",
                     size=11, role="muted"))
    if failure is not None:
        body.append(text(plot_x, axis_y + 48,
                         f'The call marked error ended with status code 2 and the message "{failure}".',
                         size=11, role="muted"))
    calls = [attribute(span, "gen_ai.tool.name") for span in spans[1:]]
    stall = written[0]
    stall_links = {link["spanId"] for link in stall.get("links", [])}
    linked = [attribute(span, "gen_ai.tool.name") for span in spans if span["spanId"] in stall_links]
    return svg(
        "otel-trace", width, height,
        "An OpenTelemetry trace in, a stall span out",
        f"A waterfall of the {len(spans)} spans of examples/otel/genai.json, a root span "
        f"{root['name']} over {len(calls)} tool calls in this order, {', '.join(calls)}. "
        f"Below it, the {stall['name']} span detect writes into the same trace runs "
        f"from {num(ms(stall['startTimeUnixNano']))} to "
        f"{num(ms(stall['endTimeUnixNano']))} ms and links to {len(linked)} "
        f"{linked[0]} calls.",
        body,
    )


# Ladder ------------------------------------------------------------

SCENARIOS = [
    "loop-clears-on-nudge",
    "fixation-clears-on-nudge",
    "loop-needs-sharper",
    "loop-needs-subtask",
    "loop-needs-fork",
    "loop-never-clears",
]


def ladder():
    width, height = 960, 586
    records = [(stem, load(f"examples/scenarios/{stem}.json")) for stem in SCENARIOS]
    body = heading(
        "Which rung clears each scenario",
        [
            "The six scripted scenarios under examples/scenarios. Each square is a step of the",
            "session, and each numbered mark is a rung westering fired when the stall held.",
        ],
    )
    # The legend.
    lx, ly = 32, 114
    for place, name in enumerate(RUNG_NAMES):
        body.append(f'<circle cx="{num(lx + 9)}" cy="{ly}" r="9" class="f-r{place + 1}" '
                    f'data-legend="{RUNG_KEYS[place]}"/>')
        body.append(text(lx + 9, ly + 4, str(place + 1), size=11, role=f"onr{place + 1}",
                         anchor="middle", weight="700"))
        body.append(text(lx + 24, ly + 4, name, size=12))
        lx += 24 + len(name) * 7 + 22
    for role, name in [("good", "progress"), ("idle", "no progress")]:
        stroke = "axis" if role == "idle" else None
        body.append(rect(lx, ly - 7, 14, 14, role, rx=3, stroke=stroke))
        body.append(text(lx + 20, ly + 4, name, size=12))
        lx += 20 + len(name) * 7 + 22
    body.append(rect(lx, ly - 2, 22, 4, "accent", rx=2))
    body.append(text(lx + 28, ly + 4, "stall the detector saw", size=12))

    outcomes = []
    cell, pitch = 26, 30
    grid_x = 262
    top = 146
    row_h = 64
    longest = max((record for _, record in records), key=lambda record: len(record["events"]))
    axis_steps = [event["step"] for event in longest["events"]]
    steps_drawn = len(axis_steps)
    outcome_x = grid_x + steps_drawn * pitch + 18
    body.append(f'<g data-grid-x="{grid_x}" data-pitch="{pitch}" data-cell="{cell}">')
    for place, (stem, record) in enumerate(records):
        y = top + place * row_h
        if place:
            body.append(line(32, y - 6, width - 32, y - 6, "grid"))
        outcome = record["outcome"]
        cleared = record.get("cleared_by")
        body.append(f'<g data-scenario="{esc(stem)}" data-outcome="{esc(outcome)}"'
                    f'{attrs([("data-cleared-by", cleared)])}>')
        body.append(text(32, y + 44, stem, size=12, mono=True))
        steps = [event["step"] for event in record["events"]]
        for event in record["events"]:
            x = grid_x + steps.index(event["step"]) * pitch
            role = "good" if event["progress"] else "idle"
            body.append(rect(x, y + 30, cell, 20, role, rx=4,
                             stroke=None if event["progress"] else "axis",
                             extra=[("data-step", event["step"]),
                                    ("data-progress", "true" if event["progress"] else "false")]))
        for detection in record["detections"]:
            span = detection["evidence_span"]
            x1 = grid_x + steps.index(span["start_step"]) * pitch
            x2 = grid_x + steps.index(span["end_step"]) * pitch + cell
            body.append(rect(x1, y + 53, x2 - x1, 3, "accent", rx=1.5,
                             extra=[("data-evidence",
                                     f"{span['start_step']} {span['end_step']}")]))
        for intervention in record["interventions"]:
            rung = RUNG_KEYS.index(intervention["rung"]) + 1
            x = grid_x + steps.index(intervention["at_step"]) * pitch + cell / 2
            body.append(line(x, y + 19, x, y + 30, f"r{rung}", width=2))
            body.append(f'<circle cx="{num(x)}" cy="{y + 10}" r="9" class="f-r{rung}" '
                        f'data-rung="{intervention["rung"]}" '
                        f'data-at-step="{intervention["at_step"]}"/>')
            body.append(text(x, y + 14, str(rung), size=11, role=f"onr{rung}",
                             anchor="middle", weight="700"))
        ox = outcome_x
        if outcome == "cleared":
            name = RUNG_NAMES[RUNG_KEYS.index(cleared)]
            body.append(f'<circle cx="{num(ox + 7)}" cy="{y + 40}" r="7" class="f-good" '
                        'data-icon="cleared"/>')
            body.append(f'<path d="M{num(ox + 3.5)},{y + 40} l2.5,2.8 l4.5,-5.6" '
                        'class="s-card" fill="none" stroke-width="2" '
                        'stroke-linecap="round" stroke-linejoin="round"/>')
            words = f"cleared by {name}"
            outcomes.append(f"{stem} clears on {name}")
        else:
            last = RUNG_NAMES[RUNG_KEYS.index(record["interventions"][-1]["rung"])]
            body.append(f'<circle cx="{num(ox + 7)}" cy="{y + 40}" r="7" class="f-bad" '
                        'data-icon="stalled"/>')
            body.append(line(ox + 4, y + 37, ox + 10, y + 43, "card", width=2))
            body.append(line(ox + 10, y + 37, ox + 4, y + 43, "card", width=2))
            words = f"still stalled after {last}"
            outcomes.append(f"{stem} is still stalled after {last}")
        body.append(text(ox + 22, y + 44, words, size=13, weight="600"))
        body.append("</g>")
    body.append("</g>")
    axis_y = top + len(records) * row_h + 8
    for column, step in enumerate(axis_steps):
        x = grid_x + column * pitch + cell / 2
        body.append(text(x, axis_y, str(step), size=10, role="muted", anchor="middle",
                         extra=[("data-axis-step", step)]))
    body.append(text(grid_x - 12, axis_y, "step", size=10, role="muted", anchor="end"))
    body.append(text(32, axis_y + 30,
                     "A rung fires only after every lower rung has been tried for that stall. "
                     "The last scenario runs out of rungs, and kill belongs to arvin.",
                     size=11, role="muted"))
    return svg(
        "ladder", width, height,
        "Which rung clears each scenario",
        f"{len(records)} scripted scenarios as rows of steps, with a mark for each rung "
        f"westering fired at the step it fired. {'. '.join(outcomes)}, where westering "
        "stops and arvin owns the kill.",
        body,
    )


# Performance -------------------------------------------------------

def performance_rows():
    """The results table of docs/performance.md, keyed by shape."""
    with open(os.path.join(ROOT, "docs", "performance.md"), encoding="utf-8") as handle:
        lines = handle.read().splitlines()
    header = next(i for i, row in enumerate(lines) if row.startswith("| Shape | Events |"))
    shapes = {}
    for row in lines[header + 2:]:
        if not row.startswith("|"):
            break
        cells = [cell.strip() for cell in row.strip("|").split("|")]
        shape = cells[0].strip("`")
        shapes.setdefault(shape, []).append((int(cells[1]), cells[3], cells[4]))
    return shapes


def seconds(cell):
    try:
        return float(cell)
    except ValueError:
        return None


CAP_SECONDS = 120


def events_label(events):
    """1000 as 1k, 1000000 as 1M."""
    for size, suffix in [(1000000, "M"), (1000, "k")]:
        if events >= size and events % size == 0:
            return f"{events // size}{suffix}"
    return str(events)


def seconds_label(value):
    return f"{value:g}"


def gain_label(before, after):
    """How many times faster after is, as a lower bound past the cap."""
    if seconds(before) is None:
        return f"over {math.floor(CAP_SECONDS / float(after))}x faster"
    return f"{round(float(before) / float(after))}x faster"


def gain(before, after):
    return (CAP_SECONDS if seconds(before) is None else float(before)) / float(after)


GAIN_CALLOUT = 10


def performance():
    width, height = 960, 600
    shapes = performance_rows()
    events_all = [events for rows in shapes.values() for events, _, _ in rows]
    values = [seconds(cell) for rows in shapes.values() for _, before, after in rows
              for cell in (before, after) if seconds(cell) is not None]
    x_lo = math.floor(math.log10(min(events_all)))
    x_hi = math.ceil(math.log10(max(events_all)))
    y_lo = math.floor(math.log10(min(values)))
    y_hi = math.ceil(math.log10(max(values + [CAP_SECONDS])))
    body = heading(
        "Seconds per run against events in the trace",
        [
            "Best of three runs of a release build at four sizes, read from the results table",
            "below. Before is the detector as it stood before the performance slice, after as it stands.",
        ],
    )
    lx = width - 32
    for label, role, dash in reversed([("before", "s2", "5 4"), ("after", "s1", None)]):
        w = 44 + len(label) * 7.5
        lx -= w
        body.append(f'<g data-legend="{label}">')
        body.append(line(lx, 36, lx + 22, 36, role, width=2, dash=dash))
        body.append(f'<circle cx="{num(lx + 11)}" cy="36" r="4" class="f-{role}"/>')
        body.append(text(lx + 28, 40, label, size=12))
        body.append("</g>")
        lx -= 8

    panel_w, panel_h, gap = 212, 214, 16
    series_roles = {"before": ("s2", "5 4"), "after": ("s1", None)}
    for place, (shape, rows) in enumerate(shapes.items()):
        px = 32 + (place % 4) * (panel_w + gap)
        py = 112 + (place // 4) * (panel_h + gap + 6)
        largest, before_largest, after_largest = rows[-1]
        win = gain(before_largest, after_largest) >= GAIN_CALLOUT
        body.append(f'<g data-shape="{esc(shape)}">')
        body.append(rect(px, py, panel_w, panel_h, "card", rx=8,
                         stroke="accent" if win else "edge", stroke_width=1.5 if win else 1))
        body.append(text(px + 12, py + 22, shape, size=12, weight="700", mono=True))
        if win:
            label = gain_label(before_largest, after_largest)
            pill_w = 14 + len(label) * 5.9
            body.append(rect(px + panel_w - 10 - pill_w, py + 9, pill_w, 18, "bg", rx=9,
                             stroke="accent"))
            body.append(text(px + panel_w - 10 - pill_w / 2, py + 22, label, size=10,
                             weight="700", anchor="middle", extra=[("data-gain", label)]))
        body.append(text(px + 12, py + 38,
                         f"after {after_largest} s at {events_label(largest)}", size=10,
                         role="muted", extra=[("data-header", after_largest)]))
        left, right = px + 44, px + panel_w - 14
        top, bottom = py + 50, py + panel_h - 30

        def sx(events):
            return left + (math.log10(events) - x_lo) / (x_hi - x_lo) * (right - left)

        def sy(value):
            return bottom - (math.log10(value) - y_lo) / (y_hi - y_lo) * (bottom - top)

        for power in range(y_lo + 1, y_hi, 2):
            value = 10 ** power
            y = sy(value)
            body.append(line(left, y, right, y, "grid",
                             extra=[("data-tick-seconds", seconds_label(value))]))
            body.append(text(left - 6, y + 4, f"{seconds_label(value)} s", size=10,
                             role="muted", anchor="end"))
        for power in range(x_lo, x_hi + 1):
            value = 10 ** power
            x = sx(value)
            body.append(line(x, top, x, bottom, "grid",
                             extra=[("data-tick-events", value)]))
            body.append(text(x, bottom + 16, events_label(value), size=10, role="muted",
                             anchor="middle"))
        body.append(line(left, bottom, right, bottom, "axis"))
        cap = sy(CAP_SECONDS)
        for series in ["before", "after"]:
            role, dash = series_roles[series]
            column = 1 if series == "before" else 2
            points = [(row[0], seconds(row[column]), row[column]) for row in rows]
            measured = [(sx(e), sy(v)) for e, v, _ in points if v is not None]
            if len(measured) > 1:
                path = " ".join(f"{'M' if i == 0 else 'L'}{num(x)},{num(y)}"
                                for i, (x, y) in enumerate(measured))
                body.append(f'<path d="{path}" class="s-{role}" fill="none" stroke-width="2" '
                            f'data-line="{series}"{attrs([("stroke-dasharray", dash)])}/>')
            for events, value, cell in points:
                if value is None:
                    x = sx(events)
                    if measured:
                        body.append(line(measured[-1][0], measured[-1][1], x, cap, role,
                                         width=1.5, dash="2 3",
                                         extra=[("data-cap-line", series)]))
                    body.append(f'<path d="M{num(x)},{num(cap - 6)} l-5,8 l10,0 Z" '
                                f'class="f-{role}" data-series="{series}" '
                                f'data-events="{events}" data-seconds="{esc(cell)}"/>')
                    body.append(text(x - 8, cap - 8, f"over {CAP_SECONDS} s", size=10,
                                     role="ink", anchor="end", weight="600",
                                     extra=[("data-cap-label", series)]))
                else:
                    body.append(f'<circle cx="{num(sx(events))}" cy="{num(sy(value))}" r="4" '
                                f'class="f-{role} s-card" stroke-width="1.5" '
                                f'data-series="{series}" data-events="{events}" '
                                f'data-seconds="{esc(cell)}"/>')
        body.append("</g>")
    body.append(text(32, height - 18,
                     "Both axes are log scales, so a line that rises one decade per decade of "
                     "events grows in proportion to the trace.",
                     size=11, role="muted"))
    last = {shape: rows[-1] for shape, rows in shapes.items()}
    slowest = max(last, key=lambda shape: float(last[shape][2]))
    capped = [shape for shape in last if seconds(last[shape][1]) is None]
    numeric = [shape for shape in last if seconds(last[shape][1]) is not None]
    worst = max(numeric, key=lambda shape: float(last[shape][1]))
    sizes = [str(events) for events, _, _ in shapes[slowest]]
    return svg(
        "performance", width, height,
        "Seconds per run against events in the trace",
        f"{len(shapes)} small multiples, one per synthetic trace shape, each plotting the "
        f"best time of a detect run at {', '.join(sizes[:-1])} and {sizes[-1]} events on "
        "log scales, before and after the performance slice. After it the slowest shape at "
        f"{last[slowest][0]} events is {slowest} at {last[slowest][2]} seconds. Before it, "
        f"{' and '.join(capped)} passed the cap of {CAP_SECONDS} seconds and {worst} took "
        f"{last[worst][1]} seconds.",
        body,
    )


FIGURES = {
    "how-it-works.svg": how_it_works,
    "detectors.svg": detectors,
    "otel-trace.svg": otel_trace,
    "ladder.svg": ladder,
    "performance.svg": performance,
}


def main(argv):
    check = "--check" in argv[1:]
    stale = []
    for name, build in FIGURES.items():
        content = build()
        path = os.path.join(MEDIA, name)
        if check:
            try:
                with open(path, encoding="utf-8", newline="") as handle:
                    current = handle.read()
            except FileNotFoundError:
                current = None
            if current != content:
                stale.append(name)
        else:
            with open(path, "w", encoding="utf-8", newline="\n") as handle:
                handle.write(content)
    if stale:
        print("figures differ from scripts/media/diagrams.py: " + ", ".join(stale))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
