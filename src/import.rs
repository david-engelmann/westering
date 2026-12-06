//! Importers from public agent log formats into a trace.
//!
//! A trace needs four things the detectors read, the order of the
//! tool calls, the tool each call used, the call as exact text,
//! and whether the call made progress. Agent logs record the
//! first three and never the fourth, so an importer derives the
//! progress flag from the results the log recorded, under a rule
//! the caller picks and the documentation states.
//!
//! Three log families are read.
//!
//! - [`Format::Openai`] reads OpenAI Chat Completions messages,
//!   where an assistant message carries `tool_calls` and a `tool`
//!   message carries the result, and OpenAI Responses items, the
//!   `function_call` and `function_call_output` items and their
//!   custom tool forms. Lines that wrap an item under a `payload`
//!   field with the type `response_item` are unwrapped first.
//! - [`Format::Anthropic`] reads Anthropic Messages content blocks,
//!   where an assistant message carries `tool_use` blocks and a
//!   user message carries `tool_result` blocks. Lines that wrap a
//!   message under a `message` field, the shape of Claude Code
//!   logs and of streamed JSON output, are unwrapped first.
//! - [`Format::Otel`] reads OpenTelemetry trace exports in OTLP
//!   JSON, where a span marked as a tool execution under the GenAI
//!   or the OpenInference conventions is one call, as the
//!   [`otel`](crate::otel) module states.
//!
//! A log is one JSON document, an array of records or an object
//! that holds them, or JSON Lines with one record on each line.
//! Nothing here touches the network, a clock, or randomness, and
//! the same log always imports to the same trace.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::pyjson::{self, ParseError, Value, int_text_cmp, py_float_repr, py_path_display};
use crate::trace::{Event, Trace};

/// A public log format an importer reads. Later versions may add a
/// format, so a match over the formats needs a wildcard arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Format {
    /// OpenAI Chat Completions messages and Responses items.
    Openai,
    /// Anthropic Messages content blocks.
    Anthropic,
    /// OpenTelemetry trace exports in OTLP JSON.
    Otel,
}

impl Format {
    /// The name the command line spells the format with.
    pub fn name(self) -> &'static str {
        match self {
            Format::Openai => "openai",
            Format::Anthropic => "anthropic",
            Format::Otel => "otel",
        }
    }
}

/// The rule that derives a call's progress flag from the log.
///
/// Under both rules a call whose result the log marks as an error
/// makes no progress, and a call with no result in the log makes
/// no progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressRule {
    /// A call makes progress when its result differs from every
    /// earlier result of the same tool. A tool that answers with
    /// what it already said has told the agent nothing new.
    ToolResult,
    /// A call makes progress unless an earlier call with the same
    /// call text returned the same result. Only an exact repeat
    /// of a call and its answer is no progress.
    CallResult,
}

impl ProgressRule {
    /// The name the command line spells the rule with.
    pub fn name(self) -> &'static str {
        match self {
            ProgressRule::ToolResult => "tool-result",
            ProgressRule::CallResult => "call-result",
        }
    }
}

/// A log the importer refuses. The message is the refusal text,
/// without the error prefix the command line adds.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ImportError(pub String);

