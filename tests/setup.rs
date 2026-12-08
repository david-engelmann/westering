//! The setup invariants, re-expressed as Rust tests under
//! PR-42.

mod common;

use common::{root, temp_dir};

/// The digest of the canonical block of AGENTS.md. It moved under
/// PUB-6, when the block was rewritten as guidance for outside
/// contributors and the gate, review, and sanitization rules the
/// first rewrite dropped were restored to it.
const CANONICAL_PREFIX_SHA256: &str =
    "eeabb0cd89928f0920539b4a9a839f68b6ff71261ac182ad345113e760d60173";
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
        "# westering\n\n{DESCRIPTION}\n\n## Try it\n\n```console\n$ westering detect --trace x\n{{}}\n```\n\n## Scope\n\n| a | b |\n\n## Related tools\n\n## Documentation\n"
    );
    assert!(readme_order_problems(&good).is_empty());
    // PUB-2. Each negative control breaks one rule and must be
    // caught by that rule alone, so dropping any single rule from
    // the check fails this test rather than passing on another
    // rule's problem. The heading swap moves two sections that
    // carry no table, so the table rule cannot catch it.
    let only = |text: &str, expected: &str| {
        let problems = readme_order_problems(text);
        assert_eq!(problems.len(), 1, "one problem expected, got {problems:?}");
        assert!(
            problems[0].starts_with(expected),
            "expected {expected:?}, got {problems:?}"
        );
    };
    let swapped = good
        .replace("## Related tools", "## Tmp")
        .replace("## Documentation", "## Related tools")
        .replace("## Tmp", "## Documentation");
    only(&swapped, "the first headings are");
    let no_output = good.replace("```console", "```text");
    only(&no_output, "Try it carries no captured run of the binary");
    let no_table = good.replace("| a | b |", "a b");
    only(&no_table, "Scope carries no table");
    let late_lede = good.replace(&format!("{DESCRIPTION}\n\n"), "").replace(
        "## Documentation\n",
        &format!("## Documentation\n\n{DESCRIPTION}\n"),
    );
    only(
        &late_lede,
        "the mechanism sentence is not the first paragraph",
    );
    let ledger = format!("{good}\n## Status\n\nClosed rounds 9 of 100.\n");
    only(&ledger, "the README carries a rounds count");
    let landed = format!("{good}\n## Status\n\nRound 9 landed in PR 21.\n");
    only(&landed, "the README carries a round ledger");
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
    // DOC-7 amends PUB-2 so README.md places DESCRIPTION inside the centered
    // hero <p><strong>...</strong></p> block before ## Try it, while
    // keeping support for plain markdown inputs in the negative-control suite.
    let before_try_it = text.split("## Try it").next().unwrap_or("");
    let in_plain = paragraphs.get(1).copied() == Some(DESCRIPTION);
    let in_hero = paragraphs
        .first()
        .is_some_and(|p| p.starts_with("<div align=\"center\">"))
        && before_try_it.contains(&format!("<p><strong>{DESCRIPTION}</strong></p>"));
    if !in_plain && !in_hero {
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
    // Try it installs the published crate and runs the binary from
    // the path, so the captured run names a bare westering. This
    // follows mechanically from the README change that made
    // `cargo install westering --locked` the first step, and the
    // console block checker puts target/debug first on PATH, so the
    // block still reruns against the binary built from this tree.
    if !try_it.contains("```console\n$ westering ") {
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

// Restated by the naming slice, NAME-1, which supersedes the PR-55
// text, and this pin holds the restated text in the same form.
const DESCRIPTION: &str = "Finds where an AI agent got stuck in a recorded trace or tool call log, looping on the same calls or fixated on one tool, and replays scripted scenarios offline to test which rescue, from a nudge to a fork, clears a stall.";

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

/// The link targets of a markdown text, read from inline links
/// and from reference definitions. An inline target starts after
/// any spaces that follow the opening parenthesis and runs to the
/// next space or closing parenthesis, so a title after the target
/// is set aside. A reference definition with nothing after its
/// label takes its target from the next line. Angle brackets around
/// a target are dropped. The quoted src and href values of HTML are
/// read too, which LAUNCH-5 added so an HTML image in the README is
/// checked like a markdown one.
fn link_targets(text: &str) -> Vec<String> {
    let clean = |raw: &str| {
        raw.trim_start_matches('<')
            .trim_end_matches('>')
            .to_string()
    };
    let mut found = Vec::new();
    for piece in text.split("](").skip(1) {
        let target: String = piece
            .trim_start()
            .chars()
            .take_while(|ch| *ch != ')' && !ch.is_whitespace())
            .collect();
        found.push(clean(&target));
    }
    let lines: Vec<&str> = text.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        let line = line.trim_start();
        if let Some(rest) = line.strip_prefix('[')
            && let Some(close) = rest.find("]:")
            && !rest[..close].contains(']')
        {
            let after = rest[close + 2..].trim();
            let target = if after.is_empty() {
                lines.get(index + 1).map(|next| next.trim()).unwrap_or("")
            } else {
                after
            };
            found.push(clean(target.split_whitespace().next().unwrap_or("")));
        }
    }
    for attribute in ["src=", "href="] {
        for piece in text.split(attribute).skip(1) {
            let mut chars = piece.chars();
            if let Some(quote) = chars.next().filter(|ch| matches!(ch, '"' | '\'')) {
                found.push(chars.take_while(|ch| *ch != quote).collect());
            }
        }
    }
    found
}

/// The link targets in a markdown text that leave the docs
/// directory, for a page that stands depth directories below it.
/// A target that starts with a URI scheme, letters then a colon,
/// stays, as does one that starts with a hash,
/// a root relative target leaves, and a relative target leaves
/// when its parent steps climb past the docs directory.
fn starts_with_scheme(target: &str) -> bool {
    let Some((scheme, _)) = target.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
}

fn links_leaving_the_directory(text: &str, depth: usize) -> Vec<String> {
    let mut found = Vec::new();
    for target in link_targets(text) {
        if target.is_empty() || target.starts_with('#') || starts_with_scheme(&target) {
            continue;
        }
        if target.starts_with('/') {
            found.push(target);
            continue;
        }
        let path = target.split(['#', '?']).next().unwrap_or("");
        let mut level = depth as i64;
        for segment in path.split('/') {
            match segment {
                ".." => level -= 1,
                "" | "." => {}
                _ => level += 1,
            }
            if level < 0 {
                found.push(target.clone());
                break;
            }
        }
    }
    found
}

/// Every markdown page under a directory, at any depth, with the
/// number of directories it stands below that directory.
fn markdown_pages(dir: &std::path::Path, depth: usize) -> Vec<(std::path::PathBuf, usize)> {
    let mut pages = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            pages.extend(markdown_pages(&path, depth + 1));
        } else if path.extension().is_some_and(|suffix| suffix == "md") {
            pages.push((path, depth));
        }
    }
    pages
}

