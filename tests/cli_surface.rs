//! The command line surface corpus.
//!
//! Every case in cli_corpus.json was classified by construction
//! against the Python implementation westering was ported from
//! under PR-36 to PR-43 and the binary together. A case whose
//! exit code, streams, and final files all match the Python
//! implementation byte for byte is marked oracle, the corpus's
//! name for that source, and carries the Python expectation.
//! A case whose exit code and final files match the Python
//! implementation but whose stream text differs is marked clap
//! and carries the binary's text, because help text and
//! malformed invocation error text are clap's presentation.
//! LAUNCH-6 gave this paragraph its wording.
//! Nothing else can enter the corpus, since a case that differs
//! in code or files is a functional divergence and stops the
//! regeneration. The split is pinned below by count, so a case
//! cannot change sides without the suite failing. Each case runs
//! the binary in a fresh directory seeded with the committed
//! example trace and the committed fixtures, plus any files the
//! case itself seeds, and compares the exit code, both streams,
//! and the full final state of the directory.
//!
//! The corpus file holds a setup map and a list of cases. The
//! setup map gives the path and text of every file a case
//! directory starts with. Each case carries its name, its source,
//! its argv, an optional seed map of further files, and an expect
//! object holding the exit code and the stdout and stderr text.
//! An expect object may also carry a files map, the explicit
//! form, and the final directory must then equal that map. An
//! expect object without one is the compact form, and the final
//! directory must then equal the setup files overlaid by the
//! case's seed files, with no file added, none missing, and no
//! body changed. The harness reads the corpus once, refuses a
//! case or an expect object that carries a field it does not
//! read, and runs the cases of each source on as many worker
//! threads as the machine offers. A failing case does not stop
//! the run, and the test ends with one assertion that names
//! every failing case in corpus order and the fields that
//! differed.
//!
//! Round 6 regeneration. Thirteen cases were re-recorded
//! against the Round 6 binary and no case was added or removed
//! and no case changed sides, so the counts below stand.
//! Eleven cases carry the scenario enumeration in their help
//! or error text, and the enumeration gains the fork scenario
//! under PR-48. Two oracle cases run the loop-never-clears
//! session, whose record gains the fork intervention under
//! PR-46. Every other case stands byte for byte as the Round 5
//! tree left it.
//!
//! Round 9 addition. One case was added under PR-63,
//! intervene-help-short, firing the help short behind intervene
//! in the direct position, and no standing case changed its
//! expectation or its side, so the counts below move by that
//! one case alone.
//!
//! Round 12 addition. Eight oracle cases were added under
//! PR-74, firing the fork scenario through intervene behind
//! its states, plain and with the judgment seam's answer
//! families on the way to the fork, and no standing case
//! changed its expectation or its side, so the total and
//! oracle counts below move by those eight cases alone.
//!
//! Compact corpus slice. Every case carried a files map equal to
//! the setup files overlaid by its own seeds, and the maps were
//! dropped under CORPUS-4, which took the corpus file from
//! 47,930,989 bytes to 2,422,657. Re-expanding every compact case
//! gave back its pre-change case in 4493 of 4493 cases under
//! CORPUS-5. No case was added or removed, no expectation
//! changed, and no case changed sides, so the counts below stand.
//! The harness reads both forms under CORPUS-1 and CORPUS-2 and
//! runs the cases on several threads under CORPUS-6.
//!
//! Command line wiring regeneration. The root gained the import,
//! mcp and version lines and detect gained its format and progress
//! flags, so 1360 clap cases were re-recorded under CLI-11 and
//! CLI-13 against a base binary built from main at 279ab52, which
//! reproduces every committed case, and the binary of this branch.
//! By stream and kind, 264 streams took the new root help, 21 the
//! new detect help and 1072 the new detect usage line, and three
//! cases took the one difference CLI-13 names for each. 3133 cases
//! stand unchanged, no oracle case changed, no case changed its
//! exit code, its final files or its side, and no case was added
//! or removed, so the counts below stand.

mod common;

use std::collections::BTreeMap;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use common::{CliOutput, run_cli, temp_dir};
use westering::pyjson::{self, Value};

const EXPECTED_CASES: usize = 4493;
const EXPECTED_ORACLE_CASES: usize = 449;
const EXPECTED_CLAP_CASES: usize = 4044;

/// The fields a case may carry.
const CASE_FIELDS: [&str; 5] = ["name", "source", "argv", "seed", "expect"];

/// The fields an expect object may carry.
const EXPECT_FIELDS: [&str; 4] = ["code", "stdout", "stderr", "files"];

/// A directory state, relative path to file text.
type Files = BTreeMap<String, String>;

/// One corpus case as the harness reads it.
#[derive(Clone, Debug)]
struct Case {
    name: String,
    source: String,
    argv: Vec<String>,
    seed: Vec<(String, String)>,
    code: i32,
    stdout: String,
    stderr: String,
    /// The explicit final files, or None for the compact form.
    files: Option<Files>,
}

/// The corpus as the harness reads it.
struct Corpus {
    setup: Vec<(String, String)>,
    cases: Vec<Case>,
}

