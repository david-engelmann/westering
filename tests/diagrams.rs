//! The figures under docs/media that scripts/media/diagrams.py draws,
//! read back against the committed files they are drawn from. VIS-1
//! to VIS-5 in CONTRACT.md. Each test reads what a reader sees, the
//! place of each mark on the figure's own labelled axes and the text
//! beside it, as well as the values each mark carries.

mod common;

use common::{field, int_of, list, root, text_of, value};
use westering::pyjson::Value;

const FIGURES: [&str; 5] = [
    "how-it-works.svg",
    "detectors.svg",
    "otel-trace.svg",
    "ladder.svg",
    "performance.svg",
];

const RAW: &str = "https://raw.githubusercontent.com/david-engelmann/westering/main/docs/media/";

const RUNGS: [(&str, &str); 4] = [
    ("nudge", "nudge"),
    ("sharper_prompt", "sharper prompt"),
    ("smaller_subtask", "smaller subtask"),
    ("fork", "fork"),
];

/// Coordinates are written with one decimal, so a place computed
/// from the data matches to within this.
const NEAR: f64 = 0.15;

fn read(relative: &str) -> String {
    std::fs::read_to_string(root().join(relative))
        .unwrap_or_else(|error| panic!("{relative} reads, {error}"))
}

fn figure(name: &str) -> String {
    read(&format!("docs/media/{name}"))
}

fn unescape(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// One start tag of an SVG, its name and its attributes in order.
#[derive(Debug)]
struct Element {
    name: String,
    attributes: Vec<(String, String)>,
}

impl Element {
    fn get(&self, key: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    fn at(&self, key: &str) -> &str {
        self.get(key)
            .unwrap_or_else(|| panic!("{} carries {key}, {:?}", self.name, self.attributes))
    }

    fn number(&self, key: &str) -> f64 {
        self.at(key)
            .parse()
            .unwrap_or_else(|_| panic!("{key} is a number, {:?}", self.attributes))
    }
}

/// The attributes of one start tag, the text after its name.
fn tag_attributes(mut body: &str) -> Vec<(String, String)> {
    let mut attributes = Vec::new();
    while let Some(equals) = body.find("=\"") {
        let key = body[..equals].trim().to_string();
        let after = &body[equals + 2..];
        let end = after.find('"').expect("an attribute value closes");
        attributes.push((key, unescape(&after[..end])));
        body = after[end + 1..].trim_start();
    }
    attributes
}

/// The start tags of an SVG in document order. Text, end tags and
/// the style block are skipped.
fn elements(svg: &str) -> Vec<Element> {
    let mut out = Vec::new();
    let mut rest = svg;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        if rest.starts_with('/') || rest.starts_with('?') || rest.starts_with('!') {
            continue;
        }
        let close = rest.find('>').expect("a tag closes");
        let tag = rest[..close].trim_end_matches('/');
        rest = &rest[close + 1..];
        let name_end = tag.find(char::is_whitespace).unwrap_or(tag.len());
        let name = tag[..name_end].to_string();
        let attributes = tag_attributes(&tag[name_end..]);
        if name == "style"
            && let Some(end) = rest.find("</style>")
        {
            rest = &rest[end..];
        }
        out.push(Element { name, attributes });
    }
    out
}

/// Each text element, its attributes and its text, in order.
fn text_elements(svg: &str) -> Vec<(Element, String)> {
    svg.split("<text ")
        .skip(1)
        .filter_map(|part| {
            let open = part.find('>')?;
            let end = part.find("</text>")?;
            let element = Element {
                name: "text".to_string(),
                attributes: tag_attributes(&part[..open]),
            };
            Some((element, unescape(&part[open + 1..end])))
        })
        .collect()
}

/// The text of each text element, in order.
fn texts(svg: &str) -> Vec<String> {
    text_elements(svg)
        .into_iter()
        .map(|(_, text)| text)
        .collect()
}

/// The text between the first start tag of a name and its end tag.
fn inner(svg: &str, name: &str) -> String {
    let start = svg
        .find(&format!("<{name} "))
        .unwrap_or_else(|| panic!("the figure holds a {name}"));
    let body = &svg[start..];
    let open = body.find('>').unwrap() + 1;
    let close = body.find(&format!("</{name}>")).unwrap();
    unescape(&body[open..close])
}

/// Each group a marker opens, up to its end tag. The groups read
/// this way hold no group of their own.
fn groups<'a>(svg: &'a str, marker: &str) -> Vec<&'a str> {
    svg.match_indices(marker)
        .map(|(at, _)| {
            let rest = &svg[at..];
            &rest[..rest.find("</g>").expect("a group closes")]
        })
        .collect()
}

/// The text from each place a marker opens to the next, or the end.
fn stretches<'a>(svg: &'a str, marker: &str) -> Vec<&'a str> {
    let starts: Vec<usize> = svg.match_indices(marker).map(|(at, _)| at).collect();
    starts
        .iter()
        .enumerate()
        .map(|(index, &at)| &svg[at..starts.get(index + 1).copied().unwrap_or(svg.len())])
        .collect()
}

fn with<'a>(all: &'a [Element], key: &str) -> Vec<&'a Element> {
    all.iter()
        .filter(|element| element.get(key).is_some())
        .collect()
}

/// A number as the script writes a coordinate, at most one decimal.
fn num(number: f64) -> String {
    let text = format!("{number:.1}");
    text.strip_suffix(".0").map(str::to_string).unwrap_or(text)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= NEAR
}

fn progress_of(event: &Value) -> bool {
    matches!(field(event, "progress"), Value::Bool(true))
}

fn failed(span: &Value) -> bool {
    matches!(field(field(span, "status"), "code"), Value::Int(code) if code == "2")
}

fn steps_of(record: &Value) -> Vec<i64> {
    list(record, "events")
        .iter()
        .map(|event| int_of(event, "step"))
        .collect()
}

fn place_of(steps: &[i64], step: i64) -> f64 {
    steps
        .iter()
        .position(|&each| each == step)
        .unwrap_or_else(|| panic!("step {step} is an event")) as f64
}

