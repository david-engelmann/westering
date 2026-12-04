//! PERF-3, PERF-4 and PERF-5. The work bounds of the detector
//! searches.
//!
//! In the test build the searches count one unit of work for every
//! call they gather, every comparison of a candidate cycle, every
//! call position they gather or level, every start they try, every
//! probe of the binary search, and every available tool they
//! examine. These pins run the searches over adversarial traces of
//! 200000 events and over generated traces, and hold the count under
//! the bound the contract states. Every pin also holds the count
//! above a floor the searches cannot go under, so a counter that
//! stopped counting fails the pin rather than passing it.

use super::*;
use crate::trace::{Event, Trace};

/// The work counted since the last call, and a fresh count.
fn take_work() -> u64 {
    WORK.with(|count| count.replace(0))
}

fn trace_of(tools: &[&str], events: Vec<Event>) -> Trace {
    Trace {
        trace_id: "work".to_string(),
        goal: "work bound".to_string(),
        tools_available: tools.iter().map(|tool| tool.to_string()).collect(),
        events,
    }
}

fn no_progress(calls: Vec<(String, String)>) -> Vec<Event> {
    calls
        .into_iter()
        .enumerate()
        .map(|(step, (tool, call))| Event::at(step as i64, &tool, &call, false))
        .collect()
}

/// Runs of three identical calls back to back in one stall window,
/// three tools in turn, the worst case of a search that gathered
/// the rest of the window again after every match.
fn loop_runs(events: usize) -> Trace {
    let three = ["grep", "read", "edit"];
    let mut calls = Vec::new();
    let mut k = 0;
    while calls.len() < events {
        let tool = three[k % 3];
        for _ in 0..3 {
            calls.push((tool.to_string(), format!("{tool}(q={k})")));
        }
        k += 1;
    }
    calls.truncate(events);
    trace_of(&three, no_progress(calls))
}

/// The fixation share at its edge, the worst case of a search that
/// walked from every start. The first half repeats three identical
/// grep calls and one read call, the second half opens with a grep
/// call that differs and repeats three varied grep calls and one
/// read call, and no span qualifies.
fn share_edge(events: usize) -> Trace {
    let mut calls = Vec::new();
    for _ in 0..events / 8 {
        for _ in 0..3 {
            calls.push(("grep".to_string(), "grep(q=a)".to_string()));
        }
        calls.push(("read".to_string(), "read(f=a)".to_string()));
    }
    calls.push(("grep".to_string(), "grep(q=b)".to_string()));
    calls.push(("read".to_string(), "read(f=head)".to_string()));
    let mut m = 0;
    while calls.len() < events {
        for i in 0..3 {
            calls.push(("grep".to_string(), format!("grep(q={m}.{i})")));
        }
        calls.push(("read".to_string(), format!("read(f={m})")));
        m += 1;
    }
    calls.truncate(events);
    trace_of(&["grep", "read"], no_progress(calls))
}

fn ceil_log2(value: u64) -> u64 {
    u64::from(64 - (value.max(1) - 1).leading_zeros())
}

/// The PERF-5 bound for a trace of n events whose list of
/// available tools holds `available` entries.
fn detect_bound(n: usize, available: usize) -> u64 {
    let n = n as u64;
    n * (15 + ceil_log2(n + 1) + available as u64)
}

/// The PERF-4 bound for one window of w events whose trace lists
/// `available` available tools.
fn fixation_bound(w: usize, available: usize) -> u64 {
    let w = w as u64;
    w * (5 + ceil_log2(w + 1) + available as u64)
}

const LARGE: usize = 200_000;

#[test]
fn ceil_log2_reads_the_bit_length() {
    assert_eq!(ceil_log2(1), 0);
    assert_eq!(ceil_log2(2), 1);
    assert_eq!(ceil_log2(3), 2);
    assert_eq!(ceil_log2(4), 2);
    assert_eq!(ceil_log2(5), 3);
    assert_eq!(ceil_log2(200_001), 18);
}