fn text_map(value: &Value, what: &str) -> Result<Vec<(String, String)>, String> {
    match value {
        Value::Object(entries) => entries
            .iter()
            .map(|(path, body)| match body {
                Value::Str(text) => Ok((path.clone(), text.clone())),
                _ => Err(format!("{what} entry {path} is not text")),
            })
            .collect(),
        _ => Err(format!("{what} is not an object")),
    }
}

fn text_field(value: &Value, field: &str, what: &str) -> Result<String, String> {
    match value.get(field) {
        Some(Value::Str(text)) => Ok(text.clone()),
        Some(_) => Err(format!("{what} field {field} is not text")),
        None => Err(format!("{what} has no {field} field")),
    }
}

fn known_fields(value: &Value, known: &[&str], what: &str) -> Result<(), String> {
    match value {
        Value::Object(entries) => {
            for (field, _) in entries {
                if !known.contains(&field.as_str()) {
                    return Err(format!("{what} carries the unknown field {field}"));
                }
            }
            Ok(())
        }
        _ => Err(format!("{what} is not an object")),
    }
}

/// Read one case, refusing a field the harness does not read so a
/// misspelt files field cannot pass as the compact form.
fn read_case(value: &Value, index: usize) -> Result<Case, String> {
    let name = text_field(value, "name", &format!("case {index}"))?;
    let what = format!("case {name}");
    known_fields(value, &CASE_FIELDS, &what)?;
    let source = text_field(value, "source", &what)?;
    let argv = match value.get("argv") {
        Some(Value::List(items)) => items
            .iter()
            .map(|item| match item {
                Value::Str(text) => Ok(text.clone()),
                _ => Err(format!("{what} argv item is not text")),
            })
            .collect::<Result<Vec<String>, String>>()?,
        Some(_) => return Err(format!("{what} field argv is not a list")),
        None => return Err(format!("{what} has no argv field")),
    };
    let seed = match value.get("seed") {
        Some(seed) => text_map(seed, &format!("{what} seed"))?,
        None => Vec::new(),
    };
    let expect = value
        .get("expect")
        .ok_or_else(|| format!("{what} has no expect field"))?;
    let expect_what = format!("{what} expect");
    known_fields(expect, &EXPECT_FIELDS, &expect_what)?;
    let code = match expect.get("code") {
        Some(Value::Int(text)) => text
            .parse::<i32>()
            .map_err(|_| format!("{expect_what} code {text} is out of range"))?,
        Some(_) => return Err(format!("{expect_what} field code is not an integer")),
        None => return Err(format!("{expect_what} has no code field")),
    };
    let stdout = text_field(expect, "stdout", &expect_what)?;
    let stderr = text_field(expect, "stderr", &expect_what)?;
    let files = match expect.get("files") {
        Some(files) => Some(
            text_map(files, &format!("{expect_what} files"))?
                .into_iter()
                .collect(),
        ),
        None => None,
    };
    Ok(Case {
        name,
        source,
        argv,
        seed,
        code,
        stdout,
        stderr,
        files,
    })
}

fn read_corpus(text: &str) -> Result<Corpus, String> {
    let corpus = pyjson::parse(text).map_err(|err| format!("corpus does not parse, {err}"))?;
    let setup = text_map(
        corpus.get("setup").ok_or("corpus has no setup field")?,
        "setup",
    )?;
    let cases = corpus
        .get("cases")
        .and_then(Value::as_list)
        .ok_or("corpus has no cases list")?
        .iter()
        .enumerate()
        .map(|(index, case)| read_case(case, index))
        .collect::<Result<Vec<Case>, String>>()?;
    Ok(Corpus { setup, cases })
}

/// The committed corpus, read once for every test in this file.
fn corpus() -> &'static Corpus {
    static CORPUS: OnceLock<Corpus> = OnceLock::new();
    CORPUS.get_or_init(|| {
        read_corpus(include_str!("cli_corpus.json"))
            .unwrap_or_else(|err| panic!("the corpus reads, {err}"))
    })
}

/// The final files a case expects. The explicit map when the case
/// carries one, otherwise the setup files overlaid by the seeds.
fn expected_files(setup: &[(String, String)], case: &Case) -> Files {
    if let Some(files) = &case.files {
        return files.clone();
    }
    let mut files: Files = setup.iter().cloned().collect();
    for (path, body) in &case.seed {
        files.insert(path.clone(), body.clone());
    }
    files
}

/// How a final directory state differs from the expected one.
#[derive(Debug, PartialEq)]
struct FilesDiff {
    added: Vec<String>,
    missing: Vec<String>,
    changed: Vec<String>,
}

/// None when the two states are equal path for path and byte for
/// byte, otherwise the paths that were added, went missing, or
/// changed their body.
fn files_diff(want: &Files, got: &Files) -> Option<FilesDiff> {
    if want == got {
        return None;
    }
    let added = got
        .keys()
        .filter(|path| !want.contains_key(*path))
        .cloned()
        .collect();
    let missing = want
        .keys()
        .filter(|path| !got.contains_key(*path))
        .cloned()
        .collect();
    let changed = want
        .iter()
        .filter(|(path, body)| got.get(*path).is_some_and(|text| text != *body))
        .map(|(path, _)| path.clone())
        .collect();
    Some(FilesDiff {
        added,
        missing,
        changed,
    })
}

