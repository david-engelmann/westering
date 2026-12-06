//! Launch slice, MCP server. MCP-1 to MCP-14, and the review
//! amendment MCP-16 to MCP-18.
//!
//! Every pin here spawns the binary with the mcp subcommand at the
//! repository root, writes a scripted conversation to its standard
//! input from a second thread, closes the input, and compares the
//! whole of standard output, standard error, and the exit code.

mod common;

use std::io::Write;
use std::process::{Command, Stdio};

use common::{
    closed_stdout_line, quoted, root, run_cli_at_root, run_with_a_closed_stdout, temp_dir,
};
use westering::json::{self, Value};
use westering::scenario_names;

/// What one run of the server printed and answered.
struct Served {
    code: i32,
    stdout: String,
    stderr: String,
}

/// Run the server over the input bytes. The input is written from
/// its own thread, so a response larger than the pipe buffer never
/// stalls the write.
fn serve_bytes(input: &[u8]) -> Served {
    let mut child = Command::new(env!("CARGO_BIN_EXE_westering"))
        .arg("mcp")
        .current_dir(root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("binary runs");
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let owned = input.to_vec();
    let writer = std::thread::spawn(move || {
        stdin.write_all(&owned).expect("input written");
    });
    let output = child.wait_with_output().expect("binary exits");
    writer.join().expect("writer thread joins");
    Served {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        stderr: String::from_utf8(output.stderr).expect("stderr is UTF-8"),
    }
}

fn serve(input: &str) -> Served {
    serve_bytes(input.as_bytes())
}

/// Serve the lines, each followed by a newline, and assert a clean
/// run that printed exactly the expected lines.
fn expect_lines(lines: &[&str], expected: &[&str]) {
    let input: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let served = serve(&input);
    let wanted: String = expected.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(served.stdout, wanted, "stdout for input\n{input}");
    assert_eq!(served.stderr, "", "stderr for input\n{input}");
    assert_eq!(served.code, 0);
}

/// The one response line the server prints for one request line.
fn answer(line: &str) -> String {
    let served = serve(&format!("{line}\n"));
    assert_eq!(served.code, 0, "stderr {}", served.stderr);
    assert_eq!(served.stdout.matches('\n').count(), 1, "{}", served.stdout);
    served.stdout.trim_end_matches('\n').to_string()
}

/// The parsed response to one request line.
fn answer_value(line: &str) -> Value {
    json::parse(&answer(line)).expect("response parses")
}

/// A legacy tools/call request line.
fn call(id: u32, name: &str, arguments: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{name}","arguments":{arguments}}}}}"#
    )
}

/// The text block and the error flag of a tool call response.
fn tool_text(response: &Value) -> (String, bool) {
    let result = response.get("result").expect("a result");
    let content = result
        .get("content")
        .and_then(Value::as_list)
        .expect("content");
    assert_eq!(content.len(), 1, "one content block");
    let block = content.first().expect("a block");
    assert_eq!(block.get("type"), Some(&Value::Str("text".to_string())));
    let text = block.get("text").and_then(Value::as_str).expect("text");
    let is_error = match result.get("isError") {
        Some(Value::Bool(flag)) => *flag,
        other => panic!("isError is a boolean, got {other:?}"),
    };
    (text.to_string(), is_error)
}

/// The refusal text of a tool call that the server refused inside
/// its result, with no structured content beside it.
fn refusal(line: &str) -> String {
    let response = answer_value(line);
    let (text, is_error) = tool_text(&response);
    assert!(is_error, "{line} answers a refusal, got {text}");
    assert!(
        response
            .get("result")
            .and_then(|result| result.get("structuredContent"))
            .is_none(),
        "a refusal carries no structured content"
    );
    text
}

/// The text of a tool call that ran, after checking that its
/// structured content is the text read back.
fn success(line: &str) -> String {
    let response = answer_value(line);
    let (text, is_error) = tool_text(&response);
    assert!(!is_error, "{line} runs, got {text}");
    let structured = response
        .get("result")
        .and_then(|result| result.get("structuredContent"))
        .expect("structured content");
    assert_eq!(
        json::to_compact_string(structured),
        json::to_compact_string(&json::parse(&text).expect("text parses")),
        "the structured content is the text read back"
    );
    text
}

/// The committed text of a file under the repository root.
fn committed(relative: &str) -> String {
    std::fs::read_to_string(root().join(relative)).expect("committed file reads")
}

/// The one line compact form of a committed JSON file, for use
/// inside a request line.
fn inline(relative: &str) -> String {
    json::to_compact_string(&json::parse(&committed(relative)).expect("committed JSON parses"))
}

/// A tool call result that ran, composed from the text the command
/// prints, as the server prints it.
fn ran(text: &str) -> String {
    format!(
        r#"{{"content": [{{"text": {}, "type": "text"}}], "isError": false, "structuredContent": {}}}"#,
        json::to_compact_string(&Value::Str(text.to_string())),
        json::to_compact_string(&json::parse(text).expect("document parses"))
    )
}

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The tool list exactly as the server prints it. MCP-7.
//
// Altered by the observability slice, OBS-6, a named consequence of
// the otel format. The format enum names otel before auto, and the
// format and trace descriptions name it.
const TOOLS: &str = r#"[{"annotations": {"openWorldHint": false, "readOnlyHint": true}, "description": "Run the looping and tool fixation stall detectors over one recorded trace of agent tool calls and return the detections, the document the westering detect command prints. Give the input inline as trace or as a file path as path, exactly one of the two. A relative path is read from the directory the server runs in.", "inputSchema": {"additionalProperties": false, "properties": {"format": {"default": "trace", "description": "How to read the input. trace is the native trace format, openai and anthropic read a tool call log, otel reads an OpenTelemetry trace export in OTLP JSON, and auto decides from the file and takes only path.", "enum": ["trace", "openai", "anthropic", "otel", "auto"], "type": "string"}, "path": {"description": "Path to a trace file or a tool call log file.", "type": "string"}, "progress": {"description": "For a tool call log, the rule that derives progress. tool-result counts a call as progress when its result differs from every earlier result of the same tool, and call-result counts it unless an earlier identical call returned the same result. The default is tool-result.", "enum": ["tool-result", "call-result"], "type": "string"}, "trace": {"description": "A native trace document, or a tool call log or trace export when format is openai, anthropic or otel, given inline.", "type": "object"}}, "type": "object"}, "name": "detect"}, {"annotations": {"openWorldHint": false, "readOnlyHint": true}, "description": "Run one of the six scripted sandbox scenarios against the graded rescue ladder and return the session record, the document the westering intervene command prints. fixtures names a directory of recorded judgment answers to play back.", "inputSchema": {"additionalProperties": false, "properties": {"fixtures": {"description": "Path to a directory of recorded judgment fixtures.", "type": "string"}, "scenario": {"description": "The scripted scenario to run.", "enum": ["fixation-clears-on-nudge", "loop-clears-on-nudge", "loop-needs-fork", "loop-needs-sharper", "loop-needs-subtask", "loop-never-clears"], "type": "string"}}, "required": ["scenario"], "type": "object"}, "name": "intervene"}]"#;

