//! The Model Context Protocol server behind `westering mcp`.
//!
//! The server reads JSON-RPC 2.0 messages from standard input, one
//! message per line, and writes each response as one line to
//! standard output, the compact printer's text with its keys in
//! sorted order. It serves the detect and intervene commands as two
//! tools, and a tool call answers the document the command prints
//! for the same input, or the text of the one error line the
//! command prints for a refusal.
//!
//! The server holds no state between lines. A request that names a
//! protocol version in its `_meta` is served under the stateless
//! revision 2026-07-28, and every other request is served under the
//! revisions that open with `initialize`, so one process answers
//! clients of both eras. Nothing here reads a clock, the network,
//! or the environment, and the same input always prints the same
//! bytes.

use std::io::{BufRead, Write};
use std::path::Path;

use westering::import::{self, Format, ProgressRule, Sniffed};
use westering::json::{self, Value};
use westering::{Trace, scenario_names};

use super::{Uncaught, detect_document, document_text, intervene_document, read_trace_file};

/// The one modern revision the server serves, named on each request
/// under the version member of `_meta`.
const MODERN_VERSION: &str = "2026-07-28";

/// The legacy revision `initialize` answers with when the client
/// asks for one the server does not serve.
const LATEST_LEGACY_VERSION: &str = "2025-11-25";

/// The legacy revisions `initialize` echoes back.
const LEGACY_VERSIONS: [&str; 3] = [LATEST_LEGACY_VERSION, "2025-06-18", "2025-03-26"];

/// The `_meta` member a modern request names its version under.
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";

/// The `_meta` member a modern result names the server under.
const SERVER_INFO_KEY: &str = "io.modelcontextprotocol/serverInfo";

/// How long a client may keep the discover result and the tool
/// list, in milliseconds. Both are fixed for a given binary.
const TTL_MS: i64 = 3_600_000;

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const UNSUPPORTED_VERSION: i64 = -32022;

/// The argument names the detect tool takes.
const DETECT_ARGUMENTS: [&str; 4] = ["trace", "path", "format", "progress"];

/// The argument names the intervene tool takes.
const INTERVENE_ARGUMENTS: [&str; 2] = ["scenario", "fixtures"];

const PROGRESS_ON_TRACE: &str =
    "progress applies only to an imported format, not to the trace format";
const AUTO_INLINE: &str = "format auto reads a file, so it takes path and not trace";

/// Serve until standard input ends, and answer the exit status.
///
/// A response standard output cannot take ends the server as an
/// internal failure, at status 1 with one error line, since the
/// write fails during the run and not at an exit flush.
pub(crate) fn serve() -> anyhow::Result<i32> {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut line: Vec<u8> = Vec::new();
    loop {
        line.clear();
        let read = input
            .read_until(b'\n', &mut line)
            .map_err(|error| anyhow::Error::new(Uncaught(format!("stdin: {}", error))))?;
        if read == 0 {
            return Ok(0);
        }
        if let Some(response) = answer_line(&line) {
            write_line(&(json::to_compact_string(&response) + "\n"))?;
        }
    }
}

/// Write one response line and flush it, so the client reads it
/// before the server reads the next line.
fn write_line(text: &str) -> anyhow::Result<()> {
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    lock.write_all(text.as_bytes())
        .and_then(|()| lock.flush())
        .map_err(|error| anyhow::Error::new(Uncaught(format!("stdout: {}", error))))
}

/// The response to one input line, or none for a blank line and a
/// notification.
fn answer_line(bytes: &[u8]) -> Option<Value> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Some(error_response(
            Value::Null,
            PARSE_ERROR,
            "Parse error",
            None,
        ));
    };
    if text
        .trim_matches(|ch| matches!(ch, ' ' | '\t' | '\r' | '\n'))
        .is_empty()
    {
        return None;
    }
    match json::parse(text) {
        Ok(message) => answer_message(&message),
        Err(_) => Some(error_response(
            Value::Null,
            PARSE_ERROR,
            "Parse error",
            None,
        )),
    }
}

