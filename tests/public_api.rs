//! Launch slice, library API. API-2, API-3, and API-7.
//!
//! Every pin here reads the crate through its documented public
//! surface alone, the crate root and the json facade, and never
//! the internal JSON module or the shared test helpers. A name this
//! file imports that leaves the public surface fails the build of
//! this test.

use std::path::PathBuf;

use westering::json::{self, ParseError, Value};
use westering::{
    CONFIDENCE_THRESHOLD, Event, FixtureLoadError, FixturePlayer, JudgmentError, JudgmentSource,
    LadderError, LoadTraceError, RunSessionError, Scenario, Trace, TraceError, apply_rung,
    build_intervention, check_answer, detect, detect_from, load_trace, next_rung, run_session,
    scenario_names, scenarios, trusted, validate_fixture,
};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_text(relative: &str) -> String {
    std::fs::read_to_string(root().join(relative)).expect("committed file reads")
}

/// The detect command's payload for a trace, built from the public
/// surface the way the binary builds it.
fn detect_payload(trace: &Trace) -> Value {
    Value::object(vec![
        ("trace_id".to_string(), Value::Str(trace.trace_id.clone())),
        ("detections".to_string(), Value::List(detect(trace))),
    ])
}

/// API-2. The pretty printer prints the committed detection
/// documents byte for byte, the bytes the detect command prints,
/// for every committed example trace.
#[test]
fn api2_pretty_printer_prints_the_committed_detection_documents() {
    for shape in ["looping", "fixation", "bring_your_own"] {
        let trace = load_trace(&root().join(format!("examples/{shape}_trace.json")))
            .expect("example trace loads");
        let printed = json::to_pretty_string(&detect_payload(&trace)) + "\n";
        let committed = read_text(&format!("examples/{shape}_detections.json"));
        assert_eq!(printed, committed, "the {shape} example drifted");
    }
}

/// API-2 and API-7. Every scenario the public surface names runs,
/// and its record prints byte for byte as the committed record the
/// intervene command printed.
#[test]
fn api2_every_scenario_record_prints_as_committed() {
    let names = scenario_names();
    assert_eq!(names.len(), 6);
    let mut listed: Vec<&str> = scenarios()
        .iter()
        .map(|item: &Scenario| item.name)
        .collect();
    listed.sort();
    assert_eq!(listed, names);
    for name in names {
        let record = run_session(name, None).expect("scenario runs");
        let printed = json::to_pretty_string(&record) + "\n";
        let committed = read_text(&format!("examples/scenarios/{name}.json"));
        assert_eq!(printed, committed, "scenario {name} drifted");
    }
}