/// The detect result for examples/looping_trace.json, exactly as the
/// server prints it.
const LOOPING_RESULT: &str = r#"{"content": [{"text": "{\n  \"detections\": [\n    {\n      \"detail\": \"call pattern of length 1 repeated 4 times with no progress\",\n      \"evidence_span\": {\n        \"end_step\": 4,\n        \"start_step\": 1\n      },\n      \"pattern\": [\n        \"grep(pattern=config, path=src)\"\n      ],\n      \"shape\": \"looping\",\n      \"trace_id\": \"trace-loop-001\"\n    }\n  ],\n  \"trace_id\": \"trace-loop-001\"\n}\n", "type": "text"}], "isError": false, "structuredContent": {"detections": [{"detail": "call pattern of length 1 repeated 4 times with no progress", "evidence_span": {"end_step": 4, "start_step": 1}, "pattern": ["grep(pattern=config, path=src)"], "shape": "looping", "trace_id": "trace-loop-001"}], "trace_id": "trace-loop-001"}}"#;

/// The detect result for the synthetic OpenAI looping log read from
/// a file named openai-loop.json, exactly as the server prints it.
const OPENAI_LOOP_RESULT: &str = r#"{"content": [{"text": "{\n  \"detections\": [\n    {\n      \"detail\": \"call pattern of length 1 repeated 3 times with no progress\",\n      \"evidence_span\": {\n        \"end_step\": 3,\n        \"start_step\": 1\n      },\n      \"pattern\": [\n        \"grep(path=\\\"src\\\", pattern=\\\"config\\\")\"\n      ],\n      \"shape\": \"looping\",\n      \"trace_id\": \"openai-loop\"\n    }\n  ],\n  \"trace_id\": \"openai-loop\"\n}\n", "type": "text"}], "isError": false, "structuredContent": {"detections": [{"detail": "call pattern of length 1 repeated 3 times with no progress", "evidence_span": {"end_step": 3, "start_step": 1}, "pattern": ["grep(path=\"src\", pattern=\"config\")"], "shape": "looping", "trace_id": "openai-loop"}], "trace_id": "openai-loop"}}"#;

const META: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}"#;

/// The server names itself in every modern result.
fn modern_meta() -> String {
    format!(
        r#""_meta": {{"io.modelcontextprotocol/serverInfo": {{"name": "westering", "version": "{VERSION}"}}}}"#
    )
}

fn discover_result() -> String {
    format!(
        r#"{{{}, "cacheScope": "public", "capabilities": {{"tools": {{}}}}, "resultType": "complete", "supportedVersions": ["2026-07-28"], "ttlMs": 3600000}}"#,
        modern_meta()
    )
}

/// One OpenAI Chat Completions tool call and its result.
fn openai_turn(id: &str, arguments: &str, result: &str) -> String {
    format!(
        r#"{{"role":"assistant","content":null,"tool_calls":[{{"id":"{id}","type":"function","function":{{"name":"grep","arguments":"{arguments}"}}}}]}},{{"role":"tool","tool_call_id":"{id}","content":"{result}"}}"#
    )
}

/// A synthetic OpenAI log in which one grep call repeats four times
/// with the same result.
fn openai_loop_log() -> String {
    let same = r#"{\"pattern\":\"config\",\"path\":\"src\"}"#;
    let turns: Vec<String> = (1..=4)
        .map(|n| openai_turn(&format!("call_{n}"), same, "no matches"))
        .collect();
    format!(
        r#"{{"messages":[{{"role":"user","content":"Find the config file"}},{}]}}"#,
        turns.join(",")
    )
}

/// A synthetic OpenAI log in which grep runs five different calls
/// that all return the same result, with read declared and unused.
/// The tool-result rule sees no progress after the first call, and
/// the call-result rule sees progress on every call.
fn openai_fixation_log() -> String {
    let turns: Vec<String> = ["config", "conf", "cfg", "settings", "setup"]
        .iter()
        .enumerate()
        .map(|(n, pattern)| {
            openai_turn(
                &format!("call_{n}"),
                &format!(r#"{{\"pattern\":\"{pattern}\"}}"#),
                "no matches",
            )
        })
        .collect();
    format!(
        r#"{{"tools":[{{"type":"function","function":{{"name":"grep"}}}},{{"type":"function","function":{{"name":"read"}}}}],"messages":[{{"role":"user","content":"Find the config file"}},{}]}}"#,
        turns.join(",")
    )
}

/// A synthetic Anthropic log in which one grep call repeats four
/// times with the same result.
fn anthropic_loop_log() -> String {
    let turns: Vec<String> = (1..=4)
        .map(|n| {
            format!(
                r#"{{"role":"assistant","content":[{{"type":"tool_use","id":"toolu_{n}","name":"grep","input":{{"pattern":"config"}}}}]}},{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"toolu_{n}","content":"no matches"}}]}}"#
            )
        })
        .collect();
    format!(
        r#"{{"messages":[{{"role":"user","content":"Find the config file"}},{}]}}"#,
        turns.join(",")
    )
}

// Altered by HARD-9 and HARD-13 so temporary directories created by
// `scratch_file` are removed when each test finishes.
struct ScratchFile {
    dir: std::path::PathBuf,
    path: String,
}

impl std::ops::Deref for ScratchFile {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.path
    }
}

