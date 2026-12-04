//! The command line surface corpus.
//!
//! Every case in cli_corpus.json was classified by construction
//! against the reference implementation the binary was checked
//! against and the binary together. A case whose exit code,
//! streams, and final files all match the reference byte for
//! byte is marked oracle and carries the reference expectation.
//! A case whose exit code and final files match the reference
//! but whose stream text differs is marked clap and carries the
//! binary's text, because help text and malformed invocation
//! error text are clap's presentation.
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
    let mut failed = failed
        .into_inner()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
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
