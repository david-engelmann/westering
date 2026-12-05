//! Launch slice, first release. REL-11 to REL-16. The changelog opens
//! with the released version under an empty Unreleased section, the
//! pages that spoke of a release to come speak of the published one,
//! and the release workflow refuses a tag pushed on a day other than
//! the one the changelog heading names.

mod common;

use common::root;
use sha2::{Digest, Sha256};

fn read(relative: &str) -> String {
    std::fs::read_to_string(root().join(relative))
        .unwrap_or_else(|error| panic!("{relative} reads, {error}"))
}

fn version() -> String {
    read("Cargo.toml")
        .lines()
        .find_map(|line| line.strip_prefix("version = "))
        .expect("Cargo.toml carries a version")
        .trim_matches('"')
        .to_string()
}

#[test]
fn the_changelog_opens_with_the_released_version() {
    // REL-11.
    let version = version();
    let changelog = read("CHANGELOG.md");
    let headings: Vec<&str> = changelog
        .lines()
        .filter(|line| line.starts_with("## "))
        .collect();
    assert_eq!(headings.first(), Some(&"## Unreleased"));
    // REL-14. A changelog with no version heading fails with a message.
    let released = headings
        .get(1)
        .unwrap_or_else(|| panic!("a version heading follows ## Unreleased"));
    let prefix = format!("## {version} - ");
    let date = released
        .strip_prefix(prefix.as_str())
        .unwrap_or_else(|| panic!("{released} names version {version}"));
    let shape = date.len() == 10
        && date.char_indices().all(|(index, c)| match index {
            4 | 7 => c == '-',
            _ => c.is_ascii_digit(),
        });
    assert!(shape, "the heading dates the release as YYYY-MM-DD, {date}");
    let unreleased = changelog
        .split_once("## Unreleased\n")
        .map(|(_, rest)| rest)
        .unwrap()
        .split("\n## ")
        .next()
        .unwrap();
    assert_eq!(
        unreleased.trim(),
        "",
        "the Unreleased section holds no entry"
    );
    assert!(changelog.contains("and the crate follows semantic versioning.\n"));
    assert!(changelog.contains(
        "- Library API settled before the first release, so no released version breaks."
    ));
}

#[test]
fn the_released_section_is_the_text_the_release_ships() {
    // REL-14. The 0.1.0 section below its heading, written by the
    // changelog commit of the first release slice and frozen from the
    // tag on. Its digest is written with the text it freezes, so this
    // pin lands in that commit.
    let changelog = read("CHANGELOG.md");
    let (_, below) = changelog
        .split_once("\n## 0.1.0 - ")
        .expect("the changelog holds the 0.1.0 heading");
    let (_, body) = below.split_once('\n').expect("the heading ends");
    let section = body.find("\n## ").map_or(body, |end| &body[..=end]);
    let entries = section
        .lines()
        .filter(|line| line.starts_with("- "))
        .count();
    let nested = section
        .lines()
        .filter(|line| line.starts_with("  - "))
        .count();
    assert_eq!((entries, nested), (44, 4), "entries and nested entries");
    let digest: String = Sha256::digest(section.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        digest, "cd35380d9a36dd21753117d2cf58059967b6314d21fefb666146bddb6a7ff363",
        "the released 0.1.0 section changed"
    );
}

#[test]
fn no_page_speaks_of_a_release_to_come() {
    // REL-12 and REL-16. The phrasings these files used before the
    // release, matched with case ignored.
    const TO_COME: [&str; 7] = [
        "No release has been published",
        "not yet published",
        "will carry",
        "a release will",
        "once a release is published",
        "once releases exist",
        "When one is",
    ];
    for page in [
        "README.md",
        "CHANGELOG.md",
        "docs/install.md",
        "docs/README.md",
        "SECURITY.md",
    ] {
        let text = read(page).to_lowercase();
        for phrase in TO_COME {
            assert!(
                !text.contains(&phrase.to_lowercase()),
                "{page} says {phrase}"
            );
        }
    }
    let version = version();
    let series: Vec<&str> = version.split('.').take(2).collect();
    assert!(read("SECURITY.md").contains(&format!(
        "The {}.{}.x series is supported.",
        series[0], series[1]
    )));
    let install = read("docs/install.md");
    for line in [
        "Each release carries archives for macOS on Apple silicon and Intel, Linux on x86_64 and aarch64, and Windows on x86_64 as a zip holding `westering.exe`, with a `SHA256SUMS` file beside them.",
        "```sh\ncurl -fsSLO https://raw.githubusercontent.com/david-engelmann/westering/main/install.sh\nsh install.sh\n```",
        "`gh attestation verify <archive> --repo david-engelmann/westering`",
    ] {
        assert!(install.contains(line), "the install page lacks {line}");
    }
    assert!(read("docs/README.md").contains("the prebuilt archives each release carries |"));
    // REL-16. The README line stands whole in the install section.
    let readme = read("README.md");
    let lines: Vec<&str> = readme.lines().collect();
    let install_at = lines
        .iter()
        .position(|line| *line == "## Install")
        .expect("the README has an install section");
    let next_at = lines
        .iter()
        .skip(install_at + 1)
        .position(|line| line.starts_with("## "))
        .map_or(lines.len(), |offset| install_at + 1 + offset);
    let at = lines
        .iter()
        .position(|line| *line == README_RELEASES)
        .expect("the README carries its releases line whole");
    assert!(
        install_at < at && at < next_at,
        "the releases line stands at line {} outside the install section, lines {} to {}",
        at + 1,
        install_at + 1,
        next_at
    );
}

