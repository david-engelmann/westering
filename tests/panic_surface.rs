//! Launch slice, panic surface. PANIC-3, PANIC-4, PANIC-6, and
//! PANIC-7.
//!
//! A refusal is an error and never a panic. The fuzz pass drives
//! the reader, the trace builder, the detectors, and the trace
//! loader over a fixed budget of generated inputs under
//! catch_unwind, and the binary runs over mutated trace files and
//! fixture directories. The generator is a splitmix64 stream with
//! a fixed seed, so every run sees the same inputs.

mod common;

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use common::{root, run_cli_at_root, temp_dir};
use westering::json::{self, ParseError, Value};
use westering::pyjson::py_eq;
use westering::{
    LoadTraceError, Trace, TraceError, detect, detect_from, load_trace, next_rung, scenario_names,
    validate_fixture,
};

const SEED: u64 = 0x5745_5354_4552_494E;
const BUDGET: usize = 20_000;
const LOAD_EVERY: usize = 16;
const DEEP_EVERY: usize = 400;
const CEILING: usize = 9994;
const MIN_ACCEPTED: usize = 500;
/// The seed of the second generator, which draws the histories of
/// PANIC-12 so the inputs of PANIC-6 stay as they were.
const HISTORY_SEED: u64 = 0x4849_5354_4F52_5953;

/// The ten refusals `Trace::from_dict` gives, in its check order.
const TRACE_REFUSALS: [&str; 10] = [
    "trace is not an object",
    "trace_id is not a non-empty string",
    "goal is not a string",
    "tools_available is not a list of strings",
    "events is not a list",
    "trace event is not an object",
    "event step is not an integer",
    "event tool and call must be strings",
    "event progress is not a boolean",
    "event steps are not strictly increasing",
];

/// The splitmix64 generator, written here so the crate takes no
/// new dependency.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number below the bound, which must not be zero.
    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    fn chance(&mut self, numerator: u64, denominator: u64) -> bool {
        self.next() % denominator < numerator
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// The splitmix64 reference stream from seed zero, so a drift in
/// the generator itself is caught before it quietly changes every
/// input.
#[test]
fn splitmix64_matches_its_reference_stream() {
    let mut rng = SplitMix64(0);
    assert_eq!(rng.next(), 0xE220_A839_7B1D_CDAF);
    assert_eq!(rng.next(), 0x6E78_9E6A_A1B9_65F4);
    assert_eq!(rng.next(), 0x06C4_5D18_8009_454F);
}

const TOKENS: [&str; 40] = [
    "{",
    "}",
    "[",
    "]",
    ",",
    ":",
    "\"step\"",
    "\"tool\"",
    "\"call\"",
    "\"progress\"",
    "\"events\"",
    "\"trace_id\"",
    "\"goal\"",
    "\"tools_available\"",
    "true",
    "false",
    "null",
    "NaN",
    "Infinity",
    "-Infinity",
    "0",
    "-0",
    "1",
    "-7",
    "12345678901234567890123",
    "1.5",
    "1e400",
    "-1e-400",
    "\"x\"",
    "\"\\u00e9\"",
    "\"\\ud800\"",
    "\"\\ud83d\\ude00\"",
    "\"\\u12\"",
    " ",
    "\n",
    "\"",
    "\\",
    "\u{e9}",
    "\"grep(pattern=config, path=src)\"",
    "01",
];

fn random_scalar(rng: &mut SplitMix64) -> Value {
    match rng.below(10) {
        0 => Value::Null,
        1 => Value::Bool(rng.chance(1, 2)),
        2 => Value::int(rng.below(100) as i64 - 50),
        3 => Value::Int("123456789012345678901234567890".to_string()),
        4 => Value::Float(*rng.pick(&[0.0, -0.0, 1.5, 0.1, 1e300, f64::NAN, f64::INFINITY])),
        5 => Value::Str(
            rng.pick(&["", "grep", "\u{e9}", "\u{1F600}", "a\"b\\c", "\n", "\u{0}"])
                .to_string(),
        ),
        6 => Value::Str(format!("grep(pattern=p{}, path=src)", rng.below(4))),
        7 => Value::List(Vec::new()),
        8 => Value::Object(Vec::new()),
        _ => Value::int(rng.below(25) as i64 - 5),
    }
}

/// A node of the value, reached by a random descent that stops at
/// each container with a chance of one in three.
fn random_node_mut<'a>(value: &'a mut Value, rng: &mut SplitMix64) -> &'a mut Value {
    let len = match &*value {
        Value::List(items) => items.len(),
        Value::Object(entries) => entries.len(),
        _ => 0,
    };
    if len == 0 || !rng.chance(2, 3) {
        return value;
    }
    let at = rng.below(len);
    match value {
        Value::List(items) => random_node_mut(&mut items[at], rng),
        Value::Object(entries) => random_node_mut(&mut entries[at].1, rng),
        other => other,
    }
}

