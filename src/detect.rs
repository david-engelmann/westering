//! Stall detectors over recorded traces.
//!
//! Two failure shapes are detected. Looping is the same
//! call, or a short cycle of calls, repeating without progress.
//! Tool fixation is one tool called over and over with varying
//! calls while the other available tools go unused and the goal
//! does not advance.
//!
//! A stall window is a maximal run of consecutive events in which
//! no event reports progress. Detectors only ever look inside
//! stall windows, so a span containing a progress call is never
//! reported. Both detectors search subspans inside a window, and a
//! fixation detection reports the shortest qualifying subspan for
//! its tool rather than the whole window. A window yields one
//! fixation detection per dominant tool that holds a qualifying
//! span in it.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::pyjson::{Value, int_text_cmp};
use crate::trace::{Event, Trace};

const LOOP_MIN_RUN: usize = 3;
const CYCLE_MIN_REPEATS: usize = 2;
const CYCLE_MAX_LENGTH: usize = 4;
const FIXATION_MIN_DOMINANT_CALLS: usize = 4;
const FIXATION_MIN_SHARE_NUM: i64 = 3;
const FIXATION_MIN_SHARE_DEN: i64 = 4;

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

// The first and last indices come from a stall window over the
// same events, so both stand inside them. Launch slice PANIC-2.
#[allow(clippy::indexing_slicing)]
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