/// One field of a case that did not match.
#[derive(Debug, PartialEq)]
enum Mismatch {
    Code { want: i32, got: i32 },
    Stdout(String),
    Stderr(String),
    Files(FilesDiff),
    Panic(String),
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Mismatch::Code { want, got } => write!(f, "exit code, want {want}, got {got}"),
            Mismatch::Stdout(at) => write!(f, "stdout, {at}"),
            Mismatch::Stderr(at) => write!(f, "stderr, {at}"),
            Mismatch::Files(diff) => write!(
                f,
                "final files, added {:?}, missing {:?}, changed {:?}",
                diff.added, diff.missing, diff.changed
            ),
            Mismatch::Panic(message) => write!(f, "the case panicked, {message}"),
        }
    }
}

/// The first line where two texts part, for a failure message.
fn first_difference(want: &str, got: &str) -> String {
    fn clip(line: Option<&str>) -> String {
        match line {
            Some(text) => format!("{:?}", text.chars().take(120).collect::<String>()),
            None => "end of text".to_string(),
        }
    }
    let mut want_lines = want.split_inclusive('\n');
    let mut got_lines = got.split_inclusive('\n');
    let mut number = 1;
    loop {
        let (left, right) = (want_lines.next(), got_lines.next());
        if left != right {
            return format!("line {number} want {} got {}", clip(left), clip(right));
        }
        if left.is_none() {
            return "texts are equal".to_string();
        }
        number += 1;
    }
}

/// Every field where one finished run of a case differs from what
/// the case expects, in a fixed order. Empty when the case passes.
fn case_mismatches(
    setup: &[(String, String)],
    case: &Case,
    out: &CliOutput,
    got_files: &Files,
) -> Vec<Mismatch> {
    let mut found = Vec::new();
    if out.code != case.code {
        found.push(Mismatch::Code {
            want: case.code,
            got: out.code,
        });
    }
    if out.stdout != case.stdout {
        found.push(Mismatch::Stdout(first_difference(
            &case.stdout,
            &out.stdout,
        )));
    }
    if out.stderr != case.stderr {
        found.push(Mismatch::Stderr(first_difference(
            &case.stderr,
            &out.stderr,
        )));
    }
    if let Some(diff) = files_diff(&expected_files(setup, case), got_files) {
        found.push(Mismatch::Files(diff));
    }
    found
}

fn write_seed(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("seed directory created");
    }
    std::fs::write(&path, text).expect("seed written");
}

fn snapshot(dir: &Path) -> Files {
    let mut files = BTreeMap::new();
    let mut stack: Vec<PathBuf> = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in std::fs::read_dir(&current).expect("case dir readable") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                let rel = path
                    .strip_prefix(dir)
                    .expect("path stands under the case dir")
                    .to_string_lossy()
                    .replace('\\', "/");
                let text = std::fs::read_to_string(&path).expect("case file is UTF-8");
                files.insert(rel, text);
            }
        }
    }
    files
}

/// A case directory, removed when the case is done with it, a
/// panicking case included.
struct CaseDir(PathBuf);

impl Drop for CaseDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// Run one case in a fresh directory and compare every field.
fn check_case(setup: &[(String, String)], case: &Case) -> Vec<Mismatch> {
    let dir = CaseDir(temp_dir("corpus"));
    for (file, text) in setup {
        write_seed(&dir.0, file, text);
    }
    for (file, text) in &case.seed {
        write_seed(&dir.0, file, text);
    }
    let args: Vec<&str> = case.argv.iter().map(String::as_str).collect();
    let out = run_cli(&args, &dir.0);
    let got_files = snapshot(&dir.0);
    case_mismatches(setup, case, &out, &got_files)
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        text.to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "a panic with no text".to_string()
    }
}

/// A case that failed, with every field that differed.
#[derive(Debug)]
struct Failure {
    name: String,
    mismatches: Vec<Mismatch>,
}

/// Run every case on the given number of worker threads. Each
/// worker takes the next case not yet taken, so a failing or
/// panicking case never stops the others, and the failures come
/// back in corpus order whatever order the workers finished in.
fn run_corpus(setup: &[(String, String)], cases: &[&Case], workers: usize) -> Vec<Failure> {
    let next = AtomicUsize::new(0);
    let failed: Mutex<Vec<(usize, Failure)>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers.clamp(1, cases.len().max(1)) {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(case) = cases.get(index) else {
                        break;
                    };
                    let mismatches = catch_unwind(AssertUnwindSafe(|| check_case(setup, case)))
                        .unwrap_or_else(|payload| vec![Mismatch::Panic(panic_text(&*payload))]);
                    if !mismatches.is_empty() {
                        failed
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .push((
                                index,
                                Failure {
                                    name: case.name.clone(),
                                    mismatches,
                                },
                            ));
                    }
                }
            });
        }
    });
    in_corpus_order(
        failed
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner()),
    )
}

/// The failures sorted by the corpus index each one carries, with
/// the index dropped, whatever order they were found in.
fn in_corpus_order(mut failed: Vec<(usize, Failure)>) -> Vec<Failure> {
    failed.sort_by_key(|(index, _)| *index);
    failed.into_iter().map(|(_, failure)| failure).collect()
}

