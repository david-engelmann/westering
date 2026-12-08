//! Launch slice, first release. REL-11 to REL-16. The changelog opens
//! with the released version under an empty Unreleased section, the
//! pages that spoke of a release to come speak of the published one,
//! and the release workflow refuses a tag pushed on a day other than
//! the one the changelog heading names. The published crate slice adds
//! CRATE-2 to CRATE-7, the pages that install the crate from crates.io
//! and the refusal of a tag that leaves an entry under Unreleased.
//! The release slice of 0.2.0 adds REL-18 and REL-19, the frozen
//! section of 0.2.0 and every text the version reaches following
//! Cargo.toml.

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
    // CRATE-7 retires the pin that the Unreleased section holds no
    // entry, which failed every slice that adds one between releases.
    // The check job of release.yml refuses a tag pushed while Unreleased
    // holds an entry instead, and its test pins that refusal.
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
    // CRATE-8. The earlier cases run version 0.1.0 through the helper
    // that takes the version, and drop the standard output it adds.
    let (code, written, _, stderr) = run_tag_check_version(event, "0.1.0", changelog);
    (code, written, stderr)
}

/// Runs the tag check of release.yml for a Cargo.toml of the given
/// version, the tag `v` and that version, and the given changelog, and
/// returns the exit code, the output file, stdout and stderr. CRATE-8.
#[cfg(unix)]
fn run_tag_check_version(
    event: &str,
    version: &str,
    changelog: &str,
) -> (i32, String, String, String) {
    let dir = common::temp_dir("tag-check");
    std::fs::write(dir.join("check.sh"), tag_check_script()).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        format!("[package]\nname = \"synthetic\"\nversion = \"{version}\"\n"),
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
    let tag = format!("v{version}");
    let (ref_name, input_tag) = match event {
        "push" => (tag.as_str(), ""),
        _ => ("main", tag.as_str()),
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
        String::from_utf8_lossy(&output.stdout).into_owned(),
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
    // heading that opens a later line is the one read. CRATE-7 moves the
    // mention above the Unreleased heading, since under it the line is
    // an entry that a push now refuses.
    passes(
        "push",
        &format!("- see ## 0.1.0 - 2000-01-01\n\n## Unreleased\n\n## 0.1.0 - {today}\n"),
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

#[cfg(unix)]
#[test]
fn the_release_check_refuses_a_push_that_leaves_an_entry_under_unreleased() {
    // CRATE-7. The stand in for date prints TODAY, so each push below
    // passes the date check and meets the check of Unreleased.
    let today = TODAY;
    let with_unreleased = |unreleased: &str| {
        format!("# Changelog\n\n## Unreleased\n{unreleased}\n## 0.1.0 - {today}\n\n- An entry.\n")
    };
    let entry = "error: CHANGELOG.md holds an entry under ## Unreleased, which this release would leave out";
    let passes = |event: &str, changelog: &str| {
        let (code, written, stderr) = run_tag_check(event, changelog);
        assert_eq!(code, 0, "{event} refused {changelog:?}, {stderr}");
        assert_eq!(written, "tag=v0.1.0\nprerelease=false\n");
    };
    let refuses = |event: &str, changelog: &str| {
        let (code, written, stderr) = run_tag_check(event, changelog);
        assert_eq!(code, 1, "{event} passed {changelog:?}");
        assert_eq!(written, "", "a refused run writes no output");
        assert_eq!(stderr, format!("{entry}\n"));
    };

    refuses("push", &with_unreleased("\n- A change to come.\n"));
    refuses("push", &with_unreleased("\n### Added\n"));
    refuses(
        "push",
        &with_unreleased("\n### Added\n\n- A change to come.\n"),
    );
    passes("push", &with_unreleased("\n\n\n"));
    passes("push", &with_unreleased("\n   \n\t\n"));
    passes(
        "workflow_dispatch",
        &with_unreleased("\n- A change to come.\n"),
    );
    // The section ends at the next heading that opens with `## `, though
    // it names no version.
    passes(
        "push",
        &format!("## Unreleased\n\n## Notes\n\n- A note.\n\n## 0.1.0 - {today}\n"),
    );
    // Only the line `## Unreleased` opens the section, so an entry under
    // a heading that merely opens with it is no entry of the section.
    passes(
        "push",
        &format!("## Unreleased notes\n\n- A note.\n\n## Unreleased\n\n## 0.1.0 - {today}\n"),
    );
    // An entry under the version heading belongs to the release, and
    // text above the Unreleased heading is no entry of it.
    passes(
        "push",
        &format!(
            "# Changelog\n\nThe crate follows semantic versioning.\n\n## Unreleased\n\n## 0.1.0 - {today}\n\n- An entry.\n\n## 0.0.9 - 2000-01-01\n\n- An older entry.\n"
        ),
    );
}

const BADGES_HERO: &str = "  <p>\n    <a href=\"https://github.com/david-engelmann/westering/actions/workflows/ci.yml\"><img src=\"https://github.com/david-engelmann/westering/actions/workflows/ci.yml/badge.svg\" alt=\"CI\"></a>\n    <a href=\"https://github.com/david-engelmann/westering/blob/main/LICENSE\"><img src=\"https://img.shields.io/badge/License-MIT-yellow.svg\" alt=\"License: MIT\"></a>\n    <a href=\"https://crates.io/crates/westering\"><img src=\"https://img.shields.io/crates/v/westering.svg\" alt=\"crates.io\"></a>\n    <a href=\"https://docs.rs/westering\"><img src=\"https://img.shields.io/docsrs/westering\" alt=\"docs.rs\"></a>\n    <a href=\"https://hol.org/registry/plugins/david-engelmann%2Fwestering\"><img src=\"https://img.shields.io/endpoint?url=https%3A%2F%2Fhol.org%2Fapi%2Fregistry%2Fbadges%2Fplugin%3Fslug%3Ddavid-engelmann%252Fwestering%26metric%3Drelease\" alt=\"HOL Registry\"></a>\n  </p>";

#[test]
fn the_readme_badges_name_the_crate_and_its_documentation() {
    // CRATE-2 amended by REG-2 and DOC-7: the centered README hero
    // holds all five badges (CI, License, crates.io, docs.rs and HOL Registry)
    // in order, and no separate plain badge line appears elsewhere.
    let readme = read("README.md");
    let hero = readme
        .split("</div>")
        .next()
        .expect("README opens with centered hero");
    assert!(
        hero.starts_with("<div align=\"center\">\n") && hero.contains(BADGES_HERO),
        "the README hero lacks the five badges in order"
    );
    let rogue_badges: Vec<&str> = readme
        .lines()
        .filter(|line| line.starts_with("[!["))
        .collect();
    assert!(rogue_badges.is_empty(), "{rogue_badges:?}");
}

const README_CRATE: &str = "Westering is published on [crates.io](https://crates.io/crates/westering), and cargo builds and installs it with Rust 1.88 or newer.";

// CRATE-10 rewords the binstall line, which now says cargo-binstall is a
// tool of its own and that the archive is fetched where one fits.
const README_BINSTALL: &str = "With cargo-binstall installed, `cargo binstall westering` fetches the release archive for the machine, where a release carries one, instead of building from source.";

#[test]
fn the_readme_installs_the_published_crate_first() {
    // CRATE-3.
    let readme = read("README.md");
    let lines: Vec<&str> = readme.lines().collect();
    let install_at = lines
        .iter()
        .position(|line| *line == "## Install")
        .expect("the README has an install section");
    let releases_at = lines
        .iter()
        .position(|line| *line == README_RELEASES)
        .expect("the README carries its releases line whole");
    assert_eq!(
        lines.get(install_at + 1..install_at + 8),
        Some(
            &[
                "",
                README_CRATE,
                "",
                "```sh",
                "cargo install westering --locked",
                "```",
                "",
            ][..]
        ),
        "the install section opens with the crate"
    );
    let binstall_at = lines
        .iter()
        .position(|line| *line == README_BINSTALL)
        .expect("the README carries its binstall line whole");
    assert!(
        install_at + 8 == binstall_at && binstall_at < releases_at,
        "the binstall line stands at line {}, the releases line at line {}",
        binstall_at + 1,
        releases_at + 1
    );
}

// CRATE-10 rewords the binstall sentence of this section as the README
// line is reworded.
const INSTALL_CRATE_SECTION: &str = "## From crates.io\n\n```sh\ncargo install westering --locked\n```\n\nThis builds the latest published version and puts `westering` in the cargo bin directory, usually `~/.cargo/bin`. With [cargo-binstall](https://github.com/cargo-bins/cargo-binstall) installed, `cargo binstall westering` fetches the archive a release carries for the machine, where it carries one, instead of building from source. The section on prebuilt binaries below names those archives.\n\n## ";

#[test]
fn the_install_page_opens_with_the_published_crate() {
    // CRATE-4.
    let install = read("docs/install.md");
    assert_eq!(
        install.lines().find(|line| line.starts_with("## ")),
        Some("## From crates.io"),
        "the first section of the install page"
    );
    assert!(
        install.contains(INSTALL_CRATE_SECTION),
        "the install page lacks its crates.io section whole"
    );
    assert!(install.contains("\n## From the main branch\n\n```sh\ncargo install --git https://github.com/david-engelmann/westering --locked\n```\n"));
    assert!(read("docs/README.md").contains(
        "| [Install](install.md) | Installing from crates.io, building from source, and the prebuilt archives each release carries |"
    ));
    assert!(read("README.md").contains(
        "\n- [Install](https://github.com/david-engelmann/westering/blob/main/docs/install.md), from crates.io, from a clone, or from a release archive\n"
    ));
    // CRATE-10. The opening sentence of the page, and the sentence above
    // the block that checks the install.
    assert!(
        install.starts_with(&format!(
            "# Install\n\n{INSTALL_PURPOSE}\n\n{INSTALL_OPENING}\n\n## From crates.io\n"
        )),
        "the install page opens with its sentence whole"
    );
    assert!(
        install.contains(&format!(
            "\n## Check the install\n\n{INSTALL_CHECK}\n\n```console\n$ ./target/debug/westering --help\n"
        )),
        "the check of the install names both paths above its block"
    );
    // The phrasings the install page used before the crate was
    // published, matched with case ignored. CRATE-10 widens the pages
    // from the six CRATE-4 named to every markdown file but CONTRACT.md,
    // which quotes them, and reads a line break as a space.
    const BEFORE: [&str; 2] = [
        "Once the crate is also published",
        "will read the same archives",
    ];
    let pages = markdown_files(&root());
    assert!(
        pages.len() > 20 && pages.iter().any(|page| page.ends_with("docs/install.md")),
        "the scan finds the pages, {}",
        pages.len()
    );
    for page in pages {
        if page == root().join("CONTRACT.md") {
            continue;
        }
        let text = std::fs::read_to_string(&page)
            .unwrap()
            .to_lowercase()
            .replace(['\r', '\n'], " ");
        for phrase in BEFORE {
            assert!(
                !text.contains(&phrase.to_lowercase()),
                "{} says {phrase}",
                page.display()
            );
        }
    }
}

// The install page opens with one plain sentence that says what the page is
// for. The pin keeps INSTALL_OPENING whole and only adds the line above it.
const INSTALL_PURPOSE: &str = "This page shows how to put the westering command on your computer.";

const INSTALL_OPENING: &str = "Westering is a Rust command line tool, published on crates.io. Cargo builds it from source with Rust 1.88 or newer, and each release also carries prebuilt binaries.";

const INSTALL_CHECK: &str = "An installed binary runs as `westering` from the path, and a build from a clone runs as `./target/debug/westering`, the path the block below uses.";

/// Every markdown file under a directory, at any depth, outside target
/// and .git. CRATE-10.
fn markdown_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "target" && name != ".git" {
                files.extend(markdown_files(&path));
            }
        } else if name.ends_with(".md") {
            files.push(path);
        }
    }
    files
}