#[test]
fn the_script_reads_only_the_standard_library_and_names_each_figure() {
    // VIS-1.
    let script = read("scripts/media/diagrams.py");
    let imports: Vec<&str> = script
        .lines()
        .filter(|line| {
            let trimmed = line.trim_start();
            trimmed.starts_with("import ") || trimmed.starts_with("from ")
        })
        .collect();
    assert_eq!(
        imports,
        [
            "import html",
            "import json",
            "import math",
            "import os",
            "import sys"
        ]
    );
    for name in FIGURES {
        assert!(script.contains(&format!("\"{name}\": ")), "{name}");
    }
    assert!(
        read("scripts/media/render.sh").contains("\npython3 scripts/media/diagrams.py\n"),
        "render.sh runs the script"
    );
    assert!(
        read(".github/workflows/ci.yml")
            .lines()
            .any(|line| line.trim() == "run: python3 scripts/media/diagrams.py --check"),
        "CI checks the figures"
    );
}

/// The fill a palette block of a style gives a role.
fn fill_of(block: &str, role: &str) -> String {
    let key = format!(".f-{role}{{fill:");
    let at = block
        .find(&key)
        .unwrap_or_else(|| panic!("the block paints {role}"))
        + key.len();
    block[at..at + block[at..].find('}').unwrap()].to_string()
}

#[test]
fn each_figure_is_a_self_contained_accessible_svg() {
    // VIS-2.
    for name in FIGURES {
        let svg = figure(name);
        assert!(
            svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" "),
            "{name}"
        );
        assert!(svg.bytes().all(|byte| byte < 128), "{name} is ASCII");
        for outside in ["href", "url(", "@import"] {
            assert!(!svg.contains(outside), "{name} carries {outside}");
        }
        assert_eq!(svg.matches("http").count(), 1, "{name} names an address");
        let style = &svg[svg.find("<style>").unwrap()..svg.find("</style>").unwrap()];
        let (light, dark) = style
            .split_once("@media (prefers-color-scheme: dark){")
            .unwrap_or_else(|| panic!("{name} has a dark palette"));
        for role in ["bg", "card", "ink", "muted"] {
            assert_ne!(
                fill_of(light, role),
                fill_of(dark, role),
                "{name} paints {role} alike in both palettes"
            );
        }
        let all = elements(&svg);
        let root_element = &all[0];
        assert_eq!(root_element.name, "svg");
        assert_eq!(root_element.at("role"), "img", "{name}");
        let stem = name.trim_end_matches(".svg");
        assert_eq!(
            root_element.at("aria-labelledby"),
            format!("{stem}-title {stem}-desc"),
            "{name}"
        );
        assert_eq!(all[1].name, "title");
        assert_eq!(all[1].at("id"), format!("{stem}-title"));
        assert_eq!(all[2].name, "desc");
        assert_eq!(all[2].at("id"), format!("{stem}-desc"));
        assert!(!inner(&svg, "title").is_empty(), "{name}");
        let words = inner(&svg, "desc").split_whitespace().count();
        assert!(words >= 20, "{name} describes itself in {words} words");
        // The first shape paints the whole figure.
        assert_eq!(all[3].name, "style");
        let background = &all[4];
        assert_eq!(background.name, "rect");
        assert_eq!(background.at("x"), "0");
        assert_eq!(background.at("y"), "0");
        assert_eq!(background.at("width"), root_element.at("width"));
        assert_eq!(background.at("height"), root_element.at("height"));
        assert_eq!(background.at("class"), "f-bg");
    }
    // Control. The readers find tags, attributes, texts and groups.
    let probe = "<svg a=\"1\"><style>x{y:z}</style><g data-x=\"&quot;q&quot;\"><text x=\"1\">a &amp; b</text></g><g data-x=\"2\"></g></svg>";
    let found = elements(probe);
    let names: Vec<&str> = found.iter().map(|element| element.name.as_str()).collect();
    assert_eq!(names, ["svg", "style", "g", "text", "g"]);
    assert_eq!(found[2].at("data-x"), "\"q\"");
    assert_eq!(texts(probe), ["a & b"]);
    assert_eq!(groups(probe, "<g data-x=").len(), 2);
    assert_eq!(
        stretches(probe, "<g data-x=")[1],
        "<g data-x=\"2\"></g></svg>"
    );
    assert_eq!(fill_of(".f-bg{fill:#fff}.s-bg{stroke:#fff}", "bg"), "#fff");
}

#[test]
fn the_how_it_works_figure_names_the_formats_detectors_and_rungs() {
    // VIS-3 and VIS-5.
    let svg = figure("how-it-works.svg");
    let cli = read("docs/cli.md");
    let values = cli
        .split("[possible values: ")
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .expect("the reference names the formats");
    let formats: Vec<&str> = values
        .split(", ")
        .filter(|format| *format != "auto")
        .collect();
    let cards = groups(&svg, "<g data-input=");
    assert_eq!(cards.len(), formats.len());
    let mut above = f64::MIN;
    for (card, format) in cards.iter().zip(&formats) {
        let drawn = elements(card);
        assert_eq!(drawn[0].at("data-input"), *format);
        assert_eq!(texts(card)[1], format!("--format {format}"));
        // The cards stand top to bottom in the order of the reference.
        let y = drawn[1].number("y");
        assert!(y > above, "{format}");
        above = y + drawn[1].number("height");
    }
    let detectors: Vec<String> = groups(&svg, "<g data-detector=")
        .iter()
        .map(|group| elements(group)[0].at("data-detector").to_string())
        .collect();
    assert_eq!(detectors, ["looping", "tool_fixation"]);
    let ladder = read("docs/ladder.md");
    let chips = groups(&svg, "<g data-rung=");
    assert_eq!(chips.len(), RUNGS.len());
    let mut left = f64::MIN;
    for (place, (chip, (key, name))) in chips.iter().zip(RUNGS).enumerate() {
        let order = place + 1;
        assert!(ladder.contains(&format!("| {order} | `{key}` |")), "{key}");
        let found = elements(chip);
        assert_eq!(found[0].at("data-rung"), key);
        assert_eq!(found[1].at("class"), format!("f-r{order}"));
        let label = format!("{order}  {name}");
        assert_eq!(texts(chip), std::slice::from_ref(&label));
        // The chips run left to right in rung order, each label
        // centred on its own chip with room to spare.
        let (x, w) = (found[1].number("x"), found[1].number("width"));
        assert!(x > left, "{key} stands right of the rung below it");
        left = x + w;
        assert!(near(found[2].number("x"), x + w / 2.0), "{key}");
        assert!(w >= 24.0 + label.len() as f64 * 7.0, "{key} has room");
    }
    assert!(
        texts(&svg)
            .iter()
            .any(|text| text == "kill, owned by arvin")
    );
}

