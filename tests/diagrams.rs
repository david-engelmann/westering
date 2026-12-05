//! The figures under docs/media that scripts/media/diagrams.py draws,
//! read back against the committed files they are drawn from. VIS-1
//! to VIS-4 in CONTRACT.md.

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
            .unwrap_or_else(|_| panic!("{key} is a number"))
    }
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
        let mut attributes = Vec::new();
        let mut body = tag[name_end..].trim_start();
        while let Some(equals) = body.find("=\"") {
            let key = body[..equals].trim().to_string();
            let after = &body[equals + 2..];
            let end = after.find('"').expect("an attribute value closes");
            attributes.push((key, unescape(&after[..end])));
            body = after[end + 1..].trim_start();
        }
        if name == "style"
            && let Some(end) = rest.find("</style>")
        {
            rest = &rest[end..];
        }
        out.push(Element { name, attributes });
    }
    out
}

/// The text of each text element, in order.
fn texts(svg: &str) -> Vec<String> {
    svg.split("<text ")
        .skip(1)
        .filter_map(|part| {
            let start = part.find('>')? + 1;
            let end = part.find("</text>")?;
            Some(unescape(&part[start..end]))
        })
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

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

#[test]
fn the_script_reads_only_the_standard_library_and_names_each_figure() {
    // VIS-1.
    let script = read("scripts/media/diagrams.py");
    let mut imports: Vec<&str> = script
        .lines()
        .filter_map(|line| line.strip_prefix("import "))
        .collect();
    imports.sort_unstable();
    assert_eq!(imports, ["html", "json", "math", "os", "sys"]);
    assert!(
        !script.lines().any(|line| line.starts_with("from ")),
        "the script imports by from"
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
            .contains("run: python3 scripts/media/diagrams.py --check\n"),
        "CI checks the figures"
    );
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
        assert!(!svg.contains("href"), "{name} carries an href");
        assert!(!svg.contains("url("), "{name} carries a url");
        assert_eq!(svg.matches("http").count(), 1, "{name} names an address");
        assert!(
            svg.contains("@media (prefers-color-scheme: dark){"),
            "{name} has a dark palette"
        );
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
    // Control. The reader finds tags, attributes and texts.
    let probe = "<svg a=\"1\"><style>x{y:z}</style><g data-x=\"&quot;q&quot;\"><text x=\"1\">a &amp; b</text></g></svg>";
    let found = elements(probe);
    let names: Vec<&str> = found.iter().map(|element| element.name.as_str()).collect();
    assert_eq!(names, ["svg", "style", "g", "text"]);
    assert_eq!(found[2].at("data-x"), "\"q\"");
    assert_eq!(texts(probe), ["a & b"]);
}

#[test]
fn the_detectors_figure_draws_each_event_and_evidence_span() {
    // VIS-3.
    let svg = figure("detectors.svg");
    let all = elements(&svg);
    let shown = texts(&svg);
    let desc = inner(&svg, "desc");
    let tiles = with(&all, "data-tool");
    let brackets = with(&all, "data-evidence");
    let groups = with(&all, "data-trace");
    let mut tile = tiles.iter();
    assert_eq!(groups.len(), 2);
    assert_eq!(brackets.len(), 2);
    for (place, stem) in ["looping", "fixation"].into_iter().enumerate() {
        let trace = value(&read(&format!("examples/{stem}_trace.json")));
        let found = value(&read(&format!("examples/{stem}_detections.json")));
        let detection = &list(&found, "detections")[0];
        assert_eq!(list(&found, "detections").len(), 1);
        assert_eq!(groups[place].at("data-trace"), text_of(&trace, "trace_id"));
        for event in list(&trace, "events") {
            let drawn = tile.next().expect("a tile per event");
            assert_eq!(drawn.at("data-step"), int_of(event, "step").to_string());
            assert_eq!(drawn.at("data-tool"), text_of(event, "tool"));
            let progress = matches!(field(event, "progress"), Value::Bool(true));
            assert_eq!(drawn.at("data-progress"), progress.to_string());
        }
        let span = field(detection, "evidence_span");
        let (first, last) = (int_of(span, "start_step"), int_of(span, "end_step"));
        assert_eq!(
            brackets[place].at("data-evidence"),
            format!("{first} {last}")
        );
        assert_eq!(
            brackets[place].at("data-shape"),
            text_of(detection, "shape")
        );
        let detail = text_of(detection, "detail");
        assert!(shown.iter().any(|text| text == detail), "{detail}");
        let shape = text_of(detection, "shape").replace('_', " ");
        let said = format!(
            "In {}, detect reports {shape} over steps {first} to {last}, {detail}.",
            text_of(&trace, "trace_id")
        );
        assert!(desc.contains(&said), "{said}");
    }
    assert!(tile.next().is_none(), "a tile stands that no event gives");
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
    // VIS-3.
    let svg = figure("otel-trace.svg");
    let all = elements(&svg);
    let desc = inner(&svg, "desc");
    let mut spans = otlp_spans(&value(&read("examples/otel/genai.json")));
    spans.sort_by_key(|span| nanos(span, "startTimeUnixNano"));
    let written = otlp_spans(&value(&read("examples/otel/genai_stalls.json")));
    let origin = nanos(&spans[0], "startTimeUnixNano");
    let scale_group = with(&all, "data-scale");
    assert_eq!(scale_group.len(), 1);
    let scale = scale_group[0].number("data-scale");
    let plot_x = scale_group[0].number("data-plot-x");
    let bars = with(&all, "data-span");
    assert_eq!(bars.len(), spans.len() + written.len());
    for (bar, span) in bars.iter().zip(spans.iter().chain(written.iter())) {
        assert_eq!(bar.at("data-span"), text_of(span, "spanId"));
        let start = (nanos(span, "startTimeUnixNano") - origin) as f64 / 1e6;
        let end = (nanos(span, "endTimeUnixNano") - origin) as f64 / 1e6;
        assert_eq!(bar.at("data-start-ms"), num(start));
        assert_eq!(bar.at("data-end-ms"), num(end));
        assert!(
            close(bar.number("x"), plot_x + start * scale, 0.5),
            "{bar:?}"
        );
        assert!(
            close(bar.number("width"), (end - start) * scale, 0.5),
            "{bar:?}"
        );
    }
    // The failed calls of the input, and no other bar, are marked.
    for (bar, span) in bars.iter().zip(&spans) {
        let failed =
            matches!(field(field(span, "status"), "code"), Value::Int(code) if code == "2");
        assert_eq!(bar.get("data-failed") == Some("true"), failed, "{bar:?}");
    }
    assert!(
        bars[spans.len()..]
            .iter()
            .all(|bar| bar.get("data-failed").is_none())
    );
    assert_eq!(
        bars.iter()
            .filter(|bar| bar.get("data-failed").is_some())
            .count(),
        1
    );
    for (bar, stall) in bars[spans.len()..].iter().zip(&written) {
        let links: Vec<&str> = list(stall, "links")
            .iter()
            .map(|link| text_of(link, "spanId"))
            .collect();
        assert_eq!(bar.at("data-links"), links.join(" "));
    }
    let calls: Vec<String> = spans.iter().filter_map(tool_name).collect();
    assert!(desc.contains(&format!("A waterfall of the {} spans", spans.len())));
    assert!(desc.contains(&format!(
        "over {} tool calls in this order, {}.",
        calls.len(),
        calls.join(", ")
    )));
}

fn rung_name(key: &str) -> &'static str {
    RUNGS
        .iter()
        .find(|(rung, _)| *rung == key)
        .map(|(_, name)| *name)
        .unwrap_or_else(|| panic!("{key} is a rung"))
}

