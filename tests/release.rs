//! Launch slice, first release. REL-11 and REL-12. The changelog opens
//! with the released version under an empty Unreleased section, and
//! the pages that spoke of a release to come speak of the published
//! one.

mod common;

use common::root;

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
    assert_eq!(headings[0], "## Unreleased");
    let prefix = format!("## {version} - ");
    let date = headings[1]
        .strip_prefix(prefix.as_str())
        .unwrap_or_else(|| panic!("{} names version {version}", headings[1]));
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
fn no_page_speaks_of_a_release_to_come() {
    // REL-12. The phrasings these files used before the release.
    const TO_COME: [&str; 6] = [
        "No release has been published",
        "not yet published",
        "will carry",
        "a release will",
        "once a release is published",
        "once releases exist",
    ];
    for page in [
        "README.md",
        "CHANGELOG.md",
        "docs/install.md",
        "docs/README.md",
        "SECURITY.md",
    ] {
        let text = read(page);
        for phrase in TO_COME {
            assert!(!text.contains(phrase), "{page} says {phrase}");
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
        "Each release carries archives for",
        "```sh\ncurl -fsSLO https://raw.githubusercontent.com/david-engelmann/westering/main/install.sh\nsh install.sh\n```",
        "`gh attestation verify <archive> --repo david-engelmann/westering`",
    ] {
        assert!(install.contains(line), "the install page lacks {line}");
    }
    assert!(read("docs/README.md").contains("the prebuilt archives each release carries |"));
    assert!(read("README.md").contains("(https://github.com/david-engelmann/westering/releases)"));
}
