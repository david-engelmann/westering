//! OpenTelemetry traces in and out.
//!
//! Reading, [`load_otel`] takes an OTLP/JSON trace export, the
//! `ExportTraceServiceRequest` a collector's file exporter or an
//! SDK's JSON serializer writes, as one document or as JSON Lines
//! with one request on each line. A span is one tool call when it
//! is marked as a tool execution, by `gen_ai.operation.name` set to
//! `execute_tool` under the OpenTelemetry GenAI conventions or by
//! `openinference.span.kind` set to `TOOL` under the OpenInference
//! conventions. The calls stand in the order of their start times,
//! the arguments and the result come from the attributes each
//! convention names, a span with an error status is a failed call,
//! and progress is derived from the results under the rule the
//! caller names, as for every log the [`import`](crate::import)
//! module reads. One import reads one trace.
//!
//! Writing, [`trace_request`], [`detect_request`] and
//! [`session_request`] build an OTLP/JSON request any OTLP backend
//! takes, a trace as an `invoke_agent` span with one
//! `execute_tool` span per event, each stall as a span with an
//! error status, and each rescue of a session as a span. The ids
//! are derived from the text they identify, and westering keeps
//! no clock, so where the input records no times the span of the
//! event at place N runs from N seconds after the epoch to N plus
//! one. The same input always gives the same request.
//!
//! The `westering.*` attributes the writer sets carry the trace
//! exactly, and the reader takes them back, so a trace written as
//! a request imports to the trace it was written from.

use std::cmp::Ordering;
use std::path::Path;

use crate::import::{
    Arguments, Gathered, ImportError, LoadLogError, ProgressRule, build_trace, call_text, fnv1a64,
    openai_arguments, read_log_file,
};
use crate::json::Value;
use crate::pyjson::{self, int_text_cmp};
use crate::sandbox::Scenario;
use crate::trace::Trace;

/// The place of one imported call in the trace it was read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolSpan {
    /// The trace id as the file holds it, in lowercase.
    pub trace_id: String,
    /// The span id as the file holds it, in lowercase.
    pub span_id: String,
    /// The id of the parent span, or `None` for a root span.
    pub parent_span_id: Option<String>,
    /// The start time in nanoseconds since the epoch, as canonical
    /// decimal text, `0` when the span records none.
    pub start_time_unix_nano: String,
    /// The end time in nanoseconds since the epoch, as canonical
    /// decimal text, `0` when the span records none.
    pub end_time_unix_nano: String,
}

/// A trace imported from an OpenTelemetry export, with the tool
/// span each event was read from.
#[derive(Clone, Debug)]
pub struct OtelTrace {
    /// The imported trace.
    pub trace: Trace,
    /// The tool span of each event, in the order of the events.
    pub spans: Vec<ToolSpan>,
}

/// Read and import one OpenTelemetry export file, refusing it as
/// [`import::load_log`](crate::import::load_log) refuses a log.
///
/// The trace id is the id of the trace the tool spans stand in, in
/// lowercase hex, unless a span carries `westering.trace_id`. A
/// file whose spans carry no trace id, or the all zero id, takes
/// its trace id from the file name as every log does.
///
/// Reading recurses once per container on the deepest path, as
/// [`crate::json::parse`] does, so a document near the ceiling needs
/// a thread stack far larger than the default. The command line runs
/// on a thread with a stack of 512 MiB for that reason.
pub fn load_otel(path: &Path, rule: ProgressRule) -> Result<OtelTrace, LoadLogError> {
    let file = read_log_file(path)?;
    import_documents(&file.records, rule, &file.trace_id).map_err(|error| file.refusal(error))
}

/// One span as a request holds it, its attributes decoded.
struct Span {
    trace_id: String,
    span_id: String,
    parent_span_id: Option<String>,
    name: String,
    start: String,
    end: String,
    attributes: Vec<(String, Value)>,
    failed: bool,
    /// The fault of a time the span carries that refuses the file.
    time_fault: Option<TimeFault>,
}

