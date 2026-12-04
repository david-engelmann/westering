//! IMPORT-2 to IMPORT-7. The importers read synthetic logs in the
//! OpenAI and Anthropic shapes into traces, and derive progress
//! under the named rule.

mod common;

use common::temp_dir;
use westering::detect;
use westering::import::{
    Format, ProgressRule, Sniffed, call_text_of, fnv1a64, import_log, load_log, sniff_file,
};
use westering::pyjson::{self, Value};
use westering::trace::Trace;

fn openai(text: &str) -> Trace {
    import_log(text, Format::Openai, ProgressRule::ToolResult, "t").expect("log imports")
}

fn anthropic(text: &str) -> Trace {
    import_log(text, Format::Anthropic, ProgressRule::ToolResult, "t").expect("log imports")
}

/// The events of a trace as (step, tool, call, progress) rows.
fn rows(trace: &Trace) -> Vec<(String, String, String, bool)> {
    trace
        .events
        .iter()
        .map(|event| {
            (
                event.step.clone(),
                event.tool.clone(),
                event.call.clone(),
                event.progress,
            )
        })
        .collect()
}

fn progress(trace: &Trace) -> Vec<bool> {
    trace.events.iter().map(|event| event.progress).collect()
}

/// One OpenAI chat exchange, an assistant call and its tool
/// result, as two message objects.
fn chat_call(id: &str, name: &str, arguments: &str, result: &str) -> String {
    format!(
        r#"{{"role": "assistant", "content": null, "tool_calls": [{{"id": "{id}", "type": "function", "function": {{"name": "{name}", "arguments": {args}}}}}]}}, {{"role": "tool", "tool_call_id": "{id}", "content": {result}}}"#,
        args = pyjson::dumps_compact(&Value::Str(arguments.to_string())),
        result = pyjson::dumps_compact(&Value::Str(result.to_string())),
    )
}

/// One Anthropic exchange, an assistant tool_use and the user's
/// tool_result, as two message objects.
fn tool_use(id: &str, name: &str, input: &str, result: &str, error: bool) -> String {
    format!(
        r#"{{"role": "assistant", "content": [{{"type": "tool_use", "id": "{id}", "name": "{name}", "input": {input}}}]}}, {{"role": "user", "content": [{{"type": "tool_result", "tool_use_id": "{id}", "content": {result}, "is_error": {error}}}]}}"#,
        result = pyjson::dumps_compact(&Value::Str(result.to_string())),
    )
}

