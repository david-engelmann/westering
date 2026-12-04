//! Launch slice, command line wiring. CLI-1 to CLI-10.
//!
//! The pins here run the binary on the detect and import commands
//! with the importer flags, on the version flag at the root, and on
//! the MCP server beside the detect command, and compare whole
//! streams and exit codes. Every log a pin writes is synthetic and
//! written by the pin itself, and the committed example logs are
//! read from examples/logs.

mod common;

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{CliOutput, root, run_cli_at_root, temp_dir};
use westering::json::{self, Value};

/// The three committed example logs, each with the format it is
/// written in, the format it is not, and the shape of the stall it
/// shows.
const LOGS: [(&str, &str, &str, &str); 3] = [
    ("openai_chat.json", "openai", "anthropic", "looping"),
    ("codex_session.jsonl", "openai", "anthropic", "looping"),
    (
        "claude_code_session.jsonl",
        "anthropic",
        "openai",
        "tool_fixation",
    ),
];

/// The committed example traces.
const TRACES: [&str; 3] = [
    "examples/looping_trace.json",
    "examples/fixation_trace.json",
    "examples/bring_your_own_trace.json",
];

fn log_path(name: &str) -> String {
    format!("examples/logs/{name}")
}

fn detections_path(name: &str) -> String {
    let stem = name.split('.').next().unwrap_or(name);
    format!("examples/logs/{stem}_detections.json")
}

fn committed(relative: &str) -> String {
    std::fs::read_to_string(root().join(relative)).expect("committed file reads")
}

/// Run the binary at the repository root with arguments that need
/// not be UTF-8.
fn run_os(args: &[OsString]) -> CliOutput {
    let output = Command::new(env!("CARGO_BIN_EXE_westering"))
        .args(args)
        .current_dir(root())
        .output()
        .expect("binary runs");
    CliOutput {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        stderr: String::from_utf8(output.stderr).expect("stderr is UTF-8"),
    }
}

fn run(args: &[&str]) -> CliOutput {
    run_cli_at_root(args)
}

/// Assert a run printed the document and nothing on standard error
/// at status 0, and answer the document.
fn ran(args: &[&str]) -> String {
    let out = run(args);
    assert_eq!(out.code, 0, "args {args:?}, stderr {}", out.stderr);
    assert_eq!(out.stderr, "", "args {args:?}");
    out.stdout
}

/// Assert a run refused with exactly the one error line at the
/// status, and printed nothing on standard output.
fn refused(args: &[&str], line: &str, code: i32) {
    let out = run(args);
    assert_eq!(out.stderr, format!("error: {line}\n"), "args {args:?}");
    assert_eq!(out.code, code, "args {args:?}");
    assert_eq!(out.stdout, "", "args {args:?}");
}

fn write(dir: &Path, name: &str, body: &[u8]) -> String {
    let path = dir.join(name);
    std::fs::write(&path, body).expect("fixture written");
    path.to_string_lossy().into_owned()
}

/// A log whose grep calls differ while every one of them finds
/// nothing, with a second tool declared and never called. Under
/// tool-result every grep after the first repeats an earlier grep
/// result and makes no progress, a fixation. Under call-result no
/// call repeats an earlier call text, so every call makes progress.
const DISAGREEING_LOG: &str = r#"{"tools":[{"type":"function","function":{"name":"grep"}},{"type":"function","function":{"name":"read"}}],"messages":[
{"role":"user","content":"Find the config loader"},
{"role":"assistant","content":null,"tool_calls":[{"id":"c1","type":"function","function":{"name":"grep","arguments":"{\"pattern\":\"a\"}"}}]},
{"role":"tool","tool_call_id":"c1","content":"none"},
{"role":"assistant","content":null,"tool_calls":[{"id":"c2","type":"function","function":{"name":"grep","arguments":"{\"pattern\":\"b\"}"}}]},
{"role":"tool","tool_call_id":"c2","content":"none"},
{"role":"assistant","content":null,"tool_calls":[{"id":"c3","type":"function","function":{"name":"grep","arguments":"{\"pattern\":\"c\"}"}}]},
{"role":"tool","tool_call_id":"c3","content":"none"},
{"role":"assistant","content":null,"tool_calls":[{"id":"c4","type":"function","function":{"name":"grep","arguments":"{\"pattern\":\"d\"}"}}]},
{"role":"tool","tool_call_id":"c4","content":"none"},
{"role":"assistant","content":null,"tool_calls":[{"id":"c5","type":"function","function":{"name":"grep","arguments":"{\"pattern\":\"e\"}"}}]},
{"role":"tool","tool_call_id":"c5","content":"none"}
]}"#;