impl Span {
    /// The value of an attribute. A key repeated in one span keeps
    /// its last value, as a key repeated in a JSON object does.
    fn attribute(&self, key: &str) -> Option<&Value> {
        self.attributes
            .iter()
            .rev()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    /// The text of an attribute that holds a string.
    fn text(&self, key: &str) -> Option<&str> {
        self.attribute(key).and_then(Value::as_str)
    }

    /// Whether the span is one tool call under either convention.
    fn is_tool(&self) -> bool {
        self.text("gen_ai.operation.name") == Some("execute_tool")
            || self.text("openinference.span.kind") == Some("TOOL")
    }
}

/// The items of a list value, or none for any other value.
fn items(value: Option<&Value>) -> &[Value] {
    match value {
        Some(Value::List(items)) => items,
        _ => &[],
    }
}

/// The canonical decimal text of an integer written as decimal
/// text, an optional minus sign and digits.
fn canonical_int(text: &str) -> Option<String> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let trimmed = digits.trim_start_matches('0');
    Some(match (trimmed.is_empty(), negative) {
        (true, _) => "0".to_string(),
        (false, true) => format!("-{trimmed}"),
        (false, false) => trimmed.to_string(),
    })
}

/// An integer written as a JSON integer or as decimal text, the
/// two forms OTLP/JSON writers use for a 64 bit integer.
fn int_of(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::Int(text) => Some(text.clone()),
        Value::Str(text) => canonical_int(text),
        _ => None,
    }
}

/// An id as lowercase hex, compared without regard to case. An id
/// of any other length or alphabet, base64 among them, or of all
/// zeros, which the specification calls invalid, reads as no id.
fn id_of(value: Option<&Value>, length: usize) -> String {
    match value.and_then(Value::as_str) {
        Some(text)
            if text.len() == length
                && text.bytes().all(|byte| byte.is_ascii_hexdigit())
                && !text.bytes().all(|byte| byte == b'0') =>
        {
            text.to_lowercase()
        }
        _ => String::new(),
    }
}

/// The length in hex characters of a trace id and of a span id.
const TRACE_ID_LENGTH: usize = 32;
const SPAN_ID_LENGTH: usize = 16;

/// Why a span time refuses the file. The order is the order of
/// precedence, so a file with both faults reports the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum TimeFault {
    /// Neither a JSON integer nor a decimal string.
    NotInteger,
    /// An integer below zero or past the largest unsigned 64 bit
    /// integer, which a fixed64 field cannot hold.
    OutOfRange,
}

/// A time in nanoseconds, zero when the span leaves it out or
/// writes null, and a fault when it is neither a JSON integer nor a
/// decimal string or falls outside the range of a fixed64.
fn time_of(value: Option<&Value>) -> Result<String, TimeFault> {
    let text = match value {
        None | Some(Value::Null) => return Ok("0".to_string()),
        present => int_of(present)
            .and_then(|text| canonical_int(&text))
            .ok_or(TimeFault::NotInteger)?,
    };
    match text.parse::<u64>() {
        Ok(_) => Ok(text),
        Err(_) => Err(TimeFault::OutOfRange),
    }
}

/// An `AnyValue` as a JSON value. A string, boolean, integer or
/// float is itself, an array a list, a key value list an object,
/// and bytes the base64 text the JSON form writes them as. An empty
/// value, or one this reader does not know, is null.
fn any_value(value: Option<&Value>) -> Value {
    let Some(Value::Object(entries)) = value else {
        return Value::Null;
    };
    for (key, inner) in entries {
        match (key.as_str(), inner) {
            ("stringValue" | "bytesValue", Value::Str(text)) => return Value::Str(text.clone()),
            ("boolValue", Value::Bool(flag)) => return Value::Bool(*flag),
            ("intValue", _) => {
                if let Some(text) = int_of(Some(inner)) {
                    return Value::Int(text);
                }
            }
            ("doubleValue", Value::Float(number)) => return Value::Float(*number),
            ("doubleValue", Value::Int(text) | Value::Str(text)) => {
                let parsed = match text.as_str() {
                    "NaN" => Some(f64::NAN),
                    "Infinity" => Some(f64::INFINITY),
                    "-Infinity" => Some(f64::NEG_INFINITY),
                    other => other.parse::<f64>().ok(),
                };
                if let Some(number) = parsed {
                    return Value::Float(number);
                }
            }
            ("arrayValue", _) => {
                return Value::List(
                    items(inner.get("values"))
                        .iter()
                        .map(|item| any_value(Some(item)))
                        .collect(),
                );
            }
            ("kvlistValue", _) => {
                return Value::object(
                    items(inner.get("values"))
                        .iter()
                        .filter_map(|entry| {
                            let key = entry.get("key").and_then(Value::as_str)?;
                            Some((key.to_string(), any_value(entry.get("value"))))
                        })
                        .collect(),
                );
            }
            _ => {}
        }
    }
    Value::Null
}