/// The failure of reading a log file. A refusal is answered on the
/// usual error path, and a document nested past the reader
/// ceiling is its own kind, as it is for a trace file.
#[derive(Debug, thiserror::Error)]
pub enum LoadLogError {
    /// The log does not hold a session the importer can read.
    #[error("{0}")]
    Import(#[from] ImportError),
    /// The log nests past the reader ceiling.
    #[error("log file is nested too deeply, {0}")]
    TooDeep(String),
}

/// A rendered argument value longer than this many characters is
/// shown shortened in the call text.
const VALUE_SHOWN_WHOLE_MAX: usize = 80;

/// How many leading characters of a shortened value stay in the
/// call text.
const VALUE_PREFIX_CHARS: usize = 60;

/// One tool call as the log records it, before its result is
/// matched to it. A log that records the call's step or progress
/// itself, as a trace westering wrote does, gives them here.
pub(crate) struct Call {
    pub(crate) id: Option<String>,
    pub(crate) tool: String,
    pub(crate) text: String,
    pub(crate) step: Option<String>,
    pub(crate) progress: Option<bool>,
}

/// One recorded result for a call id.
pub(crate) struct Outcome {
    pub(crate) text: String,
    pub(crate) error: bool,
}

/// What the importer gathers from the records of a log.
#[derive(Default)]
pub(crate) struct Gathered {
    pub(crate) goal: Option<String>,
    pub(crate) declared_tools: Vec<String>,
    pub(crate) calls: Vec<Call>,
    pub(crate) outcomes: BTreeMap<String, Outcome>,
    pub(crate) seen_ids: BTreeSet<String>,
}

impl Gathered {
    pub(crate) fn add_call(&mut self, id: Option<String>, tool: String, text: String) {
        // An empty id names no call, so it merges none and matches
        // no result.
        let id = id.filter(|id| !id.is_empty());
        if let Some(id) = &id {
            // A record that repeats a call id, the shape of a
            // streamed message written once per content block,
            // names the same call again and adds no event.
            if !self.seen_ids.insert(id.clone()) {
                return;
            }
        }
        self.calls.push(Call {
            id,
            tool,
            text,
            step: None,
            progress: None,
        });
    }

    pub(crate) fn add_outcome(&mut self, id: Option<String>, text: String, error: bool) {
        if let Some(id) = id.filter(|id| !id.is_empty()) {
            self.outcomes.entry(id).or_insert(Outcome { text, error });
        }
    }

    pub(crate) fn offer_goal(&mut self, text: Option<String>) {
        if self.goal.is_none()
            && let Some(text) = text
            && !text.trim().is_empty()
        {
            self.goal = Some(text);
        }
    }
}

/// Read and import one log file. The trace id is the file name
/// without its last extension, unless the format records one.
///
/// Reading recurses once per container on the deepest path, as
/// [`crate::json::parse`] does, so a document near the ceiling needs
/// a thread stack far larger than the default. The command line runs
/// on a thread with a stack of 512 MiB for that reason.
pub fn load_log(path: &Path, format: Format, rule: ProgressRule) -> Result<Trace, LoadLogError> {
    let file = read_log_file(path)?;
    import_records(&file.records, format, rule, &file.trace_id).map_err(|error| file.refusal(error))
}

/// The records of a log file, with the path as a refusal names it
/// and the trace id its file name gives.
pub(crate) struct LogFile {
    pub(crate) records: Vec<Value>,
    pub(crate) display: String,
    pub(crate) trace_id: String,
}

impl LogFile {
    /// An import refusal of this file, naming its path.
    pub(crate) fn refusal(&self, ImportError(message): ImportError) -> LoadLogError {
        LoadLogError::Import(ImportError(format!("{}, {}", message, self.display)))
    }
}

/// Read a log file into its records, refusing it as the log reader
/// refuses a file it cannot read, decode or parse.
pub(crate) fn read_log_file(path: &Path) -> Result<LogFile, LoadLogError> {
    let display = py_path_display(path);
    let bytes = std::fs::read(path)
        .map_err(|_| ImportError(format!("log file cannot be read, {}", display)))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| ImportError(format!("log file is not valid UTF-8, {}", display)))?;
    let trace_id = path
        .file_stem()
        .map(|stem| py_path_display(Path::new(stem)))
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "imported".to_string());
    let records = read_records(&text).map_err(|failure| record_refusal(failure, &display))?;
    Ok(LogFile {
        records,
        display,
        trace_id,
    })
}

/// Import the text of a log held in memory.
///
/// The text is one JSON document or JSON Lines. The refusal of a
/// log with no tool calls names the format, so a log read under
/// the wrong format says so.
///
/// Reading recurses once per container on the deepest path, as
/// [`crate::json::parse`] does, so a document near the ceiling needs
/// a thread stack far larger than the default. The command line runs
/// on a thread with a stack of 512 MiB for that reason.
pub fn import_log(
    text: &str,
    format: Format,
    rule: ProgressRule,
    trace_id: &str,
) -> Result<Trace, ImportError> {
    let records = read_records(text).map_err(|failure| match failure {
        RecordFailure::TooDeep => ImportError("log is nested too deeply".to_string()),
        RecordFailure::NotJson => ImportError("log is not valid JSON or JSON Lines".to_string()),
        RecordFailure::BadLine(number) => {
            ImportError(format!("log line {} is not valid JSON", number))
        }
    })?;
    import_records(&records, format, rule, trace_id)
}