// CRATE-9 adds what a result and a refusal can show, and the version
// line, to the scope CRATE-5 holds. HARD-17 adds OTel trace id and
// inner response disclosure plus the importer and OTel stack notes.
const SECURITY_SCOPE: &str = "westering runs offline as a local command line tool, as an MCP server over standard input and output, and as a Rust library. It opens no network sockets, reads only the files and directories handed to it, on its command line or in a tool call of `westering mcp`, and writes nothing but its JSON document, its help text, its version line or its MCP response lines to standard output and its refusal text to standard error. The MCP server reads any file or directory a tool call names that the user who starts it can read, by an absolute path or by a path from the directory the client starts it in. A client that relays the tool calls of a model therefore lets the model choose those files. A file that reads as a trace or a log has its trace id returned in the result, or for an OpenTelemetry export its `westering.trace_id` attribute or OTel `traceId` hex when present, or otherwise for a log its file name without the extension, and its tool names and calls as well when a stall is found. A refusal can name the path and tell whether the file could be read, and a refusal of a fixtures directory can name a file in it, a top level field of that file, an unknown field inside `response` or an unexpected `response.kind` value.";

#[test]
fn the_security_policy_covers_the_mcp_server() {
    // CRATE-5.
    let security = read("SECURITY.md");
    assert!(
        security.contains(&format!(
            "## Scope and trust model\n\n{SECURITY_SCOPE} Trace and fixture files are untrusted input."
        )),
        "SECURITY.md lacks the scope that names the MCP server"
    );
    assert!(
        !security
            .to_lowercase()
            .contains("handed to it on the command line"),
        "SECURITY.md says it reads only what the command line hands it"
    );
    // CRATE-9. The opening of the claim this slice replaced.
    assert!(
        !security.to_lowercase().contains("only the file paths"),
        "SECURITY.md says it reads only the file paths"
    );
}