#[test]
fn the_detectors_figure_draws_each_event_and_evidence_span() {
    // VIS-3 and VIS-5.
    let svg = figure("detectors.svg");
    let all = elements(&svg);
    let desc = inner(&svg, "desc");
    let layout = with(&all, "data-pitch");
    assert_eq!(layout.len(), 1);
    let (x0, pitch, width) = (
        layout[0].number("data-x0"),
        layout[0].number("data-pitch"),
        layout[0].number("data-width"),
    );
    // The tiles of a row stand apart and inside the figure.
    let figure_width = all[0].number("width");
    assert!(
        pitch >= width + 8.0,
        "tiles {width} wide at a pitch of {pitch}"
    );
    assert!(x0 >= 32.0 && x0 + 4.0 * pitch + width <= figure_width - 32.0);
    let panels = stretches(&svg, "<g data-trace=");
    assert_eq!(panels.len(), 2);
    let mut details = Vec::new();
    let mut row_above = f64::MIN;
    let mut used: Vec<String> = Vec::new();
    let mut tools: Vec<String> = Vec::new();
    for (panel, stem) in panels.iter().zip(["looping", "fixation"]) {
        let trace = value(&read(&format!("examples/{stem}_trace.json")));
        let found = value(&read(&format!("examples/{stem}_detections.json")));
        assert_eq!(list(&found, "detections").len(), 1);
        let detection = &list(&found, "detections")[0];
        for tool in list(&trace, "tools_available") {
            let tool = tool.as_str().unwrap().to_string();
            if !tools.contains(&tool) {
                tools.push(tool);
            }
        }
        assert_eq!(
            elements(panel)[0].at("data-trace"),
            text_of(&trace, "trace_id")
        );
        let events = list(&trace, "events");
        let tiles = groups(panel, "<g data-step=");
        assert_eq!(tiles.len(), events.len(), "{stem}");
        let steps = steps_of(&trace);
        let span = field(detection, "evidence_span");
        let (first, last) = (int_of(span, "start_step"), int_of(span, "end_step"));
        let row_y = elements(tiles[0])[1].number("y");
        assert!(row_y > row_above, "{stem} stands below the panel above it");
        row_above = row_y + elements(tiles[0])[1].number("height");
        for (place, (tile, event)) in tiles.iter().zip(events).enumerate() {
            let drawn = elements(tile);
            let tool = text_of(event, "tool");
            let progress = progress_of(event);
            let step = int_of(event, "step");
            assert_eq!(drawn[0].at("data-step"), step.to_string());
            assert_eq!(drawn[0].at("data-tool"), tool);
            assert_eq!(drawn[0].at("data-progress"), progress.to_string());
            assert!(near(drawn[1].number("x"), x0 + place as f64 * pitch));
            assert_eq!(drawn[1].number("width"), width);
            assert_eq!(
                drawn[1].number("y"),
                row_y,
                "{stem} {place} stands in its row"
            );
            // A tile inside the evidence span is outlined in the
            // bracket's color, and one outside it is faded.
            let inside = (first..=last).contains(&step);
            assert_eq!(drawn[0].at("data-in-span"), inside.to_string());
            assert_eq!(drawn[0].get("opacity").is_some(), !inside, "{stem} {place}");
            assert_eq!(
                drawn[1].at("class"),
                if inside {
                    "f-card s-accent"
                } else {
                    "f-card s-edge"
                },
                "{stem} {place}"
            );
            // The strip of the tool's color runs across the tile's top.
            let slot = tools.iter().position(|each| each == tool).unwrap() + 1;
            assert_eq!(drawn[2].at("class"), format!("f-s{slot}"), "{stem} {place}");
            assert!(near(drawn[2].number("y"), row_y + 1.0), "{stem} {place}");
            assert!(near(drawn[2].number("x"), drawn[1].number("x") + 1.0));
            assert!(near(drawn[2].number("width"), width - 2.0));
            let dot = drawn
                .iter()
                .find(|element| element.name == "circle")
                .unwrap();
            assert_eq!(dot.at("class").starts_with("f-good"), progress);
            let call = text_of(event, "call");
            let arguments = &call[tool.len() + 1..call.len() - 1];
            let mut expected = vec![
                format!("step {}", int_of(event, "step")),
                (if progress { "progress" } else { "no progress" }).to_string(),
                tool.to_string(),
            ];
            expected.extend(arguments.split(", ").map(str::to_string));
            assert_eq!(texts(tile), expected, "{stem} {place}");
            if !used.contains(&tool.to_string()) {
                used.push(tool.to_string());
            }
        }
        let shape = text_of(detection, "shape");
        let brackets = groups(panel, "<g data-evidence=");
        assert_eq!(brackets.len(), 1);
        let bracket = elements(brackets[0]);
        assert_eq!(bracket[0].at("data-evidence"), format!("{first} {last}"));
        assert_eq!(bracket[0].at("data-shape"), shape);
        assert!(near(
            bracket[1].number("x1"),
            x0 + place_of(&steps, first) * pitch
        ));
        assert!(near(
            bracket[1].number("x2"),
            x0 + place_of(&steps, last) * pitch + width
        ));
        // The bracket stands just above the tiles it spans.
        let bracket_y = bracket[1].number("y1");
        assert!(bracket_y < row_y && row_y - bracket_y <= 30.0, "{stem}");
        let label = format!("{}, steps {first} to {last}", shape.replace('_', " "));
        assert_eq!(texts(brackets[0]), [label]);
        let detail = text_of(detection, "detail").to_string();
        assert!(texts(panel).contains(&detail), "{stem} shows its detail");
        let said = format!(
            "In {}, detect reports {} over steps {first} to {last}, {detail}.",
            text_of(&trace, "trace_id"),
            shape.replace('_', " ")
        );
        assert!(desc.contains(&said), "{said}");
        details.push(detail);
    }
    // Each panel shows its own detail and not the other's.
    assert!(!texts(panels[0]).contains(&details[1]));
    assert!(!texts(panels[1]).contains(&details[0]));
    used.sort_by_key(|tool| tools.iter().position(|each| each == tool));
    let mut named: Vec<(f64, String)> = groups(&svg, "<g data-legend=")
        .iter()
        .map(|entry| {
            let drawn = elements(entry);
            let tool = drawn[0].at("data-legend").to_string();
            let slot = tools.iter().position(|each| *each == tool).unwrap() + 1;
            assert_eq!(drawn[1].at("class"), format!("f-s{slot}"));
            assert_eq!(texts(entry), std::slice::from_ref(&tool));
            (drawn[1].number("x"), tool)
        })
        .collect();
    // The legend reads left to right in the order the tools are offered.
    named.sort_by(|a, b| a.0.total_cmp(&b.0));
    let named: Vec<String> = named.into_iter().map(|(_, tool)| tool).collect();
    assert_eq!(named, used);
}

