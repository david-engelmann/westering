//! Launch slice, library API. API-1, API-4, and API-12.
//!
//! These pins read the declarations in the crate's source, so a
//! public module, a root re-export, or an emulation helper made
//! public or dropped from the documented surface fails here even
//! where nothing outside the crate names it yet.
//! The last pin reads the package exclude list against the files the
//! doc tests open, so the published crate carries what they read.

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
    // Altered by the launch slice command line wiring, CLI-7, the
    // amendment to API-1. The importing agent logs slice declared
    // pub mod import in src/lib.rs, so the documented module list
    // gained import in its sorted place.
    //
    // Altered by the observability slice, OBS-12, the amendment to
    // API-1. src/lib.rs declares pub mod otel, so the documented
    // module list gains otel in its sorted place.
    let expected_modules: Vec<(String, bool)> = [
        ("detect", false),
        ("import", false),
        ("json", false),
        ("judgment", false),
        ("ladder", false),
        ("otel", false),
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
/// Every top level `pub` form is read, and a line of any other form
/// or an exported macro is refused rather than passed over (API-14).
fn public_items(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in source.lines() {
        assert!(
            !line.starts_with("#[macro_export]"),
            "public_items does not read an exported macro"
        );
        if line.starts_with("pub use ") {
            names.extend(reexported_names(line));
            continue;
        }
        let Some(rest) = line.strip_prefix("pub ") else {
            continue;
        };
        let mut words = rest.split_whitespace().peekable();
        let mut keyword = words.next().unwrap_or("");
        // Function qualifiers, in the order Rust takes them. A const
        // followed by fn, async, unsafe, or extern qualifies a
        // function, and otherwise declares a constant.
        loop {
            let next = words.peek().copied().unwrap_or("");
            let qualifies_a_function = matches!(next, "fn" | "async" | "unsafe" | "extern");
            match keyword {
                "const" if qualifies_a_function => {}
                "async" | "unsafe" => {}
                "extern" => {
                    if words.peek().is_some_and(|word| word.starts_with('"')) {
                        words.next();
                    }
                }
                _ => break,
            }
            keyword = words.next().unwrap_or("");
        }
        if keyword == "static" && words.peek() == Some(&"mut") {
            words.next();
        }
        assert!(
            matches!(
                keyword,
                "fn" | "const" | "static" | "struct" | "enum" | "union" | "trait" | "type" | "mod"
            ),
            "public_items does not read the declaration {line:?}"
        );
        let name: String = words
            .next()
            .unwrap_or("")
            .chars()
            .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
            .collect();
        assert!(!name.is_empty(), "no name in the declaration {line:?}");
        names.push(name);
    }
    names.sort();
    names
}

/// API-14. The declaration reader reads every top level public form
/// and refuses a form it does not read.
#[test]
fn api14_the_declaration_reader_reads_every_public_form() {
    let forms = "pub fn a() {}\n\
                 pub const fn b() {}\n\
                 pub async fn c() {}\n\
                 pub unsafe fn d() {}\n\
                 pub const unsafe fn e() {}\n\
                 pub extern \"C\" fn f() {}\n\
                 pub const G: u8 = 0;\n\
                 pub static H: u8 = 0;\n\
                 pub static mut I: u8 = 0;\n\
                 pub struct J;\n\
                 pub enum K {}\n\
                 pub union L { x: u8 }\n\
                 pub trait M {}\n\
                 pub unsafe trait N {}\n\
                 pub type O = u8;\n\
                 pub mod p;\n\
                 pub use q::{R, S};\n\
                 pub(crate) fn hidden() {}\n\
                 \x20   pub fn method() {}\n";
    assert_eq!(
        public_items(forms),
        [
            "G", "H", "I", "J", "K", "L", "M", "N", "O", "R", "S", "a", "b", "c", "d", "e", "f",
            "p"
        ]
        .iter()
        .map(|name| name.to_string())
        .collect::<Vec<_>>()
    );
    for unread in [
        "pub impl X {}\n",
        "pub macro m() {}\n",
        "#[macro_export]\nmacro_rules! m { () => {} }\n",
    ] {
        let refused = std::panic::catch_unwind(|| public_items(unread));
        assert!(refused.is_err(), "the form {unread:?} was passed over");
    }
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

/// The public declarations at the top level of a source, each with
/// whether a `#[doc(hidden)]` line stands among the attribute and doc
/// comment lines directly above it. Every line passes through
/// `public_items`, so a form it does not read is still refused.
fn public_items_with_hidden_marks(source: &str) -> Vec<(String, bool)> {
    let mut items = Vec::new();
    let mut hidden = false;
    for line in source.lines() {
        let names = public_items(line);
        if line == "#[doc(hidden)]" {
            hidden = true;
            continue;
        }
        if names.is_empty() && (line.starts_with("#[") || line.starts_with("///")) {
            continue;
        }
        items.extend(names.into_iter().map(|name| (name, hidden)));
        hidden = false;
    }
    items.sort();
    items
}

/// API-16. src/import.rs declares no public item but the ten the
/// documentation lists and the two only the test suite reads, and
/// the two carry the hidden mark while the ten do not, as API-17
/// amended the four of API-16 and HARD-4 added load_auto.
#[test]
fn api16_the_import_module_documents_nine_items_and_hides_two() {
    let marked = |items: &[(&str, bool)]| {
        let mut items: Vec<(String, bool)> = items
            .iter()
            .map(|(name, hidden)| (name.to_string(), *hidden))
            .collect();
        items.sort();
        items
    };
    // API-17 altered this list. The two length limits of the call
    // text are read by nothing outside src/import.rs, so they are
    // private and no longer among the hidden items.
    // HARD-4 amended API-16 to add load_auto.
    assert_eq!(
        public_items_with_hidden_marks(&read_text("src/import.rs")),
        marked(&[
            ("Format", false),
            ("ImportError", false),
            ("LoadLogError", false),
            ("ProgressRule", false),
            ("Sniffed", false),
            ("import_log", false),
            ("load_auto", false),
            ("load_log", false),
            ("no_format_refusal", false),
            ("sniff_file", false),
            ("call_text_of", true),
            ("fnv1a64", true),
        ])
    );
    // Controls. The reader must be able to fail, so it is shown
    // reading a lost mark, a mark above a doc comment and a derive,
    // and a mark that does not carry past the item it stands above.
    assert_eq!(
        public_items_with_hidden_marks("/// Doc.\npub fn fnv1a64() {}\n"),
        marked(&[("fnv1a64", false)])
    );
    assert_eq!(
        public_items_with_hidden_marks(
            "#[doc(hidden)]\n/// Doc.\n#[derive(Debug)]\npub struct A;\npub fn b() {}\n"
        ),
        marked(&[("A", true), ("b", false)])
    );
    let refused = std::panic::catch_unwind(|| {
        public_items_with_hidden_marks("#[doc(hidden)]\npub impl X {}\n")
    });
    assert!(refused.is_err(), "an unread form was passed over");
}

/// The committed files under a directory of the repository, as
/// paths relative to the root with forward slashes, in sorted order.
fn files_under(relative: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![relative.to_string()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(root().join(&dir)).expect("committed directory reads") {
            let entry = entry.expect("directory entry reads");
            let name = format!("{}/{}", dir, entry.file_name().to_string_lossy());
            if entry.file_type().expect("entry type reads").is_dir() {
                pending.push(name);
            } else {
                found.push(name);
            }
        }
    }
    found.sort();
    found
}

/// The paths the doc comments of a source open through `Path::new`.
fn opened_paths(source: &str) -> Vec<String> {
    let mut paths = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim_start();
        if !(trimmed.starts_with("//!") || trimmed.starts_with("///")) {
            continue;
        }
        let mut rest = trimmed;
        while let Some(at) = rest.find("Path::new(\"") {
            let after = &rest[at + "Path::new(\"".len()..];
            let end = after.find('"').expect("the path literal closes");
            paths.push(after[..end].to_string());
            rest = &after[end..];
        }
    }
    paths
}

/// The quoted patterns of the exclude list in the manifest, in order.
fn exclude_patterns(manifest: &str) -> Vec<String> {
    let start = manifest
        .find("\nexclude = [")
        .expect("the manifest has an exclude list");
    let body = &manifest[start..];
    let close = body.find(']').expect("the exclude list closes");
    body[..close]
        .lines()
        .filter_map(|line| {
            line.trim()
                .trim_end_matches(',')
                .strip_prefix('"')
                .and_then(|inner| inner.strip_suffix('"'))
                .map(str::to_string)
        })
        .collect()
}

/// Whether one pattern of the forms the list uses matches a path, or
/// an error naming a form this reading does not cover.
fn pattern_matches(pattern: &str, path: &str) -> Result<bool, String> {
    let glob = |text: &str| text.contains(['*', '?', '[', '!', '\\']);
    if let Some(dir) = pattern.strip_suffix("/**") {
        if glob(dir) {
            return Err(format!("unread pattern form {}", pattern));
        }
        return Ok(path.starts_with(&format!("{}/", dir.trim_start_matches('/'))));
    }
    if glob(pattern) {
        return Err(format!("unread pattern form {}", pattern));
    }
    if pattern.contains('/') {
        Ok(path == pattern.trim_start_matches('/'))
    } else {
        Ok(path.rsplit('/').next() == Some(pattern))
    }
}

/// Whether the package leaves a path out, the last matching pattern
/// deciding and a pattern starting with `!` taking the path back.
fn left_out(patterns: &[String], path: &str) -> Result<bool, String> {
    let mut out = false;
    for pattern in patterns {
        let (negated, body) = match pattern.strip_prefix('!') {
            Some(body) => (true, body),
            None => (false, pattern.as_str()),
        };
        if pattern_matches(body, path)? {
            out = !negated;
        }
    }
    Ok(out)
}

/// API-12. The package carries every file a doc test opens, takes
/// back no other excluded file, and still leaves out the other
/// committed examples and the tests.
#[test]
fn api12_package_carries_every_file_a_doc_test_opens_and_no_other() {
    let patterns = exclude_patterns(&read_text("Cargo.toml"));
    let mut opened: Vec<String> = files_under("src")
        .iter()
        .flat_map(|name| opened_paths(&read_text(name)))
        .collect();
    opened.sort();
    opened.dedup();
    // The scan finds the doc test of API-6, so the checks below are
    // never vacuous.
    assert!(
        opened.contains(&"examples/looping_trace.json".to_string()),
        "the doc tests open {:?}",
        opened
    );
    for path in &opened {
        assert!(root().join(path).is_file(), "{} is committed", path);
        assert_eq!(
            left_out(&patterns, path),
            Ok(false),
            "the package carries {}, which a doc test opens",
            path
        );
    }
    for pattern in &patterns {
        if let Some(taken_back) = pattern.strip_prefix('!') {
            assert!(
                opened.iter().any(|path| path == taken_back),
                "the exclude list takes back {}, which no doc test opens",
                taken_back
            );
        }
    }
    let mut kept_out = files_under("examples");
    kept_out.retain(|path| !opened.contains(path));
    assert!(kept_out.contains(&"examples/fixation_trace.json".to_string()));
    kept_out.extend(files_under("tests"));
    kept_out.extend(["AGENTS.md".to_string(), "CONTRACT.md".to_string()]);
    for path in &kept_out {
        assert_eq!(
            left_out(&patterns, path),
            Ok(true),
            "the package leaves out {}",
            path
        );
    }
    assert_eq!(left_out(&patterns, "src/lib.rs"), Ok(false));
    // Controls. The reading decides by the last matching pattern, so a
    // negation moved ahead of the directory pattern is read as leaving
    // the file out, and it refuses a pattern form it does not read.
    let ordered = vec!["examples/**".to_string(), "!examples/a.json".to_string()];
    assert_eq!(left_out(&ordered, "examples/a.json"), Ok(false));
    assert_eq!(left_out(&ordered, "examples/b.json"), Ok(true));
    let reversed = vec!["!examples/a.json".to_string(), "examples/**".to_string()];
    assert_eq!(left_out(&reversed, "examples/a.json"), Ok(true));
    let wildcard = vec!["examples/*.json".to_string()];
    assert!(left_out(&wildcard, "examples/a.json").is_err());
    assert_eq!(
        opened_paths(
            "//! load(Path::new(\"a/b.json\"), Path::new(\"c.json\"))\nPath::new(\"d.json\")\n"
        ),
        vec!["a/b.json".to_string(), "c.json".to_string()]
    );
}

/// The doc comment directly above the first line of a source that
/// starts with the given text once trimmed, as one line of prose.
fn doc_above(source: &str, signature: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let at = lines
        .iter()
        .position(|line| line.trim_start().starts_with(signature))
        .unwrap_or_else(|| panic!("no line starts with {signature:?}"));
    let mut doc: Vec<&str> = lines[..at]
        .iter()
        .rev()
        .take_while(|line| line.trim_start().starts_with("///"))
        .map(|line| line.trim_start().trim_start_matches("///").trim())
        .collect();
    doc.reverse();
    doc.join(" ")
}

/// PANIC-13. The three file readers state the stack their recursion
/// needs.
#[test]
fn panic13_the_file_readers_state_their_stack_need() {
    for (file, signature) in [
        ("src/trace.rs", "pub fn load_trace("),
        ("src/judgment.rs", "pub fn load_fixture_file("),
        ("src/judgment.rs", "pub fn new(directory: &Path)"),
    ] {
        let doc = doc_above(&read_text(file), signature);
        for statement in [
            "Reading recurses once per container on the deepest path",
            "a document near the ceiling needs a thread stack far larger than the default",
            "The command line runs on a thread with a stack of 512 MiB",
        ] {
            assert!(
                doc.contains(statement),
                "{file} {signature} lost {statement:?}, {doc:?}"
            );
        }
    }
    // Control. A doc comment without the statement is read as such.
    let bare = "/// Read one file.\npub fn load_trace(path: &Path) {}\n";
    assert_eq!(doc_above(bare, "pub fn load_trace("), "Read one file.");
}

/// The list of parts in the crate documentation, from its first item
/// to the blank documentation line that closes it.
fn crate_parts(lib: &str) -> String {
    lib.lines()
        .take_while(|line| line.starts_with("//!"))
        .skip_while(|line| !line.starts_with("//! - "))
        .take_while(|line| *line != "//!")
        .collect::<Vec<&str>>()
        .join("\n")
}

/// API-17. The crate documentation links the import module among the
/// parts of the crate, in the list that links every other public
/// module.
#[test]
fn api17_the_crate_documentation_names_the_import_module() {
    let parts = crate_parts(&read_text("src/lib.rs"));
    for name in ["trace", "import", "ladder", "sandbox", "judgment", "json"] {
        assert!(parts.contains(&format!("[`{name}`]")), "{name} {parts}");
    }
    assert!(parts.contains("[`detect`](mod@detect)"), "{parts}");
    // Control. The reader keeps the list alone, so a link before or
    // after it does not count, and a list without the import line is
    // told apart.
    let sample = "//! See [`import`].\n//!\n//! - [`trace`] reads.\n//!   more.\n//!\n//! Also [`import`].\nmod x;\n";
    assert_eq!(crate_parts(sample), "//! - [`trace`] reads.\n//!   more.");
    assert!(!crate_parts(sample).contains("[`import`]"));
}
