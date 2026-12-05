//! Polish slice, judgment and command line mutation pins. POL-7 to
//! POL-12.
//!
//! Each test here holds a rule that a mutation run over the judgment
//! module and the command line showed no other test could fail on.
//! The rules are the request pattern item check, the choice response
//! field set, the probability labels, the fixture path rendering, the
//! trust of a kind that is not an answer, and the 8192 byte edge of a
//! failed write.

mod common;

use std::path::{Path, PathBuf};

use common::{
    closed_stdout_line, root, run_cli_at_root, run_with_a_closed_stdout, temp_dir, value, without,
};
use westering::judgment::{check_answer, trusted, validate_fixture};
use westering::pyjson::{self, Value};

const SOURCE: &str = "fixture x.json";

fn committed_pair(name: &str) -> Value {
    let text = std::fs::read_to_string(root().join("fixtures").join(name)).expect("fixture reads");
    pyjson::parse(&text).expect("fixture parses")
}

/// The record with one field set to a value, added at the end when
/// the record does not hold it.
fn with(record: &Value, key: &str, new: Value) -> Value {
    let mut record = record.clone();
    assert!(record.set(key, new), "not an object {record:?}");
    record
}

/// The text `validate_fixture` refuses a pair with.
fn refusal(pair: &Value) -> String {
    validate_fixture(pair, SOURCE)
        .expect_err("the pair is refused")
        .0
}

fn choice_pair() -> Value {
    let pair = committed_pair("recovery-loop-needs-sharper-nudge.json");
    validate_fixture(&pair, SOURCE).expect("the committed fixture validates");
    pair
}

fn response_of(pair: &Value) -> &Value {
    pair.get("response").expect("response stands")
}

#[test]
fn a_request_pattern_holding_anything_but_a_string_is_refused() {
    // POL-7. Every kind of value that is not a string, at both points.
    for name in [
        "severity-loop-needs-sharper-opening.json",
        "recovery-loop-needs-sharper-nudge.json",
    ] {
        let pair = committed_pair(name);
        validate_fixture(&pair, SOURCE).expect("the committed fixture validates");
        let request = pair.get("request").expect("request stands");
        let pattern = request
            .get("pattern")
            .and_then(Value::as_list)
            .expect("the pattern is a list");
        for item in ["1", "1.5", "null", "true", r#"["a"]"#, r#"{"a": "b"}"#] {
            let mut items = pattern.clone();
            items.push(value(item));
            let broken = with(
                &pair,
                "request",
                with(request, "pattern", Value::List(items)),
            );
            assert_eq!(
                refusal(&broken),
                "fixture x.json request field 'pattern' is not a list of strings",
                "{name} item {item}"
            );
        }
    }
}

#[test]
fn a_choice_response_carrying_another_field_is_refused() {
    // POL-8. At load, and as an answer from another source. A field
    // no kind carries, and a field a score response carries.
    let pair = choice_pair();
    let response = response_of(&pair);
    for (field, given) in [
        ("note", Value::Str("x".to_string())),
        ("score", Value::Float(0.5)),
    ] {
        let noted = with(response, field, given);
        assert_eq!(
            refusal(&with(&pair, "response", noted.clone())),
            format!(
                "fixture x.json response carries the field '{field}', which a choice response does not carry"
            )
        );
        assert_eq!(check_answer("recovery", Some(noted)), None, "field {field}");
    }
    assert_eq!(
        check_answer("recovery", Some(response.clone())),
        Some(response.clone())
    );
}