// CRATE-11 names the crate dry run in this paragraph and adds the one
// after it.
const RELEASES_CRATE: &str = "Once the tag run has published the release, `cargo publish --locked --dry-run` and then `cargo publish --locked`, run in a clean checkout of the tag, publish the crate to crates.io, so the crate holds the files of the tagged commit and `cargo binstall westering` finds the archives the release carries.";

const RELEASES_UNRELEASED: &str = "The workflow also refuses a tag pushed while the Unreleased section of CHANGELOG.md holds an entry, and a dry run warns of one, so the pull request of a release moves every entry under the heading of its version.";

#[test]
fn contributing_publishes_the_crate_from_the_tag() {
    // CRATE-6.
    assert!(
        read("CONTRIBUTING.md").contains(&format!(
            "\n## Releases\n\n{RELEASES}\n\n{RELEASES_CRATE}\n\n{RELEASES_UNRELEASED}\n"
        )),
        "CONTRIBUTING.md lacks the crate paragraph after the order of a release"
    );
}

#[cfg(unix)]
#[test]
fn the_release_check_holds_a_prerelease_and_warns_a_dry_run() {
    // CRATE-8. The stand in for date prints TODAY.
    let today = TODAY;
    let warning = "::warning::CHANGELOG.md holds an entry under ## Unreleased, so a tag push of this commit would be refused\n";
    let entry = "error: CHANGELOG.md holds an entry under ## Unreleased, which this release would leave out\n";
    let changelog = |version: &str, unreleased: &str| {
        format!(
            "# Changelog\n\n## Unreleased\n{unreleased}\n## {version} - {today}\n\n- An entry.\n"
        )
    };

    // A prerelease tag push meets the check as a release does.
    let (code, written, stdout, stderr) = run_tag_check_version(
        "push",
        "0.1.0-rc.1",
        &changelog("0.1.0-rc.1", "\n- A change to come.\n"),
    );
    assert_eq!((code, written.as_str(), stderr.as_str()), (1, "", entry));
    assert_eq!(stdout, "");
    let (code, written, stdout, stderr) =
        run_tag_check_version("push", "0.1.0-rc.1", &changelog("0.1.0-rc.1", "\n"));
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(written, "tag=v0.1.0-rc.1\nprerelease=true\n");
    assert_eq!((stdout.as_str(), stderr.as_str()), ("", ""));

    // HARD-20. Amending WIN-7, WIN-10 and CRATE-8, hyphens inside prerelease identifiers pass.
    let (code, written, stdout, stderr) =
        run_tag_check_version("push", "0.2.0-rc-1", &changelog("0.2.0-rc-1", "\n"));
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(written, "tag=v0.2.0-rc-1\nprerelease=true\n");
    assert_eq!((stdout.as_str(), stderr.as_str()), ("", ""));

    // A dry run with an entry under Unreleased warns and passes.
    let (code, written, stdout, stderr) = run_tag_check_version(
        "workflow_dispatch",
        "0.1.0",
        &changelog("0.1.0", "\n- A change to come.\n"),
    );
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(written, "tag=v0.1.0\nprerelease=false\n");
    assert_eq!((stdout.as_str(), stderr.as_str()), (warning, ""));
    // Without one it prints nothing, and neither does a push.
    for event in ["workflow_dispatch", "push"] {
        let (code, _, stdout, stderr) =
            run_tag_check_version(event, "0.1.0", &changelog("0.1.0", "\n\n"));
        assert_eq!(code, 0, "{event} refused, {stderr}");
        assert_eq!((stdout.as_str(), stderr.as_str()), ("", ""), "{event}");
    }
}