/// What the auto format reads a file as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sniffed {
    /// A native trace, read by the trace reader with its own
    /// refusals.
    Trace,
    /// A log in one of the importer formats.
    Log(Format),
}

/// Decide what a file holds for the auto format. A file whose one
/// document is an object holding trace_id and events is a native
/// trace. Otherwise it is anthropic when the anthropic reader finds
/// a tool call in it, and then openai when the openai reader finds
/// one, so a file sniffed as a format always imports in it. A file
/// that is none of these sniffs as None, and a file that cannot be read or
/// parsed is refused exactly as the log reader refuses it.
///
/// Reading recurses once per container on the deepest path, as
/// [`crate::json::parse`] does, so a document near the ceiling needs
/// a thread stack far larger than the default. The command line runs
/// on a thread with a stack of 512 MiB for that reason.
pub fn sniff_file(path: &Path) -> Result<Option<Sniffed>, LoadLogError> {
    let display = py_path_display(path);
    let bytes = std::fs::read(path)
        .map_err(|_| ImportError(format!("log file cannot be read, {}", display)))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| ImportError(format!("log file is not valid UTF-8, {}", display)))?;
    let documents = read_records(&text).map_err(|failure| record_refusal(failure, &display))?;
    Ok(sniff_documents(&documents))
}

/// The refusal for a file that [`sniff_file`] reads as neither a
/// native trace nor a log in a format it knows. The path is named as
/// the trace reader names it.
pub fn no_format_refusal(path: &Path) -> ImportError {
    ImportError(format!(
        "log file is in no format auto reads, {}",
        py_path_display(path)
    ))
}

/// Read, sniff and import one file in a single pass, so non
/// rewindable inputs such as pipes work under the auto format.
///
/// Reading recurses once per container on the deepest path, as
/// [`crate::json::parse`] does, so a document near the ceiling needs
/// a thread stack far larger than the default. The command line runs
/// on a thread with a stack of 512 MiB for that reason.
pub fn load_auto(
    path: &Path,
    progress: Option<ProgressRule>,
) -> Result<(Trace, Option<Vec<crate::otel::ToolSpan>>), LoadLogError> {
    let file = read_log_file(path)?;
    let rule = progress.unwrap_or(ProgressRule::ToolResult);
    match sniff_documents(&file.records) {
        Some(Sniffed::Trace) => {
            if progress.is_some() {
                return Err(LoadLogError::Import(ImportError(
                    "progress applies only to an imported format, not to the trace format"
                        .to_string(),
                )));
            }
            let [document] = file.records.as_slice() else {
                return Err(LoadLogError::Import(ImportError(format!(
                    "log file is in no format auto reads, {}",
                    file.display
                ))));
            };
            Trace::from_dict(document)
                .map(|trace| (trace, None))
                .map_err(|error| LoadLogError::Import(ImportError(error.0)))
        }
        Some(Sniffed::Log(Format::Otel)) => {
            crate::otel::import_documents(&file.records, rule, &file.trace_id)
                .map(|read| (read.trace, Some(read.spans)))
                .map_err(|error| file.refusal(error))
        }
        Some(Sniffed::Log(format)) => {
            import_records(&file.records, format, rule, &file.trace_id)
                .map(|trace| (trace, None))
                .map_err(|error| file.refusal(error))
        }
        None => Err(LoadLogError::Import(ImportError(format!(
            "log file is in no format auto reads, {}",
            file.display
        )))),
    }
}

