//! The setup invariants, re-expressed as Rust tests under
//! PR-42.

mod common;

use common::root;

const CANONICAL_PREFIX_SHA256: &str =
    "7d382627e57e6d5b1aed5b4785fe99f5d8e5fb3a78b86574589522445c6608a7";
const EXPECTED_PREFIX: &str = "PR";
const TEXT_SUFFIXES: [&str; 11] = [
    "md", "yml", "yaml", "py", "toml", "txt", "json", "jsonl", "rs", "sh", "lock",
];
const SKIP_PARTS: [&str; 8] = [
    ".git",
    "target",
    ".pytest_cache",
    "__pycache__",
    ".venv",
    "venv",
    "node_modules",
    ".tox",
];

#[test]
fn contract_stub_obligations_exist() {
    let text = std::fs::read_to_string(root().join("CONTRACT.md")).unwrap();
    let mut found: Vec<(u32, String)> = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix(EXPECTED_PREFIX) else {
            continue;
        };
        let Some(rest) = rest.strip_prefix("-S") else {
            continue;
        };
        let Some((number, _)) = rest.split_once('.') else {
            continue;
        };
        if number.len() == 1
            && let Ok(number) = number.parse::<u32>()
        {
            found.push((number, line.to_string()));
        }
    }
    assert!(
        found.len() >= 5,
        "expected at least 5 stub obligations, found {}",
        found.len()
    );
    let mut numbers: Vec<u32> = found.iter().map(|(number, _)| *number).collect();
    numbers.sort_unstable();
    assert_eq!(
        numbers,
        vec![1, 2, 3, 4, 5],
        "stub obligations must be exactly S1 to S5"
    );
    for (_, line) in &found {
        let words = line.split_whitespace().count();
        assert!(words >= 20, "obligation too thin at {} words", words);
    }
}

#[test]
fn agents_canonical_block_present() {
    let text = std::fs::read_to_string(root().join("AGENTS.md")).unwrap();
    assert!(text.contains("repo annex below this line"));
    let prefix = text.split("## Repo annex").next().unwrap();
    let digest = sha256_hex(prefix.as_bytes());
    assert_eq!(
        digest, CANONICAL_PREFIX_SHA256,
        "canonical block above the annex line has drifted"
    );
    let annex = text.split("## Repo annex").nth(1).unwrap();
    assert!(annex.contains("CONTRACT.md"));
}

/// The level two headings the README opens with, in order. The
/// first screen is the mechanism, a run with real output, the
/// scope table, the sibling tools, and the docs index.
const README_ORDER: [&str; 4] = [
    "## Try it",
    "## Scope",
    "## Related tools",
    "## Documentation",
];

#[test]
fn readme_follows_the_first_screen_order() {
    let text = std::fs::read_to_string(root().join("README.md")).unwrap();
    assert_eq!(readme_order_problems(&text), Vec::<String>::new());
}

#[test]
fn the_readme_order_check_can_fail() {
    let good = format!(
        "# westering\n\n{DESCRIPTION}\n\n## Try it\n\n```console\n$ ./target/debug/westering detect --trace x\n{{}}\n```\n\n## Scope\n\n| a | b |\n\n## Related tools\n\n## Documentation\n"
    );
    assert!(readme_order_problems(&good).is_empty());
    let swapped = good
        .replace("## Scope", "## Tmp")
        .replace("## Related tools", "## Scope")
        .replace("## Tmp", "## Related tools");
    assert!(!readme_order_problems(&swapped).is_empty());
    let no_output = good.replace("```console", "```text");
    assert!(!readme_order_problems(&no_output).is_empty());
    let late_lede = good.replace(&format!("{DESCRIPTION}\n\n"), "").replace(
        "## Documentation\n",
        &format!("## Documentation\n\n{DESCRIPTION}\n"),
    );
    assert!(!readme_order_problems(&late_lede).is_empty());
    let ledger = format!("{good}\n## Status\n\nClosed rounds 9 of 100.\n");
    assert!(!readme_order_problems(&ledger).is_empty());
    let landed = format!("{good}\n## Status\n\nRound 9 landed in PR 21.\n");
    assert!(!readme_order_problems(&landed).is_empty());
}