/// The failure list as the final assertion prints it.
fn report(failures: &[Failure]) -> String {
    let mut text = String::new();
    for failure in failures {
        text.push_str(&format!("case {}\n", failure.name));
        for mismatch in &failure.mismatches {
            text.push_str(&format!("    {mismatch}\n"));
        }
    }
    text
}

fn workers() -> usize {
    std::thread::available_parallelism().map_or(1, |count| count.get())
}

fn run_cases(source: &str, expected: usize) {
    let corpus = corpus();
    assert_eq!(corpus.cases.len(), EXPECTED_CASES, "corpus case count");
    let selected: Vec<&Case> = corpus
        .cases
        .iter()
        .filter(|case| case.source == source)
        .collect();
    assert_eq!(
        selected.len(),
        expected,
        "corpus {source} case count, a case changed sides"
    );
    let failures = run_corpus(&corpus.setup, &selected, workers());
    assert!(
        failures.is_empty(),
        "{} of {} {source} cases failed\n{}",
        failures.len(),
        selected.len(),
        report(&failures)
    );
}

#[test]
fn oracle_cases_match_the_python_oracle_byte_for_byte() {
    run_cases("oracle", EXPECTED_ORACLE_CASES);
}

#[test]
fn clap_cases_match_the_oracle_on_code_and_files_and_carry_clap_text() {
    run_cases("clap", EXPECTED_CLAP_CASES);
}

/// A synthetic setup for the pins below, written for this file.
fn pin_setup() -> Vec<(String, String)> {
    vec![
        ("t.json".to_string(), "{\"synthetic\":true}".to_string()),
        ("fx/a.json".to_string(), "{\"a\":1}\n".to_string()),
    ]
}

/// A synthetic case for the pins below, seeded with the given files
/// and carrying the given explicit files, or the compact form.
fn pin_case(name: &str, seed: &[(&str, &str)], files: Option<&[(&str, &str)]>) -> Case {
    Case {
        name: name.to_string(),
        source: "oracle".to_string(),
        argv: vec!["detect".to_string()],
        seed: seed
            .iter()
            .map(|(path, body)| (path.to_string(), body.to_string()))
            .collect(),
        code: 0,
        stdout: "out\n".to_string(),
        stderr: String::new(),
        files: files.map(|files| {
            files
                .iter()
                .map(|(path, body)| (path.to_string(), body.to_string()))
                .collect()
        }),
    }
}

fn pin_files(entries: &[(&str, &str)]) -> Files {
    entries
        .iter()
        .map(|(path, body)| (path.to_string(), body.to_string()))
        .collect()
}

fn pin_output(case: &Case) -> CliOutput {
    CliOutput {
        code: case.code,
        stdout: case.stdout.clone(),
        stderr: case.stderr.clone(),
    }
}

#[test]
fn compact_form_expects_the_setup_overlaid_by_the_seeds_and_nothing_else() {
    let case = pin_case("compact", &[("s.json", "S"), ("deep/s.txt", "")], None);
    let want = pin_files(&[
        ("t.json", "{\"synthetic\":true}"),
        ("fx/a.json", "{\"a\":1}\n"),
        ("s.json", "S"),
        ("deep/s.txt", ""),
    ]);
    assert_eq!(expected_files(&pin_setup(), &case), want);
    assert_eq!(files_diff(&want, &want.clone()), None);
    assert!(case_mismatches(&pin_setup(), &case, &pin_output(&case), &want).is_empty());
    // A case with no seed expects the setup files alone.
    let bare = pin_case("bare", &[], None);
    assert_eq!(
        expected_files(&pin_setup(), &bare),
        pin_files(&[
            ("t.json", "{\"synthetic\":true}"),
            ("fx/a.json", "{\"a\":1}\n")
        ])
    );
}

#[test]
fn compact_form_seed_overlays_a_setup_path_with_its_own_body() {
    let case = pin_case("overlay", &[("t.json", "seeded")], None);
    let want = expected_files(&pin_setup(), &case);
    assert_eq!(want.get("t.json").map(String::as_str), Some("seeded"));
    assert_eq!(want.len(), 2);
    let setup_body = pin_files(&[
        ("t.json", "{\"synthetic\":true}"),
        ("fx/a.json", "{\"a\":1}\n"),
    ]);
    assert_eq!(
        files_diff(&want, &setup_body),
        Some(FilesDiff {
            added: vec![],
            missing: vec![],
            changed: vec!["t.json".to_string()],
        })
    );
}

#[test]
fn compact_form_rejects_a_stray_added_file() {
    let case = pin_case("stray", &[("s.json", "S")], None);
    let want = expected_files(&pin_setup(), &case);
    let mut got = want.clone();
    got.insert("stray.txt".to_string(), String::new());
    let stray = || FilesDiff {
        added: vec!["stray.txt".to_string()],
        missing: vec![],
        changed: vec![],
    };
    assert_eq!(files_diff(&want, &got), Some(stray()));
    assert_eq!(
        case_mismatches(&pin_setup(), &case, &pin_output(&case), &got),
        vec![Mismatch::Files(stray())]
    );
}