/// Whether a value may stand as a request id, a string, an integer,
/// or a finite float, so every id the server echoes prints as JSON.
fn valid_id(id: &Value) -> bool {
    match id {
        Value::Str(_) | Value::Int(_) => true,
        Value::Float(number) => number.is_finite(),
        _ => false,
    }
}

fn invalid_request(id: Value) -> Option<Value> {
    Some(error_response(id, INVALID_REQUEST, "Invalid Request", None))
}

/// The response to one parsed message. A well formed message with
/// no id member is a notification, and no notification is answered.
fn answer_message(message: &Value) -> Option<Value> {
    if !message.is_object() {
        return invalid_request(Value::Null);
    }
    let method = match (message.get("jsonrpc"), message.get("method")) {
        (Some(Value::Str(version)), Some(Value::Str(method))) if version == "2.0" => Some(method),
        _ => None,
    };
    let Some(id) = message.get("id") else {
        return match method {
            Some(_) => None,
            None => invalid_request(Value::Null),
        };
    };
    if !valid_id(id) {
        return invalid_request(Value::Null);
    }
    let Some(method) = method else {
        return invalid_request(id.clone());
    };
    let params = message.get("params");
    match params {
        None | Some(Value::Object(_)) => {}
        Some(Value::List(_)) => {
            return Some(error_response(
                id.clone(),
                INVALID_PARAMS,
                "Invalid params",
                None,
            ));
        }
        Some(_) => return invalid_request(id.clone()),
    }
    let version = params
        .and_then(|params| params.get("_meta"))
        .and_then(|meta| meta.get(VERSION_KEY));
    let answer = match version {
        Some(version) => answer_modern(method, version, params),
        None => answer_legacy(method, params),
    };
    Some(match answer {
        Ok(result) => Value::object(vec![
            ("jsonrpc".to_string(), Value::Str("2.0".to_string())),
            ("id".to_string(), id.clone()),
            ("result".to_string(), result),
        ]),
        Err(failure) => error_response(id.clone(), failure.code, failure.message, failure.data),
    })
}

/// A JSON-RPC error a request is answered with.
struct Failure {
    code: i64,
    message: &'static str,
    data: Option<Value>,
}

fn failure(code: i64, message: &'static str) -> Failure {
    Failure {
        code,
        message,
        data: None,
    }
}

fn error_response(id: Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut error = vec![
        ("code".to_string(), Value::int(code)),
        ("message".to_string(), Value::Str(message.to_string())),
    ];
    if let Some(data) = data {
        error.push(("data".to_string(), data));
    }
    Value::object(vec![
        ("jsonrpc".to_string(), Value::Str("2.0".to_string())),
        ("id".to_string(), id),
        ("error".to_string(), Value::object(error)),
    ])
}

fn text(value: &str) -> Value {
    Value::Str(value.to_string())
}

fn entry(key: &str, value: Value) -> (String, Value) {
    (key.to_string(), value)
}

fn server_info() -> Value {
    Value::object(vec![
        entry("name", text("westering")),
        entry("version", text(env!("CARGO_PKG_VERSION"))),
    ])
}

fn capabilities() -> Value {
    Value::object(vec![entry("tools", Value::object(Vec::new()))])
}

/// The discover result, its fields named by the modern revision.
fn discover_entries() -> Vec<(String, Value)> {
    vec![
        entry("supportedVersions", Value::List(vec![text(MODERN_VERSION)])),
        entry("capabilities", capabilities()),
        entry("ttlMs", Value::int(TTL_MS)),
        entry("cacheScope", text("public")),
    ]
}

/// A result under the modern revision, which carries its result
/// type and names the server in its `_meta`.
fn modern_result(mut entries: Vec<(String, Value)>) -> Value {
    entries.push(entry("resultType", text("complete")));
    entries.push(entry(
        "_meta",
        Value::object(vec![entry(SERVER_INFO_KEY, server_info())]),
    ));
    Value::object(entries)
}

