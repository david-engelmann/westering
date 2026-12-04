//! WIN-3, WIN-4, WIN-7, WIN-10 and WIN-11. File names that are not
//! valid Unicode, on the platform that can hold them, the Windows
//! release names the binstall metadata and the release workflow
//! share, the release workflow's Windows runtime check read in place,
//! and the CI configuration that runs the suite on every platform.

mod common;

use common::root;
// The fixture helpers serve the platforms that can hold a name that
// is not valid Unicode, so other platforms leave them out.
#[cfg(any(target_os = "linux", windows))]
use common::{assert_py_eq, temp_dir, value};
#[cfg(any(target_os = "linux", windows))]
use westering::judgment::FixturePlayer;

#[cfg(any(target_os = "linux", windows))]
const FIXTURE: &str = "{\"synthetic\": true, \"judgment_point\": \"severity\", \
     \"request\": {\"trace_id\": \"odd-name\", \"shape\": \"loop\", \"pattern\": [], \
     \"evidence_span\": {\"start_step\": 0, \"end_step\": 0}}, \
     \"response\": {\"kind\": \"score\", \"score\": 0.5, \"confidence\": 0.9}}";

/// Load a fixtures directory that holds one fixture under the given
/// name and ask it the fixture's own request. A loader that reads
/// the name as text skips the file and abstains.
#[cfg(any(target_os = "linux", windows))]
fn answer_for_a_fixture_named(name: &std::ffi::OsStr) -> Option<westering::pyjson::Value> {
    let dir = temp_dir("odd-fixture-name");
    std::fs::write(dir.join(name), FIXTURE).expect("fixture written");
    let player = FixturePlayer::new(&dir).expect("player loads");
    let request = value(FIXTURE).get("request").expect("request").clone();
    let answer = player.judge("severity", &request);
    std::fs::remove_dir_all(&dir).ok();
    answer
}

#[cfg(target_os = "linux")]
#[test]
fn a_fixture_whose_name_holds_a_stray_byte_is_kept() {
    // WIN-4 on Linux. macOS refuses to create a file whose name is
    // not valid UTF-8, so the pin runs where the name can exist.
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::OsStr::from_bytes(b"odd-\xff.json");
    let answer = answer_for_a_fixture_named(name).expect("the fixture answers");
    assert_py_eq(
        &answer,
        &value(r#"{"kind": "score", "score": 0.5, "confidence": 0.9}"#),
    );
}

#[cfg(windows)]
#[test]
fn a_fixture_whose_name_holds_a_lone_surrogate_is_kept() {
    // WIN-4 on Windows.
    use std::os::windows::ffi::OsStringExt;
    let mut wide: Vec<u16> = "odd-".encode_utf16().collect();
    wide.push(0xD800);
    wide.extend(".json".encode_utf16());
    let name = std::ffi::OsString::from_wide(&wide);
    let answer = answer_for_a_fixture_named(&name).expect("the fixture answers");
    assert_py_eq(
        &answer,
        &value(r#"{"kind": "score", "score": 0.5, "confidence": 0.9}"#),
    );
}

#[cfg(windows)]
#[test]
fn a_path_with_a_lone_surrogate_shows_one_escape() {
    // WIN-3 at the binary. A loader that showed the path through its
    // encoded bytes would print three byte escapes here.
    use std::os::windows::ffi::OsStringExt;
    let mut wide: Vec<u16> = "missing-".encode_utf16().collect();
    wide.push(0xD800);
    wide.extend(".json".encode_utf16());
    let name = std::ffi::OsString::from_wide(&wide);
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_westering"))
        .arg("detect")
        .arg("--trace")
        .arg(&name)
        .current_dir(root())
        .output()
        .expect("binary runs");
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        "error: trace file cannot be read, missing-\\ud800.json\n"
    );
}

/// The value of a key in the TOML table with the given header.
fn toml_value(text: &str, header: &str, key: &str) -> String {
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == header;
            continue;
        }
        if inside
            && let Some((name, value)) = line.split_once('=')
            && name.trim() == key
        {
            return value.trim().trim_matches('"').to_string();
        }
    }
    panic!("{header} carries no {key}");
}

#[test]
fn the_windows_release_names_match_binstall() {
    // WIN-7. The Windows override names a zip, the inherited binary
    // path takes the .exe suffix, and the release workflow writes that
    // zip with that path inside it. WIN-10 reads the static build.
    let cargo = std::fs::read_to_string(root().join("Cargo.toml")).unwrap();
    let windows = "[package.metadata.binstall.overrides.x86_64-pc-windows-msvc]";
    let render = |template: &str| {
        template
            .replace("{ repo }", "https://github.com/david-engelmann/westering")
            .replace("{ version }", "0.1.0")
            .replace("{ target }", "x86_64-pc-windows-msvc")
            .replace("{ bin }", "westering")
            .replace("{ binary-ext }", ".exe")
    };
    assert_eq!(
        render(&toml_value(&cargo, windows, "pkg-url")),
        "https://github.com/david-engelmann/westering/releases/download/v0.1.0/\
         westering-v0.1.0-x86_64-pc-windows-msvc.zip"
    );
    assert_eq!(toml_value(&cargo, windows, "pkg-fmt"), "zip");
    assert_eq!(
        render(&toml_value(
            &cargo,
            "[package.metadata.binstall]",
            "bin-dir"
        )),
        "westering-v0.1.0-x86_64-pc-windows-msvc/westering.exe"
    );
    let workflow = std::fs::read_to_string(root().join(".github/workflows/release.yml")).unwrap();
    for line in [
        "STEM=\"westering-${TAG}-${MATRIX_TARGET}\"",
        "cp \"target/${MATRIX_TARGET}/release/westering.exe\" \"dist/${STEM}/westering.exe\"",
        "(cd dist && 7z a -tzip \"${STEM}.zip\" \"${STEM}\" > /dev/null)",
    ] {
        assert!(workflow.contains(line), "release.yml lost {line}");
    }
}