#[test]
fn the_readme_builds_from_a_clone_after_the_releases_line() {
    // CRATE-10.
    let readme = read("README.md");
    let lines: Vec<&str> = readme.lines().collect();
    let releases_at = lines
        .iter()
        .position(|line| *line == README_RELEASES)
        .expect("the README carries its releases line whole");
    assert_eq!(
        lines.get(releases_at + 1..releases_at + 9),
        Some(
            &[
                "",
                "From a clone, cargo builds it in place.",
                "",
                "```sh",
                "git clone https://github.com/david-engelmann/westering.git",
                "cd westering",
                "cargo build",
                "```",
            ][..]
        ),
        "the build from a clone follows the releases line"
    );
}

const SKILL_INSTALL: &str = "If it is missing, install it from crates.io with `cargo install westering --locked` (Rust 1.88 or newer), or build it from a clone of https://github.com/david-engelmann/westering with `cargo install --path . --locked`. westering builds on Linux, macOS, and Windows.";

#[test]
fn the_skill_installs_the_published_crate() {
    // CRATE-12.
    let skill = read("skills/westering/SKILL.md");
    assert!(
        skill.lines().any(|line| line == SKILL_INSTALL),
        "SKILL.md lacks its install sentence whole"
    );
    assert!(read("docs/contract.md").contains(
        "The launch sections come from the work that readied the first release and published the crate."
    ));
}