impl std::fmt::Display for ScratchFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.path)
    }
}

impl Drop for ScratchFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Write a file into a fresh scratch directory and answer its guarded path.
fn scratch_file(tag: &str, name: &str, text: &str) -> ScratchFile {
    let dir = temp_dir(tag);
    let path = dir.join(name);
    std::fs::write(&path, text).expect("scratch file written");
    ScratchFile {
        dir,
        path: path.to_string_lossy().into_owned(),
    }
}

/// MCP-1, MCP-3, MCP-4, MCP-5, MCP-6, MCP-8, MCP-9, MCP-10. A whole
/// conversation of both eras in one process, pinned byte for byte,
/// its last line carrying no newline, and a second run over the same
/// input printing the same bytes.
#[test]
fn a_scripted_conversation_prints_exactly_its_responses() {
    let log = scratch_file("mcp-conversation", "openai-loop.json", &openai_loop_log());
    let looping = inline("examples/looping_trace.json");
    let input = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test-client","version":"1.0.0"}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.to_string(),
        call(3, "detect", &format!(r#"{{"trace":{looping}}}"#)),
        call(4, "detect", &format!(r#"{{"path":{},"format":"openai"}}"#, quoted(&log))),
        call(5, "intervene", r#"{"scenario":"loop-clears-on-nudge"}"#),
        call(6, "detect", r#"{"path":"examples/no_such_trace.json"}"#),
        call(7, "detecter", "{}"),
        r#"{"jsonrpc":"2.0","id":8,"method":"tools/list""#.to_string(),
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":6}}"#.to_string(),
        String::new(),
        format!(r#"{{"jsonrpc":"2.0","id":"d1","method":"server/discover","params":{{{META}}}}}"#),
        format!(
            r#"{{"jsonrpc":"2.0","id":"d2","method":"tools/call","params":{{{META},"name":"detect","arguments":{{"trace":{looping}}}}}}}"#
        ),
        r#"{"jsonrpc":"2.0","id":"d3","method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2099-01-01"}}}"#.to_string(),
    ]
    .join("\n");
    let looping_modern = format!(
        "{{{}, {}",
        modern_meta(),
        LOOPING_RESULT[1..].replacen(
            r#""isError": false, "#,
            r#""isError": false, "resultType": "complete", "#,
            1
        )
    );
    let expected = [
        format!(
            r#"{{"id": 1, "jsonrpc": "2.0", "result": {{"capabilities": {{"tools": {{}}}}, "protocolVersion": "2025-06-18", "serverInfo": {{"name": "westering", "version": "{VERSION}"}}}}}}"#
        ),
        format!(r#"{{"id": 2, "jsonrpc": "2.0", "result": {{"tools": {TOOLS}}}}}"#),
        format!(r#"{{"id": 3, "jsonrpc": "2.0", "result": {LOOPING_RESULT}}}"#),
        format!(r#"{{"id": 4, "jsonrpc": "2.0", "result": {OPENAI_LOOP_RESULT}}}"#),
        format!(
            r#"{{"id": 5, "jsonrpc": "2.0", "result": {}}}"#,
            ran(&committed("examples/scenarios/loop-clears-on-nudge.json"))
        ),
        r#"{"id": 6, "jsonrpc": "2.0", "result": {"content": [{"text": "trace file cannot be read, examples/no_such_trace.json", "type": "text"}], "isError": true}}"#.to_string(),
        r#"{"error": {"code": -32602, "data": {"tool": "detecter"}, "message": "Unknown tool"}, "id": 7, "jsonrpc": "2.0"}"#.to_string(),
        r#"{"error": {"code": -32700, "message": "Parse error"}, "id": null, "jsonrpc": "2.0"}"#.to_string(),
        format!(r#"{{"id": "d1", "jsonrpc": "2.0", "result": {}}}"#, discover_result()),
        format!(r#"{{"id": "d2", "jsonrpc": "2.0", "result": {looping_modern}}}"#),
        r#"{"error": {"code": -32022, "data": {"requested": "2099-01-01", "supported": ["2026-07-28"]}, "message": "Unsupported protocol version"}, "id": "d3", "jsonrpc": "2.0"}"#.to_string(),
    ];
    let wanted: String = expected.iter().map(|line| format!("{line}\n")).collect();
    let served = serve(&input);
    assert_eq!(served.stdout, wanted);
    assert_eq!(served.stderr, "");
    assert_eq!(served.code, 0);
    let again = serve(&input);
    assert_eq!(again.stdout, served.stdout, "two runs print the same bytes");
}

/// MCP-1. Blank lines are skipped, a line holding only a no break
/// space is no blank line and is answered as a parse error, and a
/// final line with no newline is still answered.
#[test]
fn blank_lines_are_skipped_and_other_whitespace_is_not() {
    let served = serve("\n   \t\r\n\u{a0}\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}");
    assert_eq!(
        served.stdout,
        concat!(
            r#"{"error": {"code": -32700, "message": "Parse error"}, "id": null, "jsonrpc": "2.0"}"#,
            "\n",
            r#"{"id": 1, "jsonrpc": "2.0", "result": {}}"#,
            "\n"
        )
    );
    assert_eq!(served.stderr, "");
    assert_eq!(served.code, 0);
    let empty = serve("");
    assert_eq!((empty.stdout.as_str(), empty.code), ("", 0));
}

/// MCP-2. Lines that are not UTF-8, do not parse, or nest past the
/// reader ceiling answer a parse error under the id null.
#[test]
fn unreadable_lines_answer_a_parse_error_under_the_null_id() {
    let parse_error =
        r#"{"error": {"code": -32700, "message": "Parse error"}, "id": null, "jsonrpc": "2.0"}"#;
    let mut input: Vec<u8> = vec![0xff, 0xfe, b'\n'];
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"\n");
    input.extend_from_slice("[".repeat(10000).as_bytes());
    input.extend_from_slice("]".repeat(10000).as_bytes());
    input.push(b'\n');
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n");
    let served = serve_bytes(&input);
    assert_eq!(
        served.stdout,
        format!(
            "{parse_error}\n{parse_error}\n{parse_error}\n{}\n",
            r#"{"id": 2, "jsonrpc": "2.0", "result": {}}"#
        )
    );
    assert_eq!(served.code, 0);
}

/// MCP-2. The shape of a request at each of its edges.
#[test]
fn malformed_requests_answer_invalid_request_at_each_edge() {
    let null_id = r#"{"error": {"code": -32600, "message": "Invalid Request"}, "id": null, "jsonrpc": "2.0"}"#;
    let invalid = |id: &str| {
        format!(
            r#"{{"error": {{"code": -32600, "message": "Invalid Request"}}, "id": {id}, "jsonrpc": "2.0"}}"#
        )
    };
    let pong = |id: &str| format!(r#"{{"id": {id}, "jsonrpc": "2.0", "result": {{}}}}"#);
    expect_lines(
        &[
            r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#,
            r#""ping""#,
            r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":NaN,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":true,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":{"n":1},"method":"ping"}"#,
            r#"{"jsonrpc":2.0,"id":11,"method":"ping"}"#,
            r#"{"jsonrpc":"2","id":12,"method":"ping"}"#,
            r#"{"id":13,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":14,"method":5}"#,
            r#"{"jsonrpc":"2.0","id":15,"method":"ping","params":5}"#,
            r#"{"jsonrpc":"2.0","id":16,"method":"ping","params":[1]}"#,
            r#"{"jsonrpc":"2.0","id":"s-1","method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":123456789012345678901234567890,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":1.5,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":17,"method":"ping","params":{}}"#,
        ],
        &[
            null_id,
            null_id,
            null_id,
            null_id,
            null_id,
            null_id,
            &invalid("11"),
            &invalid("12"),
            &invalid("13"),
            &invalid("14"),
            &invalid("15"),
            r#"{"error": {"code": -32602, "message": "Invalid params"}, "id": 16, "jsonrpc": "2.0"}"#,
            &pong(r#""s-1""#),
            &pong("7"),
            &pong("123456789012345678901234567890"),
            &pong("1.5"),
            &pong("17"),
        ],
    );
}

/// MCP-3. A notification is never answered, whatever its method,
/// and a message with no id that is no notification is answered.
#[test]
fn notifications_are_never_answered() {
    expect_lines(
        &[
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","method":"no/such/notification","params":{"x":1}}"#,
            r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"detect","arguments":{"path":"examples/looping_trace.json"}}}"#,
            r#"{"jsonrpc":"2.0","method":"ping","params":5}"#,
            r#"{"jsonrpc":"2.0"}"#,
            r#"{"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
        ],
        &[
            r#"{"error": {"code": -32600, "message": "Invalid Request"}, "id": null, "jsonrpc": "2.0"}"#,
            r#"{"error": {"code": -32600, "message": "Invalid Request"}, "id": null, "jsonrpc": "2.0"}"#,
            r#"{"id": 1, "jsonrpc": "2.0", "result": {}}"#,
        ],
    );
}

/// MCP-4. The modern version is checked before the method, a legacy
/// revision named in the modern member is unsupported, a version that
/// is not a string comes back as its compact text, and a `_meta`
/// that is no object makes no request modern.
#[test]
fn an_unsupported_modern_version_answers_32022_before_the_method() {
    let unsupported = |id: u32, requested: &str| {
        format!(
            r#"{{"error": {{"code": -32022, "data": {{"requested": "{requested}", "supported": ["2026-07-28"]}}, "message": "Unsupported protocol version"}}, "id": {id}, "jsonrpc": "2.0"}}"#
        )
    };
    let request = |id: u32, method: &str, version: &str| {
        format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{{"_meta":{{"io.modelcontextprotocol/protocolVersion":{version}}}}}}}"#
        )
    };
    expect_lines(
        &[
            &request(1, "tools/list", r#""2025-11-25""#),
            &request(2, "tools/list", r#""2026-07-29""#),
            &request(3, "no/such/method", r#""2025-06-18""#),
            &request(4, "tools/list", "20260728"),
            &request(5, "no/such/method", r#""2026-07-28""#),
            r#"{"jsonrpc":"2.0","id":6,"method":"ping","params":{"_meta":"2026-07-28"}}"#,
        ],
        &[
            &unsupported(1, "2025-11-25"),
            &unsupported(2, "2026-07-29"),
            &unsupported(3, "2025-06-18"),
            &unsupported(4, "20260728"),
            r#"{"error": {"code": -32601, "message": "Method not found"}, "id": 5, "jsonrpc": "2.0"}"#,
            r#"{"id": 6, "jsonrpc": "2.0", "result": {}}"#,
        ],
    );
}

/// MCP-5. The legacy methods, the version echo at each edge, a list
/// sent before any initialize, and an unknown method.
#[test]
fn legacy_methods_answer_and_initialize_echoes_only_legacy_versions() {
    let initialize = |id: u32, version: Option<&str>| match version {
        Some(version) => format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"initialize","params":{{"protocolVersion":"{version}","capabilities":{{}},"clientInfo":{{"name":"c","version":"1"}}}}}}"#
        ),
        None => format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"initialize","params":{{}}}}"#),
    };
    let initialized = |id: u32, version: &str| {
        format!(
            r#"{{"id": {id}, "jsonrpc": "2.0", "result": {{"capabilities": {{"tools": {{}}}}, "protocolVersion": "{version}", "serverInfo": {{"name": "westering", "version": "{VERSION}"}}}}}}"#
        )
    };
    expect_lines(
        &[
            r#"{"jsonrpc":"2.0","id":0,"method":"tools/list"}"#,
            &initialize(1, Some("2025-11-25")),
            &initialize(2, Some("2025-06-18")),
            &initialize(3, Some("2025-03-26")),
            &initialize(4, Some("2024-11-05")),
            &initialize(5, Some("2026-07-28")),
            &initialize(6, None),
            r#"{"jsonrpc":"2.0","id":7,"method":"initialize"}"#,
            r#"{"jsonrpc":"2.0","id":8,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":9,"method":"server/discover"}"#,
            r#"{"jsonrpc":"2.0","id":10,"method":"resources/list"}"#,
        ],
        &[
            &format!(r#"{{"id": 0, "jsonrpc": "2.0", "result": {{"tools": {TOOLS}}}}}"#),
            &initialized(1, "2025-11-25"),
            &initialized(2, "2025-06-18"),
            // MCP-16 altered this expectation. 2025-03-26 requires a
            // server to accept batches, so it is answered with the
            // latest legacy version.
            &initialized(3, "2025-11-25"),
            &initialized(4, "2025-11-25"),
            &initialized(5, "2025-11-25"),
            &initialized(6, "2025-11-25"),
            &initialized(7, "2025-11-25"),
            r#"{"id": 8, "jsonrpc": "2.0", "result": {}}"#,
            &format!(
                r#"{{"id": 9, "jsonrpc": "2.0", "result": {}}}"#,
                discover_result()
            ),
            r#"{"error": {"code": -32601, "message": "Method not found"}, "id": 10, "jsonrpc": "2.0"}"#,
        ],
    );
}

/// MCP-6. Every modern result carries its result type and the
/// server's name, and the methods the modern revision removed are
/// not found.
#[test]
fn modern_requests_are_served_statelessly() {
    let request = |id: u32, method: &str, rest: &str| {
        format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{{{META}{rest}}}}}"#)
    };
    let refused_text = r#""content": [{"text": "detect takes exactly one of trace and path", "type": "text"}], "isError": true"#;
    expect_lines(
        &[
            &request(1, "server/discover", ""),
            &request(2, "tools/list", ""),
            &request(3, "tools/call", r#","name":"detect","arguments":{}"#),
            &request(4, "ping", ""),
            &request(5, "initialize", r#","protocolVersion":"2025-11-25""#),
            &request(6, "tools/call", r#","name":"nope""#),
        ],
        &[
            &format!(
                r#"{{"id": 1, "jsonrpc": "2.0", "result": {}}}"#,
                discover_result()
            ),
            &format!(
                r#"{{"id": 2, "jsonrpc": "2.0", "result": {{{}, "cacheScope": "public", "resultType": "complete", "tools": {TOOLS}, "ttlMs": 3600000}}}}"#,
                modern_meta()
            ),
            &format!(
                r#"{{"id": 3, "jsonrpc": "2.0", "result": {{{}, {refused_text}, "resultType": "complete"}}}}"#,
                modern_meta()
            ),
            r#"{"error": {"code": -32601, "message": "Method not found"}, "id": 4, "jsonrpc": "2.0"}"#,
            r#"{"error": {"code": -32601, "message": "Method not found"}, "id": 5, "jsonrpc": "2.0"}"#,
            r#"{"error": {"code": -32602, "data": {"tool": "nope"}, "message": "Unknown tool"}, "id": 6, "jsonrpc": "2.0"}"#,
        ],
    );
}

/// MCP-7. The tool list reads back as two tools in order, and the
/// scenario values are the ones the library names, in its order.
#[test]
fn the_tool_list_names_two_tools_and_the_library_scenarios() {
    let response = answer_value(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    let tools = response
        .get("result")
        .and_then(|result| result.get("tools"))
        .and_then(Value::as_list)
        .expect("a tool list");
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool.get("name").and_then(Value::as_str).expect("a name"))
        .collect();
    assert_eq!(names, vec!["detect", "intervene"]);
    let schema = |index: usize| {
        tools
            .get(index)
            .and_then(|tool| tool.get("inputSchema"))
            .expect("an input schema")
    };
    assert!(schema(0).get("required").is_none());
    let scenarios: Vec<&str> = schema(1)
        .get("properties")
        .and_then(|properties| properties.get("scenario"))
        .and_then(|scenario| scenario.get("enum"))
        .and_then(Value::as_list)
        .expect("a scenario enum")
        .iter()
        .map(|item| item.as_str().expect("a name"))
        .collect();
    assert_eq!(scenarios, scenario_names());
}

/// MCP-8. Params that break the call request schema and unknown
/// tools are JSON-RPC errors, and absent arguments stand as empty.
#[test]
fn call_params_that_break_the_schema_answer_32602() {
    let invalid = |id: u32| {
        format!(
            r#"{{"error": {{"code": -32602, "message": "Invalid params"}}, "id": {id}, "jsonrpc": "2.0"}}"#
        )
    };
    let unknown = |id: u32, name: &str| {
        format!(
            r#"{{"error": {{"code": -32602, "data": {{"tool": "{name}"}}, "message": "Unknown tool"}}, "id": {id}, "jsonrpc": "2.0"}}"#
        )
    };
    let scenario_list = "fixation-clears-on-nudge, loop-clears-on-nudge, loop-needs-fork, loop-needs-sharper, loop-needs-subtask and loop-never-clears";
    expect_lines(
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"nope","arguments":{}}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"Detect","arguments":{}}}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":5,"arguments":{}}}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"arguments":{}}}"#,
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call"}"#,
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"detect","arguments":[]}}"#,
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"detect","arguments":null}}"#,
            r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"intervene"}}"#,
        ],
        &[
            &unknown(1, "nope"),
            &unknown(2, "Detect"),
            &invalid(3),
            &invalid(4),
            &invalid(5),
            &invalid(6),
            &invalid(7),
            &format!(
                r#"{{"id": 8, "jsonrpc": "2.0", "result": {{"content": [{{"text": "scenario must be one of {scenario_list}", "type": "text"}}], "isError": true}}}}"#
            ),
        ],
    );
}

