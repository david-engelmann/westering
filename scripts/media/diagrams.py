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
# theme and dim to bright on the dark one.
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
    ("idle", "#e4e0d6", "#2f343e"),
    ("r1", "#84b9f3", "#1757ac"),
    ("r2", "#338ced", "#257de0"),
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
    width, height = 960, 500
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
        ("westering trace", "--format trace"),
        ("OpenAI tool call log", "--format openai"),
        ("Anthropic or Claude Code log", "--format anthropic"),
        ("OpenTelemetry trace export", "--format otel"),
    ]
    card_h, gap = 50, 10
    for place, (name, flag) in enumerate(inputs):
        y = top + place * (card_h + gap)
        body.append(rect(columns[0], y, col_w, card_h, "card", rx=8, stroke="edge",
                         extra=[("data-input", flag.split()[-1])]))
        body.append(text(columns[0] + 14, y + 21, name, size=13, weight="600"))
        body.append(text(columns[0] + 14, y + 38, flag, size=11, role="muted", mono=True))
        body.append(arrow(columns[0] + col_w + 4, y + card_h / 2, columns[1] - 6,
                          top + 115))
    body.append(text(columns[0], top + 4 * (card_h + gap) + 10,
                     "--format auto picks one from the file", size=11, role="muted"))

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
        ("Looping", ["the same calls repeat", "and none makes progress"]),
        ("Tool fixation", ["one tool takes the calls that", "find nothing, others go unused"]),
    ]
    for place, (name, lines) in enumerate(detectors):
        y = top + 80 + place * 72
        body.append(rect(columns[1] + 14, y, col_w - 28, 62, "bg", rx=6,
                         extra=[("data-detector", name.lower().replace(" ", "_"))]))
        body.append(rect(columns[1] + 14, y, 4, 62, "accent", rx=2))
        body.append(text(columns[1] + 28, y + 20, name, size=13, weight="700"))
        for row, part in enumerate(lines):
            body.append(text(columns[1] + 28, y + 37 + row * 15, part, size=11, role="muted"))

    outputs = [
        ("Detections JSON", "shape, steps and pattern"),
        ("OTLP stall spans", "--output otlp, joined to the trace"),
    ]
    for place, (name, sub) in enumerate(outputs):
        y = top + 40 + place * 90
        body.append(rect(columns[2], y, col_w, 60, "card", rx=8, stroke="edge"))
        body.append(text(columns[2] + 14, y + 25, name, size=13, weight="600"))
        body.append(text(columns[2] + 14, y + 43, sub, size=11, role="muted",
                         mono=sub.startswith("--")))
        body.append(arrow(columns[1] + col_w + 4, top + 115, columns[2] - 6, y + 30))

    # The ladder band.
    band_y = 422
    body.append(text(32, band_y - 18, "RESCUE LADDER, westering intervene", size=11,
                     role="muted", weight="700", extra=[("letter-spacing", "1.2")]))
    x = 32
    chip_h = 40
    body.append(rect(x, band_y, 110, chip_h, "card", rx=8, stroke="edge"))
    body.append(text(x + 55, band_y + 25, "scenario", size=13, anchor="middle"))
    x += 110
    for place, name in enumerate(RUNG_NAMES):
        body.append(arrow(x + 4, band_y + chip_h / 2, x + 24, band_y + chip_h / 2))
        x += 28
        body.append(rect(x, band_y, 124, chip_h, f"r{place + 1}", rx=8,
                         extra=[("data-rung", RUNG_KEYS[place])]))
        body.append(text(x + 62, band_y + 25, f"{place + 1}  {name}", size=13,
                         role=f"onr{place + 1}", anchor="middle", weight="600"))
        x += 124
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
            "Each tile is one tool call of an example trace. The bracket marks the evidence span",
            "detect reports, inside a stall window, a run of calls in which none makes progress.",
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
        body.append(rect(lx, 30, 12, 12, f"s{slot}", rx=3))
        body.append(text(lx + 18, 41, tool, size=12, mono=True))
        lx -= 10

    tile_w, tile_gap, tile_h = 168, 14, 86
    y = 110
    for name, stem, trace, detection in panels:
        body.append(f'<g data-trace="{esc(trace["trace_id"])}">')
        body.append(text(32, y, name, size=16, weight="700"))
        body.append(text(32 + len(name) * 8.6 + 12, y, f"examples/{stem}_trace.json",
                         size=12, role="muted", mono=True))
        span = detection["evidence_span"]
        first, last = span["start_step"], span["end_step"]
        steps = [event["step"] for event in trace["events"]]
        bx1 = 32 + steps.index(first) * (tile_w + tile_gap)
        bx2 = 32 + steps.index(last) * (tile_w + tile_gap) + tile_w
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
            x = 32 + place * (tile_w + tile_gap)
            slot = tools_order.index(event["tool"]) + 1
            progress = "true" if event["progress"] else "false"
            body.append(
                f'<g data-step="{event["step"]}" data-tool="{esc(event["tool"])}" '
                f'data-progress="{progress}">'
            )
            body.append(rect(x, ty, tile_w, tile_h, "card", rx=8, stroke="edge"))
            body.append(rect(x + 1, ty + 1, tile_w - 2, 4, f"s{slot}", rx=2))
            body.append(text(x + 12, ty + 24, f"step {event['step']}", size=11, role="muted"))
            if event["progress"]:
                body.append(f'<circle cx="{num(x + tile_w - 72)}" cy="{num(ty + 20)}" r="4" '
                            'class="f-good"/>')
                body.append(text(x + tile_w - 62, ty + 24, "progress", size=11))
            else:
                body.append(f'<circle cx="{num(x + tile_w - 88)}" cy="{num(ty + 20)}" r="3.5" '
                            'class="f-card s-muted" stroke-width="1.2"/>')
                body.append(text(x + tile_w - 78, ty + 24, "no progress", size=11,
                                 role="muted"))
            body.append(text(x + 12, ty + 46, event["tool"], size=15, weight="700", mono=True))
            arguments = event["call"][len(event["tool"]) + 1:-1].split(", ")
            for row, part in enumerate(arguments[:2]):
                body.append(text(x + 12, ty + 64 + row * 14, part, size=11, role="muted",
                                 mono=True))
            body.append("</g>")
        body.append(text(32, ty + tile_h + 26, "detail", size=11, role="muted",
                         weight="700"))
        body.append(text(80, ty + tile_h + 26, detection["detail"], size=12, mono=True))
        body.append("</g>")
        y += 200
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
    width, height = 960, 490
    source = load("examples/otel/genai.json")
    stalls = load("examples/otel/genai_stalls.json")
    spans = [span for rs in source["resourceSpans"] for ss in rs["scopeSpans"]
             for span in ss["spans"]]
    written = [span for rs in stalls["resourceSpans"] for ss in rs["scopeSpans"]
               for span in ss["spans"]]
    spans.sort(key=lambda span: int(span["startTimeUnixNano"]))
    root = spans[0]
    origin = int(root["startTimeUnixNano"])
    total_ms = (int(root["endTimeUnixNano"]) - origin) / 1e6
    body = heading(
        "An OpenTelemetry trace in, a stall span out",
        [
            "examples/otel/genai.json holds one agent run as GenAI spans. detect --output otlp",
            "writes the looping stall it finds as a span of the same trace, linked to its calls.",
        ],
    )
    tools = []
    for span in spans[1:]:
        tool = attribute(span, "gen_ai.tool.name")
        if tool not in tools:
            tools.append(tool)
    lx = width - 32
    legend = [(tool, f"s{place + 1}") for place, tool in enumerate(tools)]
    legend.append(("stall", "accent"))
    for label, role in reversed(legend):
        w = 28 + len(label) * 7.5
        lx -= w
        body.append(rect(lx, 30, 12, 12, role, rx=3))
        body.append(text(lx + 18, 41, label, size=12, mono=True))
        lx -= 10

    plot_x, plot_w = 300, 625
    scale = plot_w / 250.0
    top = 118
    row_h = 30
    rows = len(spans) + 1
    axis_y = top + rows * row_h + 26
    body.append(f'<g data-scale="{num(scale)}" data-plot-x="{plot_x}">')
    for tick in range(0, 251, 50):
        x = plot_x + tick * scale
        body.append(line(x, top - 8, x, axis_y - 12, "grid"))
        body.append(text(x, axis_y + 4, f"{tick} ms", size=11, role="muted", anchor="middle"))
    body.append("</g>")

    def ms(value):
        return (int(value) - origin) / 1e6

    bar_y = {}
    failure = None
    for place, span in enumerate(spans):
        y = top + place * row_h
        tool = attribute(span, "gen_ai.tool.name")
        failed = span.get("status", {}).get("code") == 2
        start, end = ms(span["startTimeUnixNano"]), ms(span["endTimeUnixNano"])
        role = "root" if tool is None else f"s{tools.index(tool) + 1}"
        body.append(text(32 + (0 if tool is None else 14), y + 15, span["name"], size=12,
                         mono=True))
        bar_y[span["spanId"]] = (plot_x + start * scale, plot_x + end * scale, y)
        body.append(rect(plot_x + start * scale, y + 2, (end - start) * scale, 16, role, rx=4,
                         extra=[("data-span", span["spanId"]), ("data-start-ms", num(start)),
                                ("data-end-ms", num(end)),
                                ("data-failed", "true" if failed else None)]))
        if failed:
            failure = (span["status"].get("message", ""), span["name"])
            body.append(text(plot_x + start * scale - 8, y + 15, "error", size=11,
                             role="bad", anchor="end", weight="700"))

    # The written stall.
    sep_y = top + len(spans) * row_h + 2
    body.append(line(32, sep_y, width - 32, sep_y, "edge", dash="3 4"))
    for span in written:
        y = sep_y + 8
        start, end = ms(span["startTimeUnixNano"]), ms(span["endTimeUnixNano"])
        links = [link["spanId"] for link in span.get("links", [])]
        body.append(text(32, y + 15, span["name"], size=12, mono=True, weight="700"))
        body.append(text(32 + len(span["name"]) * 7.4 + 10, y + 15,
                         "written by westering", size=11, role="muted"))
        for link in links:
            x1, x2, ly = bar_y[link]
            body.append(rect(x1 - 2, ly, x2 - x1 + 4, 20, "card", rx=5, stroke="accent",
                             extra=[("fill-opacity", "0")], stroke_width=2))
            body.append(line((x1 + x2) / 2, ly + 21, (x1 + x2) / 2, y + 1, "accent",
                             width=1.2, dash="2 3"))
        body.append(rect(plot_x + start * scale, y + 2, (end - start) * scale, 16, "accent",
                         rx=4, extra=[("data-span", span["spanId"]),
                                      ("data-start-ms", num(start)),
                                      ("data-end-ms", num(end)),
                                      ("data-links", " ".join(links))]))
    body.append(text(plot_x, axis_y + 30,
                     f"Times from the start of the root span, {num(total_ms)} ms in all. "
                     "The ringed calls are the evidence the stall links to.",
                     size=11, role="muted"))
    if failure:
        body.append(text(plot_x, axis_y + 48,
                         f'The call marked error ended with status code 2 and the message "{failure[0]}".',
                         size=11, role="muted"))
    calls = [attribute(span, "gen_ai.tool.name") for span in spans[1:]]
    linked = [attribute(span, "gen_ai.tool.name") for span in spans[1:]
              if span["spanId"] in written[0].get("links", []) or any(
                  link["spanId"] == span["spanId"] for link in written[0].get("links", []))]
    return svg(
        "otel-trace", width, height,
        "An OpenTelemetry trace in, a stall span out",
        f"A waterfall of the {len(spans)} spans of examples/otel/genai.json, a root span "
        f"{root['name']} over {len(calls)} tool calls in this order, {', '.join(calls)}. "
        f"Below it, the {written[0]['name']} span detect writes into the same trace runs "
        f"from {num(ms(written[0]['startTimeUnixNano']))} to "
        f"{num(ms(written[0]['endTimeUnixNano']))} ms and links to {len(linked)} "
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
    width, height = 960, 520
    body = heading(
        "Which rung clears each scenario",
        [
            "The six scripted scenarios under examples/scenarios. Each square is a step of the",
            "session, and each numbered mark is a rung westering fired when the stall held.",
        ],
    )
    # The legend.
    lx, ly = 32, 100
    for place, name in enumerate(RUNG_NAMES):
        body.append(f'<circle cx="{num(lx + 9)}" cy="{ly}" r="9" class="f-r{place + 1}"/>')
        body.append(text(lx + 9, ly + 4, str(place + 1), size=11, role=f"onr{place + 1}",
                         anchor="middle", weight="700"))
        body.append(text(lx + 24, ly + 4, name, size=12))
        lx += 24 + len(name) * 7 + 22
    for role, name in [("good", "progress"), ("idle", "no progress")]:
        body.append(rect(lx, ly - 7, 14, 14, role, rx=3))
        body.append(text(lx + 20, ly + 4, name, size=12))
        lx += 20 + len(name) * 7 + 22
    body.append(rect(lx, ly - 2, 22, 4, "accent", rx=2))
    body.append(text(lx + 28, ly + 4, "stall the detector saw", size=12))

    outcomes = []
    cell, gap = 26, 4
    grid_x = 262
    top = 136
    row_h = 54
    for place, stem in enumerate(SCENARIOS):
        record = load(f"examples/scenarios/{stem}.json")
        y = top + place * row_h
        outcome = record["outcome"]
        cleared = record.get("cleared_by")
        body.append(f'<g data-scenario="{esc(stem)}" data-outcome="{esc(outcome)}"'
                    f'{attrs([("data-cleared-by", cleared)])}>')
        body.append(text(32, y + 38, stem, size=12, mono=True))
        steps = [event["step"] for event in record["events"]]
        for event in record["events"]:
            x = grid_x + steps.index(event["step"]) * (cell + gap)
            role = "good" if event["progress"] else "idle"
            body.append(rect(x, y + 24, cell, 20, role, rx=4,
                             extra=[("data-step", event["step"]),
                                    ("data-progress", "true" if event["progress"] else "false")]))
        for detection in record["detections"]:
            span = detection["evidence_span"]
            x1 = grid_x + steps.index(span["start_step"]) * (cell + gap)
            x2 = grid_x + steps.index(span["end_step"]) * (cell + gap) + cell
            body.append(rect(x1, y + 47, x2 - x1, 3, "accent", rx=1.5,
                             extra=[("data-evidence",
                                     f"{span['start_step']} {span['end_step']}")]))
        for intervention in record["interventions"]:
            rung = RUNG_KEYS.index(intervention["rung"]) + 1
            x = grid_x + steps.index(intervention["at_step"]) * (cell + gap) + cell / 2
            body.append(f'<circle cx="{num(x)}" cy="{y + 11}" r="9" class="f-r{rung}" '
                        f'data-rung="{intervention["rung"]}" '
                        f'data-at-step="{intervention["at_step"]}"/>')
            body.append(text(x, y + 15, str(rung), size=11, role=f"onr{rung}",
                             anchor="middle", weight="700"))
        ox = grid_x + 15 * (cell + gap) + 18
        if outcome == "cleared":
            body.append(f'<circle cx="{num(ox + 7)}" cy="{y + 34}" r="7" class="f-good"/>')
            body.append(f'<path d="M{num(ox + 3.5)},{y + 34} l2.5,2.8 l4.5,-5.6" '
                        'class="s-card" fill="none" stroke-width="2" '
                        'stroke-linecap="round" stroke-linejoin="round"/>')
            words = f"cleared by {RUNG_NAMES[RUNG_KEYS.index(cleared)]}"
            outcomes.append(f"{stem} clears on {RUNG_NAMES[RUNG_KEYS.index(cleared)]}")
        else:
            body.append(f'<circle cx="{num(ox + 7)}" cy="{y + 34}" r="7" class="f-bad"/>')
            body.append(line(ox + 4, y + 31, ox + 10, y + 37, "card", width=2))
            body.append(line(ox + 10, y + 31, ox + 4, y + 37, "card", width=2))
            last = RUNG_NAMES[RUNG_KEYS.index(record["interventions"][-1]["rung"])]
            words = f"still stalled after {last}"
            outcomes.append(f"{stem} is still stalled after {last}")
        body.append(text(ox + 22, y + 38, words, size=13, weight="600"))
        body.append("</g>")
    axis_y = top + len(SCENARIOS) * row_h + 16
    for step in range(15):
        x = grid_x + step * (cell + gap) + cell / 2
        body.append(text(x, axis_y, str(step), size=10, role="muted", anchor="middle"))
    body.append(text(grid_x - 12, axis_y, "step", size=10, role="muted", anchor="end"))
    body.append(text(32, axis_y + 30,
                     "A rung fires only after every lower rung has been tried for that stall. "
                     "The last scenario runs out of rungs, and kill belongs to arvin.",
                     size=11, role="muted"))
    return svg(
        "ladder", width, height,
        "Which rung clears each scenario",
        f"{len(SCENARIOS)} scripted scenarios as rows of steps, with a mark for each rung "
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


def performance():
    width, height = 960, 600
    shapes = performance_rows()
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
        body.append(line(lx, 36, lx + 22, 36, role, width=2, dash=dash))
        body.append(f'<circle cx="{num(lx + 11)}" cy="36" r="4" class="f-{role}"/>')
        body.append(text(lx + 28, 40, label, size=12))
        lx -= 8

    panel_w, panel_h, gap = 212, 214, 16
    x_lo, x_hi = 3, 6
    y_lo, y_hi = -3, 3
    for place, (shape, rows) in enumerate(shapes.items()):
        px = 32 + (place % 4) * (panel_w + gap)
        py = 112 + (place // 4) * (panel_h + gap + 6)
        body.append(f'<g data-shape="{esc(shape)}">')
        body.append(rect(px, py, panel_w, panel_h, "card", rx=8, stroke="edge"))
        body.append(text(px + 12, py + 22, shape, size=12, weight="700", mono=True))
        left, right = px + 44, px + panel_w - 14
        top, bottom = py + 36, py + panel_h - 30

        def sx(events):
            return left + (math.log10(events) - x_lo) / (x_hi - x_lo) * (right - left)

        def sy(value):
            return bottom - (math.log10(value) - y_lo) / (y_hi - y_lo) * (bottom - top)

        for power, label in [(-2, "0.01"), (0, "1"), (2, "100")]:
            y = sy(10 ** power)
            body.append(line(left, y, right, y, "grid"))
            body.append(text(left - 6, y + 4, label, size=10, role="muted", anchor="end"))
        for power, label in [(3, "1k"), (4, "10k"), (5, "100k"), (6, "1M")]:
            x = sx(10 ** power)
            body.append(line(x, top, x, bottom, "grid"))
            body.append(text(x, bottom + 16, label, size=10, role="muted", anchor="middle"))
        body.append(line(left, bottom, right, bottom, "axis"))
        cap = sy(120)
        for column, role, dash in [(1, "s2", "5 4"), (2, "s1", None)]:
            points = []
            for events, before, after in rows:
                value = seconds((before, after)[column - 1])
                points.append((events, value, (before, after)[column - 1]))
            measured = [(sx(e), sy(v)) for e, v, _ in points if v is not None]
            if len(measured) > 1:
                path = " ".join(f"{'M' if i == 0 else 'L'}{num(x)},{num(y)}"
                                for i, (x, y) in enumerate(measured))
                body.append(f'<path d="{path}" class="s-{role}" fill="none" stroke-width="2"'
                            f'{attrs([("stroke-dasharray", dash)])}/>')
            series = "before" if column == 1 else "after"
            for events, value, cell in points:
                if value is None:
                    x = sx(events)
                    body.append(f'<path d="M{num(x)},{num(cap - 6)} l-5,8 l10,0 Z" '
                                f'class="f-{role}" data-series="{series}" '
                                f'data-events="{events}" data-seconds="{esc(cell)}"/>')
                    body.append(text(x - 8, cap + 2, "over 120 s", size=10, role="ink",
                                     anchor="end", weight="600"))
                else:
                    body.append(f'<circle cx="{num(sx(events))}" cy="{num(sy(value))}" r="4" '
                                f'class="f-{role} s-card" stroke-width="1.5" '
                                f'data-series="{series}" data-events="{events}" '
                                f'data-seconds="{esc(cell)}"/>')
        events, before, after = rows[-1]
        body.append(text(px + panel_w - 12, py + 22, f"{after} s at 1M", size=11,
                         role="muted", anchor="end"))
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
    sizes = ", ".join(str(events) for events, _, _ in shapes[slowest])
    return svg(
        "performance", width, height,
        "Seconds per run against events in the trace",
        f"{len(shapes)} small multiples, one per synthetic trace shape, each plotting the "
        f"best time of a detect run at {sizes} events on log scales, before and after "
        f"the performance slice. After it the slowest shape at {last[slowest][0]} events "
        f"is {slowest} at {last[slowest][2]} seconds. Before it, "
        f"{' and '.join(capped)} passed the cap of 120 seconds and {worst} took "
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