#[test]
fn compact_form_rejects_a_missing_seeded_or_setup_file() {
    let case = pin_case("missing", &[("s.json", "S")], None);
    let want = expected_files(&pin_setup(), &case);
    let mut got = want.clone();
    got.remove("s.json");
    assert_eq!(
        files_diff(&want, &got),
        Some(FilesDiff {
            added: vec![],
            missing: vec!["s.json".to_string()],
            changed: vec![],
        })
    );
    let mut got = want.clone();
    got.remove("fx/a.json");
    assert_eq!(
        files_diff(&want, &got),
        Some(FilesDiff {
            added: vec![],
            missing: vec!["fx/a.json".to_string()],
            changed: vec![],
        })
    );
}

#[test]
fn compact_form_rejects_a_changed_seeded_or_setup_body() {
    let case = pin_case("changed", &[("s.json", "S")], None);
    let want = expected_files(&pin_setup(), &case);
    // One trailing newline is enough to fail the case.
    let mut got = want.clone();
    got.insert("s.json".to_string(), "S\n".to_string());
    assert_eq!(
        files_diff(&want, &got),
        Some(FilesDiff {
            added: vec![],
            missing: vec![],
            changed: vec!["s.json".to_string()],
        })
    );
    let mut got = want.clone();
    got.insert("t.json".to_string(), String::new());
    assert_eq!(
        files_diff(&want, &got),
        Some(FilesDiff {
            added: vec![],
            missing: vec![],
            changed: vec!["t.json".to_string()],
        })
    );
    // A body moved to another path is one file added and one missing.
    let mut got = want.clone();
    let body = got.remove("s.json").unwrap();
    got.insert("moved/s.json".to_string(), body);
    assert_eq!(
        files_diff(&want, &got),
        Some(FilesDiff {
            added: vec!["moved/s.json".to_string()],
            missing: vec!["s.json".to_string()],
            changed: vec![],
        })
    );
}

#[test]
fn explicit_form_is_the_map_that_gets_compared() {
    let explicit = [("x.json", "X")];
    let case = pin_case("explicit", &[("s.json", "S")], Some(&explicit));
    assert_eq!(expected_files(&pin_setup(), &case), pin_files(&explicit));
    // The final state the compact form would expect fails the
    // explicit case, and the explicit map itself passes it.
    let compact_state = expected_files(&pin_setup(), &pin_case("c", &[("s.json", "S")], None));
    assert_eq!(
        case_mismatches(&pin_setup(), &case, &pin_output(&case), &compact_state),
        vec![Mismatch::Files(FilesDiff {
            added: vec![
                "fx/a.json".to_string(),
                "s.json".to_string(),
                "t.json".to_string(),
            ],
            missing: vec!["x.json".to_string()],
            changed: vec![],
        })]
    );
    assert!(
        case_mismatches(
            &pin_setup(),
            &case,
            &pin_output(&case),
            &pin_files(&explicit)
        )
        .is_empty()
    );
}

#[test]
fn explicit_empty_map_expects_an_empty_directory() {
    let case = pin_case("empty", &[("s.json", "S")], Some(&[]));
    assert_eq!(expected_files(&pin_setup(), &case), Files::new());
    let compact_state = expected_files(&pin_setup(), &pin_case("c", &[("s.json", "S")], None));
    assert!(matches!(
        case_mismatches(&pin_setup(), &case, &pin_output(&case), &compact_state).as_slice(),
        [Mismatch::Files(diff)] if diff.added.len() == 3 && diff.missing.is_empty()
    ));
    assert!(case_mismatches(&pin_setup(), &case, &pin_output(&case), &Files::new()).is_empty());
}

#[test]
fn every_field_of_a_finished_run_is_compared() {
    let case = pin_case("fields", &[], None);
    let files = expected_files(&pin_setup(), &case);
    let good = pin_output(&case);
    assert!(case_mismatches(&pin_setup(), &case, &good, &files).is_empty());
    let mut out = pin_output(&case);
    out.code = 2;
    assert_eq!(
        case_mismatches(&pin_setup(), &case, &out, &files),
        vec![Mismatch::Code { want: 0, got: 2 }]
    );
    let mut out = pin_output(&case);
    out.stdout = "out".to_string();
    assert!(matches!(
        case_mismatches(&pin_setup(), &case, &out, &files).as_slice(),
        [Mismatch::Stdout(_)]
    ));
    let mut out = pin_output(&case);
    out.stderr = "\n".to_string();
    assert!(matches!(
        case_mismatches(&pin_setup(), &case, &out, &files).as_slice(),
        [Mismatch::Stderr(_)]
    ));
    // Every differing field is reported, in a fixed order.
    let out = CliOutput {
        code: 1,
        stdout: String::new(),
        stderr: "e".to_string(),
    };
    let mut got = files.clone();
    got.insert("x".to_string(), String::new());
    let found = case_mismatches(&pin_setup(), &case, &out, &got);
    assert_eq!(found.len(), 4);
    assert!(matches!(
        found.as_slice(),
        [
            Mismatch::Code { want: 0, got: 1 },
            Mismatch::Stdout(_),
            Mismatch::Stderr(_),
            Mismatch::Files(_)
        ]
    ));
}

#[test]
fn first_difference_names_the_line_where_the_texts_part() {
    assert_eq!(
        first_difference("a\nb\nc\n", "a\nB\nc\n"),
        "line 2 want \"b\\n\" got \"B\\n\""
    );
    assert_eq!(
        first_difference("a\n", "a\nmore\n"),
        "line 2 want end of text got \"more\\n\""
    );
    assert_eq!(
        first_difference("a", "a\n"),
        "line 1 want \"a\" got \"a\\n\""
    );
}