const README_RELEASES: &str = "Prebuilt binaries for Linux, macOS and Windows are attached to each [release](https://github.com/david-engelmann/westering/releases), and the [install page](https://github.com/david-engelmann/westering/blob/main/docs/install.md) gives the script that fetches one and checks its sum.";

/// The script of the step of release.yml that checks the tag, with the
/// indentation of its block removed.
#[cfg(unix)]
fn tag_check_script() -> String {
    let workflow = read(".github/workflows/release.yml");
    let opening = "      - name: Check the tag against the package version and the changelog";
    let mut lines = workflow.lines().skip_while(|line| *line != opening);
    assert_eq!(
        lines.next(),
        Some(opening),
        "release.yml has the tag check step"
    );
    let step: Vec<&str> = lines
        .take_while(|line| !line.starts_with("      - ") && !line.starts_with("  build:"))
        .collect();
    let run = step
        .iter()
        .position(|line| *line == "        run: |")
        .expect("the tag check step runs a block");
    step.iter()
        .skip(run + 1)
        .map(|line| format!("{}\n", line.strip_prefix("          ").unwrap_or(line)))
        .collect()
}

/// The UTC date as `date -u +%F` prints it, read twice so a run that
/// straddles midnight reads again.
#[cfg(unix)]
fn utc_today() -> String {
    let read_date = || {
        let output = std::process::Command::new("date")
            .args(["-u", "+%F"])
            .output()
            .expect("date runs");
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    };
    loop {
        let before = read_date();
        if read_date() == before {
            return before;
        }
    }
}

/// Runs the tag check of release.yml in a directory holding a
/// Cargo.toml of version 0.1.0 and the given changelog, for an event
/// and its tag, and returns the exit code, the output file and stderr.
#[cfg(unix)]
fn run_tag_check(event: &str, changelog: &str) -> (i32, String, String) {
    let dir = common::temp_dir("tag-check");
    std::fs::write(dir.join("check.sh"), tag_check_script()).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"synthetic\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("CHANGELOG.md"), changelog).unwrap();
    let output_file = dir.join("output");
    std::fs::write(&output_file, "").unwrap();
    let (ref_name, input_tag) = match event {
        "push" => ("v0.1.0", ""),
        _ => ("main", "v0.1.0"),
    };
    let output = std::process::Command::new("bash")
        .arg("check.sh")
        .current_dir(&dir)
        .env("EVENT_NAME", event)
        .env("REF_NAME", ref_name)
        .env("INPUT_TAG", input_tag)
        .env("GITHUB_OUTPUT", &output_file)
        .output()
        .expect("bash runs");
    let written = std::fs::read_to_string(&output_file).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (
        output.status.code().unwrap_or(-1),
        written,
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[cfg(unix)]
#[test]
fn the_release_check_refuses_a_push_on_a_day_the_changelog_does_not_name() {
    // REL-15.
    let today = utc_today();
    let dated =
        |date: &str| format!("# Changelog\n\n## Unreleased\n\n## 0.1.0 - {date}\n\n- An entry.\n");
    let passes = |event: &str, changelog: &str| {
        let (code, written, stderr) = run_tag_check(event, changelog);
        assert_eq!(code, 0, "{event} refused, {stderr}");
        assert_eq!(written, "tag=v0.1.0\nprerelease=false\n");
    };
    let refuses = |event: &str, changelog: &str, message: &str| {
        let (code, written, stderr) = run_tag_check(event, changelog);
        assert_eq!(code, 1, "{event} passed {changelog:?}");
        assert_eq!(written, "", "a refused run writes no output");
        assert_eq!(stderr, format!("{message}\n"));
    };
    let no_heading = "error: CHANGELOG.md has no heading ## 0.1.0 - YYYY-MM-DD";

    passes("push", &dated(&today));
    passes("workflow_dispatch", &dated("2000-01-01"));
    refuses(
        "push",
        &dated("2000-01-01"),
        &format!(
            "error: CHANGELOG.md dates 0.1.0 2000-01-01, not {today}, the UTC date of this push"
        ),
    );
    refuses(
        "push",
        &format!("## Unreleased\n\n## 0.0.9 - {today}\n"),
        no_heading,
    );
    refuses("push", "## Unreleased\n\n## 0.1.0 - \n", no_heading);
    refuses("push", "## Unreleased\n\n## 0.1.0\n", no_heading);
    refuses(
        "push",
        &format!("## Unreleased\n\n## 0x1x0 - {today}\n"),
        no_heading,
    );
    refuses(
        "workflow_dispatch",
        "# Changelog\n\n## Unreleased\n",
        no_heading,
    );
    // The first heading of the version is the one read.
    refuses(
        "push",
        &format!("## 0.1.0 - 2000-01-01\n\n## 0.1.0 - {today}\n"),
        &format!(
            "error: CHANGELOG.md dates 0.1.0 2000-01-01, not {today}, the UTC date of this push"
        ),
    );
}