fn sniff_documents(documents: &[Value]) -> Option<Sniffed> {
    if let [document] = documents
        && document.get("trace_id").is_some()
        && document.get("events").is_some()
    {
        return Some(Sniffed::Trace);
    }
    // A format is named only when its own reader finds a tool call in
    // the file, so a file auto names always imports in that format.
    // The otel reader is asked last, so a file the two message
    // readers named before it was added is named as before.
    [Format::Anthropic, Format::Openai]
        .into_iter()
        .find(|format| !gather(documents, *format).calls.is_empty())
        .or_else(|| crate::otel::finds_tool_call(documents).then_some(Format::Otel))
        .map(Sniffed::Log)
}

fn record_refusal(failure: RecordFailure, display: &str) -> LoadLogError {
    match failure {
        RecordFailure::TooDeep => LoadLogError::TooDeep(display.to_string()),
        RecordFailure::NotJson => LoadLogError::Import(ImportError(format!(
            "log file is not valid JSON or JSON Lines, {}",
            display
        ))),
        RecordFailure::BadLine(number) => LoadLogError::Import(ImportError(format!(
            "log file line {} is not valid JSON, {}",
            number, display
        ))),
    }
}

enum RecordFailure {
    NotJson,
    BadLine(usize),
    TooDeep,
}

/// The documents a log holds. A text that parses whole is one
/// document. Otherwise every line that is not blank must parse on
/// its own, and the lines are the documents. When the first such
/// line does not parse either, the text is neither form, and when
/// a later line does not parse, that line is named.
fn read_records(text: &str) -> Result<Vec<Value>, RecordFailure> {
    match pyjson::parse(text) {
        Ok(value) => return Ok(vec![value]),
        Err(ParseError::TooDeep) => return Err(RecordFailure::TooDeep),
        Err(ParseError::Syntax) => {}
    }
    let mut records = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match pyjson::parse(line) {
            Ok(value) => records.push(value),
            Err(ParseError::TooDeep) => return Err(RecordFailure::TooDeep),
            Err(ParseError::Syntax) if records.is_empty() => return Err(RecordFailure::NotJson),
            Err(ParseError::Syntax) => return Err(RecordFailure::BadLine(index + 1)),
        }
    }
    if records.is_empty() {
        return Err(RecordFailure::NotJson);
    }
    Ok(records)
}

fn import_records(
    documents: &[Value],
    format: Format,
    rule: ProgressRule,
    trace_id: &str,
) -> Result<Trace, ImportError> {
    if format == Format::Otel {
        return crate::otel::import_documents(documents, rule, trace_id).map(|read| read.trace);
    }
    let gathered = gather(documents, format);
    if gathered.calls.is_empty() {
        return Err(ImportError(format!(
            "log holds no tool calls in the {} format",
            format.name()
        )));
    }
    Ok(build_trace(gathered, rule, trace_id))
}

/// The calls, results, goal and declared tools the reader of the
/// format finds in the documents of a log.
fn gather(documents: &[Value], format: Format) -> Gathered {
    let mut gathered = Gathered::default();
    for document in documents {
        let records = match document {
            Value::List(items) => items.clone(),
            Value::Object(_) => {
                gathered
                    .declared_tools
                    .extend(declared_tools(document, format));
                match container_records(document, format) {
                    Some(items) => items,
                    None => vec![document.clone()],
                }
            }
            _ => Vec::new(),
        };
        for record in &records {
            match format {
                Format::Openai => gather_openai(record, &mut gathered),
                Format::Anthropic => gather_anthropic(record, &mut gathered),
                Format::Otel => {}
            }
        }
    }
    gathered
}

/// The records a container object holds, when it is one.
fn container_records(document: &Value, format: Format) -> Option<Vec<Value>> {
    if format == Format::Openai
        && matches!(
            document.get("type").and_then(Value::as_str),
            Some(
                "function_call"
                    | "custom_tool_call"
                    | "function_call_output"
                    | "custom_tool_call_output"
            )
        )
    {
        return None;
    }
    let keys: &[&str] = match format {
        Format::Openai => &["messages", "input", "output"],
        Format::Anthropic => &["messages"],
        Format::Otel => &[],
    };
    let mut found: Option<Vec<Value>> = None;
    for key in keys {
        if let Some(Value::List(items)) = document.get(key) {
            found
                .get_or_insert_with(Vec::new)
                .extend(items.iter().cloned());
        }
    }
    found
}

