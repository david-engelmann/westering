//! IMPORT-2 to IMPORT-7, and the review amendment IMPORT-10 to
//! IMPORT-12. The importers read synthetic logs in the OpenAI and
//! Anthropic shapes into traces, and derive progress under the named
//! rule.

mod common;

use std::path::Path;

use common::{run_cli, temp_dir};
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
fn a_name_that_is_not_plain_stands_as_its_json_text() {
    // IMPORT-13. Two different argument objects whose bare names
    // would read the same read differently, a plain name with a
    // hyphen or a full stop stands bare, and the empty name and a
    // name with a space or a quote stand as JSON text.
    let two = pyjson::parse(r#"{"a": 1, "b": 2}"#).unwrap();
    let one = pyjson::parse(r#"{"a=1, b": 2}"#).unwrap();
    assert_eq!(call_text_of("t", &two), "t(a=1, b=2)");
    assert_eq!(call_text_of("t", &one), r#"t("a=1, b"=2)"#);
    assert_ne!(call_text_of("t", &two), call_text_of("t", &one));
    let plain = pyjson::parse(r#"{"file-path": 1, "v1.x_y": 2, "Z9": 3}"#).unwrap();
    assert_eq!(call_text_of("t", &plain), "t(Z9=3, file-path=1, v1.x_y=2)");
    let quoted = pyjson::parse(r#"{"": 1, "a b": 2, "q\"": 3, "\u00e9": 4}"#).unwrap();
    assert_eq!(
        call_text_of("t", &quoted),
        "t(\"\"=1, \"a b\"=2, \"q\\\"\"=3, \"\u{e9}\"=4)"
    );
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
    // IMPORT-11 altered this expectation. A Codex line holding only a
    // call's output carries no call the openai reader can import, so
    // auto now names no format for it, where it named openai and the
    // reader then refused it.
    let codex = write(
        "e.jsonl",
        r#"{"type": "response_item", "payload": {"type": "function_call_output", "call_id": "a", "output": "x"}}"#,
    );
    assert_eq!(sniff_file(&codex).unwrap(), None);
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

/// The calls of a trace, in order.
fn calls(trace: &Trace) -> Vec<String> {
    trace
        .events
        .iter()
        .map(|event| event.call.clone())
        .collect()
}

/// The two message objects of an exchange, one on each line, for a
/// JSON Lines log.
fn lines_of(exchange: &str) -> String {
    format!("{}\n", exchange.replace("}, {\"role\"", "}\n{\"role\""))
}

/// Write a file into the directory and answer its path.
fn write_in(dir: &Path, name: &str, text: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).expect("scratch log written");
    path
}

/// IMPORT-10. A call id that is the empty string is no id. Five calls
/// under the empty id read as five events in each shape that carries
/// an id, and a result under the empty id matches none of them, so
/// none makes progress where the same log under real ids makes
/// progress on every call.
#[test]
fn an_empty_call_id_merges_no_call_and_matches_no_result() {
    let chat = |id: &dyn Fn(usize) -> String| {
        let exchanges: Vec<String> = (0..5)
            .map(|n| {
                chat_call(
                    &id(n),
                    "grep",
                    &format!(r#"{{"q": {n}}}"#),
                    &format!("r{n}"),
                )
            })
            .collect();
        openai(&format!("[{}]", exchanges.join(", ")))
    };
    let expected = |made: bool| -> Vec<(String, String, String, bool)> {
        (0..5)
            .map(|n| {
                (
                    n.to_string(),
                    "grep".to_string(),
                    format!("grep(q={n})"),
                    made,
                )
            })
            .collect()
    };
    assert_eq!(rows(&chat(&|_| String::new())), expected(false));
    assert_eq!(rows(&chat(&|n| format!("c{n}"))), expected(true));
    // IMPORT-14. Only the empty string is no id, so five calls under
    // the id of one space merge into the first, which matches the
    // first result recorded under that id and makes progress.
    assert_eq!(
        rows(&chat(&|_| " ".to_string())),
        vec![(
            "0".to_string(),
            "grep".to_string(),
            "grep(q=0)".to_string(),
            true
        )]
    );
    let blocks: Vec<String> = (0..5)
        .map(|n| {
            tool_use(
                "",
                "grep",
                &format!(r#"{{"q": {n}}}"#),
                &format!("r{n}"),
                false,
            )
        })
        .collect();
    assert_eq!(
        rows(&anthropic(&format!("[{}]", blocks.join(", ")))),
        expected(false)
    );
    let items: Vec<String> = (0..5)
        .flat_map(|n| {
            [
                format!(
                    r#"{{"type": "function_call", "call_id": "", "name": "grep", "arguments": "{{\"q\": {n}}}"}}"#
                ),
                format!(r#"{{"type": "function_call_output", "call_id": "", "output": "r{n}"}}"#),
            ]
        })
        .collect();
    assert_eq!(rows(&openai(&items.join("\n"))), expected(false));
}

/// IMPORT-10. A float that is not finite shows in a call text as the
/// json printer writes it, NaN, Infinity or -Infinity, whether the
/// log writes the literal or a number past the float range, and in a
/// named and a positional argument alike.
#[test]
fn a_non_finite_float_reads_as_the_json_printer_writes_it() {
    let log = r#"[{"role": "assistant", "content": [{"type": "tool_use", "id": "u1", "name": "t", "input": {"n": NaN, "p": Infinity, "m": -Infinity, "big": 1e400, "small": -1e400}}, {"type": "tool_use", "id": "u2", "name": "t", "input": NaN}, {"type": "tool_use", "id": "u3", "name": "t", "input": [Infinity, -1E400]}]}]"#;
    assert_eq!(
        calls(&anthropic(log)),
        vec![
            "t(big=Infinity, m=-Infinity, n=NaN, p=Infinity, small=-Infinity)",
            "t(NaN)",
            "t([Infinity, -Infinity])",
        ]
    );
    let chat = format!(
        "[{}]",
        chat_call("c1", "t", r#"{"n": NaN, "m": -1e400, "p": 1e400}"#, "x")
    );
    assert_eq!(
        calls(&openai(&chat)),
        vec!["t(m=-Infinity, n=NaN, p=Infinity)"]
    );
    // The same three texts the json printer writes for those values.
    for (number, text) in [
        (f64::NAN, "NaN"),
        (f64::INFINITY, "Infinity"),
        (f64::NEG_INFINITY, "-Infinity"),
    ] {
        assert_eq!(pyjson::dumps_compact(&Value::Float(number)), text);
    }
}

/// IMPORT-11. A stray tool_result block in an otherwise OpenAI Chat
/// log carries no call the anthropic reader can import, so auto reads
/// the file as openai and the binary imports it under auto exactly as
/// under openai.
#[test]
fn a_stray_tool_result_block_leaves_an_openai_log_openai() {
    let dir = temp_dir("import-stray");
    let log = format!(
        r#"[{{"role": "user", "content": "Find the config"}}, {}, {{"role": "user", "content": [{{"type": "tool_result", "tool_use_id": "zz", "content": "stray"}}]}}, {}]"#,
        chat_call("c1", "grep", r#"{"q": "a"}"#, "none"),
        chat_call("c2", "read", r#"{"p": "b"}"#, "text"),
    );
    let path = write_in(&dir, "stray.json", &log);
    assert_eq!(
        sniff_file(&path).unwrap(),
        Some(Sniffed::Log(Format::Openai))
    );
    let trace = load_log(&path, Format::Openai, ProgressRule::ToolResult).expect("log loads");
    assert_eq!(calls(&trace), vec![r#"grep(q="a")"#, r#"read(p="b")"#]);
    let auto = run_cli(
        &["import", "--trace", "stray.json", "--format", "auto"],
        &dir,
    );
    let named = run_cli(
        &["import", "--trace", "stray.json", "--format", "openai"],
        &dir,
    );
    assert_eq!((auto.code, auto.stderr.as_str()), (0, ""));
    assert_eq!(named.code, 0);
    assert_eq!(auto.stdout, named.stdout);
    std::fs::remove_dir_all(&dir).ok();
}

/// IMPORT-11. A result with no call names no format, so auto refuses
/// a Chat log holding only a tool message and an Anthropic log holding
/// only a tool_result block, where a record shape test named a format
/// whose reader then found no call.
#[test]
fn a_result_with_no_call_names_no_format() {
    let dir = temp_dir("import-result-only");
    let tool_message = write_in(
        &dir,
        "tool.json",
        r#"[{"role": "user", "content": "hi"}, {"role": "tool", "tool_call_id": "c1", "content": "x"}]"#,
    );
    assert_eq!(sniff_file(&tool_message).unwrap(), None);
    let result_block = write_in(
        &dir,
        "result.json",
        r#"[{"role": "user", "content": [{"type": "tool_result", "tool_use_id": "u1", "content": "x"}]}]"#,
    );
    assert_eq!(sniff_file(&result_block).unwrap(), None);
    std::fs::remove_dir_all(&dir).ok();
}

/// IMPORT-11 and IMPORT-12. The anthropic reader reads messages alone,
/// so Anthropic messages held under input or output import no call,
/// auto names no format for them, and the binary refuses the file as
/// in no format auto reads. The same messages under messages import.
#[test]
fn anthropic_messages_under_input_or_output_are_in_no_format_auto_reads() {
    let dir = temp_dir("import-anthropic-keys");
    let exchange = tool_use("u1", "Read", r#"{"p": "a"}"#, "text", false);
    for key in ["input", "output"] {
        let log = format!(r#"{{"{key}": [{{"role": "user", "content": "Read it"}}, {exchange}]}}"#);
        assert_eq!(
            import_log(&log, Format::Anthropic, ProgressRule::ToolResult, "t")
                .expect_err("no anthropic call")
                .to_string(),
            "log holds no tool calls in the anthropic format",
            "{key}"
        );
        let name = format!("{key}.json");
        let path = write_in(&dir, &name, &log);
        assert_eq!(sniff_file(&path).unwrap(), None, "{key}");
        let refused = run_cli(&["detect", "--trace", &name, "--format", "auto"], &dir);
        assert_eq!(refused.code, 2, "{key}");
        assert_eq!(refused.stdout, "");
        assert_eq!(
            refused.stderr,
            format!("error: log file is in no format auto reads, {name}\n")
        );
    }
    let held = format!(r#"{{"messages": [{{"role": "user", "content": "Read it"}}, {exchange}]}}"#);
    assert_eq!(calls(&anthropic(&held)), vec![r#"Read(p="a")"#]);
    let path = write_in(&dir, "messages.json", &held);
    assert_eq!(
        sniff_file(&path).unwrap(),
        Some(Sniffed::Log(Format::Anthropic))
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// IMPORT-11. A file that carries both an anthropic tool_use and
/// tool_result pair and an openai tool call reads as anthropic under
/// auto, the anthropic reader being asked first, and the binary
/// imports it under auto exactly as under anthropic.
#[test]
fn a_file_with_both_shapes_reads_as_anthropic() {
    let dir = temp_dir("import-both");
    let log = format!(
        "[{}, {}]",
        chat_call("c1", "grep", r#"{"q": "a"}"#, "x"),
        tool_use("u1", "Read", r#"{"p": "b"}"#, "r", false)
    );
    let path = write_in(&dir, "both.json", &log);
    assert_eq!(
        sniff_file(&path).unwrap(),
        Some(Sniffed::Log(Format::Anthropic))
    );
    let import = |format: &str| {
        run_cli(
            &["import", "--trace", "both.json", "--format", format],
            &dir,
        )
    };
    let auto = import("auto");
    let as_anthropic = import("anthropic");
    let as_openai = import("openai");
    assert_eq!((auto.code, as_anthropic.code, as_openai.code), (0, 0, 0));
    assert_eq!(auto.stdout, as_anthropic.stdout);
    assert_ne!(auto.stdout, as_openai.stdout);
    std::fs::remove_dir_all(&dir).ok();
}

/// IMPORT-12, the limit of IMPORT-3. The 80 character limit counts
/// characters and not bytes. A value of 80 characters in 158 bytes
/// stands whole, and one of 81 characters shows its length in
/// characters.
#[test]
fn the_value_limit_counts_characters_not_bytes() {
    let whole = "é".repeat(78);
    let shown = call_text_of(
        "w",
        &Value::object(vec![("v".to_string(), Value::Str(whole.clone()))]),
    );
    assert_eq!(shown, format!("w(v=\"{whole}\")"));
    let long = "é".repeat(79);
    let rendered = format!("\"{long}\"");
    let prefix: String = rendered.chars().take(60).collect();
    let shown = call_text_of(
        "w",
        &Value::object(vec![("v".to_string(), Value::Str(long))]),
    );
    assert_eq!(
        shown,
        format!(
            "w(v={prefix}...[81 chars {:016x}])",
            fnv1a64(rendered.as_bytes())
        )
    );
}

/// IMPORT-12, the tools of IMPORT-5. A Responses request declares its
/// tools by name at the top of each entry and holds its items under
/// input and output, and an Anthropic request declares its tools by
/// name, so each trace lists the declared tools, the unused ones
/// among them.
#[test]
fn request_objects_declare_their_tools_in_each_shape() {
    let responses = r#"{"model": "m", "tools": [{"type": "function", "name": "grep"}, {"type": "function", "name": "read"}, {"type": "custom", "name": "apply_patch"}], "input": [{"type": "message", "role": "user", "content": [{"type": "input_text", "text": "Find it"}]}, {"type": "function_call", "call_id": "a", "name": "grep", "arguments": "{\"q\": \"x\"}"}, {"type": "function_call_output", "call_id": "a", "output": "none"}], "output": [{"type": "function_call", "call_id": "b", "name": "read", "arguments": "{}"}]}"#;
    let trace = openai(responses);
    assert_eq!(trace.tools_available, vec!["grep", "read", "apply_patch"]);
    assert_eq!(trace.goal, "Find it");
    assert_eq!(
        rows(&trace),
        vec![
            (
                "0".to_string(),
                "grep".to_string(),
                r#"grep(q="x")"#.to_string(),
                true
            ),
            (
                "1".to_string(),
                "read".to_string(),
                "read()".to_string(),
                false
            ),
        ]
    );
    let request = format!(
        r#"{{"model": "m", "tools": [{{"name": "Glob", "description": "d", "input_schema": {{"type": "object"}}}}, {{"name": "Bash", "input_schema": {{"type": "object"}}}}], "messages": [{{"role": "user", "content": "Run it"}}, {}]}}"#,
        tool_use("u1", "Bash", r#"{"command": "ls"}"#, "a.rs", false)
    );
    let trace = anthropic(&request);
    assert_eq!(trace.tools_available, vec!["Glob", "Bash"]);
    assert_eq!(calls(&trace), vec![r#"Bash(command="ls")"#]);
}

/// IMPORT-12, the native trace of IMPORT-7. Only a file whose one
/// document is an object holding both trace_id and events is the
/// native trace. An object holding trace_id without events, one
/// holding events without trace_id, and a JSON Lines file whose first
/// line holds both read as the log they carry.
#[test]
fn only_one_document_holding_trace_id_and_events_is_a_native_trace() {
    let dir = temp_dir("import-native");
    let chat = chat_call("c1", "grep", "{}", "x");
    let cases = [
        (
            "id-only.json",
            format!(r#"{{"trace_id": "x", "messages": [{chat}]}}"#),
        ),
        (
            "events-only.json",
            format!(r#"{{"events": [], "messages": [{chat}]}}"#),
        ),
        (
            "two-lines.jsonl",
            format!(
                "{}\n{}",
                r#"{"trace_id": "x", "goal": "", "tools_available": [], "events": []}"#,
                lines_of(&chat)
            ),
        ),
    ];
    for (name, text) in &cases {
        let path = write_in(&dir, name, text);
        assert_eq!(
            sniff_file(&path).unwrap(),
            Some(Sniffed::Log(Format::Openai)),
            "{name}"
        );
    }
    let both = write_in(
        &dir,
        "both.json",
        &format!(r#"{{"trace_id": "x", "events": [], "messages": [{chat}]}}"#),
    );
    assert_eq!(sniff_file(&both).unwrap(), Some(Sniffed::Trace));
    std::fs::remove_dir_all(&dir).ok();
}

/// IMPORT-12, the goal of IMPORT-5. A user message of only spaces,
/// tabs and newlines carries no words of its own, so the goal is the
/// first later message that does, as written and not trimmed, and the
/// empty text when no message does.
#[test]
fn a_goal_of_only_whitespace_is_no_goal() {
    let exchange = chat_call("c1", "grep", "{}", "x");
    let log = format!(
        r#"[{{"role": "user", "content": "   "}}, {{"role": "user", "content": [{{"type": "text", "text": " \t\n "}}]}}, {exchange}, {{"role": "user", "content": "  Find the config "}}]"#
    );
    assert_eq!(openai(&log).goal, "  Find the config ");
    let blank = format!(r#"[{{"role": "user", "content": "   "}}, {exchange}]"#);
    assert_eq!(openai(&blank).goal, "");
    let anthropic_log = format!(
        r#"[{{"role": "user", "content": "  "}}, {}, {{"role": "user", "content": "Read it"}}]"#,
        tool_use("u1", "Read", "{}", "r", false)
    );
    assert_eq!(anthropic(&anthropic_log).goal, "Read it");
}

/// IMPORT-12, the JSON text of IMPORT-3. A control character shows as
/// its lowercase \u escape, the newline, return and tab as their short
/// escapes, and the first character past the controls, the space, and
/// the delete character stand as written.
#[test]
fn call_text_escapes_control_characters_as_json() {
    let value = Value::Str("a\u{0}\u{1}\u{8}\u{c}\u{1f} \u{7f}\t\n\r\"\\".to_string());
    assert_eq!(
        call_text_of("t", &value),
        concat!(
            r#"t("a\u0000\u0001\u0008\u000c\u001f "#,
            "\u{7f}",
            r#"\t\n\r\"\\")"#
        )
    );
    let log = r#"[{"role": "assistant", "content": [{"type": "tool_use", "id": "u1", "name": "t", "input": {"s": "x\u0001y\u001b"}}]}]"#;
    assert_eq!(calls(&anthropic(log)), vec![r#"t(s="x\u0001y\u001b")"#]);
}

/// IMPORT-12, the JSON text of IMPORT-3. A float shows as the json
/// printer writes it, a whole number with its point, a negative zero
/// with its sign, and an exponent past sixteen digits or below four
/// places in the shortest form with a signed two digit exponent.
#[test]
fn floats_read_as_the_json_printer_writes_them() {
    let arguments =
        pyjson::parse("[1.0, -0.0, 100.0, 1e20, 1e16, 1e15, 1e-7, 0.0001, 0.1, 2.5]").unwrap();
    assert_eq!(
        call_text_of("t", &arguments),
        "t([1.0, -0.0, 100.0, 1e+20, 1e+16, 1000000000000000.0, 1e-07, 0.0001, 0.1, 2.5])"
    );
}

/// IMPORT-12, the refusal of IMPORT-6. An empty file and a file of
/// only whitespace hold no JSON document and no JSON line, so each is
/// refused as neither form under every format and by the sniff.
#[test]
fn an_empty_file_and_a_file_of_only_whitespace_are_not_json() {
    let dir = temp_dir("import-empty");
    for (name, text) in [("empty.json", ""), ("blank.jsonl", "  \n\t\n  \n")] {
        let path = write_in(&dir, name, text);
        let expected = format!(
            "log file is not valid JSON or JSON Lines, {}",
            path.display()
        );
        for format in [Format::Openai, Format::Anthropic] {
            assert_eq!(
                load_log(&path, format, ProgressRule::ToolResult)
                    .expect_err("not JSON")
                    .to_string(),
                expected
            );
        }
        assert_eq!(
            sniff_file(&path).expect_err("not JSON").to_string(),
            expected
        );
        assert_eq!(
            import_log(text, Format::Openai, ProgressRule::ToolResult, "t")
                .expect_err("not JSON")
                .to_string(),
            "log is not valid JSON or JSON Lines"
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// IMPORT-12, the unwrapping of IMPORT-2. A payload is unwrapped only
/// when the line's type is response_item, so a call under another
/// line type adds no event.
#[test]
fn only_a_response_item_payload_is_unwrapped() {
    let lines = [
        r#"{"type": "response_item", "payload": {"type": "function_call", "call_id": "a", "name": "shell", "arguments": "{}"}}"#,
        r#"{"type": "event_msg", "payload": {"type": "function_call", "call_id": "b", "name": "shell", "arguments": "{\"x\": 1}"}}"#,
        r#"{"type": "response_item", "payload": {"type": "function_call_output", "call_id": "a", "output": "ok"}}"#,
    ];
    assert_eq!(
        rows(&openai(&lines.join("\n"))),
        vec![(
            "0".to_string(),
            "shell".to_string(),
            "shell()".to_string(),
            true
        )]
    );
}