#[test]
fn openai_chat_messages_import_in_call_order_with_steps_from_zero() {
    let log = format!(
        r#"[{{"role": "system", "content": "be brief"}}, {{"role": "user", "content": "Find the config"}}, {}, {}]"#,
        chat_call(
            "c1",
            "grep",
            r#"{"pattern": "config", "path": "src"}"#,
            "no matches"
        ),
        chat_call("c2", "read", r#"{"path": "src/config.py"}"#, "PORT = 8080"),
    );
    let trace = openai(&log);
    assert_eq!(trace.trace_id, "t");
    assert_eq!(trace.goal, "Find the config");
    assert_eq!(trace.tools_available, vec!["grep", "read"]);
    assert_eq!(
        rows(&trace),
        vec![
            (
                "0".to_string(),
                "grep".to_string(),
                r#"grep(path="src", pattern="config")"#.to_string(),
                true
            ),
            (
                "1".to_string(),
                "read".to_string(),
                r#"read(path="src/config.py")"#.to_string(),
                true
            ),
        ]
    );
}

#[test]
fn openai_request_object_declares_the_available_tools() {
    let log = format!(
        r#"{{"model": "m", "tools": [{{"type": "function", "function": {{"name": "grep"}}}}, {{"type": "function", "function": {{"name": "edit"}}}}, {{"type": "function", "function": {{"name": "read"}}}}], "messages": [{{"role": "user", "content": [{{"type": "text", "text": "Fix it"}}]}}, {}]}}"#,
        chat_call("c1", "grep", "{}", "x"),
    );
    let trace = openai(&log);
    assert_eq!(trace.tools_available, vec!["grep", "edit", "read"]);
    assert_eq!(trace.goal, "Fix it");
    assert_eq!(trace.events[0].call, "grep()");
}

#[test]
fn openai_responses_items_and_wrapped_lines_import() {
    // JSON Lines, two lines wrapped as response_item, a custom
    // tool call, and a user message item.
    let lines = [
        r#"{"type": "session_meta", "payload": {"id": "s"}}"#,
        r#"{"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "Run the tests"}]}}"#,
        r#"{"type": "response_item", "payload": {"type": "function_call", "call_id": "a", "name": "shell", "arguments": "{\"cmd\": [\"cargo\", \"test\"]}"}}"#,
        r#"{"type": "response_item", "payload": {"type": "function_call_output", "call_id": "a", "output": "1 failed"}}"#,
        r#"{"type": "custom_tool_call", "call_id": "b", "name": "apply_patch", "input": "*** patch"}"#,
        r#"{"type": "custom_tool_call_output", "call_id": "b", "output": "done"}"#,
    ];
    let trace = openai(&lines.join("\n"));
    assert_eq!(trace.goal, "Run the tests");
    assert_eq!(
        rows(&trace),
        vec![
            (
                "0".to_string(),
                "shell".to_string(),
                r#"shell(cmd=["cargo", "test"])"#.to_string(),
                true
            ),
            (
                "1".to_string(),
                "apply_patch".to_string(),
                r#"apply_patch("*** patch")"#.to_string(),
                true
            ),
        ]
    );
}

#[test]
fn openai_arguments_that_are_not_an_object_stand_as_one_positional_value() {
    let log = format!(
        "[{}, {}]",
        chat_call("c1", "run", "not json", "ok"),
        chat_call("c2", "run", "[1, 2]", "ok")
    );
    let trace = openai(&log);
    assert_eq!(trace.events[0].call, r#"run("not json")"#);
    assert_eq!(trace.events[1].call, r#"run("[1, 2]")"#);
}

#[test]
fn anthropic_messages_import_with_the_error_mark() {
    let log = format!(
        r#"[{{"role": "user", "content": "Make the test pass"}}, {}, {}]"#,
        tool_use(
            "u1",
            "Bash",
            r#"{"command": "cargo test"}"#,
            "1 failed",
            false
        ),
        tool_use(
            "u2",
            "Edit",
            r#"{"file_path": "src/a.rs"}"#,
            "no such file",
            true
        ),
    );
    let trace = anthropic(&log);
    assert_eq!(trace.goal, "Make the test pass");
    assert_eq!(trace.tools_available, vec!["Bash", "Edit"]);
    assert_eq!(
        rows(&trace),
        vec![
            (
                "0".to_string(),
                "Bash".to_string(),
                r#"Bash(command="cargo test")"#.to_string(),
                true
            ),
            (
                "1".to_string(),
                "Edit".to_string(),
                r#"Edit(file_path="src/a.rs")"#.to_string(),
                false
            ),
        ]
    );
}

#[test]
fn anthropic_session_lines_unwrap_the_message_and_skip_a_repeated_call_id() {
    // A transcript writes one line per content block, so the same
    // assistant message can appear on two lines. Lines without a
    // message, and tool_result only user turns, give no goal.
    let lines = [
        r#"{"type": "summary", "summary": "s"}"#,
        r#"{"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "zz", "content": "stale"}]}}"#,
        r#"{"type": "user", "message": {"role": "user", "content": "List the files"}}"#,
        r#"{"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": "Listing"}, {"type": "tool_use", "id": "t1", "name": "Glob", "input": {"pattern": "*.rs"}}]}}"#,
        r#"{"type": "assistant", "message": {"role": "assistant", "content": [{"type": "tool_use", "id": "t1", "name": "Glob", "input": {"pattern": "*.rs"}}]}}"#,
        r#"{"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": [{"type": "text", "text": "a.rs"}, {"type": "image"}]}]}}"#,
    ];
    let trace = anthropic(&lines.join("\n"));
    assert_eq!(trace.goal, "List the files");
    assert_eq!(trace.events.len(), 1);
    assert_eq!(trace.events[0].call, r#"Glob(pattern="*.rs")"#);
    assert!(trace.events[0].progress);
}

#[test]
fn the_tool_result_rule_at_its_edges() {
    // grep a -> X (first result of grep), grep a -> X (repeat,
    // same result), grep a -> Y (repeat, new result), grep b -> X
    // (different call, earlier result), read -> X (first result of
    // another tool), grep c -> error Z, grep d -> no result.
    let log = format!(
        "[{}, {}, {}, {}, {}, {}, {}]",
        tool_use("1", "grep", r#"{"q": "a"}"#, "X", false),
        tool_use("2", "grep", r#"{"q": "a"}"#, "X", false),
        tool_use("3", "grep", r#"{"q": "a"}"#, "Y", false),
        tool_use("4", "grep", r#"{"q": "b"}"#, "X", false),
        tool_use("5", "read", r#"{"q": "a"}"#, "X", false),
        tool_use("6", "grep", r#"{"q": "c"}"#, "Z", true),
        r#"{"role": "assistant", "content": [{"type": "tool_use", "id": "7", "name": "grep", "input": {"q": "d"}}]}"#,
    );
    let tool = import_log(&log, Format::Anthropic, ProgressRule::ToolResult, "t").unwrap();
    assert_eq!(
        progress(&tool),
        vec![true, false, true, false, true, false, false]
    );
    let call = import_log(&log, Format::Anthropic, ProgressRule::CallResult, "t").unwrap();
    assert_eq!(
        progress(&call),
        vec![true, false, true, true, true, false, false]
    );
}

#[test]
fn an_error_result_counts_as_seen_for_the_next_call() {
    // An error is no progress, and its text is an earlier result
    // of the tool, so the same text without the mark is no
    // progress under tool-result either.
    let log = format!(
        "[{}, {}]",
        tool_use("1", "run", r#"{"n": 1}"#, "boom", true),
        tool_use("2", "run", r#"{"n": 2}"#, "boom", false),
    );
    assert_eq!(progress(&anthropic(&log)), vec![false, false]);
}

#[test]
fn call_text_sorts_names_and_shortens_long_values_with_a_digest() {
    let arguments =
        pyjson::parse(r#"{"b": 1, "a": [true, null, 1.5], "c": {"y": "é", "x": "q\"\n"}}"#)
            .unwrap();
    assert_eq!(
        call_text_of("t", &arguments),
        r#"t(a=[true, null, 1.5], b=1, c={"x": "q\"\n", "y": "é"})"#
    );
    // A value of exactly 80 characters stands whole, and one of 81
    // is shortened to 60 characters, three dots, and its length and
    // digest.
    let whole = "x".repeat(78);
    let shown = call_text_of(
        "w",
        &Value::object(vec![("v".to_string(), Value::Str(whole.clone()))]),
    );
    assert_eq!(shown, format!("w(v=\"{whole}\")"));
    let long = "y".repeat(79);
    let rendered = format!("\"{long}\"");
    let shown = call_text_of(
        "w",
        &Value::object(vec![("v".to_string(), Value::Str(long))]),
    );
    assert_eq!(
        shown,
        format!(
            "w(v={}...[81 chars {:016x}])",
            &rendered[..60],
            fnv1a64(rendered.as_bytes())
        )
    );
    // Two long values that share their first 60 characters still
    // read differently.
    let one = call_text_of("w", &Value::Str(format!("{}{}", "z".repeat(90), "1")));
    let two = call_text_of("w", &Value::Str(format!("{}{}", "z".repeat(90), "2")));
    assert_ne!(one, two);
}

#[test]
fn fnv1a64_matches_the_published_vectors() {
    assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv1a64(b"foobar"), 0x8594_4171_f739_67e8);
}

#[test]
fn a_looping_session_imports_to_a_looping_detection() {
    let mut exchanges = vec![r#"{"role": "user", "content": "Find the config"}"#.to_string()];
    for id in 0..5 {
        exchanges.push(chat_call(
            &format!("c{id}"),
            "grep",
            r#"{"pattern": "config"}"#,
            "no matches",
        ));
    }
    let trace = openai(&format!("[{}]", exchanges.join(", ")));
    let found = detect::detect(&trace);
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].get("shape"),
        Some(&Value::Str("looping".to_string()))
    );
    assert_eq!(
        pyjson::dumps_compact(found[0].get("evidence_span").unwrap()),
        r#"{"end_step": 4, "start_step": 1}"#
    );
}

#[test]
fn refusals_name_the_defect() {
    let refuse = |text: &str, format: Format| {
        import_log(text, format, ProgressRule::ToolResult, "t")
            .expect_err("the log is refused")
            .to_string()
    };
    assert_eq!(
        refuse("not json at all", Format::Openai),
        "log is not valid JSON or JSON Lines"
    );
    assert_eq!(
        refuse("{\"a\": 1}\n{\"b\": 2}\n{broken\n", Format::Openai),
        "log line 3 is not valid JSON"
    );
    assert_eq!(
        refuse(r#"[{"role": "user", "content": "hi"}]"#, Format::Openai),
        "log holds no tool calls in the openai format"
    );
    // An OpenAI log read as anthropic holds no anthropic call.
    let chat = format!("[{}]", chat_call("c", "grep", "{}", "x"));
    assert_eq!(
        refuse(&chat, Format::Anthropic),
        "log holds no tool calls in the anthropic format"
    );
}

#[test]
fn load_log_names_the_file_and_takes_the_trace_id_from_its_stem() {
    let dir = temp_dir("import-load");
    let path = dir.join("session-7.jsonl");
    std::fs::write(
        &path,
        format!(
            "{}\n",
            chat_call("c", "grep", "{}", "x").replace("}, {", "}\n{")
        ),
    )
    .unwrap();
    let trace = load_log(&path, Format::Openai, ProgressRule::ToolResult).expect("log loads");
    assert_eq!(trace.trace_id, "session-7");
    let missing = dir.join("nope.json");
    assert_eq!(
        load_log(&missing, Format::Openai, ProgressRule::ToolResult)
            .expect_err("missing file")
            .to_string(),
        format!("log file cannot be read, {}", missing.display())
    );
    let empty = dir.join("empty.json");
    std::fs::write(&empty, "[]").unwrap();
    assert_eq!(
        load_log(&empty, Format::Anthropic, ProgressRule::ToolResult)
            .expect_err("no calls")
            .to_string(),
        format!(
            "log holds no tool calls in the anthropic format, {}",
            empty.display()
        )
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn auto_sniffs_trace_then_anthropic_then_openai() {
    let dir = temp_dir("import-sniff");
    let write = |name: &str, text: &str| {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path
    };
    let trace = write(
        "a.json",
        r#"{"trace_id": "x", "goal": "", "tools_available": [], "events": []}"#,
    );
    assert_eq!(sniff_file(&trace).unwrap(), Some(Sniffed::Trace));
    // A malformed native trace still sniffs as a trace, so its
    // refusal is the trace reader's own.
    let bad_trace = write("b.json", r#"{"trace_id": 7, "events": "no"}"#);
    assert_eq!(sniff_file(&bad_trace).unwrap(), Some(Sniffed::Trace));
    let claude = write(
        "c.jsonl",
        &format!(
            "{}\n",
            tool_use("u", "Read", "{}", "r", false).replace("}, {\"role\"", "}\n{\"role\"")
        ),
    );
    assert_eq!(
        sniff_file(&claude).unwrap(),
        Some(Sniffed::Log(Format::Anthropic))
    );
    let chat = write(
        "d.json",
        &format!("[{}]", chat_call("c", "grep", "{}", "x")),
    );
    assert_eq!(
        sniff_file(&chat).unwrap(),
        Some(Sniffed::Log(Format::Openai))
    );
    let codex = write(
        "e.jsonl",
        r#"{"type": "response_item", "payload": {"type": "function_call_output", "call_id": "a", "output": "x"}}"#,
    );
    assert_eq!(
        sniff_file(&codex).unwrap(),
        Some(Sniffed::Log(Format::Openai))
    );
    let neither = write("f.json", r#"[{"role": "user", "content": "hi"}]"#);
    assert_eq!(sniff_file(&neither).unwrap(), None);
    let broken = write("g.json", "{");
    assert_eq!(
        sniff_file(&broken).expect_err("not json").to_string(),
        format!(
            "log file is not valid JSON or JSON Lines, {}",
            broken.display()
        )
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn import_is_deterministic() {
    let log = format!(
        "[{}, {}, {}]",
        tool_use("1", "a", r#"{"z": 1, "y": 2}"#, "r", false),
        tool_use("2", "b", r#"{"q": [3, 2, 1]}"#, "r", false),
        tool_use("3", "a", r#"{"y": 2, "z": 1}"#, "r", false),
    );
    let first = rows(&anthropic(&log));
    let second = rows(&anthropic(&log));
    assert_eq!(first, second);
    // Argument order in the log does not change the call text.
    assert_eq!(first[0].2, first[2].2);
}
