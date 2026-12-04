//! PERF-2. Byte identity of the detector with its pre-change form.
//!
//! The module below is a verbatim copy of the detector as it stood
//! before the performance slice, the reference the new searches are
//! held to. Only its import paths changed, from the crate to the
//! library. The test runs both over several thousand traces from a
//! fixed seed generator, the edge shapes of the performance
//! measurement among them, and requires the same detections in the
//! same order and the same printed bytes from both.

use westering::pyjson::{self, Value};
use westering::trace::{Event, Trace};

#[path = "../examples/perf/shapes.rs"]
mod shapes;

mod reference {
    use std::cmp::Ordering;
    use std::collections::BTreeMap;

    use westering::pyjson::{Value, int_text_cmp};
    use westering::trace::{Event, Trace};

    pub const LOOP_MIN_RUN: usize = 3;
    pub const CYCLE_MIN_REPEATS: usize = 2;
    pub const CYCLE_MAX_LENGTH: usize = 4;
    pub const FIXATION_MIN_DOMINANT_CALLS: usize = 4;
    pub const FIXATION_MIN_SHARE_NUM: i64 = 3;
    pub const FIXATION_MIN_SHARE_DEN: i64 = 4;

    /// Maximal index ranges of consecutive events with no progress.
    fn stall_windows(events: &[Event]) -> Vec<(usize, usize)> {
        let mut windows = Vec::new();
        let mut start: Option<usize> = None;
        for (idx, event) in events.iter().enumerate() {
            if event.progress {
                if let Some(open) = start.take() {
                    windows.push((open, idx - 1));
                }
            } else if start.is_none() {
                start = Some(idx);
            }
        }
        if let Some(open) = start {
            windows.push((open, events.len() - 1));
        }
        windows
    }

    fn detection(
        trace: &Trace,
        shape: &str,
        pattern: Vec<Value>,
        first: usize,
        last: usize,
        detail: String,
    ) -> Value {
        Value::object(vec![
            ("trace_id".to_string(), Value::Str(trace.trace_id.clone())),
            ("shape".to_string(), Value::Str(shape.to_string())),
            ("pattern".to_string(), Value::List(pattern)),
            (
                "evidence_span".to_string(),
                Value::object(vec![
                    (
                        "start_step".to_string(),
                        Value::Int(trace.events[first].step.clone()),
                    ),
                    (
                        "end_step".to_string(),
                        Value::Int(trace.events[last].step.clone()),
                    ),
                ]),
            ),
            ("detail".to_string(), Value::Str(detail)),
        ])
    }

    fn first_loop_match(trace: &Trace, first: usize, last: usize) -> Option<(Value, usize)> {
        let calls: Vec<&str> = trace.events[first..=last]
            .iter()
            .map(|event| event.call.as_str())
            .collect();
        for offset in 0..calls.len() {
            for length in 1..=CYCLE_MAX_LENGTH {
                if offset + length > calls.len() {
                    break;
                }
                let pattern = &calls[offset..offset + length];
                let needed = if length == 1 {
                    LOOP_MIN_RUN
                } else {
                    CYCLE_MIN_REPEATS
                };
                let mut repeats = 0usize;
                let mut pos = offset;
                while pos + length <= calls.len() && &calls[pos..pos + length] == pattern {
                    repeats += 1;
                    pos += length;
                }
                if repeats >= needed {
                    let end = first + offset + repeats * length - 1;
                    let detail = format!(
                        "call pattern of length {} repeated {} times with no progress",
                        length, repeats
                    );
                    let found = detection(
                        trace,
                        "looping",
                        pattern
                            .iter()
                            .map(|call| Value::Str(call.to_string()))
                            .collect(),
                        first + offset,
                        end,
                        detail,
                    );
                    return Some((found, end));
                }
            }
        }
        None
    }

    fn looping_in_window(trace: &Trace, first: usize, last: usize) -> Vec<Value> {
        let mut found = Vec::new();
        let mut start = first;
        while start <= last {
            match first_loop_match(trace, start, last) {
                Some((found_detection, end)) => {
                    found.push(found_detection);
                    start = end + 1;
                }
                None => break,
            }
        }
        found
    }

