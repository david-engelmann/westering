//! Polish slice, mutation pins. POL-2 to POL-6.
//!
//! Each test here holds a rule that a mutation run over the core
//! modules showed no other test could fail on. The rules are the
//! ladder's check of a pattern's type, its match of one stall to
//! another, the importer's reading of a plain string part, its
//! unwrap of an anthropic record, and the names of the progress
//! rules.

mod common;

use common::{run_cli_at_root, value};
use westering::import::{Format, ProgressRule, import_log};
use westering::ladder::{apply_rung, build_intervention, next_rung};
use westering::pyjson::Value;

const GOAL: &str = "Find the config file and report its path";

fn detection_with(pattern: &str) -> Value {
    value(&format!(
        r#"{{
        "trace_id": "trace-pins-001",
        "shape": "looping",
        "pattern": {pattern},
        "evidence_span": {{"start_step": 1, "end_step": 4}},
        "detail": "call pattern repeated with no progress"
        }}"#
    ))
}

fn detection() -> Value {
    detection_with(r#"["grep(pattern=config)", "read(path=src)"]"#)
}

/// The record with one field put in place of its value.
fn with(record: &Value, key: &str, new: Value) -> Value {
    match record {
        Value::Object(entries) => Value::Object(
            entries
                .iter()
                .map(|(name, old)| {
                    if name == key {
                        (name.clone(), new.clone())
                    } else {
                        (name.clone(), old.clone())
                    }
                })
                .collect(),
        ),
        other => panic!("not an object {other:?}"),
    }
}

/// The text of the refusal each ladder entry point gives for a
/// detection and a history.
fn refusals(detection: &Value, history: &[Value], rung: &str) -> Vec<String> {
    vec![
        next_rung(detection, history)
            .expect_err("next_rung refuses")
            .0,
        build_intervention(rung, detection, GOAL, Value::int(4), history, None)
            .expect_err("build_intervention refuses")
            .0,
        apply_rung(rung, detection, GOAL, Value::int(4), history, None)
            .expect_err("apply_rung refuses")
            .0,
    ]
}

#[test]
fn a_detection_pattern_that_is_not_a_list_of_strings_is_refused() {
    // POL-2.
    let text = "detection record field 'pattern' is not a list of strings";
    for pattern in [
        r#""grep(pattern=config)""#,
        r#"["grep(pattern=config)", 1]"#,
    ] {
        let broken = detection_with(pattern);
        assert_eq!(
            refusals(&broken, &[], "nudge"),
            vec![text; 3],
            "pattern {pattern}"
        );
    }
}

#[test]
fn a_history_pattern_that_is_not_a_list_of_strings_is_refused() {
    // POL-2.
    let text = "history record fired_by field 'pattern' is not a list of strings";
    let nudge =
        apply_rung("nudge", &detection(), GOAL, Value::int(4), &[], None).expect("nudge fires");
    let fired_by = nudge
        .get("fired_by")
        .expect("the record names its detection");
    for pattern in [
        r#""grep(pattern=config)""#,
        r#"["grep(pattern=config)", 1]"#,
    ] {
        let broken = with(
            &nudge,
            "fired_by",
            with(fired_by, "pattern", value(pattern)),
        );
        assert_eq!(
            refusals(&detection(), &[broken], "sharper_prompt"),
            vec![text; 3],
            "pattern {pattern}"
        );
    }
}

#[test]
fn only_the_same_calls_in_the_same_order_are_the_same_stall() {
    // POL-3. A nudge on record for a prefix of the detection's
    // pattern, for a pattern that extends it, for a pattern of the
    // same length with another call in it, or for its own calls in
    // another order, leaves nudge the next rung. The same nudge for
    // the detection's own pattern moves it on, so the history is
    // read at all.
    let current = detection();
    for other in [
        r#"["grep(pattern=config)"]"#,
        r#"["grep(pattern=config)", "read(path=src)", "test(target=config)"]"#,
        r#"["grep(pattern=config)", "test(target=config)"]"#,
        r#"["read(path=src)", "grep(pattern=config)"]"#,
    ] {
        let nudge = apply_rung(
            "nudge",
            &detection_with(other),
            GOAL,
            Value::int(4),
            &[],
            None,
        )
        .expect("nudge fires");
        assert_eq!(
            next_rung(&current, &[nudge]).expect("valid records"),
            Some("nudge".to_string()),
            "pattern {other}"
        );
    }
    let own = apply_rung("nudge", &current, GOAL, Value::int(4), &[], None).expect("nudge fires");
    assert_eq!(
        next_rung(&current, &[own]).expect("valid records"),
        Some("sharper_prompt".to_string())
    );
}

#[test]
fn a_plain_string_part_of_a_tool_result_is_its_own_text() {
    // POL-4. Two results that differ only in a plain string part
    // differ, and the first part's string standing alone as a
    // result is the same text, so it is no progress.
    let log = r#"[
        {"role": "user", "content": "Find the config"},
        {"role": "assistant", "content": null, "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "grep", "arguments": "{\"q\": \"a\"}"}}]},
        {"role": "tool", "tool_call_id": "c1", "content": ["one"]},
        {"role": "assistant", "content": null, "tool_calls": [{"id": "c2", "type": "function", "function": {"name": "grep", "arguments": "{\"q\": \"b\"}"}}]},
        {"role": "tool", "tool_call_id": "c2", "content": ["two"]},
        {"role": "assistant", "content": null, "tool_calls": [{"id": "c3", "type": "function", "function": {"name": "grep", "arguments": "{\"q\": \"c\"}"}}]},
        {"role": "tool", "tool_call_id": "c3", "content": "one"}
    ]"#;
    let trace =
        import_log(log, Format::Openai, ProgressRule::ToolResult, "t").expect("log imports");
    let progress: Vec<bool> = trace.events.iter().map(|event| event.progress).collect();
    assert_eq!(progress, vec![true, true, false]);
}