/// The first looping match in a window at or after the offset
/// `from`, with `calls` holding the calls of the whole window
/// and `first` the index of the window's first event. Returns
/// the detection and the index of the last event of its span.
// Every slice of the calls is taken only after the loop checks that
// its end stands at or before the length. Launch slice PANIC-2.
#[allow(clippy::indexing_slicing)]
fn first_loop_match(
    trace: &Trace,
    calls: &[&str],
    first: usize,
    from: usize,
) -> Option<(Value, usize)> {
    for offset in from..calls.len() {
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
            while pos + length <= calls.len() {
                work();
                if &calls[pos..pos + length] != pattern {
                    break;
                }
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

/// Every looping match in the window, in order. The calls of the
/// window are gathered once, and after a match the search resumes
/// at the event after its span, so the walk over a window does
/// work linear in its length however many matches it holds.
// The window bounds come from a stall window over the same events.
// Launch slice PANIC-2.
#[allow(clippy::indexing_slicing)]
fn looping_in_window(trace: &Trace, first: usize, last: usize) -> Vec<Value> {
    let calls: Vec<&str> = trace.events[first..=last]
        .iter()
        .map(|event| {
            work();
            event.call.as_str()
        })
        .collect();
    let mut found = Vec::new();
    let mut from = 0;
    while from < calls.len() {
        match first_loop_match(trace, &calls, first, from) {
            Some((found_detection, end)) => {
                found.push(found_detection);
                from = end + 1 - first;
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
        work();
        match positions_by_tool.get(tool) {
            None => unused.push(tool.clone()),
            Some(positions) => {
                let idx = positions.partition_point(|position| *position < start);
                if positions.get(idx).is_none_or(|position| *position > end) {
                    unused.push(tool.clone());
                }
            }
        }
    }
    unused
}

/// Whether some available tool makes no call inside the index
/// range, the test unused_available answers without building
/// its list.
fn has_unused(
    trace: &Trace,
    positions_by_tool: &BTreeMap<String, Vec<usize>>,
    start: usize,
    end: usize,
) -> bool {
    trace.tools_available.iter().any(|tool| {
        work();
        match positions_by_tool.get(tool) {
            None => true,
            Some(positions) => {
                let idx = positions.partition_point(|position| *position < start);
                positions.get(idx).is_none_or(|position| *position > end)
            }
        }
    })
}

// The share level search below rests on the level of a call
// falling by at most one from one call of a tool to the next.
const _: () = assert!(FIXATION_MIN_SHARE_DEN - FIXATION_MIN_SHARE_NUM == 1);

/// The shortest span in the window where the tool fixates, or
/// None. A qualifying span holds at least
/// FIXATION_MIN_DOMINANT_CALLS calls to the tool, the tool makes
/// at least three quarters of the calls in the span, the calls to
/// the tool are not all identical, and at least one available
/// tool goes unused in the span. The shortest qualifying span
/// starts and ends on a call to the tool, so the search runs over
/// the tool's own call positions inside the window. Returns
/// (length, start, end, dominant_calls, unused).
///
/// From each start the search finds the first end that meets the
/// share and variety conditions by a binary search over the
/// levels of the tool's calls, so the work per start is
/// logarithmic and never a walk across the window. That end
/// closes the shortest span from the start that meets both, and
/// since a longer span from the same start only uses more tools,
/// it is the one span from that start the unused test needs to
/// see. The shortest span over every start wins, the earliest
/// start breaking a tie.
// The positions are indices into the trace events, and calls,
// differs_at, level and by_level each hold one entry per position,
// total in all. The start i runs under total less the minimum
// count, i + 1 stands under total in the differs_at pass, from is
// at most total less one since differs_at holds occurrence indices
// and i stands at least the minimum count less one under total, the
// probe mid stands under high, which is at most total, and j is
// from or an occurrence index read back from by_level. Launch slice
// PANIC-2.
#[allow(clippy::indexing_slicing)]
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
        .map(|idx| {
            work();
            events[*idx].call.as_str()
        })
        .collect();
    let total = positions.len();
    // differs_at[i] is the first occurrence after i whose call
    // differs from the call at occurrence i, or None when there
    // is none.
    let mut differs_at: Vec<Option<usize>> = vec![None; total];
    for i in (0..total.saturating_sub(1)).rev() {
        work();
        if calls[i + 1] != calls[i] {
            differs_at[i] = Some(i + 1);
        } else {
            differs_at[i] = differs_at[i + 1];
        }
    }
    // The span from occurrence i to occurrence j meets the share
    // when NUM times its length is at most DEN times its count,
    // which reads level[j] <= level[i] + DEN - NUM with level[k]
    // equal to NUM times positions[k] less DEN times k. From one
    // occurrence to the next the level falls by at most DEN less
    // NUM, which is one, so when the level at the first allowed
    // end stands above the ceiling, the first end that meets the
    // share stands exactly on the ceiling, and by_level finds it.
    let level: Vec<i64> = positions
        .iter()
        .enumerate()
        .map(|(k, position)| {
            work();
            *position as i64 * FIXATION_MIN_SHARE_NUM - k as i64 * FIXATION_MIN_SHARE_DEN
        })
        .collect();
    let mut by_level: Vec<(i64, usize)> = level.iter().copied().zip(0..total).collect();
    by_level.sort_unstable();
    let mut best: Option<(usize, usize, usize, usize)> = None;
    for i in 0..=(total - FIXATION_MIN_DOMINANT_CALLS) {
        work();
        // A span whose calls to the tool are all identical never
        // qualifies, so the end stands at or past the first
        // occurrence that differs from the start.
        let Some(differs) = differs_at[i] else {
            continue;
        };
        let from = differs.max(i + FIXATION_MIN_DOMINANT_CALLS - 1);
        let ceiling = level[i] + FIXATION_MIN_SHARE_DEN - FIXATION_MIN_SHARE_NUM;
        let j = if level[from] <= ceiling {
            from
        } else {
            let key = (ceiling, from);
            let mut low = 0;
            let mut high = total;
            while low < high {
                work();
                let mid = low + (high - low) / 2;
                if by_level[mid] < key {
                    low = mid + 1;
                } else {
                    high = mid;
                }
            }
            match by_level.get(low) {
                Some(&(found_level, found)) if found_level == ceiling => found,
                _ => continue,
            }
        };
        let start = positions[i];
        let end = positions[j];
        let length = end - start + 1;
        if let Some(current) = &best
            && length >= current.0
        {
            continue;
        }
        if !has_unused(trace, positions_by_tool, start, end) {
            // A longer span from this start only uses more
            // tools.
            continue;
        }
        best = Some((length, start, end, j - i + 1));
    }
    best.map(|(length, start, end, count)| {
        let unused = unused_available(trace, positions_by_tool, start, end);
        (length, start, end, count, unused)
    })
}

/// One fixation detection per dominant tool with a qualifying
/// span. Detections are ordered by the start step of their
/// evidence spans, with the tool name breaking a tie between
/// spans that start at the same step.
// The start of a qualifying span is a call position of its tool,
// an index into the trace events. Launch slice PANIC-2.
#[allow(clippy::indexing_slicing)]
fn fixation_in_window(trace: &Trace, first: usize, last: usize) -> Vec<Value> {
    let mut positions_by_tool: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, event) in trace.events.iter().enumerate().take(last + 1).skip(first) {
        work();
        match positions_by_tool.get_mut(event.tool.as_str()) {
            Some(positions) => positions.push(idx),
            None => {
                positions_by_tool.insert(event.tool.clone(), vec![idx]);
            }
        }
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

/// Every detection in the trace, in span order, the detections the
/// detect command prints for the same trace.
///
/// The detectors read the events at step zero and after, so a stall
/// recorded wholly below step zero is not reported. This is
/// [`detect_from`] with a from step of zero.
///
/// Each detection is an object with five fields. `trace_id` names
/// the trace, `shape` is `"looping"` or `"tool_fixation"`, `pattern`
/// is the list of repeated calls for looping or a list holding the
/// one fixated tool for fixation, `evidence_span` holds the `start_step` and
/// `end_step` of the span the detection rests on, and `detail`
/// describes the catch in one sentence. Detections are ordered by
/// the start step of their spans, with the shape name breaking a
/// tie.
pub fn detect(trace: &Trace) -> Vec<Value> {
    detect_from(trace, 0)
}

/// Every detection over the events at or after `from_step`, in span
/// order.
///
/// Events whose step is below the from step are dropped before the
/// stall windows form, so a stall that starts below it is judged
/// only by its part at or after it. The sandbox harness passes the
/// step after its last intervention, so a stall already answered by
/// a rung is not reported again. The detections have the shape and
/// order [`detect`] describes.
pub fn detect_from(trace: &Trace, from_step: i64) -> Vec<Value> {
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

#[cfg(test)]
thread_local! {
    static WORK: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Count one unit of search work. The count exists in the test
/// build alone, where the work bounds of the searches are pinned,
/// and in every other build this does nothing.
#[inline(always)]
fn work() {
    #[cfg(test)]
    WORK.with(|count| count.set(count.get() + 1));
}

#[cfg(test)]
#[path = "detect_work_tests.rs"]
mod work_tests;