const PIN_CORPUS_HEAD: &str = "{\"setup\": {\"t.json\": \"T\"}, \"cases\": [";

fn pin_corpus(case: &str) -> String {
    format!("{PIN_CORPUS_HEAD}{case}]}}")
}

#[test]
fn the_reader_takes_both_forms() {
    let corpus = read_corpus(&pin_corpus(
        "{\"name\": \"c\", \"source\": \"clap\", \"argv\": [\"x\"], \"seed\": {\"s\": \"S\"}, \
         \"expect\": {\"code\": 2, \"stdout\": \"\", \"stderr\": \"e\"}}, \
         {\"name\": \"x\", \"source\": \"oracle\", \"argv\": [], \
         \"expect\": {\"code\": 0, \"files\": {}, \"stderr\": \"\", \"stdout\": \"o\"}}",
    ))
    .expect("both forms read");
    assert_eq!(corpus.setup, vec![("t.json".to_string(), "T".to_string())]);
    assert_eq!(corpus.cases.len(), 2);
    let compact = &corpus.cases[0];
    assert_eq!(compact.name, "c");
    assert_eq!(compact.source, "clap");
    assert_eq!(compact.argv, vec!["x".to_string()]);
    assert_eq!(compact.seed, vec![("s".to_string(), "S".to_string())]);
    assert_eq!(compact.code, 2);
    assert_eq!(compact.stderr, "e");
    assert_eq!(compact.files, None);
    let explicit = &corpus.cases[1];
    assert_eq!(explicit.files, Some(Files::new()));
    assert_eq!(explicit.stdout, "o");
}

#[test]
fn the_reader_refuses_a_field_it_does_not_read() {
    let misspelt = read_corpus(&pin_corpus(
        "{\"name\": \"typo\", \"source\": \"oracle\", \"argv\": [], \
         \"expect\": {\"code\": 0, \"stdout\": \"\", \"stderr\": \"\", \"file\": {}}}",
    ));
    assert_eq!(
        misspelt.err().as_deref(),
        Some("case typo expect carries the unknown field file")
    );
    let stray = read_corpus(&pin_corpus(
        "{\"name\": \"stray\", \"source\": \"oracle\", \"argv\": [], \"files\": {}, \
         \"expect\": {\"code\": 0, \"stdout\": \"\", \"stderr\": \"\"}}",
    ));
    assert_eq!(
        stray.err().as_deref(),
        Some("case stray carries the unknown field files")
    );
    let not_text = read_corpus(&pin_corpus(
        "{\"name\": \"num\", \"source\": \"oracle\", \"argv\": [], \
         \"expect\": {\"code\": 0, \"stdout\": \"\", \"stderr\": \"\", \"files\": {\"a\": 1}}}",
    ));
    assert_eq!(
        not_text.err().as_deref(),
        Some("case num expect files entry a is not text")
    );
    let not_map = read_corpus(&pin_corpus(
        "{\"name\": \"null\", \"source\": \"oracle\", \"argv\": [], \
         \"expect\": {\"code\": 0, \"stdout\": \"\", \"stderr\": \"\", \"files\": null}}",
    ));
    assert_eq!(
        not_map.err().as_deref(),
        Some("case null expect files is not an object")
    );
}

/// A small corpus built from two committed cases, renamed, with
/// deliberately wrong expectations among correct ones.
fn runner_pin_corpus() -> (Vec<Case>, Vec<&'static str>) {
    let committed = corpus();
    let plain = committed
        .cases
        .iter()
        .find(|case| case.source == "oracle" && case.seed.is_empty())
        .expect("an oracle case with no seed");
    let seeded = committed
        .cases
        .iter()
        .find(|case| case.source == "oracle" && !case.seed.is_empty())
        .expect("an oracle case with a seed");
    let renamed = |case: &Case, name: &str| {
        let mut copy = case.clone();
        copy.name = name.to_string();
        copy
    };
    let good_plain = renamed(plain, "pin-good-plain");
    let mut wrong_stdout = renamed(plain, "pin-wrong-stdout");
    wrong_stdout.stdout.push('x');
    let good_seeded = renamed(seeded, "pin-good-seeded");
    let mut wrong_code = renamed(plain, "pin-wrong-code");
    wrong_code.code += 1;
    let mut good_explicit = renamed(seeded, "pin-good-explicit");
    good_explicit.files = Some(expected_files(&committed.setup, seeded));
    let mut wrong_explicit = renamed(seeded, "pin-wrong-explicit");
    let mut short = expected_files(&committed.setup, seeded);
    short.remove(&seeded.seed[0].0);
    wrong_explicit.files = Some(short);
    let mut panicking = renamed(plain, "pin-panicking");
    panicking.seed = vec![
        ("blocker".to_string(), String::new()),
        ("blocker/inner.txt".to_string(), String::new()),
    ];
    let cases = vec![
        good_plain,
        wrong_stdout,
        good_seeded,
        wrong_code,
        good_explicit,
        wrong_explicit,
        panicking,
    ];
    let failing = vec![
        "pin-wrong-stdout",
        "pin-wrong-code",
        "pin-wrong-explicit",
        "pin-panicking",
    ];
    (cases, failing)
}