/// The tool names a request object declares in its tools list.
fn declared_tools(document: &Value, format: Format) -> Vec<String> {
    let Some(Value::List(tools)) = document.get("tools") else {
        return Vec::new();
    };
    tools
        .iter()
        .filter_map(|tool| {
            let name = match format {
                Format::Openai => tool
                    .get("function")
                    .and_then(|function| function.get("name"))
                    .or_else(|| tool.get("name")),
                Format::Anthropic => match tool {
                    Value::Str(_) => Some(tool),
                    _ => tool.get("name"),
                },
                Format::Otel => tool.get("name"),
            };
            name.and_then(Value::as_str).map(str::to_string)
        })
        .collect()
}

fn string_field(record: &Value, key: &str) -> Option<String> {
    record.get(key).and_then(Value::as_str).map(str::to_string)
}

/// The text a content value carries. A string is itself. A list
/// joins the text of its parts with newlines, and a part with no
/// text stands as its type in brackets.
fn content_text(content: Option<&Value>) -> Option<String> {
    match content? {
        Value::Str(text) => Some(text.clone()),
        Value::List(parts) => {
            let pieces: Vec<String> = parts
                .iter()
                .map(|part| match part {
                    Value::Str(text) => text.clone(),
                    _ => match part.get("text").and_then(Value::as_str) {
                        Some(text) => text.to_string(),
                        None => format!(
                            "[{}]",
                            part.get("type").and_then(Value::as_str).unwrap_or("part")
                        ),
                    },
                })
                .collect();
            Some(pieces.join("\n"))
        }
        Value::Null => None,
        other => Some(pyjson::dumps_compact(other)),
    }
}

/// The text of a user turn's own words, leaving out tool results.
fn user_words(content: Option<&Value>) -> Option<String> {
    match content? {
        Value::Str(text) => Some(text.clone()),
        Value::List(parts) => {
            let words: Vec<&str> = parts
                .iter()
                .filter_map(|part| match part {
                    Value::Str(text) => Some(text.as_str()),
                    _ => match part.get("type").and_then(Value::as_str) {
                        Some("text" | "input_text") => part.get("text").and_then(Value::as_str),
                        _ => None,
                    },
                })
                .collect();
            if words.is_empty() {
                None
            } else {
                Some(words.join("\n"))
            }
        }
        _ => None,
    }
}

fn gather_openai(record: &Value, gathered: &mut Gathered) {
    let record = match (record.get("type"), record.get("payload")) {
        (Some(Value::Str(kind)), Some(payload)) if kind == "response_item" => payload,
        _ => record,
    };
    match record.get("type").and_then(Value::as_str) {
        Some("function_call") => {
            let tool = string_field(record, "name").unwrap_or_default();
            let arguments = record.get("arguments");
            let text = call_text(&tool, &openai_arguments(arguments));
            gathered.add_call(string_field(record, "call_id"), tool, text);
            return;
        }
        Some("custom_tool_call") => {
            let tool = string_field(record, "name").unwrap_or_default();
            let input = record.get("input").cloned().unwrap_or(Value::Null);
            let text = call_text(&tool, &Arguments::Positional(input));
            gathered.add_call(string_field(record, "call_id"), tool, text);
            return;
        }
        Some("function_call_output" | "custom_tool_call_output") => {
            let text = content_text(record.get("output")).unwrap_or_default();
            gathered.add_outcome(string_field(record, "call_id"), text, false);
            return;
        }
        _ => {}
    }
    match record.get("role").and_then(Value::as_str) {
        Some("user") => gathered.offer_goal(user_words(record.get("content"))),
        Some("assistant") => {
            if let Some(Value::List(calls)) = record.get("tool_calls") {
                for call in calls {
                    let function = call.get("function");
                    let tool = function
                        .and_then(|function| string_field(function, "name"))
                        .unwrap_or_default();
                    let arguments = function.and_then(|function| function.get("arguments"));
                    let text = call_text(&tool, &openai_arguments(arguments));
                    gathered.add_call(string_field(call, "id"), tool, text);
                }
            }
        }
        Some("tool") => {
            let text = content_text(record.get("content")).unwrap_or_default();
            gathered.add_outcome(string_field(record, "tool_call_id"), text, false);
        }
        _ => {}
    }
}