#[test]
fn the_page_walk_reaches_nested_pages_with_their_depth() {
    // PUB-4 covers pages at any depth, so the walk the link test
    // uses is shown reaching a nested page and counting its depth,
    // and passing over a file that is not markdown.
    let dir = temp_dir("page-walk");
    std::fs::create_dir_all(dir.join("nested/deeper")).unwrap();
    std::fs::write(dir.join("top.md"), "").unwrap();
    std::fs::write(dir.join("nested/page.md"), "").unwrap();
    std::fs::write(dir.join("nested/deeper/leaf.md"), "").unwrap();
    std::fs::write(dir.join("nested/notes.txt"), "").unwrap();
    let found: Vec<(String, usize)> = markdown_pages(&dir, 0)
        .into_iter()
        .map(|(path, depth)| {
            let relative = path.strip_prefix(&dir).unwrap();
            let parts: Vec<String> = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            (parts.join("/"), depth)
        })
        .collect();
    assert_eq!(
        found,
        vec![
            ("nested/deeper/leaf.md".to_string(), 2),
            ("nested/page.md".to_string(), 1),
            ("top.md".to_string(), 0),
        ]
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn docs_pages_link_outside_docs_by_absolute_url() {
    // PUB-4. The handbook includes the docs pages, so a relative
    // link that leaves docs resolves on GitHub but breaks in the
    // book. Such a link must be an absolute GitHub URL.
    let docs = root().join("docs");
    let mut offenders = Vec::new();
    for (path, depth) in markdown_pages(&docs, 0) {
        let text = std::fs::read_to_string(&path).unwrap();
        for target in links_leaving_the_directory(&text, depth) {
            offenders.push(format!(
                "{} links to {}",
                path.strip_prefix(&docs).unwrap().display(),
                target
            ));
        }
    }
    assert!(offenders.is_empty(), "{offenders:?}");
    // The scan must be able to fail, so each form that leaves the
    // directory is shown caught on its own, and each form that
    // stays is shown passed.
    assert_eq!(
        links_leaving_the_directory("See [x](../CONTRIBUTING.md) and [y](cli.md).", 0),
        vec!["../CONTRIBUTING.md".to_string()]
    );
    assert_eq!(
        links_leaving_the_directory("See [x](/CONTRIBUTING.md).", 0),
        vec!["/CONTRIBUTING.md".to_string()]
    );
    assert_eq!(
        links_leaving_the_directory("See [x]( ../CONTRIBUTING.md).", 0),
        vec!["../CONTRIBUTING.md".to_string()]
    );
    assert_eq!(
        links_leaving_the_directory("See [x][ref].\n\n[ref]:\n  ../CONTRIBUTING.md\n", 0),
        vec!["../CONTRIBUTING.md".to_string()]
    );
    assert_eq!(
        links_leaving_the_directory("See [x](../README.md?u=https://example.com).", 0),
        vec!["../README.md?u=https://example.com".to_string()]
    );
    assert!(links_leaving_the_directory("Mail [x](mailto:a@example.com).", 0).is_empty());
    assert_eq!(
        links_leaving_the_directory("See [x][ref].\n\n[ref]: ../CONTRIBUTING.md\n", 0),
        vec!["../CONTRIBUTING.md".to_string()]
    );
    assert_eq!(
        links_leaving_the_directory("See [x](../../CONTRIBUTING.md).", 1),
        vec!["../../CONTRIBUTING.md".to_string()]
    );
    assert_eq!(
        links_leaving_the_directory("See [x](../cli.md \"the cli page\").", 0),
        vec!["../cli.md".to_string()]
    );
    assert!(links_leaving_the_directory("See [x](../cli.md).", 1).is_empty());
    assert!(links_leaving_the_directory("See [x](cli.md#exit-codes).", 0).is_empty());
    assert!(
        links_leaving_the_directory(
            "[z](https://github.com/david-engelmann/westering/blob/main/README.md)",
            0
        )
        .is_empty()
    );
    assert!(
        links_leaving_the_directory(
            "[ref]: https://github.com/david-engelmann/westering/blob/main/README.md\n",
            0
        )
        .is_empty()
    );
}

/// The path inside the tree that an absolute address into this
/// repository on the main branch names, without its fragment or
/// query, or nothing for any other target.
fn repository_path(target: &str) -> Option<String> {
    [
        "https://github.com/david-engelmann/westering/blob/main/",
        "https://github.com/david-engelmann/westering/tree/main/",
        "https://raw.githubusercontent.com/david-engelmann/westering/main/",
    ]
    .iter()
    .find_map(|prefix| target.strip_prefix(prefix))
    .map(|rest| rest.split(['#', '?']).next().unwrap_or("").to_string())
}

#[test]
fn readme_links_are_absolute_and_repository_links_resolve() {
    // LAUNCH-5. The README is shown on GitHub, crates.io and
    // docs.rs, so every target in it is an https address or an
    // anchor, and an address into this repository names a path the
    // tree holds, in the README and in every docs page.
    let readme = std::fs::read_to_string(root().join("README.md")).unwrap();
    let not_absolute: Vec<String> = link_targets(&readme)
        .into_iter()
        .filter(|target| !target.starts_with('#') && !target.starts_with("https://"))
        .collect();
    assert!(not_absolute.is_empty(), "{not_absolute:?}");
    let mut pages = vec![(root().join("README.md"), 0)];
    pages.extend(markdown_pages(&root().join("docs"), 0));
    let mut missing = Vec::new();
    for (page, _) in &pages {
        let text = std::fs::read_to_string(page).unwrap();
        for target in link_targets(&text) {
            if let Some(path) = repository_path(&target)
                && !root().join(&path).exists()
            {
                missing.push(format!("{} names {path}", page.display()));
            }
        }
    }
    assert!(missing.is_empty(), "{missing:?}");
    // Control. Each form of address into the repository is read, and
    // a path the tree does not hold would be reported.
    assert_eq!(
        repository_path(
            "https://github.com/david-engelmann/westering/blob/main/docs/cli.md#exit-codes"
        ),
        Some("docs/cli.md".to_string())
    );
    assert_eq!(
        repository_path("https://github.com/david-engelmann/westering/tree/main/examples"),
        Some("examples".to_string())
    );
    assert_eq!(
        repository_path(
            "https://raw.githubusercontent.com/david-engelmann/westering/main/docs/media/demo.gif"
        ),
        Some("docs/media/demo.gif".to_string())
    );
    assert_eq!(
        repository_path("https://github.com/david-engelmann/westering/releases"),
        None
    );
    assert!(!root().join("docs/no-such-page.md").exists());
    let relative =
        link_targets("[a](docs/cli.md) [b](#top) [c](https://example.com) [d](http://x)");
    let flagged: Vec<&String> = relative
        .iter()
        .filter(|target| !target.starts_with('#') && !target.starts_with("https://"))
        .collect();
    assert_eq!(flagged, ["docs/cli.md", "http://x"]);
    assert_eq!(
        link_targets("<img src=\"docs/media/icon.png\" alt=\"x\"> <a href='docs/cli.md'>c</a>"),
        ["docs/media/icon.png", "docs/cli.md"]
    );
}