fn answer_modern(method: &str, version: &Value, params: Option<&Value>) -> Result<Value, Failure> {
    if version.as_str() != Some(MODERN_VERSION) {
        let requested = match version {
            Value::Str(requested) => requested.clone(),
            other => json::to_compact_string(other),
        };
        return Err(Failure {
            code: UNSUPPORTED_VERSION,
            message: "Unsupported protocol version",
            data: Some(Value::object(vec![
                entry("requested", Value::Str(requested)),
                entry("supported", Value::List(vec![text(MODERN_VERSION)])),
            ])),
        });
    }
    let entries = match method {
        "server/discover" => discover_entries(),
        "tools/list" => vec![
            entry("tools", tool_list()),
            entry("ttlMs", Value::int(TTL_MS)),
            entry("cacheScope", text("public")),
        ],
        "tools/call" => call_tool(params)?,
        _ => return Err(failure(METHOD_NOT_FOUND, "Method not found")),
    };
    Ok(modern_result(entries))
}

fn answer_legacy(method: &str, params: Option<&Value>) -> Result<Value, Failure> {
    match method {
        "initialize" => {
            let requested = params
                .and_then(|params| params.get("protocolVersion"))
                .and_then(Value::as_str);
            let version = match requested {
                Some(requested) if LEGACY_VERSIONS.contains(&requested) => requested,
                _ => LATEST_LEGACY_VERSION,
            };
            Ok(Value::object(vec![
                entry("protocolVersion", text(version)),
                entry("capabilities", capabilities()),
                entry("serverInfo", server_info()),
            ]))
        }
        "ping" => Ok(Value::object(Vec::new())),
        "tools/list" => Ok(Value::object(vec![entry("tools", tool_list())])),
        "tools/call" => Ok(Value::object(call_tool(params)?)),
        "server/discover" => Ok(modern_result(discover_entries())),
        _ => Err(failure(METHOD_NOT_FOUND, "Method not found")),
    }
}

fn string_list(items: &[&str]) -> Value {
    Value::List(items.iter().map(|item| text(item)).collect())
}

fn property(kind: &str, description: &str) -> Vec<(String, Value)> {
    vec![
        entry("type", text(kind)),
        entry("description", text(description)),
    ]
}

fn annotations() -> Value {
    Value::object(vec![
        entry("readOnlyHint", Value::Bool(true)),
        entry("openWorldHint", Value::Bool(false)),
    ])
}

/// The two tools, detect and then intervene, with their input
/// schemas.
fn tool_list() -> Value {
    let mut format = property(
        "string",
        "How to read the input. trace is the native trace format, openai and anthropic read a tool call log, and auto decides from the file and takes only path.",
    );
    format.push(entry(
        "enum",
        string_list(&["trace", "openai", "anthropic", "auto"]),
    ));
    format.push(entry("default", text("trace")));
    let mut progress = property(
        "string",
        "For a tool call log, the rule that derives progress. tool-result counts a call as progress when its result differs from every earlier result of the same tool, and call-result counts it unless an earlier identical call returned the same result. The default is tool-result.",
    );
    progress.push(entry("enum", string_list(&["tool-result", "call-result"])));
    let detect = Value::object(vec![
        entry("name", text("detect")),
        entry(
            "description",
            text(
                "Run the looping and tool fixation stall detectors over one recorded trace of agent tool calls and return the detections, the document the westering detect command prints. Give the input inline as trace or as a file path as path, exactly one of the two. A relative path is read from the directory the server runs in.",
            ),
        ),
        entry(
            "inputSchema",
            Value::object(vec![
                entry("type", text("object")),
                entry(
                    "properties",
                    Value::object(vec![
                        entry(
                            "trace",
                            Value::object(property(
                                "object",
                                "A native trace document, or a tool call log when format is openai or anthropic, given inline.",
                            )),
                        ),
                        entry(
                            "path",
                            Value::object(property(
                                "string",
                                "Path to a trace file or a tool call log file.",
                            )),
                        ),
                        entry("format", Value::object(format)),
                        entry("progress", Value::object(progress)),
                    ]),
                ),
                entry("additionalProperties", Value::Bool(false)),
            ]),
        ),
        entry("annotations", annotations()),
    ]);
    let mut scenario = property("string", "The scripted scenario to run.");
    scenario.push(entry("enum", string_list(&scenario_names())));
    let intervene = Value::object(vec![
        entry("name", text("intervene")),
        entry(
            "description",
            text(
                "Run one of the six scripted sandbox scenarios against the graded rescue ladder and return the session record, the document the westering intervene command prints. fixtures names a directory of recorded judgment answers to play back.",
            ),
        ),
        entry(
            "inputSchema",
            Value::object(vec![
                entry("type", text("object")),
                entry(
                    "properties",
                    Value::object(vec![
                        entry("scenario", Value::object(scenario)),
                        entry(
                            "fixtures",
                            Value::object(property(
                                "string",
                                "Path to a directory of recorded judgment fixtures.",
                            )),
                        ),
                    ]),
                ),
                entry("required", string_list(&["scenario"])),
                entry("additionalProperties", Value::Bool(false)),
            ]),
        ),
        entry("annotations", annotations()),
    ]);
    Value::List(vec![detect, intervene])
}