fn gather_anthropic(record: &Value, gathered: &mut Gathered) {
    let record = match record.get("message") {
        Some(message) if message.is_object() => message,
        _ => record,
    };
    let content = record.get("content");
    match record.get("role").and_then(Value::as_str) {
        Some("user") => {
            gathered.offer_goal(user_words(content));
            if let Some(Value::List(blocks)) = content {
                for block in blocks {
                    if block.get("type").and_then(Value::as_str) == Some("tool_result") {
                        let text = content_text(block.get("content")).unwrap_or_default();
                        let error = matches!(block.get("is_error"), Some(Value::Bool(true)));
                        gathered.add_outcome(string_field(block, "tool_use_id"), text, error);
                    }
                }
            }
        }
        Some("assistant") => {
            if let Some(Value::List(blocks)) = content {
                for block in blocks {
                    if block.get("type").and_then(Value::as_str) == Some("tool_use") {
                        let tool = string_field(block, "name").unwrap_or_default();
                        let arguments = match block.get("input") {
                            Some(Value::Object(entries)) => Arguments::Named(entries.clone()),
                            Some(other) => Arguments::Positional(other.clone()),
                            None => Arguments::Positional(Value::Null),
                        };
                        let text = call_text(&tool, &arguments);
                        gathered.add_call(string_field(block, "id"), tool, text);
                    }
                }
            }
        }
        _ => {}
    }
}

/// The arguments of one call, named when the log holds an object
/// and positional otherwise.
pub(crate) enum Arguments {
    Named(Vec<(String, Value)>),
    Positional(Value),
}

/// OpenAI carries function arguments as a JSON text. A text that
/// parses to an object gives named arguments, and anything else
/// stands as one positional argument holding the text itself.
pub(crate) fn openai_arguments(arguments: Option<&Value>) -> Arguments {
    match arguments {
        Some(Value::Str(text)) => match pyjson::parse(text) {
            Ok(Value::Object(ref mut entries)) => Arguments::Named(std::mem::take(entries)),
            _ => Arguments::Positional(Value::Str(text.clone())),
        },
        Some(Value::Object(entries)) => Arguments::Named(entries.clone()),
        Some(other) => Arguments::Positional(other.clone()),
        None => Arguments::Named(Vec::new()),
    }
}

/// The call text, the tool name and its arguments in parentheses.
/// Named arguments stand as name=value in sorted name order, so
/// the same call always reads the same whatever order the log
/// wrote its arguments in. Each value is shown as JSON, and a
/// long value is shortened with its length and a digest of the
/// whole, so two different long values read differently unless
/// their 64 bit digests collide.
#[doc(hidden)]
pub fn call_text_of(tool: &str, arguments: &Value) -> String {
    let arguments = match arguments {
        Value::Object(entries) => Arguments::Named(entries.clone()),
        other => Arguments::Positional(other.clone()),
    };
    call_text(tool, &arguments)
}

pub(crate) fn call_text(tool: &str, arguments: &Arguments) -> String {
    let inner = match arguments {
        Arguments::Named(entries) => {
            let mut sorted: Vec<&(String, Value)> = entries.iter().collect();
            sorted.sort_by(|a, b| a.0.cmp(&b.0));
            sorted
                .iter()
                .map(|(name, value)| format!("{}={}", shown_name(name), shown_value(value)))
                .collect::<Vec<String>>()
                .join(", ")
        }
        Arguments::Positional(Value::Null) => String::new(),
        Arguments::Positional(value) => shown_value(value),
    };
    format!("{}({})", tool, inner)
}

/// An argument name as the call text shows it. A name of ASCII
/// letters, digits, underscores, hyphens and full stops stands bare,
/// and any other name stands as its JSON text, so a name can never
/// hold the text that separates two arguments.
fn shown_name(name: &str) -> String {
    let bare = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if bare {
        return name.to_string();
    }
    let mut quoted = String::new();
    render_string(name, &mut quoted);
    quoted
}