#[test]
fn the_0_2_0_section_is_the_text_the_release_ships() {
    // REL-18. The 0.2.0 section below its heading, written by the
    // release slice of 0.2.0 and frozen from the tag on, with the
    // entry that names the version first under Changed.
    let changelog = read("CHANGELOG.md");
    let (_, below) = changelog
        .split_once("\n## 0.2.0 - ")
        .expect("the changelog holds the 0.2.0 heading");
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
    assert_eq!((entries, nested), (25, 0), "entries and nested entries");
    assert!(section.contains("### Changed\n\n- The version is 0.2.0. "));
    let digest: String = Sha256::digest(section.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        digest, "41665af2da1965788962246308d52c5f566ed7c3de925530f18dc6fcde1ed6a4",
        "the released 0.2.0 section changed"
    );
}

#[test]
fn the_0_2_1_section_is_the_text_the_release_ships() {
    // REL-23. The 0.2.1 section below its heading, written by the
    // release slice of 0.2.1 and frozen from the tag on, with the
    // entry that names the version first under Changed.
    let changelog = read("CHANGELOG.md");
    let (_, below) = changelog
        .split_once("\n## 0.2.1 - ")
        .expect("the changelog holds the 0.2.1 heading");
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
    assert_eq!((entries, nested), (11, 0), "entries and nested entries");
    assert!(section.contains("### Changed\n\n- The version is 0.2.1. "));
    let digest: String = Sha256::digest(section.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        digest, "0bb4d7a14f7d24b00117b8649cc7a05a78b440039a8dc7738cbcc3336c299b5b",
        "the released 0.2.1 section changed"
    );
}