fn read_span(span: &Value) -> Span {
    let parent = id_of(span.get("parentSpanId"), SPAN_ID_LENGTH);
    let status = span.get("status").and_then(|status| status.get("code"));
    let start = time_of(span.get("startTimeUnixNano"));
    let end = time_of(span.get("endTimeUnixNano"));
    Span {
        trace_id: id_of(span.get("traceId"), TRACE_ID_LENGTH),
        span_id: id_of(span.get("spanId"), SPAN_ID_LENGTH),
        parent_span_id: Some(parent).filter(|id| !id.is_empty()),
        name: span
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        time_fault: [&start, &end]
            .into_iter()
            .filter_map(|time| time.as_ref().err().copied())
            .min(),
        start: start.unwrap_or_else(|_| "0".to_string()),
        end: end.unwrap_or_else(|_| "0".to_string()),
        attributes: items(span.get("attributes"))
            .iter()
            .filter_map(|attribute| {
                let key = attribute.get("key").and_then(Value::as_str)?;
                Some((key.to_string(), any_value(attribute.get("value"))))
            })
            .collect(),
        failed: int_of(status).as_deref() == Some("2"),
    }
}

/// Every span of every scope of every resource of every request,
/// in the order the file holds them.
fn spans_of(documents: &[Value]) -> Vec<Span> {
    let mut spans = Vec::new();
    for document in documents {
        for resource in items(document.get("resourceSpans")) {
            for scope in items(resource.get("scopeSpans")) {
                for span in items(scope.get("spans")) {
                    if span.is_object() {
                        spans.push(read_span(span));
                    }
                }
            }
        }
    }
    spans
}

/// Whether any span of the documents is a tool call, the test the
/// auto format asks of the otel reader.
pub(crate) fn finds_tool_call(documents: &[Value]) -> bool {
    spans_of(documents).iter().any(Span::is_tool)
}

/// The tool a tool span called.
fn tool_name(span: &Span) -> String {
    match span
        .text("gen_ai.tool.name")
        .or_else(|| span.text("tool.name"))
    {
        Some(name) => name.to_string(),
        None => span
            .name
            .strip_prefix("execute_tool ")
            .unwrap_or(&span.name)
            .to_string(),
    }
}

fn present_attribute<'a>(span: &'a Span, key: &str) -> Option<&'a Value> {
    span.attribute(key)
        .filter(|value| !matches!(value, Value::Null))
}

/// The arguments of a tool span. `tool.parameters` holds the tool's
/// definition and is never read as the arguments.
fn arguments_of(span: &Span) -> Arguments {
    openai_arguments(
        present_attribute(span, "gen_ai.tool.call.arguments")
            .or_else(|| present_attribute(span, "tool_call.function.arguments"))
            .or_else(|| present_attribute(span, "input.value")),
    )
}

/// The result of a tool span, a text as itself and any other value
/// as its compact JSON, or none when the span records none.
fn result_of(span: &Span) -> Option<String> {
    match present_attribute(span, "gen_ai.tool.call.result")
        .or_else(|| present_attribute(span, "output.value"))?
    {
        Value::Null => None,
        Value::Str(text) => Some(text.clone()),
        other => Some(pyjson::dumps_compact(other)),
    }
}

/// A list a value holds, or the JSON text of one.
fn list_or_text(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::List(items)) => items.clone(),
        Some(Value::Str(text)) => match pyjson::parse(text) {
            Ok(Value::List(ref mut items)) => std::mem::take(items),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The words of the task a span offers, the input text of an
/// OpenInference agent or chain span, or the text parts of the
/// first user message of a GenAI span's input messages.
fn goal_words(span: &Span) -> Option<String> {
    if matches!(
        span.text("openinference.span.kind"),
        Some("AGENT" | "CHAIN")
    ) && let Some(text) = span.text("input.value")
        && !text.trim().is_empty()
    {
        return Some(text.to_string());
    }
    let messages = list_or_text(span.attribute("gen_ai.input.messages"));
    for message in messages
        .iter()
        .filter(|message| message.get("role").and_then(Value::as_str) == Some("user"))
    {
        let words: Vec<&str> = items(message.get("parts"))
            .iter()
            .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|part| part.get("content").and_then(Value::as_str))
            .collect();
        let joined = words.join("\n");
        if !joined.trim().is_empty() {
            return Some(joined);
        }
    }
    None
}

