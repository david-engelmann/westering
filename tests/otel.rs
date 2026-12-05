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
    let numbers = mapped(&request, &|key, value| match (key, value) {
        ("startTimeUnixNano" | "endTimeUnixNano", Value::Str(text)) => Value::Int(text),
        (_, other) => other,
    });
    let reversed = mapped(&numbers, &|key, value| match (key, value) {
        ("spans", Value::List(mut items)) => {
            items.reverse();
            Value::List(items)
        }
        (_, other) => other,
    });
    // Every integer attribute a JSON integer, so a reader that took
    // no integer value would number the steps from 0.
    let int_numbers = mapped(&request, &|key, value| match (key, value) {
        ("intValue", Value::Str(text)) => Value::Int(text),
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
    let reversed = mapped(&request, &|key, value| match (key, value) {
        ("spans", Value::List(mut items)) => {
            items.reverse();
            Value::List(items)
        }
        (_, other) => other,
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
    // Two calls that start together keep the order the file holds.
    let tie = export(&[
        span(
            TRACE_A,
            "00f067aa0ba902b1",
            5,
            &genai_tool("second", "{}", "r"),
            "{}",
        ),
        span(
            TRACE_A,
            "00f067aa0ba902b2",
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
    let stripped = mapped(&request, &|key, value| match (key, value) {
        ("attributes", Value::List(items)) => Value::List(
            items
                .into_iter()
                .filter(|item| {
                    !item
                        .get("key")
                        .and_then(Value::as_str)
                        .is_some_and(|key| key.starts_with("westering."))
                })
                .collect(),
        ),
        (_, other) => other,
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