/// API-2. The compact printer prints one line with sorted keys and
/// a space after every comma and colon, the text Display prints,
/// and the pretty printer indents two spaces per level with no
/// trailing newline and prints an empty container on one line.
#[test]
fn api2_printers_print_the_documented_forms() {
    let value = json::parse(r#"{"b": 1, "a": [true, null, 2.5, "\u00e9"], "c": {}, "d": []}"#)
        .expect("document parses");
    let compact = r#"{"a": [true, null, 2.5, "\u00e9"], "b": 1, "c": {}, "d": []}"#;
    assert_eq!(json::to_compact_string(&value), compact);
    assert_eq!(value.to_string(), compact);
    assert_eq!(
        json::to_pretty_string(&value),
        "{\n  \"a\": [\n    true,\n    null,\n    2.5,\n    \"\\u00e9\"\n  ],\n  \"b\": 1,\n  \"c\": {},\n  \"d\": []\n}"
    );
    let floats = json::parse("[1e16, 1e15, 0.0001, 0.00001, NaN, -Infinity]").expect("parses");
    assert_eq!(
        json::to_compact_string(&floats),
        "[1e+16, 1000000000000000.0, 0.0001, 1e-05, NaN, -Infinity]"
    );
}

/// API-13. The compact printer writes the escapes its doc states.
/// A quote and a backslash take a backslash, the five named control
/// characters print as two character escapes, and every other
/// character outside printable ASCII prints in lowercase hex, with a
/// surrogate pair beyond the basic plane.
#[test]
fn api13_compact_printer_writes_the_escapes_its_doc_states() {
    let value =
        Value::Str("a\"b\\c\nd\re\tf\u{8}g\u{c}h\u{1}i\u{7f}j\u{e9}k\u{1F600}~".to_string());
    assert_eq!(
        json::to_compact_string(&value),
        r#""a\"b\\c\nd\re\tf\bg\fh\u0001i\u007fj\u00e9k\ud83d\ude00~""#
    );
    assert_eq!(
        json::to_pretty_string(&value),
        json::to_compact_string(&value)
    );
}

/// API-2. The reader keeps integers exact, keeps a repeated key at
/// its first position with its last value, and refuses a text that
/// is not one document with the syntax error.
#[test]
fn api2_reader_reads_the_documented_forms() {
    let value = json::parse(r#"{"k": 1, "n": 123456789012345678901234567890, "k": 2}"#)
        .expect("document parses");
    assert_eq!(
        value,
        Value::Object(vec![
            ("k".to_string(), Value::Int("2".to_string())),
            (
                "n".to_string(),
                Value::Int("123456789012345678901234567890".to_string())
            ),
        ])
    );
    assert_eq!(json::parse("-0").expect("parses"), Value::int(0));
    for text in ["", "[1,]", "{\"a\" 1}", "01", "[1] [2]", "nul"] {
        assert!(
            matches!(json::parse(text), Err(ParseError::Syntax)),
            "{text:?} is refused as syntax"
        );
    }
}

/// API-2. The reader's nesting ceiling stands at 9994 containers,
/// one past it is refused as too deep, on a stack the size the
/// binary runs on.
#[test]
fn api2_reader_ceiling_is_9994_containers() {
    std::thread::Builder::new()
        .stack_size(512 * 1024 * 1024)
        .spawn(|| {
            let nested = |depth: usize| "[".repeat(depth) + &"]".repeat(depth);
            assert!(json::parse(&nested(9994)).is_ok());
            assert!(matches!(
                json::parse(&nested(9995)),
                Err(ParseError::TooDeep)
            ));
        })
        .expect("thread spawns")
        .join()
        .expect("the ceiling work completes");
}

/// A trace document over the standard tools as text.
fn trace_text(events: &[(i64, &str, &str, bool)]) -> String {
    let events: Vec<Value> = events
        .iter()
        .map(|(step, tool, call, progress)| Event::at(*step, tool, call, *progress).to_value())
        .collect();
    let document = Value::object(vec![
        ("trace_id".to_string(), Value::Str("api-trace".to_string())),
        (
            "goal".to_string(),
            Value::Str("Find the config".to_string()),
        ),
        (
            "tools_available".to_string(),
            Value::List(
                ["grep", "read", "edit", "test", "finish"]
                    .iter()
                    .map(|tool| Value::Str(tool.to_string()))
                    .collect(),
            ),
        ),
        ("events".to_string(), Value::List(events)),
    ]);
    json::to_compact_string(&document)
}

fn span_of(detection: &Value) -> (Value, Value) {
    let span = detection.get("evidence_span").expect("span stands");
    (
        span.get("start_step").cloned().expect("start stands"),
        span.get("end_step").cloned().expect("end stands"),
    )
}

/// API-3. detect reads the events at step zero and after, as the
/// detect command does, and detect_from reads from the step it is
/// handed. A loop at steps -3 to -1 is invisible to detect, caught
/// by detect_from from -3, and missed again from -2, where only two
/// of the repeated calls stand in the view.
#[test]
fn api3_detect_reads_from_step_zero_and_detect_from_takes_its_step() {
    let call = "grep(pattern=config, path=src)";
    let text = trace_text(&[
        (-3, "grep", call, false),
        (-2, "grep", call, false),
        (-1, "grep", call, false),
        (0, "read", "read(path=src/config.py)", true),
    ]);
    let trace = Trace::from_dict(&json::parse(&text).expect("parses")).expect("trace is valid");
    assert!(detect(&trace).is_empty());
    assert!(detect_from(&trace, 0).is_empty());
    let found = detect_from(&trace, -3);
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].get("shape"),
        Some(&Value::Str("looping".to_string()))
    );
    assert_eq!(span_of(&found[0]), (Value::int(-3), Value::int(-1)));
    assert!(detect_from(&trace, -2).is_empty());
    for shape in ["looping", "fixation", "bring_your_own"] {
        let example = load_trace(&root().join(format!("examples/{shape}_trace.json")))
            .expect("example trace loads");
        assert_eq!(detect(&example), detect_from(&example, 0));
        assert!(!detect(&example).is_empty());
    }
}