/// The result of a tool call, or the JSON-RPC error for params that
/// break the call request schema or name an unknown tool.
fn call_tool(params: Option<&Value>) -> Result<Vec<(String, Value)>, Failure> {
    let Some(Value::Str(name)) = params.and_then(|params| params.get("name")) else {
        return Err(failure(INVALID_PARAMS, "Invalid params"));
    };
    let empty = Value::object(Vec::new());
    let arguments = match params.and_then(|params| params.get("arguments")) {
        None => &empty,
        Some(arguments) if arguments.is_object() => arguments,
        Some(_) => return Err(failure(INVALID_PARAMS, "Invalid params")),
    };
    let outcome = match name.as_str() {
        "detect" => run_detect(arguments),
        "intervene" => run_intervene(arguments),
        _ => {
            return Err(Failure {
                code: INVALID_PARAMS,
                message: "Unknown tool",
                data: Some(Value::object(vec![entry("tool", text(name))])),
            });
        }
    };
    let block = |body: String| {
        Value::List(vec![Value::object(vec![
            entry("type", text("text")),
            entry("text", Value::Str(body)),
        ])])
    };
    Ok(match outcome {
        Ok(document) => vec![
            entry("content", block(document_text(&document))),
            entry("isError", Value::Bool(false)),
            entry("structuredContent", document),
        ],
        Err(refusal) => vec![
            entry("content", block(refusal)),
            entry("isError", Value::Bool(true)),
        ],
    })
}

/// The first argument name the tool does not take, in the order
/// the call wrote its arguments.
fn unknown_argument<'a>(arguments: &'a Value, known: &[&str]) -> Option<&'a str> {
    match arguments {
        Value::Object(entries) => entries
            .iter()
            .map(|(name, _)| name.as_str())
            .find(|name| !known.contains(name)),
        _ => None,
    }
}

/// An argument the call gives, where a null value stands as absent.
fn present<'a>(arguments: &'a Value, name: &str) -> Option<&'a Value> {
    arguments
        .get(name)
        .filter(|value| !matches!(value, Value::Null))
}