/// The spans of an OTLP request, in file order.
fn otlp_spans(request: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for resource in list(request, "resourceSpans") {
        for scope in list(resource, "scopeSpans") {
            out.extend(list(scope, "spans").iter().cloned());
        }
    }
    out
}

fn nanos(span: &Value, key: &str) -> u128 {
    text_of(span, key).parse().expect("a time is decimal text")
}

fn tool_name(span: &Value) -> Option<String> {
    let attributes = field(span, "attributes").as_list()?;
    attributes.iter().find_map(|item| {
        (text_of(item, "key") == "gen_ai.tool.name")
            .then(|| text_of(field(item, "value"), "stringValue").to_string())
    })
}

#[test]
fn the_trace_figure_places_each_span_at_its_times() {
    // VIS-3 and VIS-5.
    let svg = figure("otel-trace.svg");
    let all = elements(&svg);
    let desc = inner(&svg, "desc");
    let mut spans = otlp_spans(&value(&read("examples/otel/genai.json")));
    spans.sort_by_key(|span| nanos(span, "startTimeUnixNano"));
    let written = otlp_spans(&value(&read("examples/otel/genai_stalls.json")));
    let origin = nanos(&spans[0], "startTimeUnixNano");
    let ms = |span: &Value, key: &str| (nanos(span, key) - origin) as f64 / 1e6;
    let subtitle_y = text_elements(&svg)
        .into_iter()
        .find(|(_, shown)| shown.starts_with("--output otlp writes"))
        .expect("the subtitle names the output")
        .0
        .number("y");
    let scale_group = with(&all, "data-scale");
    assert_eq!(scale_group.len(), 1);
    let scale = scale_group[0].number("data-scale");
    let plot_x = scale_group[0].number("data-plot-x");
    // The ticks the figure labels stand at their times on the scale,
    // from zero in even steps to the first past the latest end.
    let ticks = groups(&svg, "<g data-tick-ms=");
    let marks: Vec<f64> = ticks
        .iter()
        .map(|tick| {
            let drawn = elements(tick);
            let at = drawn[0].number("data-tick-ms");
            assert!(near(drawn[1].number("x1"), plot_x + at * scale));
            assert_eq!(texts(tick), [format!("{} ms", num(at))]);
            at
        })
        .collect();
    assert!(marks.len() >= 2);
    assert_eq!(marks[0], 0.0);
    let step = marks[1] - marks[0];
    assert!(marks.windows(2).all(|pair| pair[1] - pair[0] == step));
    let latest = spans
        .iter()
        .chain(&written)
        .map(|span| ms(span, "endTimeUnixNano"))
        .fold(0.0, f64::max);
    let last_tick = *marks.last().unwrap();
    assert!(last_tick >= latest && last_tick - step < latest);
    let rows = groups(&svg, "<g data-row=");
    assert_eq!(rows.len(), spans.len() + written.len());
    let mut tools: Vec<String> = Vec::new();
    let mut bars = Vec::new();
    let mut row_below = f64::MIN;
    for (place, (row, span)) in rows.iter().zip(spans.iter().chain(&written)).enumerate() {
        let drawn = elements(row);
        assert_eq!(drawn[0].at("data-row"), text_of(span, "spanId"));
        let shown = texts(row);
        assert_eq!(shown[0], text_of(span, "name"));
        let bar = drawn
            .iter()
            .find(|element| element.get("data-span").is_some())
            .unwrap();
        assert_eq!(bar.at("data-span"), text_of(span, "spanId"));
        let start = ms(span, "startTimeUnixNano");
        let end = ms(span, "endTimeUnixNano");
        assert_eq!(bar.at("data-start-ms"), num(start));
        assert_eq!(bar.at("data-end-ms"), num(end));
        let (x, width) = (bar.number("x"), bar.number("width"));
        // Each row stands below the one before it, its label on the
        // line of its own bar.
        let y = bar.number("y");
        assert!(y >= row_below, "{bar:?} stands below the row above it");
        row_below = y + bar.number("height");
        let label = text_elements(row).remove(0).0;
        assert!(
            near(label.number("y"), y + 13.0),
            "{bar:?} beside its label"
        );
        assert!(near(x, plot_x + start * scale), "{bar:?}");
        assert!(near(width, (end - start) * scale), "{bar:?}");
        assert!(x >= plot_x - NEAR && x + width <= plot_x + last_tick * scale + NEAR);
        let role = if place >= spans.len() {
            "f-bad".to_string()
        } else if let Some(tool) = tool_name(span) {
            if !tools.contains(&tool) {
                tools.push(tool.clone());
            }
            let slot = tools.iter().position(|each| *each == tool).unwrap() + 1;
            format!("f-s{slot}")
        } else {
            "f-root".to_string()
        };
        assert_eq!(bar.at("class"), role, "{bar:?}");
        if place < spans.len() {
            assert_eq!(bar.get("data-failed") == Some("true"), failed(span));
            assert_eq!(shown.iter().any(|text| text == "error"), failed(span));
        } else {
            assert!(bar.get("data-failed").is_none());
        }
        bars.push((text_of(span, "spanId").to_string(), x, width, y));
    }
    assert_eq!(spans.iter().filter(|span| failed(span)).count(), 1);
    // The rings and the link lines stand on the calls the stall links.
    let stall = &written[0];
    let links: Vec<&str> = list(stall, "links")
        .iter()
        .map(|link| text_of(link, "spanId"))
        .collect();
    let stall_bar = all
        .iter()
        .find(|element| element.get("data-links").is_some())
        .unwrap();
    assert_eq!(stall_bar.at("data-links"), links.join(" "));
    let rings = with(&all, "data-ring");
    let lines = with(&all, "data-link");
    assert_eq!(rings.len(), links.len());
    assert_eq!(lines.len(), links.len());
    for ((ring, line), link) in rings.iter().zip(&lines).zip(&links) {
        assert_eq!(ring.at("data-ring"), *link);
        assert_eq!(line.at("data-link"), *link);
        let (_, x, width, y) = bars.iter().find(|(id, ..)| id == link).unwrap();
        assert!(near(ring.number("x"), x - 2.0));
        assert!(near(ring.number("width"), width + 4.0));
        assert!(
            near(ring.number("y"), y - 2.0),
            "the ring stands on its own row"
        );
        assert!(near(line.number("x1"), x + width / 2.0));
        assert!(near(line.number("y1"), y + 19.0));
        assert!(near(line.number("y2"), stall_bar.number("y") - 1.0));
    }
    let mut legend: Vec<(f64, String)> = groups(&svg, "<g data-legend=")
        .iter()
        .map(|entry| {
            let drawn = elements(entry);
            let label = drawn[0].at("data-legend").to_string();
            let role = match tools.iter().position(|tool| *tool == label) {
                Some(place) => format!("f-s{}", place + 1),
                None => "f-bad".to_string(),
            };
            assert_eq!(drawn[1].at("class"), role);
            assert_eq!(texts(entry), std::slice::from_ref(&label));
            // The legend has a row of its own, under the subtitle and
            // over the first span.
            let y = drawn[1].number("y");
            assert!(
                y > subtitle_y && y + drawn[1].number("height") < bars[0].3,
                "{label}"
            );
            (drawn[1].number("x"), label)
        })
        .collect();
    // The legend reads left to right, the tools in call order, then
    // the stall.
    legend.sort_by(|a, b| a.0.total_cmp(&b.0));
    let legend: Vec<String> = legend.into_iter().map(|(_, label)| label).collect();
    let mut expected = tools.clone();
    expected.push("stall".to_string());
    assert_eq!(legend, expected);
    let calls: Vec<String> = spans.iter().filter_map(tool_name).collect();
    let linked: Vec<String> = spans
        .iter()
        .filter(|span| links.contains(&text_of(span, "spanId")))
        .filter_map(tool_name)
        .collect();
    for said in [
        format!("A waterfall of the {} spans", spans.len()),
        format!(
            "over {} tool calls in this order, {}.",
            calls.len(),
            calls.join(", ")
        ),
        format!(
            "runs from {} to {} ms and links to {} {} calls.",
            num(ms(stall, "startTimeUnixNano")),
            num(ms(stall, "endTimeUnixNano")),
            linked.len(),
            linked[0]
        ),
    ] {
        assert!(desc.contains(&said), "{said}");
    }
    assert!(
        texts(&svg)
            .join(" ")
            .contains("detect --format otel --output otlp"),
        "the subtitle names the command that writes the stall"
    );
}