#[test]
fn probabilities_carry_the_recovery_labels_and_no_other_key() {
    // POL-9. A fourth key at zero keeps the sum at one, and a key in
    // place of a label keeps the count at three, so the cover check is
    // the first check to refuse either, and its text is the one held.
    let pair = choice_pair();
    let response = response_of(&pair);
    let probabilities = response.get("probabilities").expect("probabilities stand");
    let fourth = with(probabilities, "stalled_out", Value::Float(0.0));
    let swapped = with(
        &without(probabilities, "getting_worse"),
        "worse",
        Value::Float(0.03),
    );
    for broken in [fourth, swapped] {
        let staged = with(&pair, "response", with(response, "probabilities", broken));
        assert_eq!(
            refusal(&staged),
            "fixture x.json response probabilities do not cover exactly the recovery labels",
            "{staged:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_fixture_path_in_an_error_line_is_the_path_pathlib_joins() {
    // POL-10. A leading pair of slashes stands, three or four collapse
    // to one, and dot and empty components fold away. The directory is
    // read in its canonical form, so its own spelling holds none of
    // those.
    use westering::judgment::FixturePlayer;
    let made = temp_dir("pathlib-join");
    let dir = std::fs::canonicalize(&made).expect("the temp path resolves");
    let fixtures = dir.join("fx");
    std::fs::create_dir_all(&fixtures).expect("fixtures directory made");
    std::fs::write(fixtures.join("bad.json"), "{").expect("fixture written");
    let parent = dir.to_str().expect("the temp path is UTF-8").to_string();
    let absolute = format!("{parent}/fx");
    assert!(absolute.starts_with('/') && !absolute.starts_with("//"));
    let cases = [
        (format!("/{absolute}"), format!("/{absolute}/bad.json")),
        (format!("//{absolute}"), format!("{absolute}/bad.json")),
        (format!("///{absolute}"), format!("{absolute}/bad.json")),
        (format!("{parent}/.//fx"), format!("{absolute}/bad.json")),
    ];
    for (spelled, named) in cases {
        let error = FixturePlayer::new(Path::new(&spelled)).expect_err("the fixture is refused");
        assert_eq!(
            error.to_string(),
            format!("fixture file is not valid JSON, {named}"),
            "spelled {spelled}"
        );
    }
    std::fs::remove_dir_all(&made).ok();
}

#[test]
fn only_a_score_or_a_choice_is_trusted() {
    // POL-11. The same confidence, above the threshold, on each kind.
    for (kind, expected) in [
        ("abstention", false),
        ("verdict", false),
        ("score", true),
        ("choice", true),
    ] {
        let response = value(&format!(r#"{{"kind": "{kind}", "confidence": 0.9}}"#));
        assert_eq!(trusted(Some(&response)), expected, "kind {kind}");
    }
}

/// A trace of one call whose trace id is the given number of
/// letters long.
fn trace_with_id(dir: &Path, length: usize) -> PathBuf {
    let path = dir.join(format!("trace-{length}.json"));
    let id = "x".repeat(length);
    let text = format!(
        r#"{{"trace_id": "{id}", "goal": "g", "tools_available": ["grep"], "events": [{{"step": 1, "tool": "grep", "call": "grep(q=a)", "progress": true}}]}}"#
    );
    std::fs::write(&path, text).expect("trace written");
    path
}

fn detect_output(trace: &Path) -> String {
    let run = run_cli_at_root(&["detect", "--trace", trace.to_str().expect("UTF-8 path")]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    run.stdout
}

/// A trace whose detect document measures exactly the given number
/// of bytes, measured from the binary's own output.
fn trace_printing(dir: &Path, size: usize) -> PathBuf {
    let base = detect_output(&trace_with_id(dir, 1)).len();
    let trace = trace_with_id(dir, size - base + 1);
    assert_eq!(detect_output(&trace).len(), size);
    trace
}

#[test]
fn an_output_of_8192_bytes_into_a_closed_stdout_is_the_large_shape() {
    // POL-12. One byte under the edge is the small shape.
    let dir = temp_dir("output-edge");
    for (size, code) in [(8191, 120), (8192, 1)] {
        let trace = trace_printing(&dir, size);
        let (got, stderr) = run_with_a_closed_stdout(
            &["detect", "--trace", trace.to_str().expect("UTF-8 path")],
            b"",
        );
        assert_eq!(got, code, "size {size}");
        assert_eq!(stderr, closed_stdout_line(), "size {size}");
    }
    std::fs::remove_dir_all(&dir).ok();
}