/// The lines of the step of a workflow with the given name, from its
/// name line to the line before the next step.
fn step_lines<'a>(workflow: &'a str, name: &str) -> Vec<&'a str> {
    let opening = format!("      - name: {name}");
    let mut lines = workflow.lines().skip_while(|line| *line != opening);
    let first = lines
        .next()
        .unwrap_or_else(|| panic!("release.yml has no step {name:?}"));
    std::iter::once(first)
        .chain(lines.take_while(|line| !line.starts_with("      - ")))
        .collect()
}

#[test]
fn the_windows_runtime_check_fails_closed_for_the_msvc_target() {
    // WIN-10. The check runs for the windows-msvc target, fails on a
    // missing binary and on any grep status but no match, refuses both
    // halves of the C runtime, and the static flag is set for that
    // target alone.
    let workflow = std::fs::read_to_string(root().join(".github/workflows/release.yml")).unwrap();
    let check = step_lines(&workflow, "Check the Windows binary needs no C runtime DLL");
    let trimmed: Vec<&str> = check.iter().map(|line| line.trim()).collect();
    for line in [
        "if: contains(matrix.target, 'windows-msvc')",
        "set -euo pipefail",
        "EXE=\"target/${MATRIX_TARGET}/release/westering.exe\"",
        "if [[ ! -f \"$EXE\" ]]; then",
        "STATUS=0",
        "grep -aqiE \"vcruntime140\\.dll|api-ms-win-crt-\" \"$EXE\" || STATUS=$?",
        "if [[ \"$STATUS\" -ne 1 ]]; then",
    ] {
        assert!(trimmed.contains(&line), "the check step lost {line}");
    }
    assert_eq!(
        trimmed.iter().filter(|line| **line == "exit 1").count(),
        2,
        "the check step fails on both of its refusals"
    );
    let build = step_lines(&workflow, "Build release binary");
    let at = build
        .iter()
        .position(|line| line.trim() == "if [[ \"$MATRIX_TARGET\" == *windows-msvc ]]; then")
        .expect("the build step tests for the windows-msvc target");
    assert_eq!(
        build.get(at + 1).map(|line| line.trim()),
        Some("export RUSTFLAGS=\"-C target-feature=+crt-static\""),
        "the static runtime flag is set under the windows-msvc test"
    );
    assert_eq!(
        workflow.matches("+crt-static").count(),
        1,
        "the static runtime flag is set in one place"
    );
    // Control. The step reader stops at the next step.
    let two = "      - name: a\n        run: x\n      - name: b\n        run: y\n";
    assert_eq!(
        step_lines(two, "a"),
        vec!["      - name: a", "        run: x"]
    );
}

#[test]
fn ci_runs_the_suite_on_three_platforms_without_stopping_early() {
    // WIN-11, pinning WIN-1, WIN-5 and WIN-9.
    let ci = std::fs::read_to_string(root().join(".github/workflows/ci.yml")).unwrap();
    let cross = step_lines_of_job(&ci, "cross-platform");
    assert!(
        cross
            .iter()
            .any(|line| line.trim() == "os: [macos-latest, windows-latest]"),
        "the cross platform job lost a platform"
    );
    let gate = step_lines_of_job(&ci, "gate");
    assert!(
        gate.iter()
            .any(|line| line.trim() == "runs-on: ubuntu-latest")
    );
    let tests: Vec<&str> = ci
        .lines()
        .map(str::trim)
        .filter(|line| line.contains("cargo test"))
        .collect();
    assert_eq!(tests.len(), 2, "{tests:?}");
    for line in tests {
        assert_eq!(line, "run: cargo test --locked --workspace --no-fail-fast");
    }
    assert!(gate.iter().any(|line| line.contains("cargo test")));
    assert!(cross.iter().any(|line| line.contains("cargo test")));
    let attributes = std::fs::read_to_string(root().join(".gitattributes")).unwrap();
    assert!(
        attributes.lines().any(|line| line == "* text=auto eol=lf"),
        ".gitattributes lost the LF rule"
    );
}

/// The lines of a job of a workflow, from its name line to the line
/// before the next job.
fn step_lines_of_job<'a>(workflow: &'a str, job: &str) -> Vec<&'a str> {
    let opening = format!("  {job}:");
    let is_job_line = |line: &str| line.starts_with("  ") && !line.starts_with("   ");
    let mut lines = workflow.lines().skip_while(|line| *line != opening);
    let first = lines
        .next()
        .unwrap_or_else(|| panic!("the workflow has no job {job:?}"));
    std::iter::once(first)
        .chain(lines.take_while(|line| !is_job_line(line)))
        .collect()
}