fn rung_name(key: &str) -> &'static str {
    RUNGS
        .iter()
        .find(|(rung, _)| *rung == key)
        .map(|(_, name)| *name)
        .unwrap_or_else(|| panic!("{key} is a rung"))
}

fn rung_order(key: &str) -> usize {
    RUNGS.iter().position(|(rung, _)| *rung == key).unwrap() + 1
}

#[test]
fn the_ladder_figure_draws_each_scenario_record() {
    // VIS-3 and VIS-5.
    let svg = figure("ladder.svg");
    let all = elements(&svg);
    let desc = inner(&svg, "desc");
    let layout = with(&all, "data-grid-x");
    assert_eq!(layout.len(), 1);
    let (grid_x, pitch, cell) = (
        layout[0].number("data-grid-x"),
        layout[0].number("data-pitch"),
        layout[0].number("data-cell"),
    );
    let mut stems: Vec<String> = std::fs::read_dir(root().join("examples/scenarios"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter_map(|name| name.strip_suffix(".json").map(str::to_string))
        .collect();
    stems.sort_unstable();
    let rows = groups(&svg, "<g data-scenario=");
    let mut drawn_stems: Vec<String> = rows
        .iter()
        .map(|row| elements(row)[0].at("data-scenario").to_string())
        .collect();
    drawn_stems.sort_unstable();
    assert_eq!(drawn_stems, stems);
    // The step axis labels each column with the step the longest
    // session took there, and stands at the column's centre.
    let longest = stems
        .iter()
        .map(|stem| steps_of(&value(&read(&format!("examples/scenarios/{stem}.json")))))
        .max_by_key(Vec::len)
        .unwrap();
    let axis: Vec<(Element, String)> = text_elements(&svg)
        .into_iter()
        .filter(|(element, _)| element.get("data-axis-step").is_some())
        .collect();
    assert_eq!(axis.len(), longest.len());
    for (place, ((element, text), step)) in axis.iter().zip(&longest).enumerate() {
        assert_eq!(text, &step.to_string());
        assert_eq!(element.at("data-axis-step"), step.to_string());
        assert!(near(
            element.number("x"),
            grid_x + place as f64 * pitch + cell / 2.0
        ));
    }
    // The legend names each rung beside a mark of its color and digit.
    let keys: Vec<&Element> = with(&all, "data-legend");
    assert_eq!(keys.len(), RUNGS.len());
    let labels = text_elements(&svg);
    for (place, (key, (rung, name))) in keys.iter().zip(RUNGS).enumerate() {
        let order = place + 1;
        assert_eq!(key.at("data-legend"), rung);
        assert_eq!(key.at("class"), format!("f-r{order}"));
        let (cx, cy) = (key.number("cx"), key.number("cy"));
        let beside = |x: f64, shown: &str| {
            labels.iter().any(|(text, said)| {
                said == shown && near(text.number("x"), x) && near(text.number("y"), cy + 4.0)
            })
        };
        assert!(beside(cx, &order.to_string()), "{rung} carries its digit");
        assert!(beside(cx + 15.0, name), "{rung} is named beside its mark");
    }
    let mut row_below = f64::MIN;
    for row in &rows {
        let drawn = elements(row);
        let shown = texts(row);
        let stem = drawn[0].at("data-scenario").to_string();
        let record = value(&read(&format!("examples/scenarios/{stem}.json")));
        let steps = steps_of(&record);
        assert_eq!(shown[0], stem);
        // The row's label, cells, marks, evidence and outcome share
        // one band, below the row above it.
        let label_y = text_elements(row)[0].0.number("y");
        let cells_y = with(&drawn, "data-progress")[0].number("y");
        let cells_h = with(&drawn, "data-progress")[0].number("height");
        let above = row_below;
        assert!(cells_y > above, "{stem} stands below the row above it");
        assert!(label_y > cells_y && label_y < cells_y + cells_h, "{stem}");
        assert!(
            near(text_elements(row).last().unwrap().0.number("y"), label_y),
            "{stem} ends in its outcome on its own line"
        );
        assert_eq!(drawn[0].at("data-outcome"), text_of(&record, "outcome"));
        let cleared = match field(&record, "cleared_by") {
            Value::Str(rung) => Some(rung.as_str()),
            _ => None,
        };
        assert_eq!(drawn[0].get("data-cleared-by"), cleared, "{stem}");
        let cells = with(&drawn, "data-progress");
        let events = list(&record, "events");
        assert_eq!(cells.len(), events.len(), "{stem}");
        for (place, (cell_mark, event)) in cells.iter().zip(events).enumerate() {
            let progress = progress_of(event);
            assert_eq!(cell_mark.at("data-step"), int_of(event, "step").to_string());
            assert_eq!(cell_mark.at("data-progress"), progress.to_string());
            assert!(
                near(cell_mark.number("x"), grid_x + place as f64 * pitch),
                "{stem}"
            );
            assert_eq!(cell_mark.number("y"), cells_y, "{stem} {place}");
            assert_eq!(axis[place].1, int_of(event, "step").to_string(), "{stem}");
            let role = if progress { "f-good" } else { "f-idle" };
            assert!(cell_mark.at("class").starts_with(role), "{stem} {place}");
        }
        let bars = with(&drawn, "data-evidence");
        let detections = list(&record, "detections");
        assert_eq!(bars.len(), detections.len(), "{stem}");
        for (bar, detection) in bars.iter().zip(detections) {
            let span = field(detection, "evidence_span");
            let (first, last) = (int_of(span, "start_step"), int_of(span, "end_step"));
            assert_eq!(bar.at("data-evidence"), format!("{first} {last}"));
            let left = grid_x + place_of(&steps, first) * pitch;
            let right = grid_x + place_of(&steps, last) * pitch + cell;
            assert!(near(bar.number("x"), left), "{stem}");
            assert!(near(bar.number("width"), right - left), "{stem}");
            let below = bar.number("y") - (cells_y + cells_h);
            assert!(
                (0.0..=6.0).contains(&below),
                "{stem} evidence under its cells"
            );
            row_below = row_below.max(bar.number("y") + bar.number("height"));
        }
        row_below = row_below.max(cells_y + cells_h);
        let marks = with(&drawn, "data-rung");
        let interventions = list(&record, "interventions");
        assert_eq!(marks.len(), interventions.len(), "{stem}");
        let mut digits = Vec::new();
        for (mark, intervention) in marks.iter().zip(interventions) {
            let rung = text_of(intervention, "rung");
            let at = int_of(intervention, "at_step");
            assert_eq!(mark.at("data-rung"), rung);
            assert_eq!(mark.at("data-at-step"), at.to_string());
            assert_eq!(mark.at("class"), format!("f-r{}", rung_order(rung)));
            let x = grid_x + place_of(&steps, at) * pitch + cell / 2.0;
            assert!(near(mark.number("cx"), x), "{stem}");
            let gap = cells_y - (mark.number("cy") + mark.number("r"));
            assert!((0.0..=14.0).contains(&gap), "{stem} mark over its cell");
            assert!(
                mark.number("cy") - mark.number("r") >= above + 8.0,
                "{stem} mark clear of the row above"
            );
            digits.push(rung_order(rung).to_string());
        }
        let shown_digits: Vec<String> = shown
            .iter()
            .filter(|text| text.len() == 1 && text.chars().all(|c| c.is_ascii_digit()))
            .cloned()
            .collect();
        assert_eq!(shown_digits, digits, "{stem}");
        let icon = with(&drawn, "data-icon");
        assert_eq!(icon.len(), 1, "{stem}");
        let (words, said, kind, role) = match cleared {
            Some(rung) => (
                format!("cleared by {}", rung_name(rung)),
                format!("{stem} clears on {}", rung_name(rung)),
                "cleared",
                "f-good",
            ),
            None => {
                let last = text_of(interventions.last().unwrap(), "rung");
                (
                    format!("still stalled after {}", rung_name(last)),
                    format!("{stem} is still stalled after {}", rung_name(last)),
                    "stalled",
                    "f-bad",
                )
            }
        };
        assert_eq!(shown.last(), Some(&words), "{stem}");
        assert_eq!(icon[0].at("data-icon"), kind, "{stem}");
        assert_eq!(icon[0].at("class"), role, "{stem}");
        assert!(desc.contains(&said), "{said}");
    }
}

/// One row of the results table of docs/performance.md, its shape,
/// events, seconds before and seconds after.
type Row = (String, String, String, String);

/// The results table of docs/performance.md, in the table's order.
fn results() -> Vec<Row> {
    let page = read("docs/performance.md");
    let mut lines = page
        .lines()
        .skip_while(|line| !line.starts_with("| Shape | Events |"));
    lines.next();
    lines.next();
    lines
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            (
                cells[0].trim_matches('`').to_string(),
                cells[1].to_string(),
                cells[3].to_string(),
                cells[4].to_string(),
            )
        })
        .collect()
}

