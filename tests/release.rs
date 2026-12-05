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
        .unwrap_or_else(|| panic!("no heading ## {version} - YYYY-MM-DD follows ## Unreleased"));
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
    let next_at = next_heading(&lines, install_at + 1);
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

/// The index of the first heading at or after `from`, any line that
/// opens with `#` outside a code block, or the count of lines when
/// none follows. REL-17.
fn next_heading(lines: &[&str], from: usize) -> usize {
    let mut in_fence = false;
    lines
        .iter()
        .enumerate()
        .skip(from)
        .find(|(_, line)| {
            if line.starts_with("```") {
                in_fence = !in_fence;
                return false;
            }
            !in_fence && line.starts_with('#')
        })
        .map_or(lines.len(), |(index, _)| index)
}

#[test]
fn the_heading_reader_skips_code_blocks_and_stops_at_any_level() {
    // REL-17. Controls for the reader the README pin uses.
    let lines = [
        "## A",
        "```sh",
        "# a comment",
        "```",
        "text",
        "### B",
        "## C",
    ];
    assert_eq!(next_heading(&lines, 1), 5);
    assert_eq!(next_heading(&lines, 6), 6);
    assert_eq!(next_heading(&["## A", "text"], 1), 2);
}

#[test]
fn contributing_gives_the_order_of_a_release() {
    // REL-15 and REL-17.
    let contributing = read("CONTRIBUTING.md");
    assert!(
        contributing.contains(&format!("\n## Releases\n\n{RELEASES}\n")),
        "CONTRIBUTING.md lacks its Releases section whole"
    );
}

const RELEASES: &str = "A release is cut from main. The version in Cargo.toml names it, and so does the heading `## VERSION - YYYY-MM-DD` in CHANGELOG.md, dated the UTC day on which the tag is pushed, below an empty Unreleased section. A manual dispatch of the release workflow on the merge commit runs the dry run, and an annotated tag `vVERSION` on that commit, pushed on the day the heading names, publishes the release with its archives, `SHA256SUMS` and attestations. The workflow refuses a tag pushed on any other UTC day, so a late push publishes nothing. The tag is then deleted from the remote and the local repository, and pushed again on the merge commit of a pull request that redates the heading. A rerun of a tag run takes only its failed jobs, since a whole rerun on a later UTC day fails the check in the same way.";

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
    // REL-17. The event, the tag and the input reach the script from the
    // expressions they name, and nothing lets the step pass on a failure.
    assert_eq!(
        step.get(..=run),
        Some(
            &[
                "        id: tag",
                "        shell: bash",
                "        env:",
                "          EVENT_NAME: ${{ github.event_name }}",
                "          REF_NAME: ${{ github.ref_name }}",
                "          INPUT_TAG: ${{ inputs.tag }}",
                "        run: |",
            ][..]
        ),
        "the lines of the tag check step down to its run block"
    );
    for line in step.iter().skip(run + 1) {
        assert!(
            line.is_empty() || line.starts_with("          "),
            "a line after the run block is not part of it, {line:?}"
        );
    }
    step.iter()
        .skip(run + 1)
        .map(|line| format!("{}\n", line.strip_prefix("          ").unwrap_or(line)))
        .collect()
}

/// The day the stand in for date prints for `date -u +%F`. REL-17.
#[cfg(unix)]
const TODAY: &str = "2031-06-15";

/// A stand in for date that prints [`TODAY`] for `date -u +%F` alone
/// and fails for any other arguments, so the test reads no clock and a
/// script that asks for another zone or form fails.
#[cfg(unix)]
const DATE_STAND_IN: &str = "#!/bin/sh\nif [ \"$#\" -eq 2 ] && [ \"$1\" = \"-u\" ] && [ \"$2\" = \"+%F\" ]; then\n  echo 2031-06-15\n  exit 0\nfi\necho \"date stand in got $*\" >&2\nexit 2\n";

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
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("date"), DATE_STAND_IN).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(bin.join("date"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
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
        .env("PATH", path)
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
    // REL-15 and REL-17. The stand in for date prints TODAY.
    let today = TODAY;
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

    passes("push", &dated(today));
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
    refuses(
        "push",
        &dated("2031-06-16"),
        "error: CHANGELOG.md dates 0.1.0 2031-06-16, not 2031-06-15, the UTC date of this push",
    );
    refuses("workflow_dispatch", &dated("2031-06-5"), no_heading);
    refuses("workflow_dispatch", &dated("2031-06-15 later"), no_heading);
    refuses(
        "push",
        &format!("## Unreleased\n\n- see ## 0.1.0 - {today}\n"),
        no_heading,
    );
    // A mention of the heading inside a line is no heading, and the
    // heading that opens a later line is the one read.
    passes(
        "push",
        &format!("## Unreleased\n\n- see ## 0.1.0 - 2000-01-01\n\n## 0.1.0 - {today}\n"),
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