/// Where the detect input comes from.
enum Source<'a> {
    Inline(&'a Value),
    File(&'a str),
}

/// How the detect input is read.
#[derive(Clone, Copy, PartialEq)]
enum ReadAs {
    Native,
    Log(Format),
    Auto,
}

/// Run the detect tool. A refusal answers the text of the one
/// error line the command line prints for it.
fn run_detect(arguments: &Value) -> Result<Value, String> {
    if let Some(name) = unknown_argument(arguments, &DETECT_ARGUMENTS) {
        return Err(format!(
            "unknown argument {}, detect takes trace, path, format and progress",
            name
        ));
    }
    let source = match (present(arguments, "trace"), present(arguments, "path")) {
        (Some(document), None) => {
            if !document.is_object() {
                return Err("trace must be a JSON object".to_string());
            }
            Source::Inline(document)
        }
        (None, Some(path)) => match path {
            Value::Str(path) if !path.is_empty() => Source::File(path),
            _ => return Err("path must be a non-empty string".to_string()),
        },
        _ => return Err("detect takes exactly one of trace and path".to_string()),
    };
    let read_as = match present(arguments, "format") {
        None => ReadAs::Native,
        Some(format) => match format.as_str() {
            Some("trace") => ReadAs::Native,
            Some("openai") => ReadAs::Log(Format::Openai),
            Some("anthropic") => ReadAs::Log(Format::Anthropic),
            Some("auto") => ReadAs::Auto,
            _ => {
                return Err("format must be one of trace, openai, anthropic and auto".to_string());
            }
        },
    };
    let progress = match present(arguments, "progress") {
        None => None,
        Some(Value::Str(rule)) if rule == "tool-result" => Some(ProgressRule::ToolResult),
        Some(Value::Str(rule)) if rule == "call-result" => Some(ProgressRule::CallResult),
        Some(_) => return Err("progress must be one of tool-result and call-result".to_string()),
    };
    if read_as == ReadAs::Auto && matches!(source, Source::Inline(_)) {
        return Err(AUTO_INLINE.to_string());
    }
    if read_as == ReadAs::Native && progress.is_some() {
        return Err(PROGRESS_ON_TRACE.to_string());
    }
    let rule = progress.unwrap_or(ProgressRule::ToolResult);
    let refusal = |error: &dyn std::fmt::Display| error.to_string();
    let trace: Trace = match (read_as, source) {
        (ReadAs::Native, Source::Inline(document)) => {
            Trace::from_dict(document).map_err(|error| refusal(&error))?
        }
        (ReadAs::Native, Source::File(path)) => {
            read_trace_file(Path::new(path)).map_err(|error| refusal(&error))?
        }
        (ReadAs::Log(format), Source::Inline(document)) => {
            import::import_log(&json::to_compact_string(document), format, rule, "inline")
                .map_err(|error| refusal(&error))?
        }
        (ReadAs::Log(format), Source::File(path)) => {
            import::load_log(Path::new(path), format, rule).map_err(|error| refusal(&error))?
        }
        (ReadAs::Auto, Source::File(path)) => {
            match import::sniff_file(Path::new(path)).map_err(|error| refusal(&error))? {
                Some(Sniffed::Trace) => {
                    if progress.is_some() {
                        return Err(PROGRESS_ON_TRACE.to_string());
                    }
                    read_trace_file(Path::new(path)).map_err(|error| refusal(&error))?
                }
                Some(Sniffed::Log(format)) => import::load_log(Path::new(path), format, rule)
                    .map_err(|error| refusal(&error))?,
                None => return Err(format!("log file is in no format auto reads, {}", path)),
            }
        }
        (ReadAs::Auto, Source::Inline(_)) => return Err(AUTO_INLINE.to_string()),
    };
    Ok(detect_document(&trace))
}

/// The items joined with commas and a final and.
fn spoken_list(items: &[&str]) -> String {
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_string(),
        Some((last, rest)) => format!("{} and {}", rest.join(", "), last),
    }
}

/// Run the intervene tool. A refusal answers the text of the one
/// error line the command line prints for it.
fn run_intervene(arguments: &Value) -> Result<Value, String> {
    if let Some(name) = unknown_argument(arguments, &INTERVENE_ARGUMENTS) {
        return Err(format!(
            "unknown argument {}, intervene takes scenario and fixtures",
            name
        ));
    }
    let names = scenario_names();
    let scenario = match present(arguments, "scenario") {
        Some(Value::Str(name)) if names.contains(&name.as_str()) => name.as_str(),
        _ => {
            return Err(format!("scenario must be one of {}", spoken_list(&names)));
        }
    };
    let fixtures = match present(arguments, "fixtures") {
        None => None,
        Some(Value::Str(path)) if !path.is_empty() => Some(Path::new(path.as_str())),
        Some(_) => return Err("fixtures must be a non-empty string".to_string()),
    };
    intervene_document(scenario, fixtures).map_err(|error| error.to_string())
}