fn mutate_value(value: &mut Value, rng: &mut SplitMix64) {
    let choice = rng.below(9);
    let node = random_node_mut(value, rng);
    match (choice, node) {
        (1, Value::Object(entries)) if !entries.is_empty() => {
            let at = rng.below(entries.len());
            entries.remove(at);
        }
        (2, node @ Value::Object(_)) => {
            let key = rng
                .pick(&["step", "tool", "call", "progress", "extra", "trace_id"])
                .to_string();
            node.set(&key, random_scalar(rng));
        }
        (3, Value::List(items)) if !items.is_empty() => {
            let at = rng.below(items.len());
            items.remove(at);
        }
        (4, Value::List(items)) if !items.is_empty() => {
            let from = rng.below(items.len());
            let to = rng.below(items.len() + 1);
            let copy = items[from].clone();
            items.insert(to, copy);
        }
        (5, Value::List(items)) if items.len() > 1 => {
            let a = rng.below(items.len());
            let b = rng.below(items.len());
            items.swap(a, b);
        }
        (6, node) => {
            let inner = std::mem::replace(node, Value::Null);
            *node = Value::List(vec![inner]);
        }
        (7, Value::Bool(flag)) => *flag = !*flag,
        (7, Value::Int(text)) => *text = (rng.below(40) as i64 - 10).to_string(),
        (7, Value::Str(text)) => {
            let suffixes: [&str; 3] = ["", "x", "\u{e9}"];
            let suffix = *rng.pick(&suffixes);
            text.push_str(suffix);
        }
        (_, node) => *node = random_scalar(rng),
    }
}

fn mutate_bytes(bytes: &mut Vec<u8>, rng: &mut SplitMix64) {
    match rng.below(6) {
        0 if !bytes.is_empty() => {
            let at = rng.below(bytes.len());
            bytes[at] = rng.next() as u8;
        }
        1 => {
            let at = rng.below(bytes.len() + 1);
            let byte = *rng.pick(&[
                b'{', b'}', b'[', b']', b',', b':', b'"', b'\\', 0xFF, 0xC3, b'-', b'0', b'e',
            ]);
            bytes.insert(at, byte);
        }
        2 if !bytes.is_empty() => {
            let at = rng.below(bytes.len());
            let end = (at + 1 + rng.below(8)).min(bytes.len());
            bytes.drain(at..end);
        }
        3 => {
            let at = rng.below(bytes.len() + 1);
            bytes.truncate(at);
        }
        4 if !bytes.is_empty() => {
            let at = rng.below(bytes.len());
            let end = (at + 1 + rng.below(16)).min(bytes.len());
            let copy: Vec<u8> = bytes[at..end].to_vec();
            let to = rng.below(bytes.len() + 1);
            bytes.splice(to..to, copy);
        }
        _ => {
            let at = rng.below(bytes.len() + 1);
            let token = rng.pick(&TOKENS).as_bytes().to_vec();
            bytes.splice(at..at, token);
        }
    }
}

fn parse_committed(relative: &str) -> Value {
    let text = std::fs::read_to_string(root().join(relative)).expect("committed file reads");
    json::parse(&text).expect("committed file parses")
}

fn json_files(relative: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root().join(relative))
        .expect("directory reads")
        .map(|entry| entry.expect("entry reads").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".json"))
        .map(|name| format!("{relative}/{name}"))
        .collect();
    names.sort();
    names
}

