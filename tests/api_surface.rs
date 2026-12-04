//! Launch slice, library API. API-1 and API-4.
//!
//! These pins read the declarations in the crate's source, so a
//! public module, a root re-export, or an emulation helper made
//! public or dropped from the documented surface fails here even
//! where nothing outside the crate names it yet.

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_text(relative: &str) -> String {
    std::fs::read_to_string(root().join(relative)).expect("committed file reads")
}

/// The names a `pub use` line or block brings in, with the module
/// path stripped.
fn reexported_names(block: &str) -> Vec<String> {
    let inner = match (block.find('{'), block.rfind('}')) {
        (Some(open), Some(close)) => &block[open + 1..close],
        _ => block
            .trim_end_matches(';')
            .rsplit("::")
            .next()
            .unwrap_or(""),
    };
    inner
        .split(',')
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .collect()
}

/// The surface src/lib.rs declares, as public modules with their
/// hidden mark and the names the root re-exports.
fn declared_surface(source: &str) -> (Vec<(String, bool)>, Vec<String>) {
    let mut modules = Vec::new();
    let mut names = Vec::new();
    let mut hidden_next = false;
    let mut pending: Option<String> = None;
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(open) = pending.as_mut() {
            open.push_str(trimmed);
            if trimmed.ends_with(';') {
                names.extend(reexported_names(open));
                pending = None;
            }
            continue;
        }
        if trimmed == "#[doc(hidden)]" {
            hidden_next = true;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("pub mod ") {
            modules.push((rest.trim_end_matches(';').to_string(), hidden_next));
        } else if trimmed.starts_with("pub use ") {
            if trimmed.ends_with(';') {
                names.extend(reexported_names(trimmed));
            } else {
                pending = Some(trimmed.to_string());
            }
        }
        hidden_next = false;
    }
    names.sort();
    (modules, names)
}

/// API-1. The crate root declares exactly the documented modules,
/// pyjson among them under its hidden mark, and re-exports exactly
/// the documented names.
#[test]
fn api1_crate_root_declares_exactly_the_documented_surface() {
    let (modules, names) = declared_surface(&read_text("src/lib.rs"));
    let expected_modules: Vec<(String, bool)> = [
        ("detect", false),
        ("json", false),
        ("judgment", false),
        ("ladder", false),
        ("sandbox", false),
        ("trace", false),
        ("pyjson", true),
    ]
    .iter()
    .map(|(name, hidden)| (name.to_string(), *hidden))
    .collect();
    assert_eq!(modules, expected_modules);
    let mut expected_names: Vec<String> = [
        "detect",
        "detect_from",
        "load_trace",
        "Trace",
        "Event",
        "TraceError",
        "LoadTraceError",
        "run_session",
        "scenario_names",
        "scenarios",
        "Scenario",
        "RunSessionError",
        "next_rung",
        "apply_rung",
        "build_intervention",
        "LadderError",
        "FixturePlayer",
        "FixtureLoadError",
        "JudgmentSource",
        "JudgmentError",
        "CONFIDENCE_THRESHOLD",
        "check_answer",
        "trusted",
        "validate_fixture",
    ]
    .iter()
    .map(|name| name.to_string())
    .collect();
    expected_names.sort();
    assert_eq!(names, expected_names);
    // Controls. The reader must be able to fail, so it is shown
    // reading a lost hidden mark and an added re-export.
    let unmarked = "pub mod pyjson;\npub use trace::{Trace, load_trace};\n";
    let (modules, names) = declared_surface(unmarked);
    assert_eq!(modules, vec![("pyjson".to_string(), false)]);
    assert_eq!(names, vec!["Trace".to_string(), "load_trace".to_string()]);
    let single = "#[doc(hidden)]\npub mod pyjson;\npub use pyjson::py_str;\n";
    let (modules, names) = declared_surface(single);
    assert_eq!(modules, vec![("pyjson".to_string(), true)]);
    assert_eq!(names, vec!["py_str".to_string()]);
}

/// The public declarations at the top level of a source, by name.
fn public_items(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in source.lines() {
        for prefix in [
            "pub fn ",
            "pub const ",
            "pub static ",
            "pub struct ",
            "pub enum ",
        ] {
            if let Some(rest) = line.strip_prefix(prefix) {
                let name: String = rest
                    .chars()
                    .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                    .collect();
                names.push(name);
            }
        }
        if line.starts_with("pub use ") {
            names.extend(reexported_names(line));
        }
    }
    names.sort();
    names
}

/// API-4. The internal pyjson module keeps public only the facade
/// types it re-exports and what the test suite or the binary reads,
/// and its first doc line states that it is internal.
#[test]
fn api4_pyjson_keeps_public_only_what_the_tests_and_binary_read() {
    let source = read_text("src/pyjson.rs");
    let mut expected: Vec<String> = [
        "ParseError",
        "Value",
        "parse",
        "py_eq",
        "py_repr",
        "py_float_repr",
        "int_text_cmp",
        "deepest_path",
        "dumps_compact",
        "dumps_indent2",
        "decimal_digit_value",
    ]
    .iter()
    .map(|name| name.to_string())
    .collect();
    expected.sort();
    assert_eq!(public_items(&source), expected);
    assert!(
        source.starts_with(
            "//! Internal module for the test suite and the command line binary,\n//! not part of the stable API."
        ),
        "the pyjson module states it is internal"
    );
    // Control. An emulation helper made public again is read.
    let reopened = "pub fn py_str(value: &Value) -> String {\npub(crate) fn py_repr_str() {}\n";
    assert_eq!(public_items(reopened), vec!["py_str".to_string()]);
    // The facade module names nothing after the emulation.
    let facade = read_text("src/json.rs");
    assert!(
        public_items(&facade)
            .iter()
            .all(|name| !name.starts_with("py_"))
    );
    assert_eq!(
        public_items(&facade),
        vec![
            "ParseError".to_string(),
            "Value".to_string(),
            "parse".to_string(),
            "to_compact_string".to_string(),
            "to_pretty_string".to_string(),
        ]
    );
}