/// A value as the call text shows it.
fn shown_value(value: &Value) -> String {
    let mut rendered = String::new();
    render(value, &mut rendered);
    let length = rendered.chars().count();
    if length <= VALUE_SHOWN_WHOLE_MAX {
        return rendered;
    }
    let prefix: String = rendered.chars().take(VALUE_PREFIX_CHARS).collect();
    format!(
        "{}...[{} chars {:016x}]",
        prefix,
        length,
        fnv1a64(rendered.as_bytes())
    )
}

/// The 64 bit FNV-1a digest of the bytes.
#[doc(hidden)]
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// JSON text of a value that keeps every character readable. A
/// string escapes only the quote, the backslash, and control
/// characters, and an object shows its keys in sorted order.
fn render(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Int(text) => out.push_str(text),
        Value::Float(number) if number.is_nan() => out.push_str("NaN"),
        Value::Float(number) if number.is_infinite() => out.push_str(if *number > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        }),
        Value::Float(number) => out.push_str(&py_float_repr(*number)),
        Value::Str(text) => render_string(text, out),
        Value::List(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                render(item, out);
            }
            out.push(']');
        }
        Value::Object(entries) => {
            let mut sorted: Vec<&(String, Value)> = entries.iter().collect();
            sorted.sort_by(|a, b| a.0.cmp(&b.0));
            out.push('{');
            for (index, (key, item)) in sorted.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                render_string(key, out);
                out.push_str(": ");
                render(item, out);
            }
            out.push('}');
        }
    }
}

fn render_string(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

pub(crate) fn build_trace(gathered: Gathered, rule: ProgressRule, trace_id: &str) -> Trace {
    let mut tools_available: Vec<String> = Vec::new();
    let mut seen_tools: BTreeSet<String> = BTreeSet::new();
    let source: Vec<String> = if gathered.declared_tools.is_empty() {
        gathered
            .calls
            .iter()
            .map(|call| call.tool.clone())
            .collect()
    } else {
        gathered.declared_tools.clone()
    };
    for tool in source {
        if seen_tools.insert(tool.clone()) {
            tools_available.push(tool);
        }
    }
    let mut results_by_tool: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut results_by_call: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    // A log that gives every call its step, rising, keeps those
    // steps, and any other log numbers its calls from 0.
    let given_steps: Option<Vec<String>> = gathered
        .calls
        .iter()
        .map(|call| call.step.clone())
        .collect::<Option<Vec<String>>>()
        .filter(|steps| {
            steps.windows(2).all(
                |pair| matches!(pair, [a, b] if int_text_cmp(a, b) == std::cmp::Ordering::Less),
            )
        });
    let mut events = Vec::new();
    for (step, call) in gathered.calls.iter().enumerate() {
        let outcome = call.id.as_ref().and_then(|id| gathered.outcomes.get(id));
        let progress = match outcome {
            None => false,
            Some(outcome) => {
                let fresh = match rule {
                    ProgressRule::ToolResult => !results_by_tool
                        .get(call.tool.as_str())
                        .is_some_and(|seen| seen.contains(outcome.text.as_str())),
                    ProgressRule::CallResult => !results_by_call
                        .get(call.text.as_str())
                        .is_some_and(|seen| seen.contains(outcome.text.as_str())),
                };
                results_by_tool
                    .entry(call.tool.as_str())
                    .or_default()
                    .insert(outcome.text.as_str());
                results_by_call
                    .entry(call.text.as_str())
                    .or_default()
                    .insert(outcome.text.as_str());
                fresh && !outcome.error
            }
        };
        let step = match given_steps.as_ref().and_then(|steps| steps.get(step)) {
            Some(given) => given.clone(),
            None => step.to_string(),
        };
        events.push(Event {
            step,
            tool: call.tool.clone(),
            call: call.text.clone(),
            progress: call.progress.unwrap_or(progress),
        });
    }
    Trace {
        trace_id: trace_id.to_string(),
        goal: gathered.goal.unwrap_or_default(),
        tools_available,
        events,
    }
}