/// A small log of one call made twice with the same result.
const NOTES_LOG: &str = r#"{"messages":[
{"role":"user","content":"Count the lines in notes.txt"},
{"role":"assistant","content":null,"tool_calls":[{"id":"c1","type":"function","function":{"name":"read","arguments":"{\"path\":\"notes.txt\"}"}}]},
{"role":"tool","tool_call_id":"c1","content":"three lines"},
{"role":"assistant","content":null,"tool_calls":[{"id":"c2","type":"function","function":{"name":"read","arguments":"{\"path\":\"notes.txt\"}"}}]},
{"role":"tool","tool_call_id":"c2","content":"three lines"}
]}"#;

/// CLI-1. With no format detect reads the native trace as before,
/// and the trace format names the same reading.
#[test]
fn detect_reads_the_native_trace_with_and_without_the_trace_format() {
    for trace in TRACES {
        let committed_text = committed(&trace.replace("_trace.json", "_detections.json"));
        assert_eq!(
            ran(&["detect", "--trace", trace]),
            committed_text,
            "{trace}"
        );
        assert_eq!(
            ran(&["detect", "--trace", trace, "--format", "trace"]),
            committed_text,
            "{trace}"
        );
    }
}

/// CLI-1. The refusals of the trace reader stand with no format,
/// each the line and the status it was before this slice.
#[test]
fn detect_keeps_the_trace_refusals_with_no_format() {
    let dir = temp_dir("wiring-trace-refusals");
    let missing = dir.join("missing.json").to_string_lossy().into_owned();
    let not_json = write(&dir, "not.json", b"{not json");
    let broken = write(
        &dir,
        "broken.json",
        br#"{"trace_id": "", "goal": "g", "tools_available": [], "events": []}"#,
    );
    refused(
        &["detect", "--trace", &missing],
        &format!("trace file cannot be read, {missing}"),
        2,
    );
    refused(
        &["detect", "--trace", &not_json],
        &format!("trace file is not valid JSON, {not_json}"),
        2,
    );
    refused(
        &["detect", "--trace", &broken],
        "trace_id is not a non-empty string",
        2,
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// CLI-1. The two progress rules read one log differently, the
/// tool-result rule finding the fixation and the call-result rule
/// finding nothing, and no rule named is the tool-result rule.
#[test]
fn the_two_progress_rules_disagree_on_one_log() {
    let dir = temp_dir("wiring-rules");
    let log = write(&dir, "rules.json", DISAGREEING_LOG.as_bytes());
    let by_tool = ran(&[
        "detect",
        "--trace",
        &log,
        "--format",
        "openai",
        "--progress",
        "tool-result",
    ]);
    let by_call = ran(&[
        "detect",
        "--trace",
        &log,
        "--format",
        "openai",
        "--progress",
        "call-result",
    ]);
    let unnamed = ran(&["detect", "--trace", &log, "--format", "openai"]);
    assert_eq!(unnamed, by_tool);
    let tool_doc = json::parse(&by_tool).expect("document parses");
    let shapes: Vec<&str> = common::list(&tool_doc, "detections")
        .iter()
        .map(|item| common::text_of(item, "shape"))
        .collect();
    assert_eq!(shapes, vec!["tool_fixation"]);
    assert_eq!(
        by_call,
        "{\n  \"detections\": [],\n  \"trace_id\": \"rules\"\n}\n"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// CLI-1. A value outside the set of either flag is refused by clap
/// in its own voice at status 2, with the possible values.
#[test]
fn a_value_outside_either_set_is_refused_by_clap() {
    let out = run(&["detect", "--trace", "x.json", "--format", "json"]);
    assert_eq!(out.code, 2);
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr.starts_with(
            "error: invalid value 'json' for '--format <FORMAT>'\n  [possible values: trace, openai, anthropic, auto]\n"
        ),
        "{}",
        out.stderr
    );
    let out = run(&["import", "--trace", "x.json", "--progress", "tool_result"]);
    assert_eq!(out.code, 2);
    assert!(
        out.stderr.starts_with(
            "error: invalid value 'tool_result' for '--progress <PROGRESS>'\n  [possible values: tool-result, call-result]\n"
        ),
        "{}",
        out.stderr
    );
}

/// CLI-2. Import prints the native trace a log reads as, whole.
#[test]
fn import_prints_the_native_trace_of_a_log() {
    let dir = temp_dir("wiring-import");
    let log = write(&dir, "notes_log.json", NOTES_LOG.as_bytes());
    let expected = r#"{
  "events": [
    {
      "call": "read(path=\"notes.txt\")",
      "progress": true,
      "step": 0,
      "tool": "read"
    },
    {
      "call": "read(path=\"notes.txt\")",
      "progress": false,
      "step": 1,
      "tool": "read"
    }
  ],
  "goal": "Count the lines in notes.txt",
  "tools_available": [
    "read"
  ],
  "trace_id": "notes_log"
}
"#;
    assert_eq!(ran(&["import", "--trace", &log]), expected);
    assert_eq!(
        ran(&["import", "--trace", &log, "--format", "openai"]),
        expected
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// CLI-2. The default format of import is auto, so a log and a
/// native trace both import with no format named, each as its own
/// format reads it.
#[test]
fn import_reads_under_auto_by_default() {
    for (name, own, _, _) in LOGS {
        let path = log_path(name);
        assert_eq!(
            ran(&["import", "--trace", &path]),
            ran(&["import", "--trace", &path, "--format", own]),
            "{name}"
        );
    }
    // The committed trace carries its synthetic mark past the four
    // fields the reader holds, so the import is the file printed in
    // the pretty form without that one field.
    let trace = "examples/looping_trace.json";
    let document = json::parse(&committed(trace)).expect("parses");
    assert!(
        document.get("synthetic").is_some(),
        "the trace carries its mark"
    );
    let reprinted = json::to_pretty_string(&common::without(&document, "synthetic")) + "\n";
    assert_eq!(ran(&["import", "--trace", trace]), reprinted);
    assert_eq!(
        ran(&["import", "--trace", trace, "--format", "trace"]),
        reprinted
    );
}

/// CLI-2. A native trace imports to its four fields alone, the
/// fields of the trace and of its events the reader does not hold
/// left out.
#[test]
fn import_leaves_out_a_field_the_trace_reader_does_not_hold() {
    let dir = temp_dir("wiring-extra");
    let trace = write(
        &dir,
        "extra.json",
        br#"{"trace_id": "t-extra", "goal": "g", "note": "kept by no reader", "tools_available": ["a"], "events": [{"step": 0, "tool": "a", "call": "a()", "progress": true, "elapsed_ms": 12}]}"#,
    );
    let expected = "{\n  \"events\": [\n    {\n      \"call\": \"a()\",\n      \"progress\": true,\n      \"step\": 0,\n      \"tool\": \"a\"\n    }\n  ],\n  \"goal\": \"g\",\n  \"tools_available\": [\n    \"a\"\n  ],\n  \"trace_id\": \"t-extra\"\n}\n";
    assert_eq!(ran(&["import", "--trace", &trace]), expected);
    std::fs::remove_dir_all(&dir).ok();
}

/// CLI-2. Detect reads back what import prints to the detections
/// detect gives on the log itself, over every example log under
/// both rules.
#[test]
fn detect_reads_back_what_import_prints() {
    let dir = temp_dir("wiring-round-trip");
    for (name, own, _, _) in LOGS {
        for rule in ["tool-result", "call-result"] {
            let path = log_path(name);
            let printed = ran(&[
                "import",
                "--trace",
                &path,
                "--format",
                own,
                "--progress",
                rule,
            ]);
            let kept = write(&dir, &format!("{rule}-{name}.json"), printed.as_bytes());
            assert_eq!(
                ran(&["detect", "--trace", &kept, "--format", "trace"]),
                ran(&[
                    "detect",
                    "--trace",
                    &path,
                    "--format",
                    own,
                    "--progress",
                    rule
                ]),
                "{name} under {rule}"
            );
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// CLI-3. Every refusal of the importer and of the sniff answers its
/// one line at its status, on detect and on import alike.
#[test]
fn each_refusal_answers_its_line_and_status() {
    let dir = temp_dir("wiring-refusals");
    let missing = dir.join("missing.json").to_string_lossy().into_owned();
    let not_utf8 = write(&dir, "bytes.json", b"{\"messages\": [\"\xff\"]}");
    let garbage = write(&dir, "garbage.txt", b"garbage");
    let bad_line = write(
        &dir,
        "bad.jsonl",
        b"{\"role\":\"user\",\"content\":\"x\"}\nnot json\n",
    );
    let no_calls = write(
        &dir,
        "quiet.json",
        br#"{"messages":[{"role":"user","content":"hi"}]}"#,
    );
    let deep_body = "[".repeat(20000) + &"]".repeat(20000);
    let deep = write(&dir, "deep.json", deep_body.as_bytes());
    let neither = write(&dir, "neither.json", br#"{"a": 1}"#);
    let broken_trace = write(
        &dir,
        "broken.json",
        br#"{"trace_id": "", "goal": "g", "tools_available": [], "events": []}"#,
    );
    let cases: Vec<(Vec<&str>, String, i32)> = vec![
        (
            vec!["--trace", &missing, "--format", "openai"],
            format!("log file cannot be read, {missing}"),
            2,
        ),
        (
            vec!["--trace", &not_utf8, "--format", "anthropic"],
            format!("log file is not valid UTF-8, {not_utf8}"),
            2,
        ),
        (
            vec!["--trace", &garbage, "--format", "openai"],
            format!("log file is not valid JSON or JSON Lines, {garbage}"),
            2,
        ),
        (
            vec!["--trace", &bad_line, "--format", "anthropic"],
            format!("log file line 2 is not valid JSON, {bad_line}"),
            2,
        ),
        (
            vec!["--trace", &no_calls, "--format", "anthropic"],
            format!("log holds no tool calls in the anthropic format, {no_calls}"),
            2,
        ),
        (
            vec!["--trace", &deep, "--format", "openai"],
            format!("log file is nested too deeply, {deep}"),
            1,
        ),
        (
            vec!["--trace", &missing, "--format", "auto"],
            format!("log file cannot be read, {missing}"),
            2,
        ),
        (
            vec!["--trace", &not_utf8, "--format", "auto"],
            format!("log file is not valid UTF-8, {not_utf8}"),
            2,
        ),
        (
            vec!["--trace", &garbage, "--format", "auto"],
            format!("log file is not valid JSON or JSON Lines, {garbage}"),
            2,
        ),
        (
            vec!["--trace", &bad_line, "--format", "auto"],
            format!("log file line 2 is not valid JSON, {bad_line}"),
            2,
        ),
        (
            vec!["--trace", &deep, "--format", "auto"],
            format!("log file is nested too deeply, {deep}"),
            1,
        ),
        (
            vec!["--trace", &neither, "--format", "auto"],
            format!("log file is in no format auto reads, {neither}"),
            2,
        ),
        (
            vec!["--trace", &broken_trace, "--format", "auto"],
            "trace_id is not a non-empty string".to_string(),
            2,
        ),
        (
            vec!["--trace", &deep, "--format", "trace"],
            format!("trace file is nested too deeply, {deep}"),
            1,
        ),
        (
            vec![
                "--trace",
                &missing,
                "--format",
                "trace",
                "--progress",
                "call-result",
            ],
            "progress applies only to an imported format, not to the trace format".to_string(),
            2,
        ),
        (
            vec![
                "--trace",
                "examples/looping_trace.json",
                "--format",
                "auto",
                "--progress",
                "tool-result",
            ],
            "progress applies only to an imported format, not to the trace format".to_string(),
            2,
        ),
        (
            vec![
                "--trace",
                &missing,
                "--format",
                "auto",
                "--progress",
                "tool-result",
            ],
            format!("log file cannot be read, {missing}"),
            2,
        ),
    ];
    for command in ["detect", "import"] {
        for (args, line, code) in &cases {
            let mut full = vec![command];
            full.extend(args.iter().copied());
            refused(&full, line, *code);
        }
    }
    // The detect default is the trace format, so a progress rule
    // with no format is refused before the missing file is read,
    // and the import default is auto, so there the sniff reads it
    // first.
    refused(
        &["detect", "--trace", &missing, "--progress", "call-result"],
        "progress applies only to an imported format, not to the trace format",
        2,
    );
    refused(
        &["import", "--trace", &missing, "--progress", "call-result"],
        &format!("log file cannot be read, {missing}"),
        2,
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// CLI-3. A path that is not UTF-8 is named in its surrogate escape
/// text, the argument reaching the reader as the OS string it was.
#[test]
fn a_non_utf8_path_is_named_in_its_surrogate_escape_text() {
    use std::os::unix::ffi::OsStringExt;
    let name = OsString::from_vec(b"missing-\xff\xfe.json".to_vec());
    for (command, format, line) in [
        (
            "detect",
            "openai",
            "log file cannot be read, missing-\\udcff\\udcfe.json",
        ),
        (
            "import",
            "auto",
            "log file cannot be read, missing-\\udcff\\udcfe.json",
        ),
        (
            "detect",
            "trace",
            "trace file cannot be read, missing-\\udcff\\udcfe.json",
        ),
    ] {
        let out = run_os(&[
            OsString::from(command),
            OsString::from("--trace"),
            name.clone(),
            OsString::from("--format"),
            OsString::from(format),
        ]);
        assert_eq!(out.stderr, format!("error: {line}\n"), "{command} {format}");
        assert_eq!(out.code, 2);
    }
}

/// CLI-3. A file that auto reads as neither kind is named in the
/// surrogate escape text of its path, which the command renders itself
/// rather than taking it from the importer. A file system that refuses
/// a name that is not UTF-8, as the one macOS keeps does with errno 92,
/// leaves that refusal unreached, so there the pin holds only that the
/// name was refused, and the Linux gate reaches the refusal.
#[test]
fn a_file_of_neither_kind_is_named_in_its_surrogate_escape_text() {
    use std::os::unix::ffi::OsStringExt;
    let dir = common::temp_dir("neither-name");
    let mut bytes = dir.to_str().expect("temp dir is UTF-8").as_bytes().to_vec();
    bytes.extend_from_slice(b"/neither-\xff.json");
    let path = OsString::from_vec(bytes);
    match std::fs::write(&path, "{\"note\": \"no calls here\"}") {
        Ok(()) => {
            let out = run_os(&[
                OsString::from("import"),
                OsString::from("--trace"),
                path.clone(),
            ]);
            assert_eq!(
                out.stderr,
                format!(
                    "error: log file is in no format auto reads, {}/neither-\\udcff.json\n",
                    dir.display()
                )
            );
            assert_eq!(out.stdout, "");
            assert_eq!(out.code, 2);
        }
        Err(error) if cfg!(target_os = "macos") => {
            assert_eq!(error.raw_os_error(), Some(92), "{error}");
        }
        Err(error) => panic!("a name that is not UTF-8 was refused, {error}"),
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// Serve the lines through the MCP server at the repository root and
/// answer the response lines.
fn serve(lines: &[String]) -> Vec<Value> {
    let input: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let mut child = Command::new(env!("CARGO_BIN_EXE_westering"))
        .arg("mcp")
        .current_dir(root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("binary runs");
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let writer = std::thread::spawn(move || {
        stdin.write_all(input.as_bytes()).expect("input written");
    });
    let output = child.wait_with_output().expect("binary exits");
    writer.join().expect("writer thread joins");
    assert_eq!(output.status.code(), Some(0));
    String::from_utf8(output.stdout)
        .expect("stdout is UTF-8")
        .lines()
        .map(|line| json::parse(line).expect("response parses"))
        .collect()
}

/// The text block and the error flag of one tool call response.
fn tool_answer(response: &Value) -> (String, bool) {
    let result = response.get("result").expect("a result");
    let text = result
        .get("content")
        .and_then(Value::as_list)
        .and_then(|blocks| blocks.first())
        .and_then(|block| block.get("text"))
        .and_then(Value::as_str)
        .expect("a text block")
        .to_string();
    let is_error = matches!(result.get("isError"), Some(Value::Bool(true)));
    (text, is_error)
}

fn quoted(text: &str) -> String {
    json::to_compact_string(&Value::Str(text.to_string()))
}

/// CLI-4. The detect tool by path answers what the detect command
/// prints for the same input, its text on success and its error
/// line on refusal, over every reading and every refusal family.
#[test]
fn the_detect_tool_and_the_detect_command_answer_alike() {
    let dir = temp_dir("wiring-differential");
    let missing = dir.join("missing.json").to_string_lossy().into_owned();
    let neither = write(&dir, "neither.json", br#"{"a": 1}"#);
    let bad_line = write(
        &dir,
        "bad.jsonl",
        b"{\"role\":\"user\",\"content\":\"x\"}\nnot json\n",
    );
    let no_calls = write(
        &dir,
        "quiet.json",
        br#"{"messages":[{"role":"user","content":"hi"}]}"#,
    );
    let mut cases: Vec<(String, Option<&str>, Option<&str>)> = Vec::new();
    for (name, own, other, _) in LOGS {
        for format in [own, "auto", other] {
            cases.push((log_path(name), Some(format), None));
        }
        cases.push((log_path(name), Some(own), Some("call-result")));
    }
    for trace in TRACES {
        cases.push((trace.to_string(), None, None));
        cases.push((trace.to_string(), Some("trace"), None));
        cases.push((trace.to_string(), Some("auto"), None));
        cases.push((trace.to_string(), Some("auto"), Some("tool-result")));
    }
    for format in ["trace", "openai", "anthropic", "auto"] {
        cases.push((missing.clone(), Some(format), None));
    }
    cases.push((neither.clone(), Some("auto"), None));
    cases.push((bad_line.clone(), Some("anthropic"), None));
    cases.push((bad_line.clone(), Some("auto"), None));
    cases.push((no_calls.clone(), Some("openai"), None));
    cases.push((missing.clone(), Some("trace"), Some("call-result")));
    cases.push((missing.clone(), None, Some("call-result")));
    let lines: Vec<String> = cases
        .iter()
        .enumerate()
        .map(|(index, (path, format, progress))| {
            let mut arguments = vec![format!("\"path\":{}", quoted(path))];
            if let Some(format) = format {
                arguments.push(format!("\"format\":{}", quoted(format)));
            }
            if let Some(progress) = progress {
                arguments.push(format!("\"progress\":{}", quoted(progress)));
            }
            format!(
                r#"{{"jsonrpc":"2.0","id":{index},"method":"tools/call","params":{{"name":"detect","arguments":{{{}}}}}}}"#,
                arguments.join(",")
            )
        })
        .collect();
    let responses = serve(&lines);
    assert_eq!(responses.len(), cases.len());
    let mut refusals = 0;
    for ((path, format, progress), response) in cases.iter().zip(&responses) {
        let mut args = vec!["detect", "--trace", path.as_str()];
        if let Some(format) = format {
            args.extend(["--format", format]);
        }
        if let Some(progress) = progress {
            args.extend(["--progress", progress]);
        }
        let out = run(&args);
        let (text, is_error) = tool_answer(response);
        if is_error {
            refusals += 1;
            assert_ne!(out.code, 0, "args {args:?}");
            assert_eq!(format!("error: {text}\n"), out.stderr, "args {args:?}");
            assert_eq!(out.stdout, "", "args {args:?}");
        } else {
            assert_eq!(out.code, 0, "args {args:?}, stderr {}", out.stderr);
            assert_eq!(text, out.stdout, "args {args:?}");
        }
    }
    // The set reaches both sides, the readings that run and the
    // refusals, so neither half of the comparison stands empty.
    assert_eq!(refusals, 16, "refusals");
    assert_eq!(cases.len() - refusals, 18, "runs");
    std::fs::remove_dir_all(&dir).ok();
}

/// The lines of a Rust source that are not comment lines.
fn code_lines(source: &str) -> String {
    source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<&str>>()
        .join("\n")
}

/// The body of a function in a source, from its signature to the
/// next function signature at the left margin.
fn function_body<'a>(source: &'a str, signature: &str) -> &'a str {
    let start = source.find(signature).expect("the function stands");
    let rest = &source[start..];
    let end = rest[signature.len()..]
        .find("\nfn ")
        .map(|offset| offset + signature.len())
        .unwrap_or(rest.len());
    &rest[..end]
}

/// CLI-4. The MCP server reaches no reader of its own, and the two
/// commands read through the one reader.
#[test]
fn the_mcp_server_reaches_no_reader_of_its_own() {
    let mcp = code_lines(&committed("src/mcp.rs"));
    assert!(
        mcp.contains("read_trace_input("),
        "src/mcp.rs calls the reader"
    );
    for name in [
        "load_log",
        "sniff_file",
        "import_log",
        "read_trace_file",
        "load_trace",
        "from_dict",
    ] {
        assert!(!mcp.contains(name), "src/mcp.rs names {name}");
    }
    let main = code_lines(&committed("src/main.rs"));
    for signature in ["fn cmd_detect(", "fn cmd_import("] {
        assert!(
            function_body(&main, signature).contains("read_trace_input(Input::File("),
            "{signature} reads through the one reader"
        );
    }
}

/// The values clap lists for a flag in a help text.
fn possible_values(help: &str, flag: &str) -> Vec<String> {
    let line = help
        .lines()
        .find(|line| line.trim_start().starts_with(flag))
        .unwrap_or_else(|| panic!("the help lists {flag}"));
    let at = line.find("[possible values: ").expect("possible values");
    line[at + "[possible values: ".len()..]
        .trim_end_matches(']')
        .split(", ")
        .map(str::to_string)
        .collect()
}

/// CLI-4. The format and progress values the detect help lists are
/// the two enums of the detect tool schema.
#[test]
fn the_tool_schema_lists_the_values_the_detect_help_lists() {
    let help = ran(&["detect", "--help"]);
    let responses = serve(&[r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#.to_string()]);
    let tools = responses
        .first()
        .and_then(|response| response.get("result"))
        .and_then(|result| result.get("tools"))
        .and_then(Value::as_list)
        .expect("a tool list");
    let properties = tools
        .first()
        .and_then(|tool| tool.get("inputSchema"))
        .and_then(|schema| schema.get("properties"))
        .expect("detect properties");
    for (flag, property) in [
        ("--format <FORMAT>", "format"),
        ("--progress <PROGRESS>", "progress"),
    ] {
        let schema: Vec<String> = properties
            .get(property)
            .and_then(|item| item.get("enum"))
            .and_then(Value::as_list)
            .expect("an enum")
            .iter()
            .map(|value| value.as_str().expect("a name").to_string())
            .collect();
        assert_eq!(possible_values(&help, flag), schema, "{property}");
    }
}

/// The package version as Cargo.toml states it.
fn package_version() -> String {
    let manifest = committed("Cargo.toml");
    let package = manifest
        .split("\n[")
        .find(|section| section.starts_with("[package]") || section.starts_with("package]"))
        .expect("a package section");
    package
        .lines()
        .find_map(|line| line.strip_prefix("version = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .expect("a package version")
        .to_string()
}

/// CLI-6. The version flag prints clap's form of the package version
/// at status 0, wherever the scan reaches it at the root.
#[test]
fn version_prints_the_package_version() {
    let expected = format!("westering {}\n", package_version());
    for args in [
        &["--version"][..],
        &["-V"][..],
        &["--v"][..],
        &["--vers"][..],
        &["-x", "-V"][..],
        &["--bogus", "--version"][..],
        &["-V", "detect"][..],
        &["-Vh"][..],
    ] {
        assert_eq!(ran(args), expected, "args {args:?}");
    }
}

/// CLI-6. A valued version token and a version token behind a
/// subcommand are refused by clap at status 2.
#[test]
fn a_valued_or_misplaced_version_token_is_refused() {
    let out = run(&["-V=x"]);
    assert_eq!(out.code, 2);
    assert_eq!(out.stdout, "");
    assert_eq!(
        out.stderr,
        "error: unexpected value 'x' for '--version' found; no more were expected\n\nUsage: westering --version <COMMAND>\n\nFor more information, try '--help'.\n"
    );
    let out = run(&["--version=", "--help"]);
    assert_eq!(out.code, 2);
    assert!(
        out.stderr
            .starts_with("error: unexpected value '' for '--version' found"),
        "{}",
        out.stderr
    );
    let out = run(&["detect", "-V"]);
    assert_eq!(out.code, 2);
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr
            .starts_with("error: unexpected argument '-V' found\n"),
        "{}",
        out.stderr
    );
}

/// Run the binary with standard output on a pipe whose read end is
/// closed before the child starts.
fn run_with_a_closed_stdout(args: &[&str]) -> (i32, String) {
    let (reader, writer) = std::io::pipe().expect("pipe opens");
    drop(reader);
    let output = Command::new(env!("CARGO_BIN_EXE_westering"))
        .args(args)
        .current_dir(root())
        .stdout(Stdio::from(writer))
        .stderr(Stdio::piped())
        .output()
        .expect("binary runs");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
    )
}

/// CLI-6. The version text takes the failed write discipline of the
/// help text, status 120 with the one error line.
#[test]
fn version_on_a_closed_stdout_answers_120_as_help_does() {
    for args in [&["--version"][..], &["-V"][..], &["--help"][..]] {
        let (code, stderr) = run_with_a_closed_stdout(args);
        assert_eq!(code, 120, "args {args:?}");
        assert_eq!(
            stderr, "error: stdout: Broken pipe (os error 32)\n",
            "args {args:?}"
        );
    }
}

/// The first record of a log, the one document of a JSON log or the
/// first line of a JSON Lines log.
fn first_record(text: &str) -> Value {
    json::parse(text)
        .or_else(|_| json::parse(text.lines().next().unwrap_or_default()))
        .expect("the first record parses")
}

/// Whether a record carries the synthetic mark at its top level or
/// in an object one level down.
fn marked_synthetic(record: &Value) -> bool {
    let mark = |value: &Value| matches!(value.get("synthetic"), Some(Value::Bool(true)));
    mark(record)
        || match record {
            Value::Object(entries) => entries.iter().any(|(_, value)| mark(value)),
            _ => false,
        }
}

/// CLI-8. Each example log is synthetic and small, and detect prints
/// its committed detections under its own format and under auto,
/// with at least one detection of the stall it shows.
#[test]
fn each_example_log_is_synthetic_small_and_shows_its_stall() {
    for (name, own, _, shape) in LOGS {
        let path = log_path(name);
        let text = committed(&path);
        assert!(text.len() < 4096, "{name} holds {} bytes", text.len());
        assert!(marked_synthetic(&first_record(&text)), "{name} is marked");
        let expected = committed(&detections_path(name));
        assert_eq!(
            ran(&["detect", "--trace", &path, "--format", own]),
            expected,
            "{name}"
        );
        assert_eq!(
            ran(&["detect", "--trace", &path, "--format", "auto"]),
            expected,
            "{name}"
        );
        let document = json::parse(&expected).expect("detections parse");
        assert!(
            common::list(&document, "detections")
                .iter()
                .any(|item| common::text_of(item, "shape") == shape),
            "{name} shows a {shape} stall"
        );
    }
    let mut on_disk: Vec<PathBuf> = std::fs::read_dir(root().join("examples/logs"))
        .expect("examples/logs reads")
        .map(|entry| entry.expect("entry").path())
        .collect();
    on_disk.sort();
    assert_eq!(on_disk.len(), 2 * LOGS.len(), "{on_disk:?}");
}

/// CLI-10. The import page is linked from the docs index and listed
/// in the book, and the skill names the import command and the MCP
/// server.
#[test]
fn the_import_page_is_linked_and_the_skill_names_import_and_mcp() {
    assert!(committed("docs/README.md").contains("(import.md)"));
    assert!(committed("book/src/SUMMARY.md").contains("(import.md)"));
    assert_eq!(
        committed("book/src/import.md"),
        "{{#include ../../docs/import.md}}\n"
    );
    let skill = committed("skills/westering/SKILL.md");
    assert!(skill.contains("westering import"), "SKILL.md names import");
    assert!(
        skill.contains("westering mcp"),
        "SKILL.md names the MCP server"
    );
}