#[test]
fn the_ladder_figure_draws_each_scenario_record() {
    // VIS-3.
    let svg = figure("ladder.svg");
    let all = elements(&svg);
    let desc = inner(&svg, "desc");
    let mut stems: Vec<String> = std::fs::read_dir(root().join("examples/scenarios"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter_map(|name| name.strip_suffix(".json").map(str::to_string))
        .collect();
    stems.sort_unstable();
    let rows: Vec<usize> = all
        .iter()
        .enumerate()
        .filter(|(_, element)| element.get("data-scenario").is_some())
        .map(|(place, _)| place)
        .collect();
    let mut drawn: Vec<String> = rows
        .iter()
        .map(|&place| all[place].at("data-scenario").to_string())
        .collect();
    drawn.sort_unstable();
    assert_eq!(drawn, stems);
    for (index, &place) in rows.iter().enumerate() {
        let end = rows.get(index + 1).copied().unwrap_or(all.len());
        let row = &all[place..end];
        let stem = row[0].at("data-scenario");
        let record = value(&read(&format!("examples/scenarios/{stem}.json")));
        assert_eq!(row[0].at("data-outcome"), text_of(&record, "outcome"));
        let cleared = match field(&record, "cleared_by") {
            Value::Str(rung) => Some(rung.as_str()),
            _ => None,
        };
        assert_eq!(row[0].get("data-cleared-by"), cleared, "{stem}");
        let cells: Vec<(String, String)> = row
            .iter()
            .filter(|element| element.get("data-progress").is_some())
            .map(|cell| {
                (
                    cell.at("data-step").to_string(),
                    cell.at("data-progress").to_string(),
                )
            })
            .collect();
        let events: Vec<(String, String)> = list(&record, "events")
            .iter()
            .map(|event| {
                let progress = matches!(field(event, "progress"), Value::Bool(true));
                (int_of(event, "step").to_string(), progress.to_string())
            })
            .collect();
        assert_eq!(cells, events, "{stem}");
        let marks: Vec<(String, String)> = row
            .iter()
            .filter(|element| element.get("data-rung").is_some())
            .map(|mark| {
                (
                    mark.at("data-rung").to_string(),
                    mark.at("data-at-step").to_string(),
                )
            })
            .collect();
        let interventions: Vec<(String, String)> = list(&record, "interventions")
            .iter()
            .map(|step| {
                (
                    text_of(step, "rung").to_string(),
                    int_of(step, "at_step").to_string(),
                )
            })
            .collect();
        assert_eq!(marks, interventions, "{stem}");
        let bars: Vec<&str> = row
            .iter()
            .filter_map(|element| element.get("data-evidence"))
            .collect();
        let spans: Vec<String> = list(&record, "detections")
            .iter()
            .map(|detection| {
                let span = field(detection, "evidence_span");
                format!(
                    "{} {}",
                    int_of(span, "start_step"),
                    int_of(span, "end_step")
                )
            })
            .collect();
        assert_eq!(bars, spans, "{stem}");
        let said = match cleared {
            Some(rung) => format!("{stem} clears on {}", rung_name(rung)),
            None => {
                let last = interventions
                    .last()
                    .expect("a stalled scenario tried a rung");
                format!("{stem} is still stalled after {}", rung_name(&last.0))
            }
        };
        assert!(desc.contains(&said), "{said}");
    }
}

/// A measured mark of the performance figure, the log10 of its
/// events and of its seconds, then its x and its y.
type Point = (f64, f64, f64, f64);

/// The results table of docs/performance.md, each row its shape,
/// events, seconds before and seconds after, in the table's order.
fn results() -> Vec<(String, String, String, String)> {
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

#[test]
fn the_performance_figure_draws_each_row_of_the_results_table() {
    // VIS-3.
    let svg = figure("performance.svg");
    let all = elements(&svg);
    let desc = inner(&svg, "desc");
    let rows = results();
    assert_eq!(rows.len(), 32);
    let mut shapes: Vec<&str> = Vec::new();
    for (shape, ..) in &rows {
        if !shapes.contains(&shape.as_str()) {
            shapes.push(shape);
        }
    }
    let groups: Vec<&str> = with(&all, "data-shape")
        .iter()
        .map(|group| group.at("data-shape"))
        .collect();
    assert_eq!(groups, shapes);
    let marks: Vec<(String, String, String)> = with(&all, "data-series")
        .iter()
        .map(|mark| {
            (
                mark.at("data-series").to_string(),
                mark.at("data-events").to_string(),
                mark.at("data-seconds").to_string(),
            )
        })
        .collect();
    let mut expected = Vec::new();
    for shape in &shapes {
        for series in ["before", "after"] {
            for (name, events, before, after) in &rows {
                if name == shape {
                    let cell = if series == "before" { before } else { after };
                    expected.push((series.to_string(), events.clone(), cell.clone()));
                }
            }
        }
    }
    assert_eq!(marks, expected);
    // In each panel every measured mark stands where one log scale
    // for seconds and one for events put it, so a mark that carries
    // the right value at the wrong place fails.
    let starts: Vec<usize> = all
        .iter()
        .enumerate()
        .filter(|(_, element)| element.get("data-shape").is_some())
        .map(|(place, _)| place)
        .collect();
    for (index, &place) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(all.len());
        let points: Vec<Point> = all[place..end]
            .iter()
            .filter(|element| element.name == "circle" && element.get("data-series").is_some())
            .map(|mark| {
                (
                    mark.number("data-events").log10(),
                    mark.number("data-seconds").log10(),
                    mark.number("cx"),
                    mark.number("cy"),
                )
            })
            .collect();
        let shape = all[place].at("data-shape");
        assert!(points.len() >= 7, "{shape}");
        let fits = |axis: fn(&Point) -> (f64, f64), rising: bool| {
            let (low, high) = points.iter().map(axis).fold(
                ((f64::MAX, 0.0), (f64::MIN, 0.0)),
                |(low, high), point| {
                    (
                        if point.0 < low.0 { point } else { low },
                        if point.0 > high.0 { point } else { high },
                    )
                },
            );
            let slope = (high.1 - low.1) / (high.0 - low.0);
            assert_eq!(slope > 0.0, rising, "{shape} scale runs the wrong way");
            points
                .iter()
                .map(axis)
                .all(|(value, at)| close(at, low.1 + (value - low.0) * slope, 0.15))
        };
        assert!(
            fits(|p| (p.0, p.2), true),
            "{shape} places events off its scale"
        );
        assert!(
            fits(|p| (p.1, p.3), false),
            "{shape} places seconds off its scale"
        );
    }
    // The description names the slowest shape after the slice at the
    // largest size, the shapes that passed the cap before it, and the
    // slowest measured shape before it.
    let largest: Vec<&(String, String, String, String)> =
        rows.iter().filter(|row| row.1 == "1000000").collect();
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
    assert_eq!(
        largest.iter().find(|row| row.0 == "loop_runs").unwrap().2,
        "over 120, stopped"
    );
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
    // before Try it, under no heading of its own.
    let readme = read("README.md");
    let at = |needle: &str| {
        readme
            .find(needle)
            .unwrap_or_else(|| panic!("the README holds {needle}"))
    };
    let recording = at("docs/media/demo.gif)");
    let figure_line = at(&format!("]({RAW}how-it-works.svg)"));
    let try_it = at("\n## Try it\n");
    assert!(recording < figure_line && figure_line < try_it);
    assert!(!readme[recording..try_it].contains("\n## "));
}