/// The base documents the mutations start from. The committed
/// example traces, a trace built from each committed scenario
/// record, and the committed fixtures.
fn base_documents() -> (Vec<Value>, Vec<Value>) {
    let mut traces: Vec<Value> = ["looping", "fixation", "bring_your_own"]
        .iter()
        .map(|shape| parse_committed(&format!("examples/{shape}_trace.json")))
        .collect();
    for path in json_files("examples/scenarios") {
        let record = parse_committed(&path);
        traces.push(Value::object(vec![
            (
                "trace_id".to_string(),
                record.get("session_id").cloned().expect("session id"),
            ),
            (
                "goal".to_string(),
                record.get("goal").cloned().expect("goal"),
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
            (
                "events".to_string(),
                record.get("events").cloned().expect("events"),
            ),
        ]));
    }
    let fixtures = json_files("fixtures")
        .iter()
        .map(|path| parse_committed(path))
        .collect();
    (traces, fixtures)
}

/// A document nested around the reader ceiling, as a bare chain
/// of lists or objects or as a chain standing in a trace field.
fn deep_text(rng: &mut SplitMix64) -> String {
    let depth = CEILING - 3 + rng.below(7);
    let chain = |depth: usize, object: bool| -> String {
        if object {
            "{\"a\": ".repeat(depth.saturating_sub(1)) + "{}" + &"}".repeat(depth.saturating_sub(1))
        } else {
            "[".repeat(depth) + &"]".repeat(depth)
        }
    };
    match rng.below(4) {
        0 => chain(depth, false),
        1 => chain(depth, true),
        2 => format!(
            "{{\"trace_id\": \"deep\", \"goal\": {}, \"tools_available\": [], \"events\": []}}",
            chain(depth - 1, false)
        ),
        _ => format!(
            "{{\"trace_id\": \"deep\", \"goal\": \"g\", \"tools_available\": [], \"events\": [{{\"step\": 0, \"tool\": \"t\", \"call\": \"c\", \"progress\": {}}}]}}",
            chain(depth - 3, rng.chance(1, 2))
        ),
    }
}

/// One generated input, as the bytes of a would be trace file.
fn generate(index: usize, rng: &mut SplitMix64, traces: &[Value], fixtures: &[Value]) -> Vec<u8> {
    if index.is_multiple_of(DEEP_EVERY) {
        return deep_text(rng).into_bytes();
    }
    let class = rng.below(100);
    if class < 15 {
        let len = rng.below(48);
        let ascii = rng.chance(1, 2);
        return (0..len)
            .map(|_| {
                let byte = rng.next() as u8;
                if ascii { byte % 0x60 + 0x20 } else { byte }
            })
            .collect();
    }
    if class < 35 {
        let count = 1 + rng.below(30);
        return (0..count).flat_map(|_| rng.pick(&TOKENS).bytes()).collect();
    }
    let mut document = if rng.chance(4, 5) {
        rng.pick(traces).clone()
    } else {
        rng.pick(fixtures).clone()
    };
    for _ in 0..1 + rng.below(3) {
        mutate_value(&mut document, rng);
    }
    let mut bytes = if rng.chance(1, 2) {
        json::to_compact_string(&document)
    } else {
        json::to_pretty_string(&document)
    }
    .into_bytes();
    if rng.chance(1, 3) {
        for _ in 0..1 + rng.below(2) {
            mutate_bytes(&mut bytes, rng);
        }
    }
    bytes
}

/// Run work under catch_unwind and fail the pass with the input
/// that made it panic.
fn guard<T>(what: &str, input: &[u8], work: impl FnOnce() -> T) -> T {
    match catch_unwind(AssertUnwindSafe(work)) {
        Ok(value) => value,
        Err(_) => {
            let shown = String::from_utf8_lossy(&input[..input.len().min(240)]).into_owned();
            panic!("{what} panicked on the input {shown:?}")
        }
    }
}

/// What the in memory path makes of an input, the answer
/// `load_trace` must agree with over the same bytes.
enum Expected {
    NotUtf8,
    NotJson,
    TooDeep,
    Refused(String),
    Accepted(Trace),
}

#[derive(Default)]
struct Tally {
    syntax: usize,
    too_deep: usize,
    refusals: BTreeMap<String, usize>,
    accepted: usize,
    loads: BTreeMap<&'static str, usize>,
    history_rung: usize,
    history_spent: usize,
    history_refused: usize,
    paired_compared: usize,
}

/// Integer text that is not decimal digits after an optional minus
/// sign, the kind of hand built value the PANIC-4 probe carried.
const ODD_INTEGER_TEXT: [&str; 8] = ["+1", " 1", "1x", "", "-", "--1", "\u{663}", "1.0"];

/// The interventions each committed scenario record holds, in order.
fn scenario_histories() -> Vec<Vec<Value>> {
    json_files("examples/scenarios")
        .iter()
        .map(|path| match parse_committed(path).get("interventions") {
            Some(Value::List(items)) if !items.is_empty() => items.clone(),
            _ => panic!("{path} records no interventions"),
        })
        .collect()
}

/// PANIC-12. Call `next_rung` three ways with a history drawn from
/// one committed scenario record, each record mutated with even odds,
/// and tally what the calls with a history answer.
fn history_calls(
    value: &Value,
    input: &[u8],
    histories: &[Vec<Value>],
    hrng: &mut SplitMix64,
    tally: &mut Tally,
) {
    let records = hrng.pick(histories);
    let mut drawn = records[0].get("fired_by").cloned().expect("fired_by");
    let mut history: Vec<Value> = records
        .iter()
        .map(|record| {
            let mut record = record.clone();
            if hrng.chance(1, 2) {
                mutate_value(&mut record, hrng);
            }
            record
        })
        .collect();
    // The pairing of the PANIC-4 probe, a float shape in the drawn
    // detection against integer text in the first record's detection.
    let paired = hrng.chance(1, 2);
    if paired {
        let float = *hrng.pick(&[1.0, -1.0, 0.5, 1e300]);
        drawn.set("shape", Value::Float(float));
        let text = hrng.pick(&ODD_INTEGER_TEXT).to_string();
        if let Some(mut fired_by) = history[0].get("fired_by").cloned() {
            fired_by.set("shape", Value::Int(text));
            history[0].set("fired_by", fired_by);
        }
    }
    let calls = [
        guard("next_rung with a drawn history", input, || {
            next_rung(value, &history)
        }),
        guard("next_rung with the value as history", input, || {
            next_rung(&drawn, std::slice::from_ref(value))
        }),
        guard("next_rung with the drawn detection", input, || {
            next_rung(&drawn, &history)
        }),
    ];
    if paired && calls[2].is_ok() {
        tally.paired_compared += 1;
    }
    for answer in calls {
        match answer {
            Ok(Some(_)) => tally.history_rung += 1,
            Ok(None) => tally.history_spent += 1,
            Err(_) => tally.history_refused += 1,
        }
    }
}

fn run_in_memory(
    input: &[u8],
    rng: &mut SplitMix64,
    histories: &[Vec<Value>],
    hrng: &mut SplitMix64,
    tally: &mut Tally,
) -> Expected {
    let Ok(text) = std::str::from_utf8(input) else {
        return Expected::NotUtf8;
    };
    let value = match guard("json::parse", input, || json::parse(text)) {
        Ok(value) => value,
        Err(ParseError::Syntax) => {
            tally.syntax += 1;
            return Expected::NotJson;
        }
        Err(ParseError::TooDeep) => {
            tally.too_deep += 1;
            return Expected::TooDeep;
        }
    };
    guard("validate_fixture", input, || {
        validate_fixture(&value, "fixture fuzz")
    })
    .ok();
    guard("next_rung", input, || next_rung(&value, &[])).ok();
    history_calls(&value, input, histories, hrng, tally);
    let compact = guard("to_compact_string", input, || {
        json::to_compact_string(&value)
    });
    let reread = guard("json::parse of the compact form", input, || {
        json::parse(&compact)
    })
    .unwrap_or_else(|_| panic!("the compact form reads back, {compact:?}"));
    assert_eq!(
        json::to_compact_string(&reread),
        compact,
        "the compact form prints the same text after a read"
    );
    match guard("Trace::from_dict", input, || Trace::from_dict(&value)) {
        Err(TraceError(message)) => {
            assert!(
                TRACE_REFUSALS.contains(&message.as_str()),
                "an undocumented trace refusal {message:?}"
            );
            *tally.refusals.entry(message.clone()).or_default() += 1;
            Expected::Refused(message)
        }
        Ok(trace) => {
            tally.accepted += 1;
            let found = guard("detect", input, || detect(&trace));
            assert_eq!(found, detect_from(&trace, 0));
            let from = rng.below(trace.events.len() + 4) as i64 - 3;
            guard("detect_from", input, || detect_from(&trace, from));
            Expected::Accepted(trace)
        }
    }
}

fn check_load(path: &Path, input: &[u8], expected: &Expected, tally: &mut Tally) {
    let shown = path.display().to_string();
    let answer = guard("load_trace", input, || load_trace(path));
    let family = match (expected, answer) {
        (Expected::NotUtf8, Err(LoadTraceError::Trace(TraceError(message)))) => {
            assert_eq!(message, format!("trace file is not valid UTF-8, {shown}"));
            "utf8"
        }
        (Expected::NotJson, Err(LoadTraceError::Trace(TraceError(message)))) => {
            assert_eq!(message, format!("trace file is not valid JSON, {shown}"));
            "json"
        }
        (Expected::TooDeep, Err(LoadTraceError::TooDeep(display))) => {
            assert_eq!(display, shown);
            "nesting"
        }
        (Expected::Refused(wanted), Err(LoadTraceError::Trace(TraceError(message)))) => {
            assert_eq!(&message, wanted);
            "trace"
        }
        (Expected::Accepted(trace), Ok(loaded)) => {
            assert_eq!(loaded.trace_id, trace.trace_id);
            assert_eq!(detect(&loaded), detect(trace));
            "accepted"
        }
        (_, answer) => panic!(
            "load_trace disagrees with the in memory path, {answer:?}, on {:?}",
            String::from_utf8_lossy(input)
        ),
    };
    *tally.loads.entry(family).or_default() += 1;
}

/// PANIC-6. The fuzz pass. Every generated input runs through the
/// reader, the trace builder, the detectors, and one in sixteen
/// through the loader, with no panic and no undocumented refusal,
/// and every family of answer is reached.
#[test]
fn panic6_fuzz_pass_meets_no_panic_and_no_undocumented_refusal() {
    std::thread::Builder::new()
        .stack_size(512 * 1024 * 1024)
        .spawn(fuzz_pass)
        .expect("thread spawns")
        .join()
        .expect("the fuzz pass completes");
}

fn fuzz_pass() {
    let (traces, fixtures) = base_documents();
    assert_eq!(traces.len(), 9);
    assert_eq!(fixtures.len(), 13);
    let dir = temp_dir("panic-fuzz");
    let path = dir.join("trace.json");
    let histories = scenario_histories();
    assert_eq!(histories.len(), 6);
    let mut rng = SplitMix64(SEED);
    let mut hrng = SplitMix64(HISTORY_SEED);
    let mut tally = Tally::default();
    for index in 0..BUDGET {
        let input = generate(index, &mut rng, &traces, &fixtures);
        let expected = run_in_memory(&input, &mut rng, &histories, &mut hrng, &mut tally);
        if index.is_multiple_of(LOAD_EVERY) {
            std::fs::write(&path, &input).expect("input written");
            check_load(&path, &input, &expected, &mut tally);
        }
    }
    // The read family, a path that is missing and a path that is
    // a directory.
    for unreadable in [dir.join("missing.json"), dir.clone()] {
        let shown = unreadable.display().to_string();
        match guard("load_trace", b"", || load_trace(&unreadable)) {
            Err(LoadTraceError::Trace(TraceError(message))) => {
                assert_eq!(message, format!("trace file cannot be read, {shown}"));
                *tally.loads.entry("read").or_default() += 1;
            }
            other => panic!("expected a read refusal, got {other:?}"),
        }
    }
    std::fs::remove_dir_all(&dir).ok();
    println!(
        "fuzz tally, syntax {}, too deep {}, accepted {}, refusals {:?}, loads {:?}, \
         history rung {}, spent {}, refused {}, paired compared {}",
        tally.syntax,
        tally.too_deep,
        tally.accepted,
        tally.refusals,
        tally.loads,
        tally.history_rung,
        tally.history_spent,
        tally.history_refused,
        tally.paired_compared
    );
    assert!(
        tally.history_rung > 0,
        "no call with a history named a rung"
    );
    assert!(
        tally.history_spent > 0,
        "no call with a history found the ladder spent"
    );
    assert!(
        tally.history_refused > 0,
        "no call with a history was refused"
    );
    assert!(
        tally.paired_compared > 0,
        "no paired history reached the float and integer text comparison"
    );
    assert!(tally.syntax > 0, "no syntax refusal was reached");
    assert!(tally.too_deep > 0, "no nesting refusal was reached");
    for refusal in TRACE_REFUSALS {
        assert!(
            tally.refusals.get(refusal).is_some_and(|count| *count > 0),
            "the trace refusal {refusal:?} was never reached, {:?}",
            tally.refusals
        );
    }
    assert!(
        tally.accepted >= MIN_ACCEPTED,
        "only {} traces were accepted",
        tally.accepted
    );
    for family in ["read", "utf8", "json", "trace", "nesting", "accepted"] {
        assert!(
            tally.loads.get(family).is_some_and(|count| *count > 0),
            "the load family {family} was never reached, {:?}",
            tally.loads
        );
    }
}

/// Copy the committed fixtures into a fresh directory.
fn fixture_copy(tag: &str) -> (PathBuf, Vec<PathBuf>) {
    let dir = temp_dir(tag);
    let mut files = Vec::new();
    for path in json_files("fixtures") {
        let source = root().join(&path);
        let target = dir.join(source.file_name().expect("file name"));
        std::fs::copy(&source, &target).expect("fixture copied");
        files.push(target);
    }
    (dir, files)
}

/// Assert the one error line or one document discipline of a run,
/// and answer its status.
fn check_run(args: &[&str]) -> i32 {
    let out = run_cli_at_root(args);
    assert!(
        matches!(out.code, 0..=2),
        "status {} for {args:?}, stderr {:?}",
        out.code,
        out.stderr
    );
    if out.code == 0 {
        assert!(
            out.stderr.is_empty(),
            "stderr on a clean run, {:?}",
            out.stderr
        );
        let document = out
            .stdout
            .strip_suffix('\n')
            .expect("the document ends with a newline");
        json::parse(document).expect("stdout is one JSON document");
    } else {
        assert!(
            out.stdout.is_empty(),
            "stdout on a refusal, {:?}",
            out.stdout
        );
        assert!(
            out.stderr.starts_with("error: ") && out.stderr.ends_with('\n'),
            "the error line for {args:?}, {:?}",
            out.stderr
        );
        assert_eq!(
            out.stderr.matches('\n').count(),
            1,
            "one stderr line for {args:?}, {:?}",
            out.stderr
        );
    }
    out.code
}

/// PANIC-7. The binary over 24 trace files and 12 fixture
/// directories from the same generator answers every run with a
/// document at status 0 or one error line at status 1 or 2.
#[test]
fn panic7_binary_answers_mutated_inputs_with_a_document_or_one_error_line() {
    let (traces, _) = base_documents();
    let mut rng = SplitMix64(SEED ^ 0x0062_696E_6172_7921);
    let mut statuses: BTreeMap<i32, usize> = BTreeMap::new();
    let dir = temp_dir("panic-binary");
    for index in 0..24 {
        let bytes = match index {
            0 => json::to_compact_string(rng.pick(&traces)).into_bytes(),
            1 => ("[".repeat(CEILING + 1) + &"]".repeat(CEILING + 1)).into_bytes(),
            2 => ("[".repeat(CEILING) + &"]".repeat(CEILING)).into_bytes(),
            _ => {
                let mut document = rng.pick(&traces).clone();
                for _ in 0..rng.below(3) {
                    mutate_value(&mut document, &mut rng);
                }
                let mut bytes = json::to_pretty_string(&document).into_bytes();
                for _ in 0..rng.below(3) {
                    mutate_bytes(&mut bytes, &mut rng);
                }
                bytes
            }
        };
        let path = dir.join(format!("trace-{index}.json"));
        std::fs::write(&path, &bytes).expect("trace written");
        let code = check_run(&["detect", "--trace", path.to_str().expect("UTF-8 path")]);
        *statuses.entry(code).or_default() += 1;
    }
    let names = scenario_names();
    for index in 0..12 {
        let (fixtures_dir, files) = fixture_copy("panic-binary-fixtures");
        match index {
            0 => {}
            1 => {
                let deep = "[".repeat(CEILING + 1) + &"]".repeat(CEILING + 1);
                std::fs::write(fixtures_dir.join("zz-deep.json"), deep).expect("written");
            }
            _ => {
                let target = rng.pick(&files).clone();
                let text = std::fs::read_to_string(&target).expect("fixture reads");
                let mut document = json::parse(&text).expect("fixture parses");
                for _ in 0..rng.below(3) {
                    mutate_value(&mut document, &mut rng);
                }
                let mut bytes = json::to_pretty_string(&document).into_bytes();
                for _ in 0..rng.below(2) {
                    mutate_bytes(&mut bytes, &mut rng);
                }
                std::fs::write(&target, bytes).expect("fixture written");
            }
        }
        let scenario = *rng.pick(&names);
        let code = check_run(&[
            "intervene",
            "--scenario",
            scenario,
            "--fixtures",
            fixtures_dir.to_str().expect("UTF-8 path"),
        ]);
        *statuses.entry(code).or_default() += 1;
        std::fs::remove_dir_all(&fixtures_dir).ok();
    }
    std::fs::remove_dir_all(&dir).ok();
    println!("binary statuses {statuses:?}");
    for status in [0, 1, 2] {
        assert!(
            statuses.get(&status).is_some_and(|count| *count > 0),
            "status {status} never appeared, {statuses:?}"
        );
    }
}

/// PANIC-3. Setting a key on a value that is not an object leaves
/// it unchanged and never panics. On the base tree the first call
/// panics.
#[test]
fn panic3_set_on_a_value_that_is_not_an_object_leaves_it_unchanged() {
    for original in [
        Value::Null,
        Value::List(vec![Value::int(1)]),
        Value::Str("x".to_string()),
        Value::int(7),
    ] {
        let mut value = original.clone();
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            value.set("k", Value::Bool(true));
        }));
        assert!(outcome.is_ok(), "set panicked on {original:?}");
        assert_eq!(value, original);
    }
}