    /// Available tools that make no call inside the index range.
    fn unused_available(
        trace: &Trace,
        positions_by_tool: &BTreeMap<String, Vec<usize>>,
        start: usize,
        end: usize,
    ) -> Vec<String> {
        let mut unused = Vec::new();
        for tool in &trace.tools_available {
            match positions_by_tool.get(tool) {
                None => unused.push(tool.clone()),
                Some(positions) => {
                    let idx = positions.partition_point(|position| *position < start);
                    if idx >= positions.len() || positions[idx] > end {
                        unused.push(tool.clone());
                    }
                }
            }
        }
        unused
    }

    /// The shortest span in the window where the tool fixates, or
    /// None. A qualifying span holds at least
    /// FIXATION_MIN_DOMINANT_CALLS calls to the tool, the tool makes
    /// at least three quarters of the calls in the span, the calls to
    /// the tool are not all identical, and at least one available
    /// tool goes unused in the span. The shortest qualifying span
    /// starts and ends on a call to the tool, so the search walks the
    /// tool's own call positions inside the window. Returns (length,
    /// start, end, dominant_calls, unused).
    fn fixation_span_for_tool(
        trace: &Trace,
        positions_by_tool: &BTreeMap<String, Vec<usize>>,
        tool: &str,
    ) -> Option<(usize, usize, usize, usize, Vec<String>)> {
        let positions = positions_by_tool.get(tool)?;
        if positions.len() < FIXATION_MIN_DOMINANT_CALLS {
            return None;
        }
        let events = &trace.events;
        let calls: Vec<&str> = positions
            .iter()
            .map(|idx| events[*idx].call.as_str())
            .collect();
        let total = positions.len();
        // differs_at[i] is the first occurrence after i whose call
        // differs from the call at occurrence i, or None when there
        // is none.
        let mut differs_at: Vec<Option<usize>> = vec![None; total];
        for i in (0..total.saturating_sub(1)).rev() {
            if calls[i + 1] != calls[i] {
                differs_at[i] = Some(i + 1);
            } else {
                differs_at[i] = differs_at[i + 1];
            }
        }
        let mut best: Option<(usize, usize, usize, usize, Vec<String>)> = None;
        for i in 0..=(total - FIXATION_MIN_DOMINANT_CALLS) {
            let mut j = i + FIXATION_MIN_DOMINANT_CALLS - 1;
            while j < total {
                let start = positions[i];
                let end = positions[j];
                let length = end - start + 1;
                if let Some(current) = &best
                    && length >= current.0
                {
                    break;
                }
                let count = j - i + 1;
                let deficit =
                    length as i64 * FIXATION_MIN_SHARE_NUM - count as i64 * FIXATION_MIN_SHARE_DEN;
                if deficit > 0 {
                    // One more call to this tool can cut the deficit
                    // by at most FIXATION_MIN_SHARE_DEN minus
                    // FIXATION_MIN_SHARE_NUM, which is one, so no
                    // occurrence before j plus the deficit can reach
                    // the share threshold from this start.
                    j += deficit as usize;
                    continue;
                }
                match differs_at[i] {
                    None => break,
                    Some(differs) if differs > j => {
                        j = differs;
                        continue;
                    }
                    _ => {}
                }
                let unused = unused_available(trace, positions_by_tool, start, end);
                if unused.is_empty() {
                    // A longer span from this start only uses more
                    // tools.
                    break;
                }
                best = Some((length, start, end, count, unused));
                break;
            }
        }
        best
    }

    /// One fixation detection per dominant tool with a qualifying
    /// span. Detections are ordered by the start step of their
    /// evidence spans, with the tool name breaking a tie between
    /// spans that start at the same step.
    fn fixation_in_window(trace: &Trace, first: usize, last: usize) -> Vec<Value> {
        let mut positions_by_tool: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (idx, event) in trace.events.iter().enumerate().take(last + 1).skip(first) {
            positions_by_tool
                .entry(event.tool.clone())
                .or_default()
                .push(idx);
        }
        let mut found: Vec<(String, String, Value)> = Vec::new();
        for tool in positions_by_tool.keys() {
            let Some((length, start, end, count, unused)) =
                fixation_span_for_tool(trace, &positions_by_tool, tool)
            else {
                continue;
            };
            let detail = format!(
                "tool {} made {} of {} calls with no progress while {} went unused",
                tool,
                count,
                length,
                unused.join(", ")
            );
            let found_detection = detection(
                trace,
                "tool_fixation",
                vec![Value::Str(tool.clone())],
                start,
                end,
                detail,
            );
            found.push((
                trace.events[start].step.clone(),
                tool.clone(),
                found_detection,
            ));
        }
        found.sort_by(|a, b| int_text_cmp(&a.0, &b.0).then_with(|| a.1.cmp(&b.1)));
        found
            .into_iter()
            .map(|(_, _, found_detection)| found_detection)
            .collect()
    }