#[test]
fn a_plain_string_part_of_a_user_message_is_the_goal() {
    // POL-4.
    let log = r#"[
        {"role": "user", "content": ["Fix the parser"]},
        {"role": "assistant", "content": [{"type": "tool_use", "id": "1", "name": "grep", "input": {"q": "a"}}]},
        {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "1", "content": "x"}]}
    ]"#;
    let trace =
        import_log(log, Format::Anthropic, ProgressRule::ToolResult, "t").expect("log imports");
    assert_eq!(trace.goal, "Fix the parser");
}

#[test]
fn an_anthropic_record_whose_message_is_not_an_object_is_read_as_it_stands() {
    // POL-5. A message field that holds anything but an object is
    // not the record, so the record's own role and content are read.
    for message in [r#""note""#, "null", "7", r#"["note"]"#] {
        let lines = [
            format!(r#"{{"message": {message}, "role": "user", "content": "Fix the parser"}}"#),
            format!(
                r#"{{"message": {message}, "role": "assistant", "content": [{{"type": "tool_use", "id": "1", "name": "grep", "input": {{"q": "a"}}}}]}}"#
            ),
            format!(
                r#"{{"message": {message}, "role": "user", "content": [{{"type": "tool_result", "tool_use_id": "1", "content": "x"}}]}}"#
            ),
        ];
        let trace = import_log(
            &lines.join("\n"),
            Format::Anthropic,
            ProgressRule::ToolResult,
            "t",
        )
        .unwrap_or_else(|error| panic!("message {message} {error:?}"));
        assert_eq!(trace.goal, "Fix the parser", "message {message}");
        let tools: Vec<&str> = trace
            .events
            .iter()
            .map(|event| event.tool.as_str())
            .collect();
        assert_eq!(tools, vec!["grep"], "message {message}");
        // The call makes progress only when its result record is
        // read, since a call with no result makes none.
        let progress: Vec<bool> = trace.events.iter().map(|event| event.progress).collect();
        assert_eq!(progress, vec![true], "message {message}");
    }
}

#[test]
fn the_progress_rule_names_are_the_command_line_spellings() {
    // POL-6. The command line takes each name, and refuses a name
    // outside the table, so taking them is a real check.
    let rules = [
        (ProgressRule::ToolResult, "tool-result"),
        (ProgressRule::CallResult, "call-result"),
    ];
    for (rule, spelled) in rules {
        assert_eq!(rule.name(), spelled);
        let run = run_cli_at_root(&[
            "detect",
            "--trace",
            "examples/logs/openai_chat.json",
            "--format",
            "openai",
            "--progress",
            rule.name(),
        ]);
        assert_eq!(run.code, 0, "{}", run.stderr);
    }
    let unknown = run_cli_at_root(&[
        "detect",
        "--trace",
        "examples/logs/openai_chat.json",
        "--format",
        "openai",
        "--progress",
        "xyzzy",
    ]);
    assert_eq!(unknown.code, 2);
}
