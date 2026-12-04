//! WIN-3, WIN-4 and WIN-7. File names that are not valid Unicode,
//! on the platform that can hold them, and the Windows release names
//! the binstall metadata and the release workflow share.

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
    // zip with that path inside it from a statically linked build.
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
        "export RUSTFLAGS=\"-C target-feature=+crt-static\"",
        "if grep -aqi \"vcruntime140.dll\" \"target/${MATRIX_TARGET}/release/westering.exe\"; then",
    ] {
        assert!(workflow.contains(line), "release.yml lost {line}");
    }
}