    /// Every detection in the trace at or after from_step, in span
    /// order.
    pub fn detect(trace: &Trace, from_step: i64) -> Vec<Value> {
        let from = from_step.to_string();
        let events: Vec<Event> = trace
            .events
            .iter()
            .filter(|event| int_text_cmp(&event.step, &from) != Ordering::Less)
            .cloned()
            .collect();
        let view = Trace {
            trace_id: trace.trace_id.clone(),
            goal: trace.goal.clone(),
            tools_available: trace.tools_available.clone(),
            events,
        };
        let mut found: Vec<Value> = Vec::new();
        for (first, last) in stall_windows(&view.events) {
            found.extend(looping_in_window(&view, first, last));
            found.extend(fixation_in_window(&view, first, last));
        }
        found.sort_by(|a, b| {
            int_text_cmp(span_start(a), span_start(b)).then_with(|| shape_of(a).cmp(shape_of(b)))
        });
        found
    }

    fn span_start(detection: &Value) -> &str {
        match detection
            .get("evidence_span")
            .and_then(|span| span.get("start_step"))
        {
            Some(Value::Int(text)) => text,
            _ => "",
        }
    }

    fn shape_of(detection: &Value) -> &str {
        match detection.get("shape") {
            Some(Value::Str(text)) => text,
            _ => "",
        }
    }
}

/// A fixed seed xorshift sequence, so the generated traces are the
/// same on every run.
struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

const POOL: [&str; 6] = ["grep", "read", "edit", "test", "finish", "plan"];

fn trace_of(available: Vec<String>, events: Vec<Event>) -> Trace {
    Trace {
        trace_id: "reference".to_string(),
        goal: "byte identity".to_string(),
        tools_available: available,
        events,
    }
}

fn steps_from(base: i64, gaps: &mut Xorshift, count: usize) -> Vec<String> {
    let mut step = base;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        out.push(step.to_string());
        step += 1 + gaps.below(3) as i64;
    }
    out
}

/// A random trace. The tool mix, the number of call variants per
/// tool, the progress rate, and the available list all vary, the
/// available list with repeats and with tools the trace never
/// calls, and the steps start anywhere from negative to positive
/// with gaps between them.
fn random_trace(seq: &mut Xorshift) -> (Trace, i64) {
    let events = seq.below(90);
    let kinds = 1 + seq.below(5);
    let variants = 1 + seq.below(4);
    let dominant = seq.below(3) == 0;
    let progress_rate = [0, 6, 12, 40][seq.below(4)];
    let steps = steps_from(seq.below(100) as i64 - 50, seq, events);
    let mut list = Vec::with_capacity(events);
    for step in steps {
        let tool = if dominant && seq.below(4) != 0 {
            POOL[0]
        } else {
            POOL[seq.below(kinds)]
        };
        let variant = seq.below(variants);
        let progress = progress_rate > 0 && seq.below(progress_rate) == 0;
        list.push(Event {
            step,
            tool: tool.to_string(),
            call: format!("{tool}(v={variant})"),
            progress,
        });
    }
    let available: Vec<String> = (0..seq.below(8))
        .map(|_| POOL[seq.below(POOL.len())].to_string())
        .collect();
    let first = list.first().map_or(0, |event| event.step.parse().unwrap());
    let from = first + seq.below(9) as i64 - 3;
    (trace_of(available, list), from)
}

/// A trace at the fixation share edge. One tool makes about three
/// quarters of the calls in long runs of identical calls, so the
/// share and the variety tests are close on many spans, and the
/// available list is exactly the tools called or those tools and
/// one more, so the unused test answers both ways.
fn share_critical_trace(seq: &mut Xorshift) -> (Trace, i64) {
    let events = 8 + seq.below(150);
    let mut list = Vec::with_capacity(events);
    let mut variant = 0;
    for step in 0..events {
        let (tool, call) = if seq.below(4) != 0 {
            if seq.below(6) == 0 {
                variant += 1;
            }
            ("grep", format!("grep(v={variant})"))
        } else {
            let other = POOL[1 + seq.below(2)];
            (other, format!("{other}(v={})", seq.below(3)))
        };
        let progress = seq.below(60) == 0;
        list.push(Event::at(step as i64, tool, &call, progress));
    }
    let mut available = vec!["grep".to_string(), "read".to_string(), "edit".to_string()];
    if seq.below(2) == 0 {
        available.push("finish".to_string());
    }
    (trace_of(available, list), 0)
}