/// Every way the text departs from the README first screen
/// order. An empty list is a README in order.
fn readme_order_problems(text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let paragraphs: Vec<&str> = text
        .split("\n\n")
        .map(str::trim)
        .filter(|block| !block.is_empty())
        .collect();
    if paragraphs.get(1).copied() != Some(DESCRIPTION) {
        problems.push("the mechanism sentence is not the first paragraph".to_string());
    }
    let headings: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("## "))
        .collect();
    if headings.len() < README_ORDER.len() || headings[..README_ORDER.len()] != README_ORDER {
        problems.push(format!("the first headings are {:?}", headings));
    }
    let try_it = text
        .split("## Try it")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .unwrap_or("");
    if !try_it.contains("```console\n$ ./target/debug/westering ") {
        problems.push("Try it carries no captured run of the binary".to_string());
    }
    let scope = text
        .split("## Scope")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .unwrap_or("");
    if !scope.contains("\n| ") {
        problems.push("Scope carries no table".to_string());
    }
    if text.contains("Closed rounds ") {
        problems.push("the README carries a rounds count".to_string());
    }
    let landed = text.split("Round ").skip(1).any(|rest| {
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        !digits.is_empty() && rest[digits.len()..].starts_with(" landed in PR")
    });
    if landed {
        problems.push("the README carries a round ledger".to_string());
    }
    problems
}

#[test]
fn no_em_or_en_dash_in_text_files() {
    let em = "\u{2014}".as_bytes();
    let en = "\u{2013}".as_bytes();
    let mut bad = Vec::new();
    let mut stack = vec![root()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let relative = path.strip_prefix(root()).unwrap().to_path_buf();
            if relative
                .components()
                .any(|part| SKIP_PARTS.contains(&part.as_os_str().to_str().unwrap_or("")))
            {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let suffix = path
                .extension()
                .map(|s| s.to_str().unwrap_or(""))
                .unwrap_or("");
            // PR-42 covers the text files of the tree, so the
            // scan takes every file whose suffix names a text
            // form and every file with no suffix at all whose
            // bytes decode as UTF-8. A file with no suffix whose
            // bytes do not decode is not a text file and stands
            // outside the scan, as does any file whose suffix
            // names no text form.
            let bytes = std::fs::read(&path).unwrap();
            let is_text = TEXT_SUFFIXES.contains(&suffix)
                || (suffix.is_empty() && std::str::from_utf8(&bytes).is_ok());
            if !is_text {
                continue;
            }
            if contains_bytes(&bytes, em) || contains_bytes(&bytes, en) {
                bad.push(relative);
            }
        }
    }
    assert!(bad.is_empty(), "em or en dash found in {:?}", bad);
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// SHA-256 from the sha2 crate, the adopted tool for it. The
/// AGENTS pin below is its own check, and the known vector test
/// pins the digest itself.
fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(data);
    digest.iter().map(|byte| format!("{:02x}", byte)).collect()
}

#[test]
fn the_standing_boundary_statements_name_arvin() {
    let roadmap = std::fs::read_to_string(root().join("ROADMAP.md")).unwrap();
    assert!(
        roadmap.contains("The last rung of the ladder belongs to arvin"),
        "the roadmap boundary statement must name arvin"
    );
    let ladder = std::fs::read_to_string(root().join("src/ladder.rs")).unwrap();
    assert!(
        ladder.contains("kill belongs to arvin"),
        "the ladder boundary statement must name arvin"
    );
    let agents = std::fs::read_to_string(root().join("AGENTS.md")).unwrap();
    assert!(
        agents.contains("Arvin, a separate tool, is the last rung"),
        "the annex boundary statement must name arvin"
    );
    let readme = std::fs::read_to_string(root().join("README.md")).unwrap();
    assert!(
        readme.contains("that rung belongs to arvin"),
        "the README boundary statement must name arvin"
    );
    let contract = std::fs::read_to_string(root().join("CONTRACT.md")).unwrap();
    assert!(
        contract.contains("belongs to arvin alone"),
        "the PR-45 boundary statement must name arvin"
    );
    // The kill rung owner's former working name is assembled
    // from pieces so this pin does not itself carry it. No
    // surface carries it, the contract's amendment record
    // included.
    let former = concat!("dead", "man");
    for (name, text) in [
        ("README.md", &readme),
        ("ROADMAP.md", &roadmap),
        ("src/ladder.rs", &ladder),
        ("AGENTS.md", &agents),
        ("CONTRACT.md", &contract),
    ] {
        assert!(
            !text.to_lowercase().contains(former),
            "{name} must not name the kill rung's owner by its former working name"
        );
    }
}

const DESCRIPTION: &str = "An offline policy lab for a graded stall rescue ladder. It reads recorded traces of agent work, detects looping and fixation stalls, and replays scripted scenarios against the ladder, recording which rung clears the stall.";

#[test]
fn the_description_stands_on_every_surface() {
    for path in [
        "README.md",
        "Cargo.toml",
        "src/lib.rs",
        "tests/cli_corpus.json",
    ] {
        let text = std::fs::read_to_string(root().join(path)).unwrap();
        assert!(
            text.contains(DESCRIPTION),
            "the description must stand in {path}"
        );
    }
}

#[test]
fn sha256_matches_a_known_vector() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}