/// 1000 as 1k and 1000000 as 1M, as the figure labels sizes.
fn events_label(events: u64) -> String {
    match events {
        n if n >= 1_000_000 && n % 1_000_000 == 0 => format!("{}M", n / 1_000_000),
        n if n >= 1000 && n % 1000 == 0 => format!("{}k", n / 1000),
        n => n.to_string(),
    }
}

/// A linear map through two points, value to place.
fn map_through(a: (f64, f64), b: (f64, f64)) -> impl Fn(f64) -> f64 {
    move |value| a.1 + (value - a.0) * (b.1 - a.1) / (b.0 - a.0)
}

/// The points of a path of move and line commands.
fn path_points(d: &str) -> Vec<(f64, f64)> {
    d.split_whitespace()
        .map(|part| {
            let (x, y) = part[1..].split_once(',').unwrap();
            (x.parse().unwrap(), y.parse().unwrap())
        })
        .collect()
}

#[test]
fn the_performance_figure_draws_each_row_of_the_results_table() {
    // VIS-3 and VIS-5.
    let svg = figure("performance.svg");
    let desc = inner(&svg, "desc");
    let rows = results();
    assert_eq!(rows.len(), 32);
    let mut shapes: Vec<&str> = Vec::new();
    for (shape, ..) in &rows {
        if !shapes.contains(&shape.as_str()) {
            shapes.push(shape);
        }
    }
    let panels = stretches(&svg, "<g data-shape=");
    assert_eq!(panels.len(), shapes.len());
    for (panel, shape) in panels.iter().zip(&shapes) {
        let drawn = elements(panel);
        assert_eq!(drawn[0].at("data-shape"), *shape);
        let labels = text_elements(panel);
        // The axes, read from the ticks the panel labels.
        let seconds_ticks: Vec<(f64, f64)> = with(&drawn, "data-tick-seconds")
            .iter()
            .map(|tick| {
                let label = tick.at("data-tick-seconds");
                let y = tick.number("y1");
                // Each tick names its seconds with the unit.
                let named = format!("{label} s");
                assert!(
                    labels
                        .iter()
                        .any(|(text, shown)| *shown == named && near(text.number("y"), y + 4.0)),
                    "{shape} labels the tick {label}"
                );
                (label.parse::<f64>().unwrap().log10(), y)
            })
            .collect();
        let events_ticks: Vec<(f64, f64)> = with(&drawn, "data-tick-events")
            .iter()
            .map(|tick| {
                let events: u64 = tick.at("data-tick-events").parse().unwrap();
                let x = tick.number("x1");
                assert!(
                    labels
                        .iter()
                        .any(|(text, shown)| *shown == events_label(events)
                            && near(text.number("x"), x)),
                    "{shape} labels the tick {events}"
                );
                ((events as f64).log10(), x)
            })
            .collect();
        assert!(
            seconds_ticks.len() >= 2 && events_ticks.len() >= 2,
            "{shape}"
        );
        let y_of = map_through(seconds_ticks[0], *seconds_ticks.last().unwrap());
        let x_of = map_through(events_ticks[0], *events_ticks.last().unwrap());
        let mine: Vec<&Row> = rows.iter().filter(|row| row.0 == *shape).collect();
        for (series, slot) in [("before", "s2"), ("after", "s1")] {
            let marks: Vec<&Element> = drawn
                .iter()
                .filter(|element| element.get("data-series") == Some(series))
                .collect();
            assert_eq!(marks.len(), mine.len(), "{shape} {series}");
            let mut measured = Vec::new();
            for (mark, row) in marks.iter().zip(&mine) {
                let cell = if series == "before" { &row.2 } else { &row.3 };
                assert_eq!(mark.at("data-events"), row.1);
                assert_eq!(mark.at("data-seconds"), cell);
                let events: f64 = row.1.parse().unwrap();
                assert!(
                    mark.at("class").starts_with(&format!("f-{slot}")),
                    "{shape} {series}"
                );
                match cell.parse::<f64>() {
                    Ok(seconds) => {
                        assert_eq!(mark.name, "circle");
                        let (x, y) = (mark.number("cx"), mark.number("cy"));
                        assert!(near(x, x_of(events.log10())), "{shape} {series}");
                        assert!(near(y, y_of(seconds.log10())), "{shape} {series}");
                        measured.push((x, y));
                    }
                    Err(_) => {
                        // A run past the cap stands at the cap.
                        assert!(cell.starts_with("over 120"), "{cell}");
                        assert_eq!(mark.name, "path");
                        let tip = path_points(mark.at("d").split(" l").next().unwrap())[0];
                        let cap = y_of(120f64.log10());
                        assert!(near(tip.0, x_of(events.log10())), "{shape} cap");
                        assert!(near(tip.1 + 6.0, cap), "{shape} cap");
                        // A dotted line leads from the last measured
                        // run up to the cap, which is named above it.
                        let lead = drawn
                            .iter()
                            .find(|element| element.get("data-cap-line") == Some(series))
                            .unwrap_or_else(|| panic!("{shape} leads {series} to the cap"));
                        let from = *measured.last().unwrap();
                        assert!(near(lead.number("x1"), from.0) && near(lead.number("y1"), from.1));
                        assert!(near(lead.number("x2"), tip.0) && near(lead.number("y2"), cap));
                        assert_eq!(lead.at("class"), format!("s-{slot}"));
                        let (said, shown) = labels
                            .iter()
                            .find(|(text, _)| text.get("data-cap-label") == Some(series))
                            .unwrap_or_else(|| panic!("{shape} names the cap"));
                        assert_eq!(shown, "over 120 s");
                        assert!(said.number("x") < tip.0, "{shape} cap label left of it");
                        assert!(near(said.number("y"), cap - 8.0), "{shape} cap label above");
                    }
                }
            }
            let line = drawn
                .iter()
                .find(|element| element.get("data-line") == Some(series))
                .unwrap_or_else(|| panic!("{shape} draws the {series} line"));
            assert_eq!(line.at("class"), format!("s-{slot}"));
            let points = path_points(line.at("d"));
            assert_eq!(points.len(), measured.len(), "{shape} {series}");
            for (a, b) in points.iter().zip(&measured) {
                assert!(near(a.0, b.0) && near(a.1, b.1), "{shape} {series} line");
            }
        }
        let largest = mine.last().unwrap();
        let header = labels
            .iter()
            .find(|(text, _)| text.get("data-header").is_some())
            .unwrap();
        assert_eq!(header.0.at("data-header"), largest.3);
        let size = events_label(largest.1.parse().unwrap());
        assert_eq!(header.1, format!("after {} s at {size}", largest.3));
        // A shape whose run at the largest size is at least ten times
        // faster after the slice is outlined and names its gain, a
        // lower bound when the run before passed the cap.
        let before = largest.2.parse::<f64>().ok();
        let after: f64 = largest.3.parse().unwrap();
        let gain = before.unwrap_or(120.0) / after;
        let called = labels
            .iter()
            .find(|(text, _)| text.get("data-gain").is_some());
        let card = drawn.iter().find(|element| element.name == "rect").unwrap();
        if gain >= 10.0 {
            let words = match before {
                Some(_) => format!("{}x faster", gain.round()),
                None => format!("over {}x faster", gain.floor()),
            };
            let (text, shown) = called.unwrap_or_else(|| panic!("{shape} names its gain"));
            assert_eq!(shown, &words, "{shape}");
            assert_eq!(text.at("data-gain"), words, "{shape}");
            assert_eq!(card.at("class"), "f-card s-accent", "{shape}");
        } else {
            assert!(called.is_none(), "{shape} names no gain");
            assert_eq!(card.at("class"), "f-card s-edge", "{shape}");
        }
    }
    let legend = groups(&svg, "<g data-legend=");
    let named: Vec<String> = legend
        .iter()
        .map(|entry| {
            let drawn = elements(entry);
            let label = drawn[0].at("data-legend").to_string();
            let slot = match label.as_str() {
                "before" => "s2",
                "after" => "s1",
                other => panic!("the legend names {other}"),
            };
            assert_eq!(drawn[1].at("class"), format!("s-{slot}"));
            assert_eq!(drawn[2].at("class"), format!("f-{slot}"));
            assert_eq!(texts(entry), std::slice::from_ref(&label));
            label
        })
        .collect();
    let mut sorted = named.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, ["after", "before"], "the legend names both series");
    // The description names the slowest shape after the slice at the
    // largest size, the shapes that passed the cap before it, and the
    // slowest measured shape before it.
    let largest: Vec<&Row> = rows.iter().filter(|row| row.1 == "1000000").collect();
    assert_eq!(largest.len(), shapes.len());
    let slowest = largest
        .iter()
        .max_by(|a, b| a.3.parse::<f64>().unwrap().total_cmp(&b.3.parse().unwrap()))
        .unwrap();
    assert!(desc.contains(&format!("is {} at {} seconds", slowest.0, slowest.3)));
    let capped: Vec<&str> = largest
        .iter()
        .filter(|row| row.2.parse::<f64>().is_err())
        .map(|row| row.0.as_str())
        .collect();
    assert_eq!(capped, ["loop_runs"]);
    assert!(desc.contains(&format!(
        "{} passed the cap of 120 seconds",
        capped.join(" and ")
    )));
    let worst = largest
        .iter()
        .filter(|row| row.2.parse::<f64>().is_ok())
        .max_by(|a, b| a.2.parse::<f64>().unwrap().total_cmp(&b.2.parse().unwrap()))
        .unwrap();
    assert!(desc.contains(&format!("{} took {} seconds", worst.0, worst.2)));
    // Control. The path reader and the labels read what they should.
    assert_eq!(path_points("M1,2 L3.5,4"), [(1.0, 2.0), (3.5, 4.0)]);
    assert_eq!(events_label(1000), "1k");
    assert_eq!(events_label(1_000_000), "1M");
    assert_eq!(events_label(1500), "1500");
}

