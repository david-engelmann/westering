//! PERF-1, PERF-6 and PERF-7. The inputs of the performance
//! measurement, the work counter, and the page that reports the
//! measurement.
//!
//! The measurement example writes its traces through the shapes
//! module, and this test reads the same module, so the bytes the
//! measurement ran on are the bytes pinned here.

mod common;

#[path = "../examples/perf/shapes.rs"]
mod shapes;
#[path = "../examples/perf/table.rs"]
mod table;

use common::root;
use shapes::{SHAPES, trace_json};
use westering::pyjson::{self, Value};
use westering::trace::Trace;

/// The SHA-256 digest of every shape at 1000 and 10000 events.
const DIGESTS: [(&str, usize, &str); 16] = [
    (
        "no_windows",
        1000,
        "a7f8ef8c44ba2587a3587a91140ac80cc5f0e1132b42cf5aa28e9812c3accce7",
    ),
    (
        "no_windows",
        10000,
        "ef4bdd40abc29ea6cae012d8c76399832c1c7ba7e01d380e7fd3a7866e008f93",
    ),
    (
        "long_distinct",
        1000,
        "9c6afeea312e69d41dba9a34305aa1bb0eedc2657c90f2bd2c6513b6e774c45c",
    ),
    (
        "long_distinct",
        10000,
        "535efd355f87367c8455835f7ab4f171e7669eb368376aa8e3941475d4caae40",
    ),
    (
        "short_windows",
        1000,
        "bf63271f82324ccc47141c57acc87573da342ac6a125ab0b120ce0e073c4659b",
    ),
    (
        "short_windows",
        10000,
        "37847c19f068a9fbb6ba6fbf2c6f44b9907a35edbeff0342021bbd7b9fdf2443",
    ),
    (
        "long_identical",
        1000,
        "2711a776052dad899d7d08fbb6bb2136486b98c9e6e6632076b2c540d1ce1062",
    ),
    (
        "long_identical",
        10000,
        "4a2996b6a8b893cc6cc2dd68939021f9e678e42195009a7acf94b6430ea4ebd7",
    ),
    (
        "near_cycles",
        1000,
        "bb5be8ac73e8cee978cf61da853a17e5df2532f37423fc82d16f20a780e78fb5",
    ),
    (
        "near_cycles",
        10000,
        "2884f6b5f799b4b82f1e225a64b6e0fbf98aa0fd9fa96967e4d32453b98c9a91",
    ),
    (
        "fixation_heavy",
        1000,
        "bb6c599f9fd29269015ae46204fe15fb8c188331f494889df5952a576bb2bb4e",
    ),
    (
        "fixation_heavy",
        10000,
        "089339938b0d14f5f675b47a2b637a8ba030344d25d3ac953d7e138f8974740c",
    ),
    (
        "loop_runs",
        1000,
        "790998ef2f629361e8a2f2b246eb0c2147fca83f9a73582a9deb2ce69e330d6d",
    ),
    (
        "loop_runs",
        10000,
        "0f6638d719b1898937ae487cfbb612da60972435254021a17faeac83767671d8",
    ),
    (
        "share_edge",
        1000,
        "0dc4621d403396d7b343e29d149d2e7aafa5240eaccca4b84fb195fb798e256e",
    ),
    (
        "share_edge",
        10000,
        "d15d9f6464c743cece1b00a77c769fdf8d7e5bd24fa3af3a929d48f428a84c1e",
    ),
];

/// The detections each shape yields at 1000 events, as the page
/// reports them, with the count of looping catches among them.
const DETECTIONS_AT_1000: [(&str, usize, usize); 8] = [
    ("no_windows", 0, 0),
    ("long_distinct", 0, 0),
    ("short_windows", 222, 111),
    ("long_identical", 1, 1),
    ("near_cycles", 0, 0),
    ("fixation_heavy", 16, 0),
    ("loop_runs", 333, 333),
    ("share_edge", 2, 2),
];

fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(data);
    digest.iter().map(|byte| format!("{:02x}", byte)).collect()
}

#[test]
fn every_shape_writes_its_pinned_bytes() {
    for name in SHAPES {
        let sizes: Vec<usize> = DIGESTS
            .iter()
            .filter(|(shape, _, _)| *shape == name)
            .map(|(_, events, _)| *events)
            .collect();
        assert_eq!(sizes, vec![1000, 10000], "{name} is pinned at both sizes");
    }
    for (name, events, digest) in DIGESTS {
        let text = trace_json(name, events).expect("the shape is known");
        assert_eq!(
            sha256_hex(text.as_bytes()),
            digest,
            "{name} at {events} events no longer writes the measured bytes"
        );
        assert_eq!(
            trace_json(name, events).as_deref(),
            Some(text.as_str()),
            "{name} writes the same bytes on a second call"
        );
    }
    assert!(trace_json("no_such_shape", 10).is_none());
}

#[test]
fn every_shape_is_a_synthetic_trace_of_the_asked_length() {
    for name in SHAPES {
        for events in [0, 1, 7, 8, 9, 17, 1000] {
            let text = trace_json(name, events).expect("the shape is known");
            let data = pyjson::parse(&text).expect("the trace parses");
            assert_eq!(
                data.get("synthetic"),
                Some(&Value::Bool(true)),
                "{name} is marked synthetic"
            );
            let trace = Trace::from_dict(&data).expect("the trace loads");
            assert_eq!(trace.events.len(), events, "{name} at {events} events");
            for (step, event) in trace.events.iter().enumerate() {
                assert_eq!(event.step, step.to_string(), "{name} steps count from zero");
            }
        }
    }
}