#[test]
fn the_runner_reports_every_failing_case_by_name_in_corpus_order() {
    let setup = &corpus().setup;
    let (cases, failing) = runner_pin_corpus();
    let selected: Vec<&Case> = cases.iter().collect();
    let seeded_path = cases[2].seed[0].0.clone();
    let plain_code = cases[0].code;
    let mut reports = Vec::new();
    for workers in [1, 3, 64] {
        let failures = run_corpus(setup, &selected, workers);
        let names: Vec<&str> = failures.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, failing, "failing names at {workers} workers");
        assert!(matches!(
            failures[0].mismatches.as_slice(),
            [Mismatch::Stdout(_)]
        ));
        assert_eq!(
            failures[1].mismatches,
            vec![Mismatch::Code {
                want: plain_code + 1,
                got: plain_code
            }]
        );
        assert_eq!(
            failures[2].mismatches,
            vec![Mismatch::Files(FilesDiff {
                added: vec![seeded_path.clone()],
                missing: vec![],
                changed: vec![],
            })]
        );
        assert!(matches!(
            failures[3].mismatches.as_slice(),
            [Mismatch::Panic(message)] if message.contains("seed directory created")
        ));
        let text = report(&failures);
        assert!(text.contains(&format!(
            "case pin-wrong-code\n    exit code, want {}, got {}\n",
            plain_code + 1,
            plain_code
        )));
        for name in &failing {
            assert!(
                text.contains(&format!("case {name}\n")),
                "{name} in the report"
            );
        }
        assert!(
            !text.contains("pin-good"),
            "a passing case stays out of the report"
        );
        reports.push(text);
    }
    assert!(reports.windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn the_runner_passes_a_corpus_with_no_wrong_expectation() {
    let setup = &corpus().setup;
    let (cases, failing) = runner_pin_corpus();
    let passing: Vec<&Case> = cases
        .iter()
        .filter(|case| !failing.contains(&case.name.as_str()))
        .collect();
    assert_eq!(passing.len(), 3);
    assert!(run_corpus(setup, &passing, 2).is_empty());
    assert!(run_corpus(setup, &[], 4).is_empty());
}

#[test]
fn the_reader_refuses_a_seed_or_setup_body_that_is_not_text() {
    let seed_number = read_corpus(&pin_corpus(
        "{\"name\": \"seeded\", \"source\": \"oracle\", \"argv\": [], \"seed\": {\"s\": 1}, \
         \"expect\": {\"code\": 0, \"stdout\": \"\", \"stderr\": \"\"}}",
    ));
    assert_eq!(
        seed_number.err().as_deref(),
        Some("case seeded seed entry s is not text")
    );
    let seed_list = read_corpus(&pin_corpus(
        "{\"name\": \"seeded\", \"source\": \"oracle\", \"argv\": [], \"seed\": [\"s\"], \
         \"expect\": {\"code\": 0, \"stdout\": \"\", \"stderr\": \"\"}}",
    ));
    assert_eq!(
        seed_list.err().as_deref(),
        Some("case seeded seed is not an object")
    );
    let case = "{\"name\": \"c\", \"source\": \"oracle\", \"argv\": [], \
                \"expect\": {\"code\": 0, \"stdout\": \"\", \"stderr\": \"\"}}";
    let setup_number = read_corpus(&format!(
        "{{\"setup\": {{\"t.json\": \"T\", \"fx/a.json\": null}}, \"cases\": [{case}]}}"
    ));
    assert_eq!(
        setup_number.err().as_deref(),
        Some("setup entry fx/a.json is not text")
    );
    let setup_list = read_corpus(&format!("{{\"setup\": [\"t.json\"], \"cases\": [{case}]}}"));
    assert_eq!(setup_list.err().as_deref(), Some("setup is not an object"));
    // The same corpus with text bodies reads, so the refusals above
    // turn on the bodies alone.
    let good = read_corpus(&format!(
        "{{\"setup\": {{\"t.json\": \"T\", \"fx/a.json\": \"\"}}, \"cases\": [{case}]}}"
    ))
    .expect("text bodies read");
    assert_eq!(good.setup.len(), 2);
}

#[test]
fn the_report_names_each_failure_with_the_fields_that_differed() {
    let case = pin_case("fields", &[("s.json", "S")], None);
    let want = expected_files(&pin_setup(), &case);
    let mut got = want.clone();
    got.insert("x".to_string(), String::new());
    got.remove("s.json");
    got.insert("t.json".to_string(), "{}".to_string());
    let out = CliOutput {
        code: 2,
        stdout: "OUT\n".to_string(),
        stderr: "e".to_string(),
    };
    let failures = vec![
        Failure {
            name: "every-field".to_string(),
            mismatches: case_mismatches(&pin_setup(), &case, &out, &got),
        },
        Failure {
            name: "panicked".to_string(),
            mismatches: vec![Mismatch::Panic("seed written".to_string())],
        },
    ];
    assert_eq!(
        report(&failures),
        "case every-field\n\
         \x20   exit code, want 0, got 2\n\
         \x20   stdout, line 1 want \"out\\n\" got \"OUT\\n\"\n\
         \x20   stderr, line 1 want end of text got \"e\"\n\
         \x20   final files, added [\"x\"], missing [\"s.json\"], changed [\"t.json\"]\n\
         case panicked\n\
         \x20   the case panicked, seed written\n"
    );
    assert_eq!(report(&[]), "");
}

#[test]
fn failures_come_back_in_corpus_order_whatever_order_they_arrive_in() {
    let failure = |name: &str| Failure {
        name: name.to_string(),
        mismatches: vec![Mismatch::Stdout(String::new())],
    };
    let names = |failures: Vec<Failure>| -> Vec<String> {
        failures.into_iter().map(|failure| failure.name).collect()
    };
    assert_eq!(
        names(in_corpus_order(vec![
            (5, failure("fifth")),
            (0, failure("first")),
            (3, failure("third")),
        ])),
        vec!["first", "third", "fifth"]
    );
    assert_eq!(
        names(in_corpus_order(vec![
            (9, failure("last")),
            (4, failure("middle")),
            (1, failure("early")),
        ])),
        vec!["early", "middle", "last"]
    );
    assert!(in_corpus_order(Vec::new()).is_empty());
}

/// Write a value the way Python's json.dumps does with an indent of
/// one space, a bare comma between items, a colon and one space
/// between a key and its value, ensure_ascii off, and the stored key
/// order.
fn write_python_indent1(value: &Value, level: usize, out: &mut String) {
    fn string(text: &str, out: &mut String) {
        out.push('"');
        for ch in text.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                '\u{08}' => out.push_str("\\b"),
                '\u{0c}' => out.push_str("\\f"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('"');
    }
    let pad = |level: usize| " ".repeat(level);
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Int(text) => out.push_str(text),
        Value::Float(number) if number.is_finite() => out.push_str(&pyjson::py_float_repr(*number)),
        Value::Float(number) if number.is_nan() => out.push_str("NaN"),
        Value::Float(number) => out.push_str(if *number > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        }),
        Value::Str(text) => string(text, out),
        Value::List(items) if items.is_empty() => out.push_str("[]"),
        Value::List(items) => {
            out.push_str("[\n");
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&pad(level + 1));
                write_python_indent1(item, level + 1, out);
            }
            out.push('\n');
            out.push_str(&pad(level));
            out.push(']');
        }
        Value::Object(entries) if entries.is_empty() => out.push_str("{}"),
        Value::Object(entries) => {
            out.push_str("{\n");
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&pad(level + 1));
                string(key, out);
                out.push_str(": ");
                write_python_indent1(item, level + 1, out);
            }
            out.push('\n');
            out.push_str(&pad(level));
            out.push('}');
        }
    }
}