/// API-3. A trace built by hand from public fields runs through the
/// detectors like a loaded one.
#[test]
fn api3_a_hand_built_trace_detects() {
    let call = "grep(pattern=config, path=src)";
    let trace = Trace {
        trace_id: "hand-built".to_string(),
        goal: "Find the config".to_string(),
        tools_available: vec!["grep".to_string(), "read".to_string()],
        events: (1..=3)
            .map(|step| Event::at(step, "grep", call, false))
            .collect(),
    };
    let found = detect(&trace);
    assert_eq!(found.len(), 1);
    assert_eq!(span_of(&found[0]), (Value::int(1), Value::int(3)));
}

/// API-7. A refused trace surfaces through the documented error
/// types with the documented refusal text.
#[test]
fn api7_trace_refusals_surface_through_the_public_error_types() {
    let missing = root().join("examples/no_such_trace.json");
    match load_trace(&missing) {
        Err(LoadTraceError::Trace(TraceError(message))) => {
            assert!(
                message.starts_with("trace file cannot be read, "),
                "{message}"
            );
        }
        other => panic!("expected a read refusal, got {other:?}"),
    }
    let refusal = Trace::from_dict(&json::parse("[]").expect("parses")).expect_err("refused");
    assert_eq!(refusal.to_string(), "trace is not an object");
    let unknown = run_session("no-such-scenario", None).expect_err("refused");
    assert!(
        matches!(unknown, RunSessionError::UnknownScenario(ref name) if name == "no-such-scenario")
    );
}

/// API-7. The ladder entry points at the root fire nudge first,
/// refuse a sharper prompt with no nudge on record, and agree with
/// each other on the record they build.
#[test]
fn api7_ladder_entry_points_hold_the_order() {
    let trace = load_trace(&root().join("examples/looping_trace.json")).expect("loads");
    let detection = detect(&trace).remove(0);
    assert_eq!(
        next_rung(&detection, &[]).expect("valid records"),
        Some("nudge".to_string())
    );
    let refused: LadderError = build_intervention(
        "sharper_prompt",
        &detection,
        &trace.goal,
        Value::int(4),
        &[],
        None,
    )
    .expect_err("sharper prompt waits for nudge");
    assert_eq!(
        refused.to_string(),
        "sharper_prompt cannot fire before nudge for the same stall"
    );
    let built = build_intervention("nudge", &detection, &trace.goal, Value::int(4), &[], None)
        .expect("nudge fires");
    let applied = apply_rung("nudge", &detection, &trace.goal, Value::int(4), &[], None)
        .expect("nudge fires");
    assert_eq!(built, applied);
    assert_eq!(built.get("rung"), Some(&Value::Str("nudge".to_string())));
    assert_eq!(
        next_rung(&detection, &[built]).expect("valid records"),
        Some("sharper_prompt".to_string())
    );
}

/// API-7. The judgment surface at the root loads the committed
/// fixtures and changes only what the records carry. The nudge
/// scenario's recovery fixture answers recovering at a trusted
/// confidence, so the intervention record carries that choice with
/// the fixtures and carries no recovery field without them.
#[test]
fn api7_judgment_surface_plays_back_the_committed_fixtures() {
    let fixtures = root().join("fixtures");
    let player = FixturePlayer::new(&fixtures).expect("fixtures load");
    let source: &dyn JudgmentSource = &player;
    let with = run_session("loop-clears-on-nudge", Some(source)).expect("runs");
    let without = run_session("loop-clears-on-nudge", None).expect("runs");
    let first = |record: &Value| {
        record
            .get("interventions")
            .and_then(Value::as_list)
            .and_then(|items| items.first())
            .cloned()
            .expect("one intervention")
    };
    assert_eq!(
        first(&with).get("recovery"),
        Some(&Value::Str("recovering".to_string()))
    );
    assert_eq!(first(&without).get("recovery"), None);
    let pair = json::parse(&read_text("fixtures/recovery-loop-clears-on-nudge.json"))
        .expect("fixture parses");
    let checked = validate_fixture(&pair, "fixture recovery").expect("fixture is valid");
    let response = checked.get("response").cloned();
    let answer = check_answer("recovery", response);
    assert!(trusted(answer.as_ref()));
    assert_eq!(CONFIDENCE_THRESHOLD, 0.6);
    let missing = root().join("fixtures-that-do-not-exist");
    match FixturePlayer::new(&missing) {
        Err(FixtureLoadError::Judgment(JudgmentError(message))) => {
            assert!(
                message.starts_with("fixtures directory cannot be read, "),
                "{message}"
            );
        }
        other => panic!("expected a directory refusal, got {other:?}"),
    }
}
