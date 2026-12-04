//! End to end CLI tests for detect and intervene.

mod common;

use common::{root, run_cli_at_root, temp_dir, text_of};
use westering::pyjson;

/// Run the binary with standard output on a pipe whose read
/// end is closed before the child starts, so the child's
/// first write to standard output meets a broken pipe with
/// no timing window in the result.
fn run_with_a_closed_stdout(args: &[&str]) -> (i32, String) {
    let (reader, writer) = std::io::pipe().expect("pipe opens");
    drop(reader);
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_westering"))
        .args(args)
        .current_dir(root())
        .stdout(std::process::Stdio::from(writer))
        .stderr(std::process::Stdio::piped())
        .output()
        .expect("binary runs");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
    )
}

#[test]
fn help_on_a_closed_stdout_answers_120_with_the_error_line() {
    // PR-37. The failed write discipline covers every byte
    // the tool prints to standard output, the help text
    // included. The binary answers 120 when its help cannot
    // be written, since the help is a small output, in its
    // own one error line discipline rather than exiting 0.
    for args in [
        &["--help"][..],
        &["detect", "--help"][..],
        &["intervene", "--help"][..],
    ] {
        let (code, stderr) = run_with_a_closed_stdout(args);
        assert_eq!(code, 120, "args {:?}", args);
        assert_eq!(stderr, closed_stdout_line(), "args {:?}", args);
    }
}

/// The one error line a write to a pipe with no reader answers
/// with. The line is the error prefix, the stream name, and the
/// operating system's own text for the failed write, so the text
/// after the stream name is the platform's. Unix reports a
/// broken pipe. Windows reports the pipe closing, error 232, in
/// the system's display language, so the Windows line takes its
/// text from the system message for that error rather than from
/// an English literal.
#[cfg(unix)]
fn closed_stdout_line() -> String {
    "error: stdout: Broken pipe (os error 32)\n".to_string()
}
#[cfg(windows)]
fn closed_stdout_line() -> String {
    format!(
        "error: stdout: {}\n",
        std::io::Error::from_raw_os_error(232)
    )
}

#[test]
fn the_usage_line_names_westering_whatever_the_file_is_called() {
    // WIN-8. clap takes the program name from the file unless the
    // command names it, and a Windows build is a file named
    // westering.exe. A copy of the binary under another name must
    // still print westering in its usage line, on every platform.
    let dir = temp_dir("renamed-binary");
    let copy = dir.join(format!("renamed{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_westering"), &copy).expect("binary copied");
    let output = std::process::Command::new(&copy)
        .arg("detect")
        .current_dir(root())
        .output()
        .expect("binary runs");
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        "error: the following required arguments were not provided:\n  \
         --trace <TRACE>\n\nUsage: westering detect --trace <TRACE>\n\n\
         For more information, try '--help'.\n"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_utf8_shows_one_escape_per_stray_byte() {
    // The display rule of the path readers on Unix, pinned at the
    // binary. The argument holds one byte that is not valid UTF-8,
    // and the refusal line shows it as its surrogate escape.
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::OsStr::from_bytes(b"missing-\xff.json");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_westering"))
        .arg("detect")
        .arg("--trace")
        .arg(name)
        .current_dir(root())
        .output()
        .expect("binary runs");
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        "error: trace file cannot be read, missing-\\udcff.json\n"
    );
}

#[test]
fn detect_looping_example_matches_the_committed_output() {
    let out = run_cli_at_root(&["detect", "--trace", "examples/looping_trace.json"]);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let committed = std::fs::read_to_string(root().join("examples/looping_detections.json"))
        .expect("committed output reads");
    assert_eq!(out.stdout, committed);
}

#[test]
fn detect_fixation_example_matches_the_committed_output() {
    let out = run_cli_at_root(&["detect", "--trace", "examples/fixation_trace.json"]);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let committed = std::fs::read_to_string(root().join("examples/fixation_detections.json"))
        .expect("committed output reads");
    assert_eq!(out.stdout, committed);
}

#[test]
fn detect_output_is_byte_identical_across_two_runs() {
    let first = run_cli_at_root(&["detect", "--trace", "examples/looping_trace.json"]);
    let second = run_cli_at_root(&["detect", "--trace", "examples/looping_trace.json"]);
    assert_eq!(first.code, 0);
    assert_eq!(second.code, 0);
    assert_eq!(first.stdout, second.stdout);
}

#[test]
fn intervene_runs_a_sandbox_session_end_to_end() {
    let out = run_cli_at_root(&["intervene", "--scenario", "loop-needs-sharper"]);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let record = pyjson::parse(&out.stdout).expect("record parses");
    assert_eq!(text_of(&record, "outcome"), "cleared");
    let rungs: Vec<String> = common::list(&record, "interventions")
        .iter()
        .map(|item| text_of(item, "rung").to_string())
        .collect();
    assert_eq!(
        rungs,
        vec!["nudge".to_string(), "sharper_prompt".to_string()]
    );
}

#[test]
fn detect_on_a_missing_trace_exits_2_without_a_traceback() {
    let dir = temp_dir("missing-trace");
    let missing = dir.join("nope.json").to_string_lossy().into_owned();
    let out = run_cli_at_root(&["detect", "--trace", &missing]);
    assert_eq!(out.code, 2);
    assert!(!out.stderr.contains("Traceback"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn detect_on_invalid_json_exits_2_without_a_traceback() {
    let dir = temp_dir("bad-json");
    let bad = dir.join("bad.json");
    std::fs::write(&bad, "{not json").expect("file written");
    let bad_text = bad.to_string_lossy().into_owned();
    let out = run_cli_at_root(&["detect", "--trace", &bad_text]);
    assert_eq!(out.code, 2);
    assert!(!out.stderr.contains("Traceback"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn detect_on_non_monotonic_steps_exits_2_without_a_traceback() {
    let dir = temp_dir("unordered");
    let bad = dir.join("unordered.json");
    let payload = common::value(
        r#"{
        "trace_id": "trace-unordered",
        "goal": "Find the config file and report its path",
        "tools_available": ["grep", "read"],
        "events": [
            {"step": 0, "tool": "grep", "call": "grep(pattern=a, path=src)", "progress": false},
            {"step": 2, "tool": "grep", "call": "grep(pattern=b, path=src)", "progress": false},
            {"step": 1, "tool": "grep", "call": "grep(pattern=c, path=src)", "progress": false}
        ]
        }"#,
    );
    std::fs::write(&bad, pyjson::dumps_compact(&payload)).expect("file written");
    let bad_text = bad.to_string_lossy().into_owned();
    let out = run_cli_at_root(&["detect", "--trace", &bad_text]);
    assert_eq!(out.code, 2);
    assert!(!out.stderr.contains("Traceback"));
    std::fs::remove_dir_all(&dir).ok();
}