/// The name a tool definition gives, at its top or under
/// `function`.
fn definition_name(definition: &Value) -> Option<String> {
    definition
        .get("name")
        .or_else(|| {
            definition
                .get("function")
                .and_then(|inner| inner.get("name"))
        })
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// The tool names a span declares, the definitions in the order the
/// span holds them and then the `llm.tools` entries in the order of
/// their index.
fn declared_tools(span: &Span) -> Vec<String> {
    let mut names: Vec<String> = list_or_text(span.attribute("gen_ai.tool.definitions"))
        .iter()
        .filter_map(definition_name)
        .collect();
    let mut last_place: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for (place, (key, _)) in span.attributes.iter().enumerate() {
        if key.starts_with("llm.tools.") {
            last_place.insert(key.as_str(), place);
        }
    }
    let mut indexed: Vec<(&str, String)> = Vec::new();
    for (place, (key, value)) in span.attributes.iter().enumerate() {
        let Some(rest) = key.strip_prefix("llm.tools.") else {
            continue;
        };
        // A key the span repeats is read once, at its last value.
        if last_place.get(key.as_str()) != Some(&place) {
            continue;
        }
        let Some((index, field)) = rest.split_once('.') else {
            continue;
        };
        if index.is_empty() || !index.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        let name = match (field, value) {
            ("tool.name", Value::Str(name)) => Some(name.clone()),
            ("tool.json_schema", Value::Str(text)) => {
                pyjson::parse(text).ok().as_ref().and_then(definition_name)
            }
            _ => None,
        };
        if let Some(name) = name {
            indexed.push((index.trim_start_matches('0'), name));
        }
    }
    // The tools stand in the order of their index read as a number,
    // as the flattened list they come from orders them, and tools of
    // one number in the order of the span.
    indexed.sort_by(|(a, _), (b, _)| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
    names.extend(indexed.into_iter().map(|(_, name)| name));
    names
}

/// The values the `westering.*` attributes give the whole trace,
/// each from the earliest starting span that carries it.
#[derive(Default)]
struct Given {
    trace_id: Option<String>,
    goal: Option<String>,
    tools: Option<Vec<String>>,
}

impl Given {
    fn offer(&mut self, span: &Span) {
        if self.trace_id.is_none()
            && let Some(id) = span.text("westering.trace_id")
            && !id.is_empty()
        {
            self.trace_id = Some(id.to_string());
        }
        if self.goal.is_none()
            && let Some(goal) = span.text("westering.goal")
        {
            self.goal = Some(goal.to_string());
        }
        if self.tools.is_none()
            && let Some(Value::List(tools)) = span.attribute("westering.tools_available")
        {
            self.tools = tools
                .iter()
                .map(|tool| tool.as_str().map(str::to_string))
                .collect();
        }
    }
}

/// Import the documents of an OpenTelemetry export. The trace id
/// is the id of the trace the tool spans stand in, or the fallback
/// when they stand in none.
pub(crate) fn import_documents(
    documents: &[Value],
    rule: ProgressRule,
    fallback_id: &str,
) -> Result<OtelTrace, ImportError> {
    let mut spans = spans_of(documents);
    match spans.iter().filter_map(|span| span.time_fault).min() {
        Some(TimeFault::NotInteger) => {
            return Err(ImportError(
                "log holds a span time that is not an integer in the otel format".to_string(),
            ));
        }
        Some(TimeFault::OutOfRange) => {
            return Err(ImportError(
                "log holds a span time below zero or past the largest unsigned 64 bit integer in the otel format".to_string(),
            ));
        }
        None => {}
    }
    // A stable sort, so spans that start together keep the order
    // the file holds them in.
    spans.sort_by(|a, b| int_text_cmp(&a.start, &b.start));
    let mut trace_ids: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for span in spans.iter().filter(|span| span.is_tool()) {
        trace_ids.insert(span.trace_id.as_str());
    }
    let trace_hex = match (trace_ids.len(), trace_ids.iter().next()) {
        (0, _) | (_, None) => {
            return Err(ImportError(
                "log holds no tool calls in the otel format".to_string(),
            ));
        }
        (1, Some(&one)) => one.to_string(),
        (many, _) => {
            return Err(ImportError(format!(
                "log holds tool calls of {} traces in the otel format, and one import reads one trace",
                many
            )));
        }
    };
    let mut gathered = Gathered::default();
    let mut given = Given::default();
    let mut tool_spans = Vec::new();
    for (index, span) in spans
        .iter()
        .filter(|span| span.trace_id == trace_hex)
        .enumerate()
    {
        given.offer(span);
        gathered.offer_goal(goal_words(span));
        gathered.declared_tools.extend(declared_tools(span));
        if !span.is_tool() {
            continue;
        }
        let key = format!("span-{index}");
        let tool = tool_name(span);
        let text = match span.text("westering.call") {
            Some(text) => text.to_string(),
            None => call_text(&tool, &arguments_of(span)),
        };
        gathered.add_call(Some(key.clone()), tool, text);
        if let Some(call) = gathered.calls.last_mut() {
            call.step = int_of(span.attribute("westering.step"));
            call.progress = match span.attribute("westering.progress") {
                Some(Value::Bool(flag)) => Some(*flag),
                _ => None,
            };
        }
        if let Some(result) = result_of(span) {
            gathered.add_outcome(Some(key), result, span.failed);
        }
        tool_spans.push(ToolSpan {
            trace_id: span.trace_id.clone(),
            span_id: span.span_id.clone(),
            parent_span_id: span.parent_span_id.clone(),
            start_time_unix_nano: span.start.clone(),
            end_time_unix_nano: span.end.clone(),
        });
    }
    let id = if trace_hex.is_empty() {
        fallback_id
    } else {
        &trace_hex
    };
    let mut trace = build_trace(gathered, rule, id);
    if let Some(trace_id) = given.trace_id {
        trace.trace_id = trace_id;
    }
    if let Some(goal) = given.goal {
        trace.goal = goal;
    }
    if let Some(tools) = given.tools {
        trace.tools_available = tools;
    }
    Ok(OtelTrace {
        trace,
        spans: tool_spans,
    })
}

/// The crate version the resource and the scope name.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// One second in nanoseconds.
const SECOND: u128 = 1_000_000_000;

/// Sixteen lowercase hex characters of the FNV-1a digest of a
/// text, never all zeros.
fn digest_hex(text: &str) -> String {
    let digest = fnv1a64(text.as_bytes());
    format!("{:016x}", if digest == 0 { 1 } else { digest })
}

/// The 32 character trace id westering writes for a trace id.
fn trace_hex(trace_id: &str) -> String {
    format!(
        "{}{}",
        digest_hex(&format!("westering trace {trace_id}")),
        digest_hex(&format!("westering trace id {trace_id}"))
    )
}

/// The 16 character span id of the span a role and a place name in
/// a trace.
fn span_hex(trace: &str, role: &str, place: usize) -> String {
    digest_hex(&format!("{trace} {role} {place}"))
}

/// The time of a whole number of seconds after the epoch, as
/// decimal text of nanoseconds.
fn seconds(count: usize) -> String {
    (count as u128 * SECOND).to_string()
}

fn attribute(key: &str, value: Value) -> Value {
    Value::object(vec![
        ("key".to_string(), Value::Str(key.to_string())),
        ("value".to_string(), value),
    ])
}

fn string_value(text: &str) -> Value {
    Value::object(vec![(
        "stringValue".to_string(),
        Value::Str(text.to_string()),
    )])
}

fn int_value(text: &str) -> Value {
    Value::object(vec![("intValue".to_string(), Value::Str(text.to_string()))])
}

fn bool_value(flag: bool) -> Value {
    Value::object(vec![("boolValue".to_string(), Value::Bool(flag))])
}

fn strings_value(texts: &[String]) -> Value {
    Value::object(vec![(
        "arrayValue".to_string(),
        Value::object(vec![(
            "values".to_string(),
            Value::List(texts.iter().map(|text| string_value(text)).collect()),
        )]),
    )])
}

/// One span the writer emits, before it is a JSON value.
struct Out {
    trace_id: String,
    span_id: String,
    parent_span_id: Option<String>,
    name: String,
    start: String,
    end: String,
    attributes: Vec<Value>,
    error: Option<String>,
    links: Vec<(String, String)>,
}

impl Out {
    fn into_value(self) -> Value {
        let mut entries = vec![
            ("traceId".to_string(), Value::Str(self.trace_id)),
            ("spanId".to_string(), Value::Str(self.span_id)),
        ];
        if let Some(parent) = self.parent_span_id {
            entries.push(("parentSpanId".to_string(), Value::Str(parent)));
        }
        entries.extend([
            ("name".to_string(), Value::Str(self.name)),
            ("kind".to_string(), Value::int(1)),
            ("startTimeUnixNano".to_string(), Value::Str(self.start)),
            ("endTimeUnixNano".to_string(), Value::Str(self.end)),
            ("attributes".to_string(), Value::List(self.attributes)),
        ]);
        if !self.links.is_empty() {
            entries.push((
                "links".to_string(),
                Value::List(
                    self.links
                        .into_iter()
                        .map(|(trace_id, span_id)| {
                            Value::object(vec![
                                ("traceId".to_string(), Value::Str(trace_id)),
                                ("spanId".to_string(), Value::Str(span_id)),
                            ])
                        })
                        .collect(),
                ),
            ));
        }
        let status = match self.error {
            Some(message) => Value::object(vec![
                ("code".to_string(), Value::int(2)),
                ("message".to_string(), Value::Str(message)),
            ]),
            None => Value::object(Vec::new()),
        };
        entries.push(("status".to_string(), status));
        Value::object(entries)
    }
}

/// The request that carries the spans, in the order they start.
fn request(mut spans: Vec<Out>) -> Value {
    spans.sort_by(|a, b| int_text_cmp(&a.start, &b.start));
    let resource = Value::object(vec![(
        "attributes".to_string(),
        Value::List(vec![
            attribute("service.name", string_value("westering")),
            attribute("service.version", string_value(VERSION)),
        ]),
    )]);
    let scope = Value::object(vec![
        ("name".to_string(), Value::Str("westering".to_string())),
        ("version".to_string(), Value::Str(VERSION.to_string())),
    ]);
    Value::object(vec![(
        "resourceSpans".to_string(),
        Value::List(vec![Value::object(vec![
            ("resource".to_string(), resource),
            (
                "scopeSpans".to_string(),
                Value::List(vec![Value::object(vec![
                    ("scope".to_string(), scope),
                    (
                        "spans".to_string(),
                        Value::List(spans.into_iter().map(Out::into_value).collect()),
                    ),
                ])]),
            ),
        ])]),
    )])
}

/// A trace written as spans, the root and one tool span per event,
/// with the ids the stall and rescue spans join.
struct Written {
    trace: String,
    root: String,
    spans: Vec<Out>,
}

/// Write a trace as OBS-8 writes it, the root named and carrying
/// the extra attributes given.
fn write_trace(trace: &Trace, root_name: &str, extra: Vec<Value>) -> Written {
    let hex = trace_hex(&trace.trace_id);
    let root = span_hex(&hex, "root", 0);
    let mut attributes = vec![
        attribute("gen_ai.operation.name", string_value("invoke_agent")),
        attribute("westering.trace_id", string_value(&trace.trace_id)),
        attribute("westering.goal", string_value(&trace.goal)),
        attribute(
            "westering.tools_available",
            strings_value(&trace.tools_available),
        ),
    ];
    attributes.extend(extra);
    let mut spans = vec![Out {
        trace_id: hex.clone(),
        span_id: root.clone(),
        parent_span_id: None,
        name: root_name.to_string(),
        start: seconds(0),
        end: seconds(trace.events.len()),
        attributes,
        error: None,
        links: Vec::new(),
    }];
    for (place, event) in trace.events.iter().enumerate() {
        spans.push(Out {
            trace_id: hex.clone(),
            span_id: span_hex(&hex, "call", place),
            parent_span_id: Some(root.clone()),
            name: format!("execute_tool {}", event.tool),
            start: seconds(place),
            end: seconds(place + 1),
            attributes: vec![
                attribute("gen_ai.operation.name", string_value("execute_tool")),
                attribute("gen_ai.tool.name", string_value(&event.tool)),
                attribute("westering.call", string_value(&event.call)),
                attribute("westering.progress", bool_value(event.progress)),
                attribute("westering.step", int_value(&event.step)),
            ],
            error: None,
            links: Vec::new(),
        });
    }
    Written {
        trace: hex,
        root,
        spans,
    }
}

/// The places of the events whose steps the evidence span of a
/// detection covers, the first and the last.
fn evidence_places(trace: &Trace, detection: &Value) -> Option<(usize, usize)> {
    let span = detection.get("evidence_span")?;
    let start = int_of(span.get("start_step"))?;
    let end = int_of(span.get("end_step"))?;
    let inside = |step: &str| {
        int_text_cmp(step, &start) != Ordering::Less
            && int_text_cmp(step, &end) != Ordering::Greater
    };
    let first = trace.events.iter().position(|event| inside(&event.step))?;
    let last = trace.events.iter().rposition(|event| inside(&event.step))?;
    Some((first, last))
}

/// The attributes and the status message of the stall span of a
/// detection.
fn stall_parts(detection: &Value) -> (String, Vec<Value>, String) {
    let text = |key: &str| {
        detection
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let shape = text("shape");
    let detail = text("detail");
    let span = detection.get("evidence_span");
    let step =
        |key: &str| int_of(span.and_then(|span| span.get(key))).unwrap_or_else(|| "0".to_string());
    let pattern: Vec<String> = items(detection.get("pattern"))
        .iter()
        .filter_map(|item| item.as_str().map(str::to_string))
        .collect();
    let attributes = vec![
        attribute("westering.stall.shape", string_value(&shape)),
        attribute("westering.stall.detail", string_value(&detail)),
        attribute("westering.stall.start_step", int_value(&step("start_step"))),
        attribute("westering.stall.end_step", int_value(&step("end_step"))),
        attribute("westering.stall.pattern", strings_value(&pattern)),
    ];
    (shape, attributes, detail)
}

/// The stall span of a detection under the root of a written trace,
/// timed over the places of its evidence.
fn stall_under_root(written: &Written, trace: &Trace, place: usize, detection: &Value) -> Out {
    let (shape, attributes, detail) = stall_parts(detection);
    let (start, end) = match evidence_places(trace, detection) {
        Some((first, last)) => (seconds(first), seconds(last + 1)),
        None => (seconds(0), seconds(trace.events.len())),
    };
    Out {
        trace_id: written.trace.clone(),
        span_id: span_hex(&written.trace, "stall", place),
        parent_span_id: Some(written.root.clone()),
        name: format!("stall {shape}"),
        start,
        end,
        attributes,
        error: Some(detail),
        links: Vec::new(),
    }
}

/// The request that holds a trace as spans, a root span named
/// `invoke_agent` and one `execute_tool` span per event, each
/// carrying the `westering.*` attributes the otel reader takes
/// back.
pub fn trace_request(trace: &Trace) -> Value {
    request(write_trace(trace, "invoke_agent", Vec::new()).spans)
}

/// The request that holds the detections of a trace, each a span
/// named `stall` and its shape with an error status.
///
/// Given the tool spans the trace was read from, as [`load_otel`]
/// answers them, each carrying a trace id and a span id and some
/// carrying a start time, the request holds only the stall spans, each in the
/// input's trace under the parent of the first call of its
/// evidence, timed from the start of that call to the latest end
/// its evidence records, never before that start, and linked to
/// every tool span of its evidence. Otherwise the request holds the
/// trace as [`trace_request`] writes it with each stall span under
/// its root.
pub fn detect_request(trace: &Trace, spans: Option<&[ToolSpan]>, detections: &[Value]) -> Value {
    let joinable = |spans: &&[ToolSpan]| {
        spans.len() == trace.events.len()
            && spans
                .iter()
                .all(|span| !span.trace_id.is_empty() && !span.span_id.is_empty())
            && spans.iter().any(|span| span.start_time_unix_nano != "0")
    };
    let Some(spans) = spans.filter(joinable) else {
        let mut written = write_trace(trace, "invoke_agent", Vec::new());
        for (place, detection) in detections.iter().enumerate() {
            let stall = stall_under_root(&written, trace, place, detection);
            written.spans.push(stall);
        }
        return request(written.spans);
    };
    let mut out = Vec::new();
    for (place, detection) in detections.iter().enumerate() {
        let (shape, attributes, detail) = stall_parts(detection);
        let evidence: &[ToolSpan] = match evidence_places(trace, detection) {
            Some((first, last)) => spans.get(first..=last).unwrap_or_default(),
            None => &[],
        };
        let Some(first) = evidence.first() else {
            continue;
        };
        let start = &first.start_time_unix_nano;
        let end = evidence
            .iter()
            .map(|span| &span.end_time_unix_nano)
            .chain([start])
            .max_by(|a, b| int_text_cmp(a, b))
            .unwrap_or(start);
        out.push(Out {
            trace_id: first.trace_id.clone(),
            span_id: span_hex(&first.trace_id, &format!("stall {}", first.span_id), place),
            parent_span_id: first.parent_span_id.clone(),
            name: format!("stall {shape}"),
            start: start.clone(),
            end: end.clone(),
            attributes,
            error: Some(detail),
            links: evidence
                .iter()
                .map(|span| (span.trace_id.clone(), span.span_id.clone()))
                .collect(),
        });
    }
    request(out)
}

/// The request that holds a session record of a scenario as spans.
///
/// The root span is named `invoke_agent` and the scenario and
/// carries the session's id, goal and the scenario's tools as
/// [`trace_request`] writes them, with the scenario, the outcome
/// and the rung that cleared the stall. Each event is a tool span,
/// each detection the record holds a stall span under the root,
/// and each intervention a span named `rescue` and its rung, timed
/// over the step it fired at.
pub fn session_request(scenario: &Scenario, record: &Value) -> Value {
    let text = |key: &str| {
        record
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let events = items(record.get("events"))
        .iter()
        .map(|event| crate::trace::Event {
            step: int_of(event.get("step")).unwrap_or_else(|| "0".to_string()),
            tool: event
                .get("tool")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            call: event
                .get("call")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            progress: matches!(event.get("progress"), Some(Value::Bool(true))),
        })
        .collect();
    let trace = Trace {
        trace_id: text("session_id"),
        goal: text("goal"),
        tools_available: scenario
            .tools_available
            .iter()
            .map(|tool| tool.to_string())
            .collect(),
        events,
    };
    let mut extra = vec![
        attribute("gen_ai.agent.name", string_value(scenario.name)),
        attribute("westering.scenario", string_value(scenario.name)),
        attribute("westering.outcome", string_value(&text("outcome"))),
    ];
    if let Some(Value::Str(rung)) = record.get("cleared_by") {
        extra.push(attribute("westering.cleared_by", string_value(rung)));
    }
    let mut written = write_trace(&trace, &format!("invoke_agent {}", scenario.name), extra);
    for (place, detection) in items(record.get("detections")).iter().enumerate() {
        let stall = stall_under_root(&written, &trace, place, detection);
        written.spans.push(stall);
    }
    for (place, intervention) in items(record.get("interventions")).iter().enumerate() {
        let rung = intervention
            .get("rung")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let at_step = int_of(intervention.get("at_step")).unwrap_or_else(|| "0".to_string());
        let at = trace
            .events
            .iter()
            .position(|event| event.step == at_step)
            .unwrap_or(0);
        let mut attributes = vec![
            attribute("westering.rescue.rung", string_value(rung)),
            attribute("westering.rescue.at_step", int_value(&at_step)),
            attribute(
                "westering.rescue.message",
                string_value(
                    intervention
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                ),
            ),
            attribute(
                "westering.rescue.shape",
                string_value(
                    intervention
                        .get("fired_by")
                        .and_then(|fired| fired.get("shape"))
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                ),
            ),
        ];
        for judgment in ["severity", "recovery"] {
            if let Some(value) = intervention.get(judgment) {
                attributes.push(attribute(
                    &format!("westering.rescue.{judgment}"),
                    string_value(&pyjson::dumps_compact(value)),
                ));
            }
        }
        written.spans.push(Out {
            trace_id: written.trace.clone(),
            span_id: span_hex(&written.trace, "rescue", place),
            parent_span_id: Some(written.root.clone()),
            name: format!("rescue {rung}"),
            start: seconds(at),
            end: seconds(at + 1),
            attributes,
            error: None,
            links: Vec::new(),
        });
    }
    request(written.spans)
}