/// The tags the addresses of a text under the raw host of this
/// repository name, a path segment of `v` and a digit onward.
fn raw_tags(text: &str) -> Vec<&str> {
    const RAW: &str = "https://raw.githubusercontent.com/david-engelmann/westering/";
    text.match_indices(RAW)
        .filter_map(|(at, _)| text.get(at + RAW.len()..))
        .filter_map(|rest| rest.split('/').next())
        .filter(|segment| {
            segment
                .strip_prefix('v')
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        })
        .collect()
}

#[test]
fn every_text_the_version_reaches_follows_cargo_toml() {
    // REL-19. A later bump that misses one of these places fails here.
    let version = version();
    let tag = format!("v{version}");
    let readme = read("README.md");
    let tags = raw_tags(&readme);
    assert!(tags.len() >= 2, "{tags:?}");
    assert!(tags.iter().all(|named| *named == tag), "{tags:?}");
    assert!(readme.contains(&format!("fetch the example trace from the {tag} tag,")));
    assert!(
        read(".github/workflows/release.yml").contains(&format!("        default: \"{tag}\"\n"))
    );
    assert!(read("Cargo.lock").contains(&format!(
        "[[package]]\nname = \"westering\"\nversion = \"{version}\"\n"
    )));
    let (series, _) = version
        .rsplit_once('.')
        .expect("the version has three numbers");
    assert!(read("SECURITY.md").contains(&format!("\nThe {series}.x series is supported.")));
    let roadmap = read("ROADMAP.md");
    let opening = roadmap
        .split("\n\n")
        .nth(1)
        .expect("the roadmap opens with a paragraph");
    let names_version = opening
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .any(|word| word.trim_end_matches('.') == version);
    assert!(names_version, "{opening}");
}

#[test]
fn the_tag_reader_finds_only_tags() {
    // REL-19. The reader the version pin uses, at its edges.
    let raw = "https://raw.githubusercontent.com/david-engelmann/westering/";
    let text = format!(
        "{raw}v0.2.0/a {raw}main/b {raw}vendor/c {raw}v1/d https://raw.githubusercontent.com/other/westering/v9.9.9/e"
    );
    assert_eq!(raw_tags(&text), ["v0.2.0", "v1"]);
}

#[test]
fn security_policy_lists_all_stack_sensitive_readers_and_contributing_lists_full_gate() {
    // HARD-17 and HARD-18. SECURITY.md lists the importer and OTel
    // readers requiring the 512 MiB stack, and CONTRIBUTING.md lists
    // scripts/check_console_blocks.py and cargo package --locked in its gate.
    let security = read("SECURITY.md");
    for symbol in [
        "`westering.trace_id`",
        "`traceId`",
        "`response.kind`",
        "`json::parse`",
        "`trace::load_trace`",
        "`judgment::load_fixture_file`",
        "`FixturePlayer::new`",
        "`import::load_log`",
        "`import::import_log`",
        "`import::sniff_file`",
        "`import::load_auto`",
        "`otel::load_otel`",
    ] {
        assert!(security.contains(symbol), "SECURITY.md omits {symbol}");
    }

    let contributing = read("CONTRIBUTING.md");
    let gate_section = contributing
        .split("\n## Local gate\n")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .expect("CONTRIBUTING.md has a Local gate section");
    assert!(gate_section.contains("python3 scripts/check_console_blocks.py"));
    assert!(gate_section.contains("cargo package --locked"));
}
