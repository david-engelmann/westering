//! Observability slice, OpenTelemetry traces in and out. OBS-1 to
//! OBS-13.

mod common;

use std::cmp::Ordering;
use std::path::Path;

use common::{CliOutput, root, run_cli_at_root, temp_dir};
use westering::json::{self, Value};
use westering::otel::{
    OtelTrace, ToolSpan, detect_request, load_otel, session_request, trace_request,
};
use westering::pyjson::int_text_cmp;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The committed example traces and logs, each with the format the
/// import command reads it in.
const EXAMPLES: [(&str, &str); 13] = [
    ("examples/looping_trace.json", "trace"),
    ("examples/fixation_trace.json", "trace"),
    ("examples/bring_your_own_trace.json", "trace"),
    ("examples/logs/openai_chat.json", "openai"),
    ("examples/logs/codex_session.jsonl", "openai"),
    ("examples/logs/claude_code_session.jsonl", "anthropic"),
    ("examples/otel/genai.json", "otel"),
    ("examples/otel/genai.jsonl", "otel"),
    ("examples/otel/genai_string_args.json", "otel"),
    ("examples/otel/genai_chat.json", "otel"),
    ("examples/otel/openinference.json", "otel"),
    ("examples/otel/openinference_llm.json", "otel"),
    ("examples/otel/openinference_genai_bridge.json", "otel"),
];

const SCENARIOS: [&str; 6] = [
    "fixation-clears-on-nudge",
    "loop-clears-on-nudge",
    "loop-needs-fork",
    "loop-needs-sharper",
    "loop-needs-subtask",
    "loop-never-clears",
];

fn run(args: &[&str]) -> CliOutput {
    run_cli_at_root(args)
}

/// The standard output of a run that succeeded with nothing on
/// standard error.
fn ran(args: &[&str]) -> String {
    let out = run(args);
    assert_eq!(out.code, 0, "args {args:?}, stderr {}", out.stderr);
    assert_eq!(out.stderr, "", "args {args:?}");
    out.stdout
}

fn parsed(text: &str) -> Value {
    json::parse(text).expect("the output parses")
}

fn read(relative: &str) -> String {
    std::fs::read_to_string(root().join(relative)).expect("the committed file reads")
}

fn write(dir: &Path, name: &str, text: &str) -> String {
    let path = dir.join(name);
    std::fs::write(&path, text).expect("the file is written");
    path.to_string_lossy().into_owned()
}

fn text_at<'a>(value: &'a Value, key: &str) -> &'a str {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("{key} is a string in {value}"))
}

fn list_at<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_list)
        .unwrap_or_else(|| panic!("{key} is a list in {value}"))
}

/// The one resource, scope and span list a request holds.
fn spans_of(request: &Value) -> &[Value] {
    let resources = list_at(request, "resourceSpans");
    assert_eq!(resources.len(), 1, "{request}");
    let scopes = list_at(&resources[0], "scopeSpans");
    assert_eq!(scopes.len(), 1, "{request}");
    list_at(&scopes[0], "spans")
}

/// The value of an attribute of a span, as the request writes it.
fn attribute<'a>(span: &'a Value, key: &str) -> Option<&'a Value> {
    list_at(span, "attributes")
        .iter()
        .find(|item| item.get("key").and_then(Value::as_str) == Some(key))
        .and_then(|item| item.get("value"))
}

fn string_attribute<'a>(span: &'a Value, key: &str) -> &'a str {
    attribute(span, key)
        .and_then(|value| value.get("stringValue"))
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("{key} is a string attribute of {span}"))
}

fn int_attribute(span: &Value, key: &str) -> String {
    attribute(span, key)
        .and_then(|value| value.get("intValue"))
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("{key} is an integer attribute of {span}"))
        .to_string()
}

fn strings_attribute(span: &Value, key: &str) -> Vec<String> {
    attribute(span, key)
        .and_then(|value| value.get("arrayValue"))
        .map(|array| list_at(array, "values"))
        .unwrap_or_else(|| panic!("{key} is an array attribute of {span}"))
        .iter()
        .map(|item| text_at(item, "stringValue").to_string())
        .collect()
}

fn named<'a>(spans: &'a [Value], prefix: &str) -> Vec<&'a Value> {
    spans
        .iter()
        .filter(|span| text_at(span, "name").starts_with(prefix))
        .collect()
}

/// Every value of the tree with the function applied bottom up.
fn mapped(value: &Value, f: &dyn Fn(&str, Value) -> Value) -> Value {
    match value {
        Value::Object(entries) => Value::Object(
            entries
                .iter()
                .map(|(key, item)| (key.clone(), f(key, mapped(item, f))))
                .collect(),
        ),
        Value::List(items) => Value::List(items.iter().map(|item| mapped(item, f)).collect()),
        other => other.clone(),
    }
}

/// A request text from span texts, under one resource and scope.
fn export(spans: &[String]) -> String {
    format!(
        r#"{{"resourceSpans":[{{"resource":{{}},"scopeSpans":[{{"scope":{{}},"spans":[{}]}}]}}]}}"#,
        spans.join(",")
    )
}

/// A span text. The attributes and status are given as JSON text.
fn span(trace: &str, id: &str, start: u64, attributes: &str, status: &str) -> String {
    format!(
        r#"{{"traceId":"{trace}","spanId":"{id}","name":"execute_tool t","kind":1,"startTimeUnixNano":"{start}","endTimeUnixNano":"{}","attributes":[{attributes}],"status":{status}}}"#,
        start + 1
    )
}

fn string_pair(key: &str, text: &str) -> String {
    format!(
        r#"{{"key":"{key}","value":{{"stringValue":{}}}}}"#,
        json::to_compact_string(&Value::Str(text.to_string()))
    )
}

/// The attributes of a GenAI tool span with JSON text arguments and
/// a result.
fn genai_tool(tool: &str, arguments: &str, result: &str) -> String {
    [
        string_pair("gen_ai.operation.name", "execute_tool"),
        string_pair("gen_ai.tool.name", tool),
        string_pair("gen_ai.tool.call.arguments", arguments),
        string_pair("gen_ai.tool.call.result", result),
    ]
    .join(",")
}

const TRACE_A: &str = "0af7651916cd43dd8448eb211c80319c";

fn events(document: &Value) -> Vec<(String, String, String, bool)> {
    list_at(document, "events")
        .iter()
        .map(|event| {
            let step = match event.get("step") {
                Some(Value::Int(text)) => text.clone(),
                other => panic!("step {other:?}"),
            };
            let progress = matches!(event.get("progress"), Some(Value::Bool(true)));
            (
                step,
                text_at(event, "tool").to_string(),
                text_at(event, "call").to_string(),
                progress,
            )
        })
        .collect()
}

#[test]
fn obs1_the_json_lines_twin_imports_to_the_same_trace() {
    let whole = ran(&[
        "import",
        "--trace",
        "examples/otel/genai.json",
        "--format",
        "otel",
    ]);
    let lines = ran(&[
        "import",
        "--trace",
        "examples/otel/genai.jsonl",
        "--format",
        "otel",
    ]);
    assert_eq!(whole, lines);
    // The twin holds several requests, so the reader reads every line.
    let twin = read("examples/otel/genai.jsonl");
    assert!(twin.lines().filter(|line| !line.is_empty()).count() > 1);
    assert_eq!(events(&parsed(&whole)).len(), 7);
}