/// The shapes of the performance measurement at small sizes, each
/// with a rotation that drops the first few events so the block
/// boundaries fall at every offset.
fn shape_trace(shape: usize, events: usize, rotation: usize) -> Trace {
    let mut calls: Vec<(String, String, bool)> = Vec::new();
    let three = ["grep", "read", "edit"];
    let total = events + rotation;
    let mut k = 0;
    while calls.len() < total {
        match shape {
            0 => {
                let tool = three[k % 3];
                for _ in 0..3 {
                    calls.push((tool.to_string(), format!("{tool}(q={k})"), false));
                }
            }
            1 => {
                for _ in 0..3 {
                    calls.push(("grep".to_string(), format!("grep(q={k})"), false));
                }
                for i in 0..4 {
                    calls.push(("read".to_string(), format!("read(f={k}.{i})"), false));
                }
                calls.push(("edit".to_string(), format!("edit(e={k})"), false));
                calls.push(("test".to_string(), format!("test(t={k})"), true));
            }
            2 => {
                calls.push(("grep".to_string(), "grep(q=a)".to_string(), false));
                calls.push(("read".to_string(), "read(f=b)".to_string(), false));
                calls.push(("edit".to_string(), "edit(e=c)".to_string(), false));
                calls.push(("test".to_string(), format!("test(t={k})"), false));
            }
            3 => {
                let tool = format!("tool{:02}", k % 5);
                for i in 0..6 {
                    calls.push((tool.clone(), format!("{tool}(q={k}.{i})"), false));
                }
            }
            4 => {
                calls.push(("grep".to_string(), "grep(q=same)".to_string(), false));
            }
            _ => {
                if k == 0 {
                    for _ in 0..events / 8 {
                        for _ in 0..3 {
                            calls.push(("grep".to_string(), "grep(q=a)".to_string(), false));
                        }
                        calls.push(("read".to_string(), "read(f=a)".to_string(), false));
                    }
                    calls.push(("grep".to_string(), "grep(q=b)".to_string(), false));
                    calls.push(("read".to_string(), "read(f=head)".to_string(), false));
                }
                for i in 0..3 {
                    calls.push(("grep".to_string(), format!("grep(q={k}.{i})"), false));
                }
                calls.push(("read".to_string(), format!("read(f={k})"), false));
            }
        }
        k += 1;
    }
    calls.truncate(total);
    let list: Vec<Event> = calls
        .into_iter()
        .skip(rotation)
        .enumerate()
        .map(|(step, (tool, call, progress))| Event::at(step as i64, &tool, &call, progress))
        .collect();
    // The share edge shape lists only its two tools at an even
    // rotation, so no span qualifies there, and lists one tool
    // more at an odd rotation, so a span at the edge qualifies.
    let available: Vec<String> = match shape {
        5 if rotation.is_multiple_of(2) => vec!["grep".to_string(), "read".to_string()],
        0 | 5 => vec!["grep".to_string(), "read".to_string(), "edit".to_string()],
        3 => (0..5)
            .map(|t| format!("tool{t:02}"))
            .chain(["finish".to_string()])
            .collect(),
        _ => POOL.iter().map(|tool| tool.to_string()).collect(),
    };
    trace_of(available, list)
}

/// Steps far past the i64 range, held as decimal text, and steps
/// out of order, which a hand built trace may carry though a loaded
/// trace never does.
fn unusual_steps_trace(seq: &mut Xorshift) -> (Trace, i64) {
    let (mut trace, _) = random_trace(seq);
    if seq.below(2) == 0 {
        for (k, event) in trace.events.iter_mut().enumerate() {
            event.step = format!("{}{:06}", "9".repeat(24), k * 2);
        }
    } else {
        let count = trace.events.len();
        for event in trace.events.iter_mut() {
            event.step = (seq.below(count.max(1) * 2) as i64 - 5).to_string();
        }
    }
    (trace, seq.below(7) as i64 - 3)
}

fn assert_identical(trace: &Trace, from: i64, label: &str) -> Vec<Value> {
    let new = westering::detect::detect_from(trace, from);
    let old = reference::detect(trace, from);
    assert_eq!(new, old, "{label} detections differ");
    let new_text = pyjson::dumps_indent2(&Value::List(new.clone()));
    let old_text = pyjson::dumps_indent2(&Value::List(old));
    assert_eq!(new_text, old_text, "{label} printed bytes differ");
    new
}