#[test]
fn each_page_shows_its_figures() {
    // VIS-4.
    let pages = [
        ("README.md", vec!["how-it-works.svg", "ladder.svg"]),
        ("docs/README.md", vec!["how-it-works.svg"]),
        ("docs/detectors.md", vec!["detectors.svg"]),
        ("docs/ladder.md", vec!["ladder.svg"]),
        ("docs/observability.md", vec!["otel-trace.svg"]),
        ("docs/performance.md", vec!["performance.svg"]),
    ];
    let mut shown: Vec<&str> = Vec::new();
    for (page, names) in &pages {
        let text = read(page);
        for name in names {
            let tail = format!("]({RAW}{name})");
            let line = text
                .lines()
                .find(|line| line.starts_with("![") && line.ends_with(&tail))
                .unwrap_or_else(|| panic!("{page} shows {name}"));
            let alt = &line[2..line.len() - tail.len()];
            assert!(
                alt.split_whitespace().count() >= 8,
                "{page} gives {name} the alt text {alt}"
            );
            shown.push(name);
        }
    }
    for name in FIGURES {
        assert!(shown.contains(&name), "no page shows {name}");
    }
    // The README shows how westering works after the recording and
    // before Try it, under no heading of its own, and the ladder in
    // its intervene section.
    let readme = read("README.md");
    let at = |needle: &str| {
        readme
            .find(needle)
            .unwrap_or_else(|| panic!("the README holds {needle}"))
    };
    // DOC-8 amends VIS-4: demo.gif is embedded as HTML <img> before how-it-works.svg.
    let recording = at("docs/media/demo.gif");
    let figure_line = at(&format!("]({RAW}how-it-works.svg)"));
    let try_it = at("\n## Try it\n");
    assert!(recording < figure_line && figure_line < try_it);
    assert!(!readme[recording..try_it].contains("\n## "));
    let intervene = at("\n### intervene\n");
    let section_end = readme[intervene + 1..]
        .find("\n## ")
        .into_iter()
        .chain(readme[intervene + 1..].find("\n### "))
        .min()
        .map_or(readme.len(), |end| intervene + 1 + end);
    assert!(readme[intervene..section_end].contains(&format!("]({RAW}ladder.svg)")));
}