#[test]
fn the_pin_writer_matches_python_json_dumps_with_the_corpus_settings() {
    // The expected text is what Python's json.dumps gives for this
    // value with an indent of one space, ensure_ascii off, a bare
    // comma between items, a colon and one space after each key, and
    // keys in their stored order.
    let value = pyjson::parse(
        "{\"b\": [1, \"\u{e9}\\n\\\"\\\\\", true, null, {}, []], \
         \"a\": {\"k\": \"\\u0001\\t\u{7f}\u{663}\"}, \"c\": -12}",
    )
    .expect("the pin value parses");
    let mut out = String::new();
    write_python_indent1(&value, 0, &mut out);
    assert_eq!(
        out,
        "{\n \"b\": [\n  1,\n  \"\u{e9}\\n\\\"\\\\\",\n  true,\n  null,\n  {},\n  []\n ],\n \
         \"a\": {\n  \"k\": \"\\u0001\\t\u{7f}\u{663}\"\n },\n \"c\": -12\n}"
    );
}

#[test]
fn the_corpus_file_keeps_its_writer_settings() {
    let committed = include_str!("cli_corpus.json");
    let value = pyjson::parse(committed).expect("corpus parses");
    // The writer keeps the stored key order, so a file whose keys were
    // all sorted would also come back unchanged. The order of the top
    // level fields and of the first two fields of every case holds the
    // file to the order it was written in, and a sorted file breaks it.
    let keys = |value: &Value| -> Vec<String> {
        match value {
            Value::Object(entries) => entries.iter().map(|(key, _)| key.clone()).collect(),
            _ => panic!("corpus value is an object"),
        }
    };
    assert_eq!(
        keys(&value),
        vec!["setup", "cases"],
        "top level field order"
    );
    for case in value.get("cases").and_then(Value::as_list).expect("cases") {
        let order = keys(case);
        assert_eq!(
            order[..2.min(order.len())],
            ["name", "source"],
            "case field order {order:?}"
        );
    }
    let mut written = String::new();
    write_python_indent1(&value, 0, &mut written);
    written.push('\n');
    if written != committed {
        let at = written
            .bytes()
            .zip(committed.bytes())
            .position(|(left, right)| left != right)
            .unwrap_or(written.len().min(committed.len()));
        let window = |text: &str| {
            let bytes = &text.as_bytes()[at.saturating_sub(40)..text.len().min(at + 40)];
            String::from_utf8_lossy(bytes).into_owned()
        };
        panic!(
            "tests/cli_corpus.json is not in its writer settings, first difference at byte {at} \
             of {} committed and {} rewritten, committed {:?}, rewritten {:?}",
            committed.len(),
            written.len(),
            window(committed),
            window(&written)
        );
    }
}