#[test]
fn obs1_times_and_integers_read_as_numbers_or_text() {
    let dir = temp_dir("otel-forms");
    let native = r#"{"trace_id": "forms", "goal": "g", "tools_available": ["a", "b"], "events": [
        {"step": 10, "tool": "a", "call": "a(x=1)", "progress": false},
        {"step": 20, "tool": "b", "call": "b()", "progress": true},
        {"step": 35, "tool": "a", "call": "a(x=1)", "progress": false}]}"#;
    let native_path = write(&dir, "forms.json", native);
    let expected = ran(&["import", "--trace", &native_path, "--format", "trace"]);
    let request = parsed(&ran(&[
        "import",
        "--trace",
        &native_path,
        "--output",
        "otlp",
    ]));
    // The spans in reverse order with every time a JSON integer, so a
    // reader that took no integer time would read them in file order.
    // HARD-5 gives Value an iterative Drop, so mapped closures borrow
    // inner fields by reference instead of moving out of Value.
    let numbers = mapped(&request, &|key, value| match (key, value) {
        ("startTimeUnixNano" | "endTimeUnixNano", Value::Str(ref text)) => Value::Int(text.clone()),
        (_, other) => other,
    });
    let reversed = mapped(&numbers, &|key, mut value| match (key, &mut value) {
        ("spans", Value::List(items)) => {
            let mut items = std::mem::take(items);
            items.reverse();
            Value::List(items)
        }
        _ => value,
    });
    // Every integer attribute a JSON integer, so a reader that took
    // no integer value would number the steps from 0.
    let int_numbers = mapped(&request, &|key, value| match (key, value) {
        ("intValue", Value::Str(ref text)) => Value::Int(text.clone()),
        (_, other) => other,
    });
    for (name, variant) in [
        ("text.json", &request),
        ("numbers.json", &reversed),
        ("ints.json", &int_numbers),
    ] {
        let path = write(&dir, name, &json::to_compact_string(variant));
        assert_eq!(
            ran(&["import", "--trace", &path, "--format", "otel"]),
            expected,
            "{name}"
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs1_start_times_with_leading_zeros_read_as_their_numbers() {
    // The file holds the later call first. Compared as written, the
    // longer text of the earlier start would sort after the other.
    let early = span(
        TRACE_A,
        "00f067aa0ba902b2",
        100,
        &genai_tool("early", "{}", "r"),
        "{}",
    )
    .replace(
        r#""startTimeUnixNano":"100""#,
        r#""startTimeUnixNano":"0000100""#,
    );
    assert!(early.contains("0000100"));
    let request = export(&[
        span(
            TRACE_A,
            "00f067aa0ba902b1",
            200,
            &genai_tool("late", "{}", "r"),
            "{}",
        ),
        early,
    ]);
    let dir = temp_dir("otel-zeros");
    let path = write(&dir, "zeros.json", &request);
    let tools: Vec<String> = events(&parsed(&ran(&[
        "import", "--trace", &path, "--format", "otel",
    ])))
    .into_iter()
    .map(|(_, tool, _, _)| tool)
    .collect();
    assert_eq!(tools, ["early", "late"]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs1_a_repeated_key_keeps_its_last_value() {
    let attributes = [
        string_pair("gen_ai.operation.name", "execute_tool"),
        string_pair("gen_ai.tool.name", "first_entry"),
        string_pair("gen_ai.tool.name", "last_entry"),
    ]
    .join(",");
    let request = export(&[span(TRACE_A, "00f067aa0ba902b1", 1, &attributes, "{}")]);
    let dir = temp_dir("otel-repeated");
    let path = write(&dir, "repeated.json", &request);
    let tools: Vec<String> = events(&parsed(&ran(&[
        "import", "--trace", &path, "--format", "otel",
    ])))
    .into_iter()
    .map(|(_, tool, _, _)| tool)
    .collect();
    assert_eq!(tools, ["last_entry"]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs2_spans_out_of_start_order_import_in_start_order() {
    let expected = ran(&[
        "import",
        "--trace",
        "examples/otel/genai.json",
        "--format",
        "otel",
    ]);
    let request = parsed(&read("examples/otel/genai.json"));
    let reversed = mapped(&request, &|key, mut value| match (key, &mut value) {
        ("spans", Value::List(items)) => {
            let mut items = std::mem::take(items);
            items.reverse();
            Value::List(items)
        }
        _ => value,
    });
    let dir = temp_dir("otel-order");
    let path = write(&dir, "reversed.json", &json::to_compact_string(&reversed));
    assert_eq!(
        ran(&["import", "--trace", &path, "--format", "otel"]),
        expected
    );
    // The serializer wrote the parent after its children.
    let spans = spans_of(&request);
    assert_eq!(
        text_at(spans.last().expect("a span"), "name"),
        "invoke_agent probe_fixer"
    );
    // Two calls that start together keep the order the file holds,
    // and their span ids run against it, so a sort on the span id
    // fails here (OBS-16).
    let tie = export(&[
        span(
            TRACE_A,
            "00f067aa0ba902b2",
            5,
            &genai_tool("second", "{}", "r"),
            "{}",
        ),
        span(
            TRACE_A,
            "00f067aa0ba902b1",
            5,
            &genai_tool("first", "{}", "r"),
            "{}",
        ),
        span(
            TRACE_A,
            "00f067aa0ba902b3",
            1,
            &genai_tool("zero", "{}", "r"),
            "{}",
        ),
    ]);
    let tie_path = write(&dir, "tie.json", &tie);
    let tools: Vec<String> = events(&parsed(&ran(&[
        "import", "--trace", &tie_path, "--format", "otel",
    ])))
    .into_iter()
    .map(|(_, tool, _, _)| tool)
    .collect();
    assert_eq!(tools, ["zero", "second", "first"]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs2_a_span_with_both_marks_is_one_call_and_a_span_with_neither_is_none() {
    let bridge = parsed(&read("examples/otel/openinference_genai_bridge.json"));
    let tools: Vec<&Value> = spans_of(&bridge)
        .iter()
        .filter(|span| {
            attribute(span, "openinference.span.kind").and_then(|value| value.get("stringValue"))
                == Some(&Value::Str("TOOL".to_string()))
        })
        .collect();
    assert_eq!(tools.len(), 7);
    for span in &tools {
        assert_eq!(
            string_attribute(span, "gen_ai.operation.name"),
            "execute_tool"
        );
    }
    let document = parsed(&ran(&[
        "import",
        "--trace",
        "examples/otel/openinference_genai_bridge.json",
        "--format",
        "otel",
    ]));
    assert_eq!(events(&document).len(), 7);
    // The LLM example holds seven LLM spans and an agent span beside
    // its seven tool spans, and only the tool spans are calls.
    let llm = parsed(&read("examples/otel/openinference_llm.json"));
    assert_eq!(spans_of(&llm).len(), 15);
    let document = parsed(&ran(&[
        "import",
        "--trace",
        "examples/otel/openinference_llm.json",
        "--format",
        "otel",
    ]));
    assert_eq!(events(&document).len(), 7);
    // A span named execute_tool whose operation is chat is no call.
    let dir = temp_dir("otel-marks");
    let request = export(&[
        span(
            TRACE_A,
            "00f067aa0ba902b1",
            1,
            &genai_tool("kept", "{}", "r"),
            "{}",
        ),
        span(
            TRACE_A,
            "00f067aa0ba902b2",
            2,
            &[
                string_pair("gen_ai.operation.name", "chat"),
                string_pair("tool.name", "dropped"),
            ]
            .join(","),
            "{}",
        ),
    ]);
    let path = write(&dir, "marks.json", &request);
    let tools: Vec<String> = events(&parsed(&ran(&[
        "import", "--trace", &path, "--format", "otel",
    ])))
    .into_iter()
    .map(|(_, tool, _, _)| tool)
    .collect();
    assert_eq!(tools, ["kept"]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs2_the_tool_name_falls_back_in_order() {
    let dir = temp_dir("otel-names");
    let request = export(&[
        span(
            TRACE_A,
            "00f067aa0ba902b1",
            1,
            &[
                string_pair("openinference.span.kind", "TOOL"),
                string_pair("gen_ai.tool.name", "genai"),
                string_pair("tool.name", "openinference"),
            ]
            .join(","),
            "{}",
        ),
        span(
            TRACE_A,
            "00f067aa0ba902b2",
            2,
            &[
                string_pair("openinference.span.kind", "TOOL"),
                string_pair("tool.name", "openinference"),
            ]
            .join(","),
            "{}",
        ),
        span(
            TRACE_A,
            "00f067aa0ba902b3",
            3,
            &string_pair("gen_ai.operation.name", "execute_tool"),
            "{}",
        ),
    ]);
    let path = write(&dir, "names.json", &request);
    let tools: Vec<String> = events(&parsed(&ran(&[
        "import", "--trace", &path, "--format", "otel",
    ])))
    .into_iter()
    .map(|(_, tool, _, _)| tool)
    .collect();
    // The third span is named execute_tool t and carries no name.
    assert_eq!(tools, ["genai", "openinference", "t"]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs3_map_and_text_arguments_import_alike() {
    let maps = ran(&[
        "import",
        "--trace",
        "examples/otel/genai.json",
        "--format",
        "otel",
    ]);
    let texts = ran(&[
        "import",
        "--trace",
        "examples/otel/genai_string_args.json",
        "--format",
        "otel",
    ]);
    assert_eq!(maps, texts);
    // The twins differ in the form the arguments stand in.
    let map_span = spans_of(&parsed(&read("examples/otel/genai.json")))[0].clone();
    let text_span = spans_of(&parsed(&read("examples/otel/genai_string_args.json")))[0].clone();
    assert!(
        attribute(&map_span, "gen_ai.tool.call.arguments")
            .is_some_and(|value| value.get("kvlistValue").is_some())
    );
    assert!(
        attribute(&text_span, "gen_ai.tool.call.arguments")
            .is_some_and(|value| value.get("stringValue").is_some())
    );
    let calls: Vec<String> = events(&parsed(&maps))
        .into_iter()
        .map(|event| event.2)
        .collect();
    assert_eq!(
        calls,
        [
            r#"search_files(path="src", pattern="parse_header")"#,
            r#"read_file(path="src/parser.rs")"#,
            r#"run_tests(target="parser")"#,
            r#"run_tests(target="parser")"#,
            r#"run_tests(target="parser")"#,
            r#"run_tests(target="parser")"#,
            r#"read_file(path="src/missing.rs")"#,
        ]
    );
}

#[test]
fn obs3_tool_parameters_never_stand_as_the_arguments() {
    // The OpenInference example carries tool.parameters, the tool's
    // definition, beside input.value on every tool span.
    let request = parsed(&read("examples/otel/openinference.json"));
    let first = spans_of(&request)[0].clone();
    assert!(string_attribute(&first, "tool.parameters").contains("\"properties\""));
    let document = parsed(&ran(&[
        "import",
        "--trace",
        "examples/otel/openinference.json",
        "--format",
        "otel",
    ]));
    assert_eq!(
        events(&document)[0].2,
        r#"search_files(path="src", pattern="parse_header")"#
    );
    // A span with tool.parameters and no arguments has no arguments.
    let dir = temp_dir("otel-parameters");
    let only = export(&[span(
        TRACE_A,
        "00f067aa0ba902b1",
        1,
        &[
            string_pair("openinference.span.kind", "TOOL"),
            string_pair("tool.name", "lookup"),
            string_pair("tool.parameters", r#"{"type": "object"}"#),
        ]
        .join(","),
        "{}",
    )]);
    let path = write(&dir, "only.json", &only);
    let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
    assert_eq!(events(&document)[0].2, "lookup()");
    // The arguments are read in their order of precedence.
    let both = export(&[span(
        TRACE_A,
        "00f067aa0ba902b1",
        1,
        &[
            string_pair("openinference.span.kind", "TOOL"),
            string_pair("tool.name", "lookup"),
            string_pair("input.value", r#"{"from": "input"}"#),
            string_pair("tool_call.function.arguments", r#"{"from": "function"}"#),
        ]
        .join(","),
        "{}",
    )]);
    let path = write(&dir, "both.json", &both);
    let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
    assert_eq!(events(&document)[0].2, r#"lookup(from="function")"#);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs3_a_failed_call_makes_no_progress() {
    let document = parsed(&ran(&[
        "import",
        "--trace",
        "examples/otel/genai.json",
        "--format",
        "otel",
    ]));
    let progress: Vec<bool> = events(&document).into_iter().map(|event| event.3).collect();
    assert_eq!(progress, [true, true, true, false, false, false, false]);
    // A call with a fresh result makes progress unless it failed.
    let dir = temp_dir("otel-failed");
    for (status, fresh) in [("{}", true), (r#"{"code":2,"message":"boom"}"#, false)] {
        let request = export(&[
            span(
                TRACE_A,
                "00f067aa0ba902b1",
                1,
                &genai_tool("t", "{}", "one"),
                "{}",
            ),
            span(
                TRACE_A,
                "00f067aa0ba902b2",
                2,
                &genai_tool("t", "{}", "two"),
                status,
            ),
        ]);
        let path = write(&dir, "failed.json", &request);
        let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
        assert_eq!(events(&document)[1].3, fresh, "status {status}");
    }
    // A call with no result makes no progress.
    let request = export(&[span(
        TRACE_A,
        "00f067aa0ba902b1",
        1,
        &[
            string_pair("gen_ai.operation.name", "execute_tool"),
            string_pair("gen_ai.tool.name", "t"),
        ]
        .join(","),
        "{}",
    )]);
    let path = write(&dir, "none.json", &request);
    let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
    assert!(!events(&document)[0].3);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs4_tool_calls_of_two_traces_are_refused() {
    let dir = temp_dir("otel-two");
    let request = export(&[
        span(
            TRACE_A,
            "00f067aa0ba902b1",
            1,
            &genai_tool("t", "{}", "r"),
            "{}",
        ),
        span(
            "4bf92f3577b34da6a3ce929d0e0e4736",
            "00f067aa0ba902b2",
            2,
            &genai_tool("t", "{}", "r"),
            "{}",
        ),
    ]);
    let path = write(&dir, "two.json", &request);
    for format in ["otel", "auto"] {
        let out = run(&["detect", "--trace", &path, "--format", format]);
        assert_eq!(
            out.stderr,
            format!(
                "error: log holds tool calls of 2 traces in the otel format, and one import reads one trace, {path}\n"
            )
        );
        assert_eq!(out.code, 2);
        assert_eq!(out.stdout, "");
    }
    // A span of another trace that holds no call does not count.
    let request = export(&[
        span(
            TRACE_A,
            "00f067aa0ba902b1",
            1,
            &genai_tool("t", "{}", "r"),
            "{}",
        ),
        span(
            "4bf92f3577b34da6a3ce929d0e0e4736",
            "00f067aa0ba902b2",
            2,
            &string_pair("gen_ai.operation.name", "chat"),
            "{}",
        ),
    ]);
    let path = write(&dir, "one.json", &request);
    let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
    assert_eq!(text_at(&document, "trace_id"), TRACE_A);
    let out = run(&["import", "--trace", &path, "--format", "openai"]);
    assert_eq!(
        out.stderr,
        format!("error: log holds no tool calls in the openai format, {path}\n")
    );
    let empty = write(&dir, "empty.json", &export(&[]));
    let out = run(&["import", "--trace", &empty, "--format", "otel"]);
    assert_eq!(
        out.stderr,
        format!("error: log holds no tool calls in the otel format, {empty}\n")
    );
    assert_eq!(out.code, 2);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs4_the_trace_id_is_the_lowercase_id_or_the_file_name() {
    let dir = temp_dir("otel-ids");
    let request = export(&[span(
        "0AF7651916CD43DD8448EB211C80319C",
        "00F067AA0BA902B1",
        1,
        &genai_tool("t", "{}", "r"),
        "{}",
    )]);
    let path = write(&dir, "upper.json", &request);
    let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
    assert_eq!(text_at(&document, "trace_id"), TRACE_A);
    let request = export(&[span(
        "00000000000000000000000000000000",
        "00f067aa0ba902b1",
        1,
        &genai_tool("t", "{}", "r"),
        "{}",
    )]);
    let path = write(&dir, "zeros.json", &request);
    let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
    assert_eq!(text_at(&document, "trace_id"), "zeros");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs4_the_span_that_starts_first_gives_the_goal() {
    let agent = |words: &str| {
        [
            string_pair("openinference.span.kind", "AGENT"),
            string_pair("input.value", words),
        ]
        .join(",")
    };
    let messages = |words: &str| {
        let text =
            format!(r#"[{{"role":"user","parts":[{{"type":"text","content":"{words}"}}]}}]"#);
        string_pair("gen_ai.input.messages", &text)
    };
    let dir = temp_dir("otel-goal");
    for (late, early) in [
        (agent("the later goal"), agent("the earlier goal")),
        (messages("the later goal"), messages("the earlier goal")),
        (agent("the later goal"), messages("the earlier goal")),
    ] {
        // The file holds the later span first.
        let request = export(&[
            span(TRACE_A, "00f067aa0ba902b1", 30, &late, "{}"),
            span(TRACE_A, "00f067aa0ba902b2", 10, &early, "{}"),
            span(
                TRACE_A,
                "00f067aa0ba902b3",
                50,
                &genai_tool("t", "{}", "r"),
                "{}",
            ),
        ]);
        let path = write(&dir, "goal.json", &request);
        let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
        assert_eq!(text_at(&document, "goal"), "the earlier goal");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs4_the_goal_and_tools_of_each_example_are_the_declared_ones() {
    let tools = ["search_files", "read_file", "run_tests"];
    let goal = "Make the parser tests pass.";
    for (example, expected_goal) in [
        ("genai", ""),
        ("genai_string_args", ""),
        ("genai_chat", goal),
        ("openinference", goal),
        ("openinference_llm", goal),
        ("openinference_genai_bridge", goal),
    ] {
        let path = format!("examples/otel/{example}.json");
        let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
        assert_eq!(text_at(&document, "goal"), expected_goal, "{example}");
        let declared: Vec<&str> = list_at(&document, "tools_available")
            .iter()
            .map(|tool| tool.as_str().expect("a name"))
            .collect();
        assert_eq!(declared, tools, "{example}");
    }
    // Declared tools come before the tools the calls used, from each
    // form a span declares them in.
    let dir = temp_dir("otel-declared");
    let declare = |key: &str, text: &str| string_pair(key, text);
    let request = export(&[
        span(
            TRACE_A,
            "00f067aa0ba902b1",
            1,
            &[
                declare("gen_ai.operation.name", "chat"),
                declare(
                    "gen_ai.tool.definitions",
                    r#"[{"type": "function", "name": "alpha"}, {"type": "function", "function": {"name": "beta"}}]"#,
                ),
                declare("llm.tools.0.tool.json_schema", r#"{"type": "function", "function": {"name": "gamma"}}"#),
                declare("llm.tools.1.tool.name", "delta"),
                declare(
                    "gen_ai.input.messages",
                    r#"[{"role": "system", "parts": [{"type": "text", "content": "rules"}]}, {"role": "user", "parts": [{"type": "text", "content": "first words"}, {"type": "image", "content": "x"}, {"type": "text", "content": "second words"}]}]"#,
                ),
            ]
            .join(","),
            "{}",
        ),
        span(TRACE_A, "00f067aa0ba902b2", 2, &genai_tool("epsilon", "{}", "r"), "{}"),
    ]);
    let path = write(&dir, "declared.json", &request);
    let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
    let declared: Vec<&str> = list_at(&document, "tools_available")
        .iter()
        .map(|tool| tool.as_str().expect("a name"))
        .collect();
    assert_eq!(declared, ["alpha", "beta", "gamma", "delta"]);
    assert_eq!(text_at(&document, "goal"), "first words\nsecond words");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs5_a_written_trace_reads_back_as_the_trace_it_was_written_from() {
    let dir = temp_dir("otel-roundtrip");
    for (index, (example, format)) in EXAMPLES.iter().enumerate() {
        let expected = ran(&["import", "--trace", example, "--format", format]);
        let request = ran(&[
            "import", "--trace", example, "--format", format, "--output", "otlp",
        ]);
        let path = write(&dir, &format!("request-{index}.json"), &request);
        assert_eq!(
            ran(&["import", "--trace", &path, "--format", "otel"]),
            expected,
            "{example}"
        );
    }
    // The steps, progress and call text come from the westering
    // attributes, so a request whose tool spans lose them reads
    // otherwise.
    let request = parsed(&ran(&[
        "import",
        "--trace",
        "examples/bring_your_own_trace.json",
        "--output",
        "otlp",
    ]));
    let stripped = mapped(&request, &|key, mut value| match (key, &mut value) {
        ("attributes", Value::List(items)) => Value::List(
            std::mem::take(items)
                .into_iter()
                .filter(|item| {
                    !item
                        .get("key")
                        .and_then(Value::as_str)
                        .is_some_and(|key| key.starts_with("westering."))
                })
                .collect(),
        ),
        _ => value,
    });
    let path = write(&dir, "stripped.json", &json::to_compact_string(&stripped));
    assert_ne!(
        ran(&["import", "--trace", &path, "--format", "otel"]),
        ran(&["import", "--trace", "examples/bring_your_own_trace.json"])
    );
    std::fs::remove_dir_all(&dir).ok();
}

fn int_pair(key: &str, number: &str) -> String {
    format!(r#"{{"key":"{key}","value":{{"intValue":"{number}"}}}}"#)
}

#[test]
fn obs5_steps_that_do_not_rise_or_stand_on_some_calls_give_places() {
    let dir = temp_dir("otel-steps");
    for (given, expected) in [
        ([Some("4"), Some("9")], ["4", "9"]),
        ([Some("5"), Some("3")], ["0", "1"]),
        ([Some("5"), Some("5")], ["0", "1"]),
        ([Some("5"), None], ["0", "1"]),
        ([None, Some("5")], ["0", "1"]),
    ] {
        let spans: Vec<String> = given
            .iter()
            .enumerate()
            .map(|(place, step)| {
                let mut attributes = genai_tool("t", "{}", &format!("r{place}"));
                if let Some(step) = step {
                    attributes = format!("{attributes},{}", int_pair("westering.step", step));
                }
                span(
                    TRACE_A,
                    &format!("00f067aa0ba902b{place}"),
                    place as u64 + 1,
                    &attributes,
                    "{}",
                )
            })
            .collect();
        let path = write(&dir, "steps.json", &export(&spans));
        let steps: Vec<String> = events(&parsed(&ran(&[
            "import", "--trace", &path, "--format", "otel",
        ])))
        .into_iter()
        .map(|(step, _, _, _)| step)
        .collect();
        assert_eq!(steps, expected, "given {given:?}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs5_the_span_that_starts_first_gives_each_value_of_the_trace() {
    let tools = |names: &[&str]| {
        let values: Vec<String> = names
            .iter()
            .map(|name| format!(r#"{{"stringValue":"{name}"}}"#))
            .collect();
        format!(
            r#"{{"key":"westering.tools_available","value":{{"arrayValue":{{"values":[{}]}}}}}}"#,
            values.join(",")
        )
    };
    let given = |trace_id: &str, goal: &str, names: &[&str]| {
        [
            string_pair("westering.trace_id", trace_id),
            string_pair("westering.goal", goal),
            tools(names),
        ]
        .join(",")
    };
    let call = span(
        TRACE_A,
        "00f067aa0ba902b3",
        50,
        &genai_tool("t", "{}", "r"),
        "{}",
    );
    let dir = temp_dir("otel-given");
    // The file holds the later span first.
    let request = export(&[
        span(
            TRACE_A,
            "00f067aa0ba902b1",
            30,
            &given("later-id", "the later goal", &["later_tool"]),
            "{}",
        ),
        span(
            TRACE_A,
            "00f067aa0ba902b2",
            10,
            &given("earlier-id", "the earlier goal", &["earlier_tool"]),
            "{}",
        ),
        call.clone(),
    ]);
    let path = write(&dir, "given.json", &request);
    let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
    assert_eq!(text_at(&document, "trace_id"), "earlier-id");
    assert_eq!(text_at(&document, "goal"), "the earlier goal");
    let available: Vec<&str> = list_at(&document, "tools_available")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(available, ["earlier_tool"]);
    // An empty id gives none, so a later id gives the trace its id,
    // and with no other the trace keeps the id of its spans.
    let request = export(&[
        span(
            TRACE_A,
            "00f067aa0ba902b1",
            30,
            &string_pair("westering.trace_id", "later-id"),
            "{}",
        ),
        span(
            TRACE_A,
            "00f067aa0ba902b2",
            10,
            &string_pair("westering.trace_id", ""),
            "{}",
        ),
        call.clone(),
    ]);
    let path = write(&dir, "empty.json", &request);
    let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
    assert_eq!(text_at(&document, "trace_id"), "later-id");
    let request = export(&[
        span(
            TRACE_A,
            "00f067aa0ba902b2",
            10,
            &string_pair("westering.trace_id", ""),
            "{}",
        ),
        call,
    ]);
    let path = write(&dir, "only_empty.json", &request);
    let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
    assert_eq!(text_at(&document, "trace_id"), TRACE_A);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs6_auto_names_otel_for_the_examples() {
    for example in [
        "genai",
        "genai_string_args",
        "genai_chat",
        "openinference",
        "openinference_llm",
        "openinference_genai_bridge",
    ] {
        let path = format!("examples/otel/{example}.json");
        assert_eq!(
            ran(&["detect", "--trace", &path, "--format", "auto"]),
            ran(&["detect", "--trace", &path, "--format", "otel"]),
            "{example}"
        );
        assert_eq!(
            ran(&["import", "--trace", &path]),
            ran(&["import", "--trace", &path, "--format", "otel"]),
            "{example}"
        );
    }
    assert_eq!(
        ran(&[
            "detect",
            "--trace",
            "examples/otel/genai.json",
            "--format",
            "otel"
        ]),
        read("examples/otel/genai_detections.json")
    );
}

#[test]
fn obs6_the_mcp_detect_tool_reads_otel() {
    let request = [
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"detect","arguments":{"path":"examples/otel/genai.json","format":"otel"}}}"#,
    ]
    .map(|line| format!("{line}\n"))
    .concat();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_westering"))
        .arg("mcp")
        .current_dir(root())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("the server runs");
    {
        use std::io::Write;
        let mut stdin = child.stdin.take().expect("stdin is piped");
        stdin
            .write_all(request.as_bytes())
            .expect("the input is written");
    }
    let output = child.wait_with_output().expect("the server exits");
    let stdout = String::from_utf8(output.stdout).expect("UTF-8");
    let lines: Vec<Value> = stdout.lines().map(parsed).collect();
    assert_eq!(lines.len(), 2, "{stdout}");
    let tools = list_at(lines[0].get("result").expect("a result"), "tools");
    let detect = tools
        .iter()
        .find(|tool| text_at(tool, "name") == "detect")
        .expect("the detect tool");
    let formats: Vec<&str> = detect
        .get("inputSchema")
        .and_then(|schema| schema.get("properties"))
        .and_then(|properties| properties.get("format"))
        .map(|format| list_at(format, "enum"))
        .expect("the format enum")
        .iter()
        .map(|name| name.as_str().expect("a name"))
        .collect();
    assert_eq!(formats, ["trace", "openai", "anthropic", "otel", "auto"]);
    let result = lines[1].get("result").expect("a result");
    assert_eq!(result.get("isError"), Some(&Value::Bool(false)));
    let structured = result.get("structuredContent").expect("structured content");
    assert_eq!(
        json::to_pretty_string(structured) + "\n",
        read("examples/otel/genai_detections.json")
    );
}

/// Every request the committed examples and scenarios print.
fn printed_requests() -> Vec<(String, String)> {
    let mut requests = Vec::new();
    for (example, format) in EXAMPLES {
        for command in ["import", "detect"] {
            let args = ["--trace", example, "--format", format, "--output", "otlp"];
            let mut full = vec![command];
            full.extend(args);
            requests.push((format!("{command} {example}"), ran(&full)));
        }
    }
    for scenario in SCENARIOS {
        requests.push((
            format!("intervene {scenario}"),
            ran(&["intervene", "--scenario", scenario, "--output", "otlp"]),
        ));
    }
    requests
}

fn is_hex(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        && !text.bytes().all(|byte| byte == b'0')
}

fn is_decimal(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'))
}

/// Every integer value of every attribute is decimal text.
fn check_values(value: &Value, label: &str) {
    match value {
        Value::Object(entries) => {
            for (key, item) in entries {
                if key == "intValue" {
                    let text = item
                        .as_str()
                        .unwrap_or_else(|| panic!("{label} intValue is text"));
                    let digits = text.strip_prefix('-').unwrap_or(text);
                    assert!(is_decimal(digits), "{label} intValue {text}");
                }
                check_values(item, label);
            }
        }
        Value::List(items) => items.iter().for_each(|item| check_values(item, label)),
        _ => {}
    }
}

#[test]
fn obs7_every_request_takes_the_specified_forms() {
    let requests = printed_requests();
    assert_eq!(requests.len(), EXAMPLES.len() * 2 + SCENARIOS.len());
    let mut stall_spans = 0;
    for (label, text) in &requests {
        let request = parsed(text);
        let resource = &list_at(&request, "resourceSpans")[0];
        let resource_attributes =
            list_at(resource.get("resource").expect("a resource"), "attributes");
        let resource_pairs: Vec<(String, String)> = resource_attributes
            .iter()
            .map(|item| {
                (
                    text_at(item, "key").to_string(),
                    text_at(item.get("value").expect("a value"), "stringValue").to_string(),
                )
            })
            .collect();
        assert_eq!(
            resource_pairs,
            [
                ("service.name".to_string(), "westering".to_string()),
                ("service.version".to_string(), VERSION.to_string())
            ],
            "{label}"
        );
        let scope = list_at(resource, "scopeSpans")[0]
            .get("scope")
            .expect("a scope");
        assert_eq!(text_at(scope, "name"), "westering", "{label}");
        assert_eq!(text_at(scope, "version"), VERSION, "{label}");
        let spans = spans_of(&request);
        let mut previous = "0".to_string();
        for span in spans {
            assert!(is_hex(text_at(span, "traceId"), 32), "{label} {span}");
            assert!(is_hex(text_at(span, "spanId"), 16), "{label} {span}");
            if let Some(parent) = span.get("parentSpanId") {
                assert!(is_hex(parent.as_str().expect("text"), 16), "{label} {span}");
            }
            assert_eq!(span.get("kind"), Some(&Value::int(1)), "{label} {span}");
            let start = text_at(span, "startTimeUnixNano");
            let end = text_at(span, "endTimeUnixNano");
            assert!(is_decimal(start) && is_decimal(end), "{label} {span}");
            assert_ne!(int_text_cmp(end, start), Ordering::Less, "{label} {span}");
            assert_ne!(
                int_text_cmp(start, &previous),
                Ordering::Less,
                "{label} start order"
            );
            previous = start.to_string();
            let status = span.get("status").expect("a status");
            if text_at(span, "name").starts_with("stall ") {
                stall_spans += 1;
                assert_eq!(status.get("code"), Some(&Value::int(2)), "{label} {span}");
                assert!(status.get("message").and_then(Value::as_str).is_some());
            } else {
                assert_eq!(status, &Value::object(Vec::new()), "{label} {span}");
            }
            for link in span
                .get("links")
                .and_then(Value::as_list)
                .into_iter()
                .flatten()
            {
                assert!(is_hex(text_at(link, "traceId"), 32), "{label} {link}");
                assert!(is_hex(text_at(link, "spanId"), 16), "{label} {link}");
            }
        }
        check_values(&request, label);
    }
    assert!(stall_spans > 0);
    // The same input always prints the same bytes.
    assert_eq!(printed_requests(), requests);
}

#[test]
fn obs7_where_the_input_records_no_times_each_step_takes_a_second() {
    let request = parsed(&ran(&[
        "import",
        "--trace",
        "examples/looping_trace.json",
        "--output",
        "otlp",
    ]));
    let spans = spans_of(&request);
    let calls = named(spans, "execute_tool ");
    assert_eq!(calls.len(), 5);
    for (place, span) in calls.iter().enumerate() {
        assert_eq!(
            text_at(span, "startTimeUnixNano"),
            (place as u128 * 1_000_000_000).to_string()
        );
        assert_eq!(
            text_at(span, "endTimeUnixNano"),
            ((place as u128 + 1) * 1_000_000_000).to_string()
        );
    }
    let root_span = &spans[0];
    assert_eq!(text_at(root_span, "startTimeUnixNano"), "0");
    assert_eq!(text_at(root_span, "endTimeUnixNano"), "5000000000");
}

/// The digest OBS-7 states, the 64 bit FNV-1a hash of the text's
/// bytes as 16 lowercase hex characters, written independently of
/// the crate.
fn fnv_digest(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{:016x}", if hash == 0 { 1 } else { hash })
}

#[test]
fn obs7_the_ids_are_the_digests_of_the_texts_stated() {
    // The published FNV-1a 64 test vector, so the digest is the hash
    // the contract names.
    assert_eq!(fnv_digest(""), "cbf29ce484222325");
    assert_eq!(fnv_digest("a"), "af63dc4c8601ec8c");
    let id = text_at(&parsed(&read("examples/looping_trace.json")), "trace_id").to_string();
    let hex = format!(
        "{}{}",
        fnv_digest(&format!("westering trace {id}")),
        fnv_digest(&format!("westering trace id {id}"))
    );
    let request = parsed(&ran(&[
        "detect",
        "--trace",
        "examples/looping_trace.json",
        "--output",
        "otlp",
    ]));
    let spans = spans_of(&request);
    let mut seen = std::collections::BTreeMap::new();
    for span in spans {
        assert_eq!(text_at(span, "traceId"), hex);
        let role = match text_at(span, "name") {
            "invoke_agent" => "root",
            name if name.starts_with("execute_tool ") => "call",
            name if name.starts_with("stall ") => "stall",
            other => panic!("span {other}"),
        };
        let place = seen.entry(role).or_insert(0usize);
        assert_eq!(
            text_at(span, "spanId"),
            fnv_digest(&format!("{hex} {role} {place}")),
            "{role} {place}"
        );
        *place += 1;
    }
    assert_eq!(seen.get("root"), Some(&1));
    assert_eq!(seen.get("stall"), Some(&1));
    // A rescue span takes its id the same way.
    let request = parsed(&ran(&[
        "intervene",
        "--scenario",
        "loop-needs-sharper",
        "--output",
        "otlp",
    ]));
    let spans = spans_of(&request);
    let root = named(spans, "invoke_agent")[0];
    let session = string_attribute(root, "westering.trace_id");
    let hex = format!(
        "{}{}",
        fnv_digest(&format!("westering trace {session}")),
        fnv_digest(&format!("westering trace id {session}"))
    );
    for (place, rescue) in named(spans, "rescue ").into_iter().enumerate() {
        assert_eq!(text_at(rescue, "traceId"), hex);
        assert_eq!(
            text_at(rescue, "spanId"),
            fnv_digest(&format!("{hex} rescue {place}"))
        );
    }
}

#[test]
fn obs8_the_import_request_holds_a_root_and_one_tool_span_per_event() {
    for (example, format) in EXAMPLES {
        let document = parsed(&ran(&["import", "--trace", example, "--format", format]));
        let request = parsed(&ran(&[
            "import", "--trace", example, "--format", format, "--output", "otlp",
        ]));
        let spans = spans_of(&request);
        let roots: Vec<&Value> = spans
            .iter()
            .filter(|span| span.get("parentSpanId").is_none())
            .collect();
        assert_eq!(roots.len(), 1, "{example}");
        let root_span = roots[0];
        assert_eq!(text_at(root_span, "name"), "invoke_agent", "{example}");
        assert_eq!(
            string_attribute(root_span, "gen_ai.operation.name"),
            "invoke_agent"
        );
        assert_eq!(
            string_attribute(root_span, "westering.trace_id"),
            text_at(&document, "trace_id")
        );
        assert_eq!(
            string_attribute(root_span, "westering.goal"),
            text_at(&document, "goal")
        );
        let tools: Vec<String> = list_at(&document, "tools_available")
            .iter()
            .map(|tool| tool.as_str().expect("a name").to_string())
            .collect();
        assert_eq!(
            strings_attribute(root_span, "westering.tools_available"),
            tools
        );
        let expected = events(&document);
        let calls: Vec<&Value> = spans
            .iter()
            .filter(|span| span.get("parentSpanId").is_some())
            .collect();
        assert_eq!(calls.len(), expected.len(), "{example}");
        for (span, (step, tool, call, progress)) in calls.iter().zip(&expected) {
            assert_eq!(text_at(span, "name"), format!("execute_tool {tool}"));
            assert_eq!(
                span.get("parentSpanId"),
                root_span.get("spanId"),
                "{example}"
            );
            assert_eq!(text_at(span, "traceId"), text_at(root_span, "traceId"));
            assert_eq!(
                string_attribute(span, "gen_ai.operation.name"),
                "execute_tool"
            );
            assert_eq!(string_attribute(span, "gen_ai.tool.name"), tool);
            assert_eq!(string_attribute(span, "westering.call"), call);
            assert_eq!(&int_attribute(span, "westering.step"), step);
            assert_eq!(
                attribute(span, "westering.progress").and_then(|value| value.get("boolValue")),
                Some(&Value::Bool(*progress))
            );
        }
    }
    // The trace id is derived from the trace's id, so two traces with
    // different ids stand in different traces.
    let looping = parsed(&ran(&[
        "import",
        "--trace",
        "examples/looping_trace.json",
        "--output",
        "otlp",
    ]));
    let fixation = parsed(&ran(&[
        "import",
        "--trace",
        "examples/fixation_trace.json",
        "--output",
        "otlp",
    ]));
    assert_ne!(
        text_at(&spans_of(&looping)[0], "traceId"),
        text_at(&spans_of(&fixation)[0], "traceId")
    );
}

#[test]
fn obs9_the_genai_stall_joins_the_input_trace() {
    let request = parsed(&read("examples/otel/genai_stalls.json"));
    assert_eq!(
        ran(&[
            "detect",
            "--trace",
            "examples/otel/genai.json",
            "--format",
            "otel",
            "--output",
            "otlp"
        ]),
        read("examples/otel/genai_stalls.json")
    );
    let spans = spans_of(&request);
    assert_eq!(spans.len(), 1);
    let stall = &spans[0];
    assert_eq!(text_at(stall, "name"), "stall looping");
    assert_eq!(
        text_at(stall, "traceId"),
        "4bf92f3577b34da6a3ce929d0e0e0001"
    );
    // The agent span is the parent of every call of the example.
    assert_eq!(text_at(stall, "parentSpanId"), "5a00000000000001");
    // The evidence runs from step 3 to step 5, the spans 5 to 7.
    assert_eq!(text_at(stall, "startTimeUnixNano"), "1767225600110000123");
    assert_eq!(text_at(stall, "endTimeUnixNano"), "1767225600210000123");
    let links: Vec<(&str, &str)> = list_at(stall, "links")
        .iter()
        .map(|link| (text_at(link, "traceId"), text_at(link, "spanId")))
        .collect();
    let trace = "4bf92f3577b34da6a3ce929d0e0e0001";
    assert_eq!(
        links,
        [
            (trace, "5a00000000000005"),
            (trace, "5a00000000000006"),
            (trace, "5a00000000000007")
        ]
    );
    let detections = parsed(&read("examples/otel/genai_detections.json"));
    let detection = &list_at(&detections, "detections")[0];
    let status = stall.get("status").expect("a status");
    assert_eq!(status.get("code"), Some(&Value::int(2)));
    assert_eq!(text_at(status, "message"), text_at(detection, "detail"));
    assert_eq!(string_attribute(stall, "westering.stall.shape"), "looping");
    assert_eq!(
        string_attribute(stall, "westering.stall.detail"),
        text_at(detection, "detail")
    );
    assert_eq!(int_attribute(stall, "westering.stall.start_step"), "3");
    assert_eq!(int_attribute(stall, "westering.stall.end_step"), "5");
    assert_eq!(
        strings_attribute(stall, "westering.stall.pattern"),
        [r#"run_tests(target="parser")"#]
    );
}

#[test]
fn obs9_each_detection_of_a_trace_is_a_stall_span_under_its_root() {
    for (example, format) in EXAMPLES {
        let detections = parsed(&ran(&["detect", "--trace", example, "--format", format]));
        let detections = list_at(&detections, "detections");
        let request = parsed(&ran(&[
            "detect", "--trace", example, "--format", format, "--output", "otlp",
        ]));
        let spans = spans_of(&request);
        let stalls = named(spans, "stall ");
        assert_eq!(stalls.len(), detections.len(), "{example}");
        for (stall, detection) in stalls.iter().zip(detections) {
            assert_eq!(
                text_at(stall, "name"),
                format!("stall {}", text_at(detection, "shape"))
            );
            let evidence = detection.get("evidence_span").expect("a span");
            assert_eq!(
                int_attribute(stall, "westering.stall.start_step"),
                json::to_compact_string(evidence.get("start_step").expect("a step"))
            );
            assert_eq!(
                int_attribute(stall, "westering.stall.end_step"),
                json::to_compact_string(evidence.get("end_step").expect("a step"))
            );
        }
        if format == "otel" {
            // Only the stall spans, in the input's own trace.
            assert_eq!(spans.len(), stalls.len(), "{example}");
            continue;
        }
        let root_span = spans
            .iter()
            .find(|span| span.get("parentSpanId").is_none())
            .expect("a root");
        for stall in &stalls {
            assert_eq!(stall.get("parentSpanId"), root_span.get("spanId"));
        }
    }
    // A stall span of a trace is timed over the places of its
    // evidence, the looping example's steps 1 to 4.
    let request = parsed(&ran(&[
        "detect",
        "--trace",
        "examples/looping_trace.json",
        "--output",
        "otlp",
    ]));
    let stall = named(spans_of(&request), "stall ")[0];
    assert_eq!(text_at(stall, "startTimeUnixNano"), "1000000000");
    assert_eq!(text_at(stall, "endTimeUnixNano"), "5000000000");
}

#[test]
fn obs10_a_session_reads_back_as_its_record() {
    let dir = temp_dir("otel-sessions");
    for scenario in SCENARIOS {
        let record = parsed(&ran(&["intervene", "--scenario", scenario]));
        let text = ran(&["intervene", "--scenario", scenario, "--output", "otlp"]);
        let request = parsed(&text);
        let path = write(&dir, &format!("{scenario}.json"), &text);
        let trace = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
        assert_eq!(text_at(&trace, "trace_id"), text_at(&record, "session_id"));
        assert_eq!(text_at(&trace, "goal"), text_at(&record, "goal"));
        assert_eq!(events(&trace), events(&record), "{scenario}");
        let tools: Vec<&str> = list_at(&trace, "tools_available")
            .iter()
            .map(|tool| tool.as_str().expect("a name"))
            .collect();
        let scenario_tools = westering::scenarios()
            .into_iter()
            .find(|each| each.name == scenario)
            .expect("the scenario")
            .tools_available;
        assert_eq!(tools, scenario_tools);
        let spans = spans_of(&request);
        let root_span = &spans[0];
        assert_eq!(
            text_at(root_span, "name"),
            format!("invoke_agent {scenario}")
        );
        assert_eq!(string_attribute(root_span, "gen_ai.agent.name"), scenario);
        assert_eq!(string_attribute(root_span, "westering.scenario"), scenario);
        assert_eq!(
            string_attribute(root_span, "westering.outcome"),
            text_at(&record, "outcome")
        );
        match record.get("cleared_by") {
            Some(Value::Str(rung)) => {
                assert_eq!(string_attribute(root_span, "westering.cleared_by"), rung);
            }
            _ => assert!(attribute(root_span, "westering.cleared_by").is_none()),
        }
        let detections = list_at(&record, "detections");
        let stalls = named(spans, "stall ");
        assert_eq!(stalls.len(), detections.len(), "{scenario}");
        // The stall spans are the record's own detections in order,
        // which a detect over the whole session need not find.
        let stall_steps: Vec<(String, String)> = stalls
            .iter()
            .map(|stall| {
                (
                    int_attribute(stall, "westering.stall.start_step"),
                    int_attribute(stall, "westering.stall.end_step"),
                )
            })
            .collect();
        let record_steps: Vec<(String, String)> = detections
            .iter()
            .map(|detection| {
                let evidence = detection.get("evidence_span").expect("a span");
                (
                    json::to_compact_string(evidence.get("start_step").expect("a step")),
                    json::to_compact_string(evidence.get("end_step").expect("a step")),
                )
            })
            .collect();
        assert_eq!(stall_steps, record_steps, "{scenario}");
        let interventions = list_at(&record, "interventions");
        let rescues = named(spans, "rescue ");
        let rungs: Vec<String> = rescues
            .iter()
            .map(|span| string_attribute(span, "westering.rescue.rung").to_string())
            .collect();
        let record_rungs: Vec<String> = interventions
            .iter()
            .map(|intervention| text_at(intervention, "rung").to_string())
            .collect();
        assert_eq!(rungs, record_rungs, "{scenario}");
        for (span, intervention) in rescues.iter().zip(interventions) {
            assert_eq!(
                text_at(span, "name"),
                format!("rescue {}", text_at(intervention, "rung"))
            );
            assert_eq!(
                string_attribute(span, "westering.rescue.message"),
                text_at(intervention, "message")
            );
            assert_eq!(
                int_attribute(span, "westering.rescue.at_step"),
                json::to_compact_string(intervention.get("at_step").expect("a step"))
            );
            let fired_by = intervention
                .get("fired_by")
                .expect("the detection that fired it");
            assert_eq!(
                string_attribute(span, "westering.rescue.shape"),
                text_at(fired_by, "shape")
            );
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs10_each_rescue_span_runs_over_the_event_at_its_step() {
    for scenario in SCENARIOS {
        let request = parsed(&ran(&[
            "intervene",
            "--scenario",
            scenario,
            "--output",
            "otlp",
        ]));
        let spans = spans_of(&request);
        let rescues = named(spans, "rescue ");
        assert!(!rescues.is_empty(), "{scenario}");
        for rescue in rescues {
            let at = int_attribute(rescue, "westering.rescue.at_step");
            let calls: Vec<&Value> = named(spans, "execute_tool ")
                .into_iter()
                .filter(|call| int_attribute(call, "westering.step") == at)
                .collect();
            assert_eq!(calls.len(), 1, "{scenario} at {at}");
            assert_ne!(at, "0", "{scenario}");
            for key in ["startTimeUnixNano", "endTimeUnixNano"] {
                assert_eq!(text_at(rescue, key), text_at(calls[0], key), "{scenario}");
            }
        }
    }
}

#[test]
fn obs10_recorded_judgments_ride_on_the_rescue_spans() {
    // The committed fixtures answer severity 0.82 and still_stalled
    // for the nudge of loop-needs-sharper, and only recovering for its
    // sharper prompt.
    let request = parsed(&ran(&[
        "intervene",
        "--scenario",
        "loop-needs-sharper",
        "--fixtures",
        "fixtures",
        "--output",
        "otlp",
    ]));
    let rescues = named(spans_of(&request), "rescue ");
    assert_eq!(rescues.len(), 2);
    assert_eq!(
        string_attribute(rescues[0], "westering.rescue.severity"),
        "0.82"
    );
    assert_eq!(
        string_attribute(rescues[0], "westering.rescue.recovery"),
        r#""still_stalled""#
    );
    assert!(attribute(rescues[1], "westering.rescue.severity").is_none());
    assert_eq!(
        string_attribute(rescues[1], "westering.rescue.recovery"),
        r#""recovering""#
    );
    // Without fixtures no rescue span carries a judgment.
    let request = parsed(&ran(&[
        "intervene",
        "--scenario",
        "loop-needs-sharper",
        "--output",
        "otlp",
    ]));
    for rescue in named(spans_of(&request), "rescue ") {
        assert!(attribute(rescue, "westering.rescue.severity").is_none());
        assert!(attribute(rescue, "westering.rescue.recovery").is_none());
    }
}

#[test]
fn obs12_the_module_holds_the_declared_surface() {
    // Each item is named, so the test does not build when one goes.
    let _load: fn(&Path, westering::import::ProgressRule) -> Result<OtelTrace, _> = load_otel;
    let _trace: fn(&westering::Trace) -> Value = trace_request;
    let _detect: fn(&westering::Trace, Option<&[ToolSpan]>, &[Value]) -> Value = detect_request;
    let _session: fn(&westering::Scenario, &Value) -> Value = session_request;
    let loaded = load_otel(
        &root().join("examples/otel/genai.json"),
        westering::import::ProgressRule::ToolResult,
    )
    .expect("the example reads");
    assert_eq!(loaded.trace.events.len(), loaded.spans.len());
    assert_eq!(loaded.spans[0].span_id, "5a00000000000002");
    assert_eq!(
        loaded.spans[0].parent_span_id.as_deref(),
        Some("5a00000000000001")
    );
    assert_eq!(loaded.spans[0].start_time_unix_nano, "1767225600005000123");
    let source = read("src/import.rs");
    assert!(source.contains("#[non_exhaustive]\npub enum Format {"));
}

#[test]
fn obs13_no_token_of_the_corpus_begins_with_the_new_long() {
    let corpus = parsed(&read("tests/cli_corpus.json"));
    let cases = list_at(&corpus, "cases");
    assert!(cases.len() > 4000);
    for case in cases {
        for token in list_at(case, "argv") {
            let token = token.as_str().expect("a token");
            assert!(
                !token.starts_with("--o"),
                "{} holds {token}",
                text_at(case, "name")
            );
        }
    }
}

/// A span text with each field given or left out, the attributes as
/// JSON text.
fn loose_span(
    trace: Option<&str>,
    id: Option<&str>,
    parent: Option<&str>,
    start: Option<&str>,
    end: Option<&str>,
    attributes: &str,
) -> String {
    let mut fields = Vec::new();
    for (key, value) in [
        ("traceId", trace),
        ("spanId", id),
        ("parentSpanId", parent),
        ("startTimeUnixNano", start),
        ("endTimeUnixNano", end),
    ] {
        if let Some(value) = value {
            fields.push(format!(r#""{key}":{value}"#));
        }
    }
    fields.push(r#""name":"execute_tool t""#.to_string());
    fields.push(format!(r#""attributes":[{attributes}]"#));
    format!("{{{}}}", fields.join(","))
}

fn quoted(text: &str) -> String {
    format!("\"{text}\"")
}

/// The span id of the call at a place of the loop exports below.
fn loop_id(place: usize) -> String {
    format!("00f067aa0ba902b{place}")
}

/// Four calls of one tool with the same arguments and result, the
/// first of which makes progress, so detect finds one looping stall
/// over the calls at places 1 to 3. Each call takes its parent,
/// start and end from the lists, and every call carries the trace
/// id and span ids when `ids` is set.
fn loop_export(
    ids: bool,
    parents: [Option<&str>; 4],
    starts: [Option<&str>; 4],
    ends: [Option<&str>; 4],
) -> String {
    let spans: Vec<String> = (0..4)
        .map(|place| {
            let trace = quoted(TRACE_A);
            let id = quoted(&loop_id(place));
            let parent = parents[place].map(quoted);
            loose_span(
                ids.then_some(trace.as_str()),
                ids.then_some(id.as_str()),
                parent.as_deref(),
                starts[place],
                ends[place],
                &genai_tool("t", r#"{"a":1}"#, "same"),
            )
        })
        .collect();
    export(&spans)
}

/// The stall spans of the request detect prints for a file read
/// under the otel format.
fn otel_request(path: &str) -> Value {
    parsed(&ran(&[
        "detect", "--trace", path, "--format", "otel", "--output", "otlp",
    ]))
}

const STARTS: [Option<&str>; 4] = [Some("10"), Some("20"), Some("30"), Some("40")];
const ENDS: [Option<&str>; 4] = [Some("11"), Some("21"), Some("31"), Some("41")];
const NO_PARENTS: [Option<&str>; 4] = [None; 4];

#[test]
fn obs14_an_id_that_is_not_hex_of_its_length_reads_as_none() {
    let dir = temp_dir("otel-bad-ids");
    let call = genai_tool("t", "{}", "r");
    for (name, trace) in [
        ("base64", "W46/95gDgQPSabYzgT/GDA=="),
        ("short", "0af7651916cd43dd8448eb211c80319"),
        ("letters", "0af7651916cd43dd8448eb211c80319g"),
    ] {
        let request = export(&[span(trace, "00f067aa0ba902b1", 1, &call, "{}")]);
        let path = write(&dir, &format!("{name}.json"), &request);
        let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
        assert_eq!(text_at(&document, "trace_id"), name, "{trace}");
    }
    // A parent id of zeros or of the wrong length is no parent, so
    // the stall over the calls it starts stands as a root.
    for (parent, expected) in [
        ("0000000000000000", None),
        ("00f067aa0ba902", None),
        ("00F067AA0BA902AA", Some("00f067aa0ba902aa")),
    ] {
        let path = write(
            &dir,
            "parent.json",
            &loop_export(true, [Some(parent); 4], STARTS, ENDS),
        );
        let request = otel_request(&path);
        let stalls = spans_of(&request);
        assert_eq!(stalls.len(), 1, "{parent}");
        assert_eq!(
            stalls[0].get("parentSpanId").and_then(Value::as_str),
            expected,
            "{parent}"
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs14_a_time_that_is_not_an_integer_refuses_the_file() {
    let dir = temp_dir("otel-bad-times");
    let mut starts = STARTS;
    let mut ends = ENDS;
    starts[2] = Some("2.0e9");
    let float_start = write(
        &dir,
        "float_start.json",
        &loop_export(true, NO_PARENTS, starts, ENDS),
    );
    ends[1] = Some(r#""1.5""#);
    let text_end = write(
        &dir,
        "text_end.json",
        &loop_export(true, NO_PARENTS, STARTS, ends),
    );
    for path in [&float_start, &text_end] {
        let out = run(&["import", "--trace", path, "--format", "otel"]);
        assert_eq!(out.code, 2, "{path}");
        assert_eq!(out.stdout, "", "{path}");
        assert_eq!(
            out.stderr,
            format!(
                "error: log holds a span time that is not an integer in the otel format, {path}\n"
            )
        );
    }
    // A time left out or written as null reads as zero, and a JSON
    // integer reads as itself.
    let mut starts = STARTS;
    starts[0] = Some("null");
    starts[1] = None;
    starts[2] = Some("2000000000");
    let lenient = write(
        &dir,
        "lenient.json",
        &loop_export(true, NO_PARENTS, starts, ENDS),
    );
    let tools = events(&parsed(&ran(&[
        "import", "--trace", &lenient, "--format", "otel",
    ])));
    assert_eq!(tools.len(), 4);
    std::fs::remove_dir_all(&dir).ok();
}

/// Whether a request holds the trace as OBS-8 writes it, with its
/// one stall under the root and no empty id.
fn holds_the_written_trace(request: &Value) -> bool {
    let spans = spans_of(request);
    let roots = named(spans, "invoke_agent");
    let calls = named(spans, "execute_tool ");
    let stalls = named(spans, "stall ");
    let ids_well_formed = spans
        .iter()
        .all(|span| is_hex(text_at(span, "traceId"), 32) && is_hex(text_at(span, "spanId"), 16));
    roots.len() == 1
        && calls.len() == 4
        && stalls.len() == 1
        && ids_well_formed
        && stalls[0].get("parentSpanId") == roots[0].get("spanId")
}

#[test]
fn obs15_without_ids_or_times_the_stall_stands_under_a_root() {
    let dir = temp_dir("otel-unjoined");
    let no_ids = write(
        &dir,
        "no_ids.json",
        &loop_export(false, NO_PARENTS, STARTS, ENDS),
    );
    let no_times = write(
        &dir,
        "no_times.json",
        &loop_export(true, NO_PARENTS, [None; 4], ENDS),
    );
    let some_times = write(
        &dir,
        "some_times.json",
        &loop_export(
            true,
            NO_PARENTS,
            [Some("10"), None, Some("30"), Some("40")],
            ENDS,
        ),
    );
    for path in [&no_ids, &no_times] {
        assert!(holds_the_written_trace(&otel_request(path)), "{path}");
    }
    // With every id and some start time the stall joins the input's
    // trace and the request holds it alone.
    let joined = write(
        &dir,
        "joined.json",
        &loop_export(true, NO_PARENTS, STARTS, ENDS),
    );
    for path in [&joined, &some_times] {
        let request = otel_request(path);
        let spans = spans_of(&request);
        assert_eq!(spans.len(), 1, "{path}");
        assert_eq!(text_at(&spans[0], "traceId"), TRACE_A, "{path}");
        assert!(!holds_the_written_trace(&request), "{path}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs15_a_joined_stall_ends_at_the_latest_end_its_evidence_records() {
    let dir = temp_dir("otel-ends");
    for (ends, expected) in [
        // The last call records no end.
        ([Some("11"), Some("21"), Some("31"), None], "31"),
        // An earlier call ends after the last one.
        ([Some("11"), Some("45"), Some("31"), Some("41")], "45"),
        // No call of the evidence records an end.
        ([Some("11"), None, None, None], "20"),
    ] {
        let path = write(
            &dir,
            "ends.json",
            &loop_export(true, NO_PARENTS, STARTS, ends),
        );
        let request = otel_request(&path);
        let stall = &spans_of(&request)[0];
        assert_eq!(text_at(stall, "startTimeUnixNano"), "20", "{ends:?}");
        assert_eq!(text_at(stall, "endTimeUnixNano"), expected, "{ends:?}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs15_the_stall_stands_under_the_parent_of_its_first_call() {
    let dir = temp_dir("otel-parents");
    let first = "00f067aa0ba90201";
    let other = "00f067aa0ba90202";
    for (parents, expected) in [
        (
            [Some(other), Some(first), Some(other), Some(other)],
            Some(first),
        ),
        ([Some(first), None, Some(other), Some(other)], None),
    ] {
        let path = write(
            &dir,
            "parents.json",
            &loop_export(true, parents, STARTS, ENDS),
        );
        let request = otel_request(&path);
        let stall = &spans_of(&request)[0];
        assert_eq!(
            stall.get("parentSpanId").and_then(Value::as_str),
            expected,
            "{parents:?}"
        );
        // The evidence starts at the call at place 1.
        assert_eq!(text_at(&list_at(stall, "links")[0], "spanId"), loop_id(1));
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs15_a_stall_joined_to_a_written_request_takes_an_id_of_its_own() {
    let dir = temp_dir("otel-rejoin");
    let written = ran(&[
        "detect",
        "--trace",
        "examples/looping_trace.json",
        "--output",
        "otlp",
    ]);
    let path = write(&dir, "written.json", &written);
    let input_ids: Vec<String> = spans_of(&parsed(&written))
        .iter()
        .map(|span| text_at(span, "spanId").to_string())
        .collect();
    let request = otel_request(&path);
    let stalls = spans_of(&request);
    assert_eq!(stalls.len(), 1);
    let stall = &stalls[0];
    let trace = text_at(stall, "traceId");
    let first_call = text_at(&list_at(stall, "links")[0], "spanId");
    assert_eq!(
        text_at(stall, "spanId"),
        fnv_digest(&format!("{trace} stall {first_call} 0"))
    );
    assert!(!input_ids.contains(&text_at(stall, "spanId").to_string()));
    // The input already holds a stall span, under its root.
    assert_eq!(named(spans_of(&parsed(&written)), "stall ").len(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs16_a_repeated_llm_tools_key_declares_its_last_value() {
    let llm = [
        string_pair("openinference.span.kind", "LLM"),
        string_pair("llm.tools.0.tool.name", "first_tool"),
        string_pair("llm.tools.0.tool.name", "last_tool"),
    ]
    .join(",");
    let request = export(&[
        span(TRACE_A, "00f067aa0ba902b1", 1, &llm, "{}"),
        span(
            TRACE_A,
            "00f067aa0ba902b2",
            2,
            &genai_tool("t", "{}", "r"),
            "{}",
        ),
    ]);
    let dir = temp_dir("otel-llm-tools");
    let path = write(&dir, "tools.json", &request);
    let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
    let tools: Vec<&str> = list_at(&document, "tools_available")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(tools, ["last_tool"]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs16_the_genai_arguments_and_result_win() {
    let mark = string_pair("gen_ai.operation.name", "execute_tool");
    let name = string_pair("gen_ai.tool.name", "t");
    let genai = string_pair("gen_ai.tool.call.arguments", r#"{"a":1}"#);
    let function = string_pair("tool_call.function.arguments", r#"{"b":2}"#);
    let input = string_pair("input.value", r#"{"c":3}"#);
    let calls = [
        [
            mark.clone(),
            name.clone(),
            genai,
            function.clone(),
            input.clone(),
        ]
        .join(","),
        [mark.clone(), name.clone(), function, input.clone()].join(","),
        [mark.clone(), name.clone(), input].join(","),
    ];
    let spans: Vec<String> = calls
        .iter()
        .enumerate()
        .map(|(place, attributes)| {
            span(TRACE_A, &loop_id(place), place as u64 + 1, attributes, "{}")
        })
        .collect();
    let dir = temp_dir("otel-precedence");
    let path = write(&dir, "arguments.json", &export(&spans));
    let texts: Vec<String> = events(&parsed(&ran(&[
        "import", "--trace", &path, "--format", "otel",
    ])))
    .into_iter()
    .map(|(_, _, call, _)| call)
    .collect();
    assert_eq!(texts, ["t(a=1)", "t(b=2)", "t(c=3)"]);
    // Two calls whose GenAI results agree read as the same result,
    // so the second makes no progress, whatever their output.value.
    // Without the GenAI results the texts that differ make progress.
    for (with_genai, second_progress) in [(true, false), (false, true)] {
        let spans: Vec<String> = ["x1", "x2"]
            .iter()
            .enumerate()
            .map(|(place, output)| {
                let mut attributes = vec![
                    mark.clone(),
                    name.clone(),
                    string_pair("output.value", output),
                ];
                if with_genai {
                    attributes.push(string_pair("gen_ai.tool.call.result", "same"));
                }
                span(
                    TRACE_A,
                    &loop_id(place),
                    place as u64 + 1,
                    &attributes.join(","),
                    "{}",
                )
            })
            .collect();
        let path = write(&dir, "results.json", &export(&spans));
        let progress: Vec<bool> = events(&parsed(&ran(&[
            "import", "--trace", &path, "--format", "otel",
        ])))
        .into_iter()
        .map(|(_, _, _, progress)| progress)
        .collect();
        assert_eq!(progress, [true, second_progress], "{with_genai}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs17_a_time_outside_a_fixed64_refuses_the_file() {
    let dir = temp_dir("otel-range-times");
    let range_line = "log holds a span time below zero or past the largest unsigned 64 bit integer in the otel format";
    let mut negative = STARTS;
    negative[2] = Some("-30");
    let mut past = STARTS;
    past[3] = Some(r#""18446744073709551616""#);
    let mut long_end = ENDS;
    long_end[1] = Some(r#""99999999999999999999999""#);
    for (name, starts, ends) in [
        ("negative.json", negative, ENDS),
        ("past.json", past, ENDS),
        ("long_end.json", STARTS, long_end),
    ] {
        let path = write(&dir, name, &loop_export(true, NO_PARENTS, starts, ends));
        for command in ["import", "detect"] {
            let out = run(&[command, "--trace", &path, "--format", "otel"]);
            assert_eq!(out.code, 2, "{name} {command}");
            assert_eq!(out.stdout, "", "{name} {command}");
            assert_eq!(out.stderr, format!("error: {range_line}, {path}\n"));
        }
    }
    // The edges read. The largest fixed64 is a time, and negative
    // zero is zero.
    let mut edges = STARTS;
    edges[0] = Some("-0");
    edges[3] = Some(r#""18446744073709551615""#);
    let path = write(
        &dir,
        "edges.json",
        &loop_export(true, NO_PARENTS, edges, ENDS),
    );
    let tools = events(&parsed(&ran(&[
        "import", "--trace", &path, "--format", "otel",
    ])));
    assert_eq!(tools.len(), 4);
    let request = otel_request(&path);
    let stall = &spans_of(&request)[0];
    assert_eq!(text_at(stall, "startTimeUnixNano"), "20");
    assert_eq!(text_at(stall, "endTimeUnixNano"), "41");
    // Negative zero written as text reads as zero too.
    let mut text_zero = STARTS;
    text_zero[0] = Some(r#""-0""#);
    let path = write(
        &dir,
        "text_zero.json",
        &loop_export(true, NO_PARENTS, text_zero, ENDS),
    );
    let tools = events(&parsed(&ran(&[
        "import", "--trace", &path, "--format", "otel",
    ])));
    assert_eq!(tools.len(), 4);
    // A float beside a negative time reports the line of OBS-14,
    // whether the two stand in two spans or in one, in either order.
    let mut two_spans = STARTS;
    two_spans[1] = Some("-20");
    two_spans[2] = Some("2.5");
    let mut start_negative = STARTS;
    start_negative[2] = Some("-5");
    let mut end_float = ENDS;
    end_float[2] = Some("2.5");
    let mut start_float = STARTS;
    start_float[2] = Some("2.5");
    let mut end_negative = ENDS;
    end_negative[2] = Some("-5");
    for (name, starts, ends) in [
        ("two_spans.json", two_spans, ENDS),
        ("start_negative.json", start_negative, end_float),
        ("start_float.json", start_float, end_negative),
    ] {
        let path = write(&dir, name, &loop_export(true, NO_PARENTS, starts, ends));
        let out = run(&["import", "--trace", &path, "--format", "otel"]);
        assert_eq!(out.code, 2, "{name}");
        assert_eq!(
            out.stderr,
            format!(
                "error: log holds a span time that is not an integer in the otel format, {path}\n"
            ),
            "{name}"
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs17_a_span_id_that_is_not_hex_of_its_length_reads_as_none() {
    let dir = temp_dir("otel-bad-span-ids");
    for (label, ids) in [
        ("base64", ["AAAAAAAAEAA="; 4]),
        ("not hex", ["zzzzzzzzzzzzzzzz"; 4]),
        ("short hex", ["00f067aa0ba9"; 4]),
        (
            "upper case",
            [
                "00F067AA0BA902B0",
                "00F067AA0BA902B1",
                "00F067AA0BA902B2",
                "00F067AA0BA902B3",
            ],
        ),
    ] {
        let spans: Vec<String> = (0..4)
            .map(|place| {
                loose_span(
                    Some(&quoted(TRACE_A)),
                    Some(&quoted(ids[place])),
                    None,
                    STARTS[place],
                    ENDS[place],
                    &genai_tool("t", r#"{"a":1}"#, "same"),
                )
            })
            .collect();
        let path = write(&dir, "ids.json", &export(&spans));
        let request = otel_request(&path);
        if label == "upper case" {
            // A span id in upper case is an id, so the stall joins.
            let stalls = spans_of(&request);
            assert_eq!(stalls.len(), 1, "{label}");
            assert_eq!(text_at(&stalls[0], "traceId"), TRACE_A.to_lowercase());
            let links: Vec<&str> = list_at(&stalls[0], "links")
                .iter()
                .map(|link| text_at(link, "spanId"))
                .collect();
            assert_eq!(
                links,
                ["00f067aa0ba902b1", "00f067aa0ba902b2", "00f067aa0ba902b3"]
            );
        } else {
            assert!(holds_the_written_trace(&request), "{label}");
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs17_a_first_call_with_no_start_gives_a_stall_that_starts_at_zero() {
    let dir = temp_dir("otel-null-start");
    // The call before the evidence starts at 0 too, and the stable
    // sort keeps the file's order of the two, so the call with no
    // start opens the evidence.
    for start in [Some("null"), None] {
        let mut starts = STARTS;
        starts[0] = Some("0");
        starts[1] = start;
        let path = write(
            &dir,
            "null.json",
            &loop_export(true, NO_PARENTS, starts, ENDS),
        );
        let request = otel_request(&path);
        let stalls = spans_of(&request);
        assert_eq!(stalls.len(), 1, "{start:?}");
        assert_eq!(text_at(&stalls[0], "traceId"), TRACE_A, "{start:?}");
        assert_eq!(text_at(&stalls[0], "startTimeUnixNano"), "0", "{start:?}");
        assert_eq!(text_at(&stalls[0], "endTimeUnixNano"), "41", "{start:?}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn obs17_a_stall_whose_evidence_ends_before_it_starts_ends_at_its_start() {
    let dir = temp_dir("otel-early-ends");
    let path = write(
        &dir,
        "early.json",
        &loop_export(
            true,
            NO_PARENTS,
            STARTS,
            [Some("11"), Some("5"), Some("6"), Some("7")],
        ),
    );
    let request = otel_request(&path);
    let stall = &spans_of(&request)[0];
    assert_eq!(text_at(stall, "startTimeUnixNano"), "20");
    assert_eq!(text_at(stall, "endTimeUnixNano"), "20");
    std::fs::remove_dir_all(&dir).ok();
}

/// The tools an import of a file declares, where an LLM span holds
/// the named keys and one tool span follows it.
fn declared(dir: &Path, keys: &[(&str, &str)]) -> Vec<String> {
    let mut llm = vec![string_pair("openinference.span.kind", "LLM")];
    llm.extend(keys.iter().map(|(key, name)| string_pair(key, name)));
    let request = export(&[
        span(TRACE_A, "00f067aa0ba902b1", 1, &llm.join(","), "{}"),
        span(
            TRACE_A,
            "00f067aa0ba902b2",
            2,
            &genai_tool("t", "{}", "r"),
            "{}",
        ),
    ]);
    let path = write(dir, "tools.json", &request);
    let document = parsed(&ran(&["import", "--trace", &path, "--format", "otel"]));
    list_at(&document, "tools_available")
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

#[test]
fn obs17_llm_tools_stand_in_the_order_of_their_index() {
    let dir = temp_dir("otel-llm-tools-order");
    assert_eq!(
        declared(
            &dir,
            &[
                ("llm.tools.0.tool.name", "a"),
                ("llm.tools.1.tool.name", "b"),
                ("llm.tools.0.tool.name", "c"),
            ],
        ),
        ["c", "b"]
    );
    assert_eq!(
        declared(
            &dir,
            &[
                ("llm.tools.10.tool.name", "eleventh"),
                ("llm.tools.9.tool.name", "tenth"),
            ],
        ),
        ["tenth", "eleventh"]
    );
    assert_eq!(
        declared(
            &dir,
            &[
                ("llm.tools.7.tool.name", "seven"),
                ("llm.tools.05.tool.name", "five"),
            ],
        ),
        ["five", "seven"]
    );
    // Two tools at one number keep the order of the span.
    assert_eq!(
        declared(
            &dir,
            &[
                ("llm.tools.0.tool.name", "n0"),
                ("llm.tools.0.tool.json_schema", r#"{"name":"s0"}"#),
                ("llm.tools.1.tool.json_schema", r#"{"name":"s1"}"#),
                ("llm.tools.1.tool.name", "n1"),
            ],
        ),
        ["n0", "s0", "s1", "n1"]
    );
    // Control. Keys in index order keep it.
    assert_eq!(
        declared(
            &dir,
            &[
                ("llm.tools.0.tool.name", "first"),
                ("llm.tools.1.tool.name", "second"),
            ],
        ),
        ["first", "second"]
    );
    std::fs::remove_dir_all(&dir).ok();
}