/// PANIC-3. The answer of set says whether the entry was set.
#[test]
fn panic3_set_answers_whether_it_set_the_entry() {
    let mut object = Value::object(vec![("a".to_string(), Value::int(1))]);
    assert!(object.set("a", Value::int(2)));
    assert!(object.set("b", Value::int(3)));
    assert_eq!(
        object,
        Value::Object(vec![
            ("a".to_string(), Value::int(2)),
            ("b".to_string(), Value::int(3)),
        ])
    );
    let mut list = Value::List(Vec::new());
    assert!(!list.set("a", Value::int(1)));
    assert_eq!(list, Value::List(Vec::new()));
}

/// PANIC-4. Integer text that is not digits after an optional
/// minus sign equals no float and never panics, and canonical text
/// compares exactly as before. On the base tree the probe records
/// panic in a debug build.
#[test]
fn panic4_integer_and_float_equality_never_panics_on_hand_built_text() {
    let detection = json::parse(
        r#"{"trace_id": "t", "shape": 1.0, "pattern": [], "evidence_span": {"start_step": 0, "end_step": 0}}"#,
    )
    .expect("parses");
    let mut fired_by = detection.clone();
    fired_by.set("shape", Value::Int("+1".to_string()));
    let history = vec![Value::object(vec![
        ("rung".to_string(), Value::Str("nudge".to_string())),
        ("fired_by".to_string(), fired_by),
    ])];
    let answer = catch_unwind(AssertUnwindSafe(|| next_rung(&detection, &history)))
        .expect("next_rung does not panic");
    assert_eq!(
        answer.expect("records are valid"),
        Some("nudge".to_string())
    );
    let cases: [(&str, f64, bool); 12] = [
        ("1", 1.0, true),
        ("-1", -1.0, true),
        ("0", 0.0, true),
        ("9007199254740992", 9007199254740992.0, true),
        ("9007199254740993", 9007199254740992.0, false),
        ("12345678901234567890", 12345678901234567890.0, false),
        ("+1", 1.0, false),
        (" 1", 1.0, false),
        ("1x", 1.0, false),
        ("", 1.0, false),
        ("-", -1.0, false),
        ("--1", -1.0, false),
    ];
    for (text, float, equal) in cases {
        let int = Value::Int(text.to_string());
        let answer = catch_unwind(|| {
            (
                py_eq(&int, &Value::Float(float)),
                py_eq(&Value::Float(float), &int),
            )
        })
        .unwrap_or_else(|_| panic!("py_eq panicked on {text:?}"));
        assert_eq!(answer, (equal, equal), "{text:?} against {float}");
    }
}