#[test]
fn every_shape_yields_the_detections_the_page_names() {
    for (name, total, loops) in DETECTIONS_AT_1000 {
        let text = trace_json(name, 1000).expect("the shape is known");
        let trace = Trace::from_dict(&pyjson::parse(&text).unwrap()).unwrap();
        let found = westering::detect::detect(&trace);
        let looping = found
            .iter()
            .filter(|item| item.get("shape") == Some(&Value::Str("looping".to_string())))
            .count();
        assert_eq!(
            (found.len(), looping),
            (total, loops),
            "{name} at 1000 events"
        );
    }
}

#[test]
fn the_performance_page_stands_in_the_index_and_the_book() {
    let read = |path: &str| std::fs::read_to_string(root().join(path)).unwrap();
    let page = read("docs/performance.md");
    assert!(page.starts_with("# Performance\n"));
    assert!(
        page.contains("cargo run --release --example perf -- measure"),
        "the page names the command that reruns the measurement"
    );
    for name in SHAPES {
        assert!(page.contains(&format!("`{name}`")), "the page names {name}");
    }
    assert!(read("docs/README.md").contains("| [Performance](performance.md) |"));
    assert_eq!(
        read("book/src/performance.md"),
        "{{#include ../../docs/performance.md}}\n"
    );
    assert!(read("book/src/SUMMARY.md").contains("\n- [Performance](performance.md)\n"));
}

#[test]
fn the_sources_read_no_clock_and_count_work_in_the_test_build_alone() {
    let markers = [
        ["Inst", "ant"].concat(),
        ["System", "Time"].concat(),
        ["std::", "time"].concat(),
    ];
    let mut scanned = 0;
    for entry in std::fs::read_dir(root().join("src")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|suffix| suffix != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for marker in &markers {
            assert!(
                !text.contains(marker.as_str()),
                "{} names {marker}",
                path.display()
            );
        }
        scanned += 1;
    }
    assert!(scanned >= 9, "the scan reads every source, read {scanned}");
    // Every line of the detector that names the counter stands
    // under a test build attribute, the declaration through its
    // thread local block and the increment directly.
    let detect = std::fs::read_to_string(root().join("src/detect.rs")).unwrap();
    let lines: Vec<&str> = detect.lines().collect();
    let mut named = 0;
    for (at, line) in lines.iter().enumerate() {
        if !line.contains("WORK") {
            continue;
        }
        named += 1;
        let above = lines[at - 1].trim();
        let guarded = above == "#[cfg(test)]"
            || (above == "thread_local! {" && lines[at - 2].trim() == "#[cfg(test)]");
        assert!(
            guarded,
            "src/detect.rs line {} counts outside the test build",
            at + 1
        );
    }
    assert_eq!(named, 2, "the counter is declared once and counted once");
}

/// PERF-10. The page and the doc of the example state what turn
/// taking does and does not do, where each column of counts came
/// from, and the complexity with the cost of each lookup.
#[test]
fn the_page_states_the_turns_the_counts_and_the_complexity() {
    let read = |path: &str| std::fs::read_to_string(root().join(path)).unwrap();
    let page = read("docs/performance.md").replace('\n', " ");
    for statement in [
        "which spreads a load that comes and goes across both without making it equal for each",
        "Every count of work now is a count the unit tests pin",
        "one run of an instrumented copy of the old detector, with the same counter at the same places, that the tree does not keep",
        "| O(W log W + W A log W) per window,",
        "| O(n log n + n A log n), at most",
        "which the counted units count as one unit each",
        "| 466668 |",
        "| 2484422 |",
        "| 4673302 |",
        "| 3509418 |",
    ] {
        assert!(page.contains(statement), "the page lost {statement:?}");
    }
    assert!(
        !page.contains("the load fell on both alike"),
        "the page claims turn taking made the load equal"
    );
    let example: String = read("examples/perf/main.rs")
        .lines()
        .filter_map(|line| line.strip_prefix("//!"))
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        example.contains("which spreads a load that comes and goes on a shared machine across them without making it equal for each"),
        "the example doc lost the turn taking statement"
    );
    assert!(!example.contains("falls on all of them alike"));
}

/// The cells of a Markdown table line.
fn cells(line: &str) -> usize {
    line.matches('|').count() - 1
}

/// PERF-11. Every row the example prints has one cell for every
/// column of the header, the row of a size every binary skipped
/// among them.
#[test]
fn every_row_of_the_measurement_table_fills_the_header() {
    for count in 1..=3 {
        let (header, rule) = table::header(count);
        assert_eq!(cells(&header), 5 + 2 * count);
        assert_eq!(cells(&rule), cells(&header));
        let seconds = " 0.0100 |".repeat(count);
        let rss = " 2.6 |".repeat(count);
        let measured = table::row(
            "loop_runs",
            1000,
            0.1,
            "333",
            &seconds,
            &rss,
            "d7c89d97a88d945e",
        );
        assert_eq!(cells(&measured), cells(&header), "{measured}");
        let skipped = table::skipped_row("loop_runs", 1000000, count);
        assert_eq!(cells(&skipped), cells(&header), "{skipped}");
    }
    assert_eq!(
        table::skipped_row("share_edge", 1000000, 2),
        "| share_edge | 1000000 | | | skipped | skipped | | | every binary skipped |"
    );
}