/// MCP-9. A call that runs answers the document the command prints,
/// as the command prints it, inline, by path, and for intervene with
/// and without fixtures.
#[test]
fn a_call_that_runs_answers_what_the_command_prints() {
    let inline_text = success(&call(
        1,
        "detect",
        &format!(r#"{{"trace":{}}}"#, inline("examples/looping_trace.json")),
    ));
    assert_eq!(inline_text, committed("examples/looping_detections.json"));
    let by_path = success(&call(
        2,
        "detect",
        r#"{"path":"examples/fixation_trace.json","format":"trace"}"#,
    ));
    let cli = run_cli_at_root(&["detect", "--trace", "examples/fixation_trace.json"]);
    assert_eq!(cli.code, 0);
    assert_eq!(by_path, cli.stdout);
    let session = success(&call(3, "intervene", r#"{"scenario":"loop-needs-fork"}"#));
    assert_eq!(
        session,
        committed("examples/scenarios/loop-needs-fork.json")
    );
    let with_fixtures = success(&call(
        4,
        "intervene",
        r#"{"scenario":"loop-needs-sharper","fixtures":"fixtures"}"#,
    ));
    let cli = run_cli_at_root(&[
        "intervene",
        "--scenario",
        "loop-needs-sharper",
        "--fixtures",
        "fixtures",
    ]);
    assert_eq!(cli.code, 0);
    assert_eq!(with_fixtures, cli.stdout);
    assert_ne!(
        with_fixtures,
        committed("examples/scenarios/loop-needs-sharper.json"),
        "the fixtures reach the session"
    );
}

/// MCP-10. A refusal at status 2 and at status 1 answers the text of
/// the command's one error line, and the server serves on.
#[test]
fn a_refusal_answers_the_text_of_the_command_error_line() {
    let cli_refusal = |args: &[&str], status: i32| {
        let out = run_cli_at_root(args);
        assert_eq!(out.code, status, "{args:?}");
        assert_eq!(out.stdout, "");
        out.stderr
            .strip_prefix("error: ")
            .and_then(|rest| rest.strip_suffix('\n'))
            .expect("one error line")
            .to_string()
    };
    let missing = "target/mcp_missing_trace.json";
    assert_eq!(
        refusal(&call(
            1,
            "detect",
            &format!(r#"{{"path":{}}}"#, quoted(missing))
        )),
        cli_refusal(&["detect", "--trace", missing], 2)
    );
    let broken = r#"{"trace_id":"t","tools_available":[],"events":[]}"#;
    let broken_file = scratch_file("mcp-broken", "broken.json", broken);
    assert_eq!(
        refusal(&call(2, "detect", &format!(r#"{{"trace":{broken}}}"#))),
        cli_refusal(&["detect", "--trace", &broken_file], 2)
    );
    let deep_file = scratch_file(
        "mcp-deep",
        "deep.json",
        &format!("{}{}", "[".repeat(10000), "]".repeat(10000)),
    );
    assert_eq!(
        refusal(&call(
            3,
            "detect",
            &format!(r#"{{"path":{}}}"#, quoted(&deep_file))
        )),
        cli_refusal(&["detect", "--trace", &deep_file], 1)
    );
    let no_dir = "target/mcp_no_fixtures";
    assert_eq!(
        refusal(&call(
            4,
            "intervene",
            &format!(r#"{{"scenario":"loop-needs-fork","fixtures":"{no_dir}"}}"#)
        )),
        cli_refusal(
            &[
                "intervene",
                "--scenario",
                "loop-needs-fork",
                "--fixtures",
                no_dir
            ],
            2
        )
    );
    let served = serve(&format!(
        "{}\n{}\n",
        call(5, "detect", &format!(r#"{{"path":{}}}"#, quoted(missing))),
        r#"{"jsonrpc":"2.0","id":6,"method":"ping"}"#
    ));
    assert!(
        served
            .stdout
            .ends_with("{\"id\": 6, \"jsonrpc\": \"2.0\", \"result\": {}}\n"),
        "the server serves on after a refusal"
    );
}

/// MCP-11. Each argument rule is refused at its edge, in the order
/// the contract states, and a null argument stands as absent.
#[test]
fn each_argument_rule_is_refused_at_its_edge() {
    let looping = inline("examples/looping_trace.json");
    let detect = |arguments: &str| refusal(&call(1, "detect", arguments));
    let intervene = |arguments: &str| refusal(&call(1, "intervene", arguments));
    assert_eq!(
        detect(r#"{"path":"examples/looping_trace.json","fromat":"trace"}"#),
        "unknown argument fromat, detect takes trace, path, format and progress"
    );
    assert_eq!(
        detect(r#"{"bogus":null}"#),
        "unknown argument bogus, detect takes trace, path, format and progress"
    );
    assert_eq!(
        detect(&format!(
            r#"{{"trace":{looping},"path":"examples/looping_trace.json"}}"#
        )),
        "detect takes exactly one of trace and path"
    );
    assert_eq!(detect("{}"), "detect takes exactly one of trace and path");
    assert_eq!(
        detect(r#"{"trace":null,"path":null}"#),
        "detect takes exactly one of trace and path"
    );
    assert_eq!(detect(r#"{"trace":[]}"#), "trace must be a JSON object");
    assert_eq!(detect(r#"{"path":""}"#), "path must be a non-empty string");
    assert_eq!(detect(r#"{"path":7}"#), "path must be a non-empty string");
    // Altered by the observability slice, OBS-6, a named consequence
    // of the otel format joining the spoken list before auto.
    assert_eq!(
        detect(r#"{"path":"examples/looping_trace.json","format":"Trace"}"#),
        "format must be one of trace, openai, anthropic, otel and auto"
    );
    assert_eq!(
        detect(r#"{"path":"examples/looping_trace.json","format":1}"#),
        "format must be one of trace, openai, anthropic, otel and auto"
    );
    assert_eq!(
        detect(
            r#"{"path":"examples/looping_trace.json","format":"openai","progress":"tool_result"}"#
        ),
        "progress must be one of tool-result and call-result"
    );
    assert_eq!(
        detect(&format!(r#"{{"trace":{looping},"format":"auto"}}"#)),
        "format auto reads a file, so it takes path and not trace"
    );
    assert_eq!(
        detect(r#"{"path":"examples/looping_trace.json","progress":"tool-result"}"#),
        "progress applies only to an imported format, not to the trace format"
    );
    assert_eq!(
        detect(
            r#"{"path":"examples/looping_trace.json","format":"trace","progress":"call-result"}"#
        ),
        "progress applies only to an imported format, not to the trace format"
    );
    let scenario_rule = "scenario must be one of fixation-clears-on-nudge, loop-clears-on-nudge, loop-needs-fork, loop-needs-sharper, loop-needs-subtask and loop-never-clears";
    assert_eq!(intervene("{}"), scenario_rule);
    assert_eq!(
        intervene(r#"{"scenario":"Loop-Needs-Fork"}"#),
        scenario_rule
    );
    assert_eq!(intervene(r#"{"scenario":5}"#), scenario_rule);
    assert_eq!(
        intervene(r#"{"scenario":"loop-needs-fork","fixtures":""}"#),
        "fixtures must be a non-empty string"
    );
    assert_eq!(
        intervene(r#"{"scenario":"loop-needs-fork","extra":1}"#),
        "unknown argument extra, intervene takes scenario and fixtures"
    );
    assert_eq!(
        success(&call(
            2,
            "detect",
            &format!(r#"{{"trace":{looping},"path":null,"format":null,"progress":null}}"#)
        )),
        committed("examples/looping_detections.json")
    );
    assert_eq!(
        success(&call(
            3,
            "intervene",
            r#"{"scenario":"loop-needs-fork","fixtures":null}"#
        )),
        committed("examples/scenarios/loop-needs-fork.json")
    );
}

/// The structured content of a detect call that ran.
fn detect_document(arguments: &str) -> Value {
    json::parse(&success(&call(1, "detect", arguments))).expect("document parses")
}

fn detections(document: &Value) -> &Vec<Value> {
    document
        .get("detections")
        .and_then(Value::as_list)
        .expect("a detections list")
}

fn trace_id(document: &Value) -> &str {
    document
        .get("trace_id")
        .and_then(Value::as_str)
        .expect("a trace id")
}

fn shapes(document: &Value) -> Vec<&str> {
    detections(document)
        .iter()
        .map(|item| item.get("shape").and_then(Value::as_str).expect("a shape"))
        .collect()
}

/// MCP-12. The formats read inline and by path as the importer
/// obligations state.
#[test]
fn the_formats_read_inline_and_by_path_as_the_importer_states() {
    let inline_openai = detect_document(&format!(
        r#"{{"trace":{},"format":"openai"}}"#,
        openai_loop_log()
    ));
    assert_eq!(trace_id(&inline_openai), "inline");
    assert_eq!(shapes(&inline_openai), vec!["looping"]);
    let inline_anthropic = detect_document(&format!(
        r#"{{"trace":{},"format":"anthropic"}}"#,
        anthropic_loop_log()
    ));
    assert_eq!(trace_id(&inline_anthropic), "inline");
    assert_eq!(shapes(&inline_anthropic), vec!["looping"]);
    assert_eq!(
        refusal(&call(
            1,
            "detect",
            &format!(r#"{{"trace":{},"format":"anthropic"}}"#, openai_loop_log())
        )),
        "log holds no tool calls in the anthropic format"
    );
    let log = scratch_file("mcp-formats", "openai-loop.json", &openai_loop_log());
    let by_openai = detect_document(&format!(r#"{{"path":{},"format":"openai"}}"#, quoted(&log)));
    let by_auto = detect_document(&format!(r#"{{"path":{},"format":"auto"}}"#, quoted(&log)));
    assert_eq!(trace_id(&by_openai), "openai-loop");
    assert_eq!(by_openai, by_auto);
    let fixation = scratch_file("mcp-formats", "fixation.json", &openai_fixation_log());
    let tool_result = detect_document(&format!(
        r#"{{"path":{},"format":"openai"}}"#,
        quoted(&fixation)
    ));
    let named = detect_document(&format!(
        r#"{{"path":{},"format":"openai","progress":"tool-result"}}"#,
        quoted(&fixation)
    ));
    let call_result = detect_document(&format!(
        r#"{{"path":{},"format":"auto","progress":"call-result"}}"#,
        quoted(&fixation)
    ));
    assert_eq!(shapes(&tool_result), vec!["tool_fixation"]);
    assert_eq!(tool_result, named, "tool-result is the default rule");
    assert!(detections(&call_result).is_empty());
    let trace_read = detect_document(r#"{"path":"examples/looping_trace.json"}"#);
    let auto_read = detect_document(r#"{"path":"examples/looping_trace.json","format":"auto"}"#);
    assert_eq!(trace_read, auto_read);
    assert_eq!(
        refusal(&call(
            1,
            "detect",
            r#"{"path":"examples/looping_trace.json","format":"auto","progress":"call-result"}"#
        )),
        "progress applies only to an imported format, not to the trace format"
    );
    let neither = scratch_file("mcp-formats", "neither.json", r#"{"hello":"world"}"#);
    assert_eq!(
        refusal(&call(
            1,
            "detect",
            &format!(r#"{{"path":{},"format":"auto"}}"#, quoted(&neither))
        )),
        format!("log file is in no format auto reads, {neither}")
    );
}

/// MCP-13. A response standard output cannot take ends the server at
/// status 1 with one error line.
#[test]
fn a_closed_stdout_ends_the_server_at_status_1() {
    let (code, stderr) = run_with_a_closed_stdout(
        &["mcp"],
        b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n",
    );
    assert_eq!(code, 1);
    assert_eq!(stderr, closed_stdout_line());
}

/// MCP-14. The subcommand prints its own help, the root help names
/// it, and it takes no argument.
#[test]
fn the_subcommand_prints_its_help_and_takes_no_argument() {
    let help = run_cli_at_root(&["mcp", "--help"]);
    assert_eq!(help.code, 0);
    assert_eq!(
        help.stdout,
        "Serve the Model Context Protocol over standard input and output\n\nUsage: westering mcp\n\nOptions:\n  -h, --help  Print help\n"
    );
    let root_help = run_cli_at_root(&["--help"]);
    assert!(root_help.stdout.contains(
        "\n  intervene  Run a scripted sandbox session\n  mcp        Serve the Model Context Protocol over standard input and output\n\nOptions:"
    ));
    let extra = run_cli_at_root(&["mcp", "extra"]);
    assert_eq!(extra.code, 2);
    assert_eq!(extra.stdout, "");
}

/// MCP-17. An id is echoed as the value the reader parses it to, in
/// the printer's form. The float 1E2 comes back as 100.0, the integer
/// -0 as 0, and an unpaired surrogate escape as U+FFFD, which the
/// printer writes as the escape \ufffd, alone or inside other text. A
/// paired surrogate escape stands as the one character it names.
#[test]
fn an_id_is_echoed_in_the_printer_form_of_its_parsed_value() {
    let pong = |id: &str| format!(r#"{{"id": {id}, "jsonrpc": "2.0", "result": {{}}}}"#);
    expect_lines(
        &[
            r#"{"jsonrpc":"2.0","id":1E2,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":-0,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":"\ud800","method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":"a\udc00b","method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":"\ud83d\ude00","method":"ping"}"#,
        ],
        &[
            &pong("100.0"),
            &pong("0"),
            &pong(r#""\ufffd""#),
            &pong(r#""a\ufffdb""#),
            &pong(r#""\ud83d\ude00""#),
        ],
    );
    let replaced = answer_value(r#"{"jsonrpc":"2.0","id":"\ud800","method":"ping"}"#);
    assert_eq!(
        replaced.get("id"),
        Some(&Value::Str("\u{fffd}".to_string()))
    );
    let paired = answer_value(r#"{"jsonrpc":"2.0","id":"\ud83d\ude00","method":"ping"}"#);
    assert_eq!(paired.get("id"), Some(&Value::Str("\u{1f600}".to_string())));
}

/// MCP-17. Of the legacy results only the server/discover result
/// carries resultType, and every modern result carries it.
#[test]
fn only_the_legacy_discover_result_carries_a_result_type() {
    let looping = inline("examples/looping_trace.json");
    let legacy = [
        (
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#.to_string(),
            false,
        ),
        (r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#.to_string(), false),
        (r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#.to_string(), false),
        (call(4, "detect", &format!(r#"{{"trace":{looping}}}"#)), false),
        (call(5, "detect", "{}"), false),
        (call(6, "intervene", r#"{"scenario":"loop-needs-fork"}"#), false),
        (r#"{"jsonrpc":"2.0","id":7,"method":"server/discover"}"#.to_string(), true),
    ];
    let modern = |id: u32, method: &str, rest: &str| {
        format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{{{META}{rest}}}}}"#)
    };
    let requests: Vec<(String, bool)> = legacy
        .into_iter()
        .chain([
            (modern(8, "server/discover", ""), true),
            (modern(9, "tools/list", ""), true),
            (
                modern(10, "tools/call", r#","name":"detect","arguments":{}"#),
                true,
            ),
        ])
        .collect();
    let input: String = requests
        .iter()
        .map(|(line, _)| format!("{line}\n"))
        .collect();
    let served = serve(&input);
    assert_eq!((served.code, served.stderr.as_str()), (0, ""));
    let lines: Vec<&str> = served.stdout.lines().collect();
    assert_eq!(lines.len(), requests.len());
    for ((request, carries), line) in requests.iter().zip(lines) {
        let response = json::parse(line).expect("response parses");
        let result = response.get("result").expect("a result");
        assert_eq!(
            result.get("resultType").and_then(Value::as_str),
            carries.then_some("complete"),
            "{request}"
        );
    }
}

/// MCP-18. A byte that is not UTF-8 inside a string member makes the
/// line no UTF-8, so it is answered with -32700 under the id null, in
/// params and in the id alike, where a server that decoded the line
/// with replacement characters would answer the request. The server
/// serves the next line.
#[test]
fn a_non_utf8_byte_inside_a_string_answers_a_parse_error() {
    let parse_error =
        r#"{"error": {"code": -32700, "message": "Parse error"}, "id": null, "jsonrpc": "2.0"}"#;
    let mut input: Vec<u8> = Vec::new();
    input.extend_from_slice(
        b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":{\"x\":\"\xff\"}}\n",
    );
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":\"a\xc3\",\"method\":\"ping\"}\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}\n");
    let served = serve_bytes(&input);
    assert_eq!(
        served.stdout,
        format!(
            "{parse_error}\n{parse_error}\n{}\n",
            r#"{"id": 3, "jsonrpc": "2.0", "result": {}}"#
        )
    );
    assert_eq!(served.stderr, "");
    assert_eq!(served.code, 0);
}

/// MCP-18. A `_meta` that holds the version member as null is modern
/// under MCP-4, so it is answered with -32022 and `requested` of
/// `null` before its method is read, while a `_meta` without the
/// member leaves the request legacy.
#[test]
fn a_null_meta_version_is_modern_and_unsupported() {
    let unsupported = |id: u32| {
        format!(
            r#"{{"error": {{"code": -32022, "data": {{"requested": "null", "supported": ["2026-07-28"]}}, "message": "Unsupported protocol version"}}, "id": {id}, "jsonrpc": "2.0"}}"#
        )
    };
    let null_version = r#""_meta":{"io.modelcontextprotocol/protocolVersion":null}"#;
    expect_lines(
        &[
            &format!(r#"{{"jsonrpc":"2.0","id":1,"method":"ping","params":{{{null_version}}}}}"#),
            &format!(
                r#"{{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{{{null_version}}}}}"#
            ),
            r#"{"jsonrpc":"2.0","id":3,"method":"ping","params":{"_meta":{}}}"#,
        ],
        &[
            &unsupported(1),
            &unsupported(2),
            r#"{"id": 3, "jsonrpc": "2.0", "result": {}}"#,
        ],
    );
}