#[derive(Default)]
struct Reach {
    traces: usize,
    looping: usize,
    fixation: usize,
    two_fixations: usize,
    both_shapes: usize,
}

impl Reach {
    fn record(&mut self, found: &[Value]) {
        self.traces += 1;
        let shapes: Vec<&str> = found
            .iter()
            .map(|item| match item.get("shape") {
                Some(Value::Str(text)) => text.as_str(),
                _ => "",
            })
            .collect();
        let fixations = shapes.iter().filter(|s| **s == "tool_fixation").count();
        let loops = shapes.iter().filter(|s| **s == "looping").count();
        self.looping += usize::from(loops > 0);
        self.fixation += usize::from(fixations > 0);
        self.two_fixations += usize::from(fixations > 1);
        self.both_shapes += usize::from(fixations > 0 && loops > 0);
    }
}

#[test]
fn the_searches_match_the_reference_on_generated_traces() {
    let mut seq = Xorshift(0x00c0_ffee_d00d_5eed);
    let mut reach = Reach::default();
    for round in 0..2500 {
        let (trace, from) = random_trace(&mut seq);
        let found = assert_identical(&trace, from, &format!("random round {round}"));
        reach.record(&found);
    }
    for round in 0..800 {
        let (trace, from) = share_critical_trace(&mut seq);
        let found = assert_identical(&trace, from, &format!("share round {round}"));
        reach.record(&found);
    }
    for round in 0..300 {
        let (trace, from) = unusual_steps_trace(&mut seq);
        let found = assert_identical(&trace, from, &format!("steps round {round}"));
        reach.record(&found);
    }
    assert_eq!(reach.traces, 3600);
    assert!(
        reach.looping > 2000
            && reach.fixation > 1500
            && reach.two_fixations > 800
            && reach.both_shapes > 1200,
        "the generated traces reach every path, looping {} fixation {} two fixations {} both {}",
        reach.looping,
        reach.fixation,
        reach.two_fixations,
        reach.both_shapes
    );
}

#[test]
fn the_searches_match_the_reference_on_the_measured_shapes() {
    let mut traces = 0;
    for shape in 0..6 {
        for events in [0, 1, 3, 4, 5, 7, 8, 9, 16, 31, 64, 97, 160, 240] {
            for rotation in 0..9 {
                let trace = shape_trace(shape, events, rotation);
                assert_eq!(trace.events.len(), events);
                for from in [-1, 0, 2, 5] {
                    assert_identical(
                        &trace,
                        from,
                        &format!("shape {shape} events {events} rotation {rotation} from {from}"),
                    );
                    traces += 1;
                }
            }
        }
    }
    assert_eq!(traces, 6 * 14 * 9 * 4);
}

/// PERF-9. The eight measured shapes as examples/perf/shapes.rs
/// writes them, read through the trace reader.
#[test]
fn the_searches_match_the_reference_on_the_eight_measured_shapes() {
    let mut reach = Reach::default();
    let mut traces = 0;
    for name in shapes::SHAPES {
        for events in [0, 1, 4, 7, 8, 9, 16, 33, 64, 100, 257, 1000] {
            let text = shapes::trace_json(name, events).expect("a measured shape");
            let trace = Trace::from_dict(&pyjson::parse(&text).expect("the trace parses"))
                .expect("the shape is a trace");
            assert_eq!(trace.events.len(), events);
            for from in [-1, 0, 2, 5] {
                let found = assert_identical(&trace, from, &format!("{name} {events} from {from}"));
                reach.record(&found);
                traces += 1;
            }
        }
    }
    assert_eq!(traces, 8 * 12 * 4);
    assert!(
        reach.looping > 0 && reach.fixation > 0,
        "the measured shapes reach both searches, looping {} fixation {}",
        reach.looping,
        reach.fixation
    );
}

#[test]
fn the_searches_match_the_reference_on_the_share_edge_at_scale() {
    // The share edge shape at a size where the walk of the
    // reference from every start in the first half is long, which
    // is where a search that skips work could skip a span.
    for events in [2_000, 2_001, 2_003, 2_006] {
        let trace = shape_trace(5, events, 0);
        let found = assert_identical(&trace, 0, &format!("share edge {events}"));
        assert_eq!(
            found.len(),
            2,
            "the share edge yields its two looping catches"
        );
    }
}