#[test]
fn looping_work_stays_linear_over_back_to_back_runs() {
    let trace = loop_runs(LARGE);
    take_work();
    let found = looping_in_window(&trace, 0, LARGE - 1);
    let spent = take_work();
    assert_eq!(found.len(), LARGE / 3, "every run of three is a catch");
    assert!(
        spent >= LARGE as u64,
        "the counter counts at least one unit per call gathered, counted {spent}"
    );
    assert!(
        spent <= 10 * LARGE as u64,
        "looping work {spent} passes ten units per event over {LARGE} events"
    );
    // PERF-8. The count is deterministic, so it is pinned exactly.
    assert_eq!(spent, 466_668, "the looping work count moved");
}

#[test]
fn fixation_work_stays_near_linear_at_the_share_edge() {
    let trace = share_edge(LARGE);
    take_work();
    let found = fixation_in_window(&trace, 0, LARGE - 1);
    let spent = take_work();
    assert!(found.is_empty(), "no span at the share edge qualifies");
    let starts = (LARGE as u64 * 3) / 4 - 3;
    assert!(
        spent >= starts,
        "the counter counts at least one unit per grep start, counted {spent}"
    );
    let bound = fixation_bound(LARGE, 2);
    assert!(
        spent <= bound,
        "fixation work {spent} passes the bound {bound} over {LARGE} events"
    );
    // PERF-8. The count is deterministic, so it is pinned exactly.
    assert_eq!(spent, 2_484_422, "the fixation work count moved");
}

#[test]
fn detect_work_stays_under_the_bound_on_both_adversarial_traces() {
    // PERF-8. Each count is deterministic, so it is pinned exactly.
    for (name, trace, exact) in [
        ("loop_runs", loop_runs(LARGE), 4_673_302),
        ("share_edge", share_edge(LARGE), 3_509_418),
    ] {
        take_work();
        let found = detect_from(&trace, 0);
        let spent = take_work();
        assert!(!found.is_empty(), "{name} yields its looping catches");
        let bound = detect_bound(LARGE, trace.tools_available.len());
        assert!(
            spent >= LARGE as u64 && spent <= bound,
            "{name} work {spent} stands outside {LARGE} to {bound}"
        );
        assert_eq!(spent, exact, "the {name} work count moved");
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

    fn below(&mut self, bound: u64) -> usize {
        (self.next() % bound) as usize
    }
}

#[test]
fn detect_work_stays_under_the_bound_on_generated_traces() {
    let pool = ["grep", "read", "edit", "test", "finish", "plan"];
    let mut seq = Xorshift(0x5eed_f00d_cafe_0001);
    let mut fixation_catches = 0;
    let mut looping_catches = 0;
    for round in 0..600 {
        let events = seq.below(400);
        let kinds = 1 + seq.below(4);
        let variants = 1 + seq.below(4) as u64;
        let dominant = seq.below(2) == 0;
        let mut calls = Vec::new();
        for _ in 0..events {
            let tool = if dominant && seq.below(4) != 0 {
                pool[0]
            } else {
                pool[seq.below(kinds as u64)]
            };
            let variant = seq.below(variants);
            calls.push((tool.to_string(), format!("{tool}(v={variant})")));
        }
        let mut list = no_progress(calls);
        for event in list.iter_mut() {
            event.progress = seq.below(12) == 0;
        }
        let available: Vec<&str> = (0..seq.below(7)).map(|_| pool[seq.below(6)]).collect();
        let trace = trace_of(&available, list);
        take_work();
        let found = detect_from(&trace, 0);
        let spent = take_work();
        let bound = detect_bound(events, available.len());
        assert!(
            spent <= bound,
            "round {round} work {spent} passes the bound {bound} over {events} events"
        );
        for item in &found {
            match item.get("shape") {
                Some(Value::Str(shape)) if shape == "tool_fixation" => fixation_catches += 1,
                _ => looping_catches += 1,
            }
        }
    }
    assert!(
        fixation_catches > 100 && looping_catches > 100,
        "the generated traces reach both searches, {fixation_catches} fixation and {looping_catches} looping catches"
    );
}
