//! Naming slice, plain description and package contents. NAME-1 to
//! NAME-5.

mod common;

use std::path::{Path, PathBuf};

use common::root;

/// The description NAME-1 restates.
const DESCRIPTION: &str = "Finds where an AI agent got stuck in a recorded trace or tool call log, looping on the same calls or fixated on one tool, and replays scripted scenarios offline to test which rescue, from a nudge to a fork, clears a stall.";

fn read(relative: &str) -> String {
    std::fs::read_to_string(root().join(relative))
        .unwrap_or_else(|error| panic!("{relative} reads, {error}"))
}

/// A text folded for a phrase scan. The comment markers at the start
/// of a line, of line comments, block comments and their continuation
/// lines, are dropped, and every run of whitespace, line breaks among
/// it, becomes one space, so a phrase wrapped across lines or across
/// comment lines still reads as one run of words.
fn folded(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            ["//!", "///", "//", "/**", "/*", "*", "#"]
                .iter()
                .find_map(|marker| trimmed.strip_prefix(marker))
                .unwrap_or(trimmed)
        })
        .collect();
    lines
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[test]
fn the_fold_joins_a_phrase_wrapped_across_comment_lines() {
    // NAME-5. Each wrapped form must read as the phrase it wraps. The
    // texts are built here so this file does not hold the phrases.
    let wrapped = [
        (
            ["Codex", "session"],
            "file",
            "//! It reads a ",
            "\n//! ",
            " too.",
        ),
        (["Claude", "Code"], "transcript", "/* ", "\n * ", " */"),
        (["a", "session"], "log", "/**\n * ", "\n * ", "\n */"),
        (["a", "policy"], "lab", "# ", "\n# ", ""),
    ];
    for (head, tail, open, wrap, close) in wrapped {
        let text = format!("{open}{}{wrap}{tail}{close}", head.join(" "));
        let phrase = format!("{} {tail}", head.join(" ")).to_lowercase();
        assert!(
            folded(&text).contains(&phrase),
            "{text:?} folds to {:?}",
            folded(&text)
        );
    }
}

/// Every file under a directory, at any depth, leaving out the git
/// directory and the build and tool directories .gitignore names.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).expect("the directory reads") {
        let path = entry.expect("the entry reads").path();
        let name = path.file_name().and_then(|name| name.to_str());
        if matches!(
            name,
            Some(
                ".git"
                    | "target"
                    | "build"
                    | "dist"
                    | "node_modules"
                    | ".venv"
                    | "venv"
                    | "__pycache__"
                    | ".idea"
                    | ".vscode"
            )
        ) {
            continue;
        }
        if path.is_dir() {
            files.extend(files_under(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[test]
fn the_restated_description_stands_at_every_position() {
    // NAME-1.
    let lines = [
        ("Cargo.toml", format!("description = \"{DESCRIPTION}\"")),
        ("src/lib.rs", format!("//! {DESCRIPTION}")),
        ("src/main.rs", format!("    about = \"{DESCRIPTION}\",")),
        // DOC-7 amends NAME-1: README.md renders DESCRIPTION inside the centered hero.
        (
            "README.md",
            format!("  <p><strong>{DESCRIPTION}</strong></p>"),
        ),
        ("book/src/introduction.md", DESCRIPTION.to_string()),
        (
            ".claude-plugin/plugin.json",
            format!("  \"description\": \"{DESCRIPTION}\","),
        ),
        (
            ".claude-plugin/marketplace.json",
            format!("      \"description\": \"{DESCRIPTION}\""),
        ),
        (
            "docs/media/social-card-light.svg",
            format!("<title>westering, {DESCRIPTION}</title>"),
        ),
        (
            "docs/media/social-card-dark.svg",
            format!("<title>westering, {DESCRIPTION}</title>"),
        ),
    ];
    for (path, line) in lines {
        assert!(
            read(path).lines().any(|each| each == line),
            "{path} lacks the line {line:?}"
        );
    }
    let readme = read("README.md");
    assert!(!readme.contains("In plain words"));
    // DOC-7 and DOC-8 move the centered hero and demo.gif before the
    // six-scenarios paragraph, which remains before ## Try it.
    let before_try_it = readme.split("## Try it").next().unwrap_or("");
    assert!(
        before_try_it.starts_with("<div align=\"center\">")
            && before_try_it.contains(&format!("<p><strong>{DESCRIPTION}</strong></p>")),
        "{readme}"
    );
    let demo_at = before_try_it.find("docs/media/demo.gif").unwrap_or(0);
    assert!(demo_at > 0, "{readme}");
    assert!(
        before_try_it[demo_at..].contains(
            "It also runs six scripted scenarios that test which kind of prompt, from a short nudge up to splitting the work, gets a stuck agent moving again, and one where nothing does."
        ),
        "{readme}"
    );
    assert!(
        read("ROADMAP.md").lines().any(|line| line.starts_with(
            "Westering is an offline tool for recorded traces and scripted scenarios, "
        )),
        "ROADMAP.md does not call westering an offline tool"
    );
}

#[test]
fn no_text_outside_the_contract_keeps_the_old_frame() {
    // NAME-1. The phrases are built here so this file does not hold
    // them itself.
    let phrases = [
        ["policy", "lab"].join(" "),
        ["graded stall", "rescue ladder"].join(" "),
    ];
    let mut found = Vec::new();
    for path in files_under(&root()) {
        if path == root().join("CONTRACT.md") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let lower = folded(&text);
        for phrase in &phrases {
            if lower.contains(phrase.as_str()) {
                found.push(format!("{} holds {phrase:?}", path.display()));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn the_keywords_name_the_surfaces() {
    // NAME-2.
    let cargo = read("Cargo.toml");
    let keywords = cargo
        .lines()
        .find(|line| line.starts_with("keywords = "))
        .expect("Cargo.toml carries keywords");
    assert_eq!(
        keywords,
        r#"keywords = ["agents", "llm", "mcp", "claude-code", "stall-detection"]"#
    );
}

#[test]
fn the_package_carries_no_git_dot_file() {
    // NAME-3. Cargo reads the file list from git in a checkout, the
    // one place either file can be listed.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = std::process::Command::new(cargo)
        .args([
            "package",
            "--list",
            "--offline",
            "--locked",
            "--allow-dirty",
        ])
        .current_dir(root())
        .output()
        .expect("cargo runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let listed = String::from_utf8(output.stdout).expect("the list is UTF-8");
    let files: Vec<String> = listed.lines().map(|line| line.replace('\\', "/")).collect();
    assert!(files.iter().any(|file| file == "src/lib.rs"), "{listed}");
    // Cargo writes .cargo_vcs_info.json itself when it packages a
    // checkout, and no other dot path belongs in the package.
    let dotted: Vec<&String> = files
        .iter()
        .filter(|file| file.starts_with('.') && file.as_str() != ".cargo_vcs_info.json")
        .collect();
    assert!(dotted.is_empty(), "{listed}");
}

/// The frontmatter description of the Agent Skill.
fn skill_description() -> String {
    let skill = read("skills/westering/SKILL.md");
    let line = skill
        .lines()
        .find(|line| line.starts_with("description: "))
        .expect("SKILL.md carries a description");
    line["description: ".len()..].to_string()
}

/// The description NAME-4 states.
const SKILL_DESCRIPTION: &str = "Check your own log, or a recorded trace of your tool calls, for looping or tool fixation stalls with the westering command line tool, and run its six scripted rescue scenarios to see which ladder rung clears a stall. Use when you suspect you are repeating the same calls without progress, or when asked to analyse an agent trace for stalls.";

#[test]
fn the_skill_description_says_what_then_when() {
    // NAME-4.
    let description = skill_description();
    assert_eq!(description, SKILL_DESCRIPTION);
    let sentences: Vec<&str> = description.split_inclusive(". ").map(str::trim).collect();
    assert_eq!(sentences.len(), 2, "{description}");
    assert!(
        sentences[0].starts_with("Check your own log"),
        "{description}"
    );
    assert!(sentences[1].starts_with("Use when "), "{description}");
    assert!(sentences[1].ends_with('.'), "{description}");
}

#[test]
fn a_file_an_agent_wrote_is_a_log() {
    // NAME-5. The phrases are built here so this file does not hold
    // them itself.
    let codex = ["codex session", "file"].join(" ");
    let claude = ["claude code", "transcript"].join(" ");
    let session = ["session", "log"].join(" ");
    let mut found = Vec::new();
    for path in files_under(&root()) {
        let relative = path
            .strip_prefix(root())
            .expect("under the root")
            .to_string_lossy()
            .replace('\\', "/");
        if relative == "CONTRACT.md" {
            continue;
        }
        let Ok(mut text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if relative == "CHANGELOG.md" {
            // The released sections are the record, and only the
            // Unreleased section above the first version heading is
            // read.
            let released = text.find("\n## 0.").unwrap_or(text.len());
            text.truncate(released);
        }
        let lower = folded(&text);
        for phrase in [&codex, &claude] {
            if lower.contains(phrase.as_str()) {
                found.push(format!("{relative} holds {phrase:?}"));
            }
        }
        if relative == "docs/agent-session.md" {
            // The tool descriptions a real client run wrote are
            // quoted as captured, and only those lines may hold the
            // third phrase, so only that phrase is read without them.
            text = text
                .lines()
                .filter(|line| !line.starts_with("  \"description\": \""))
                .collect::<Vec<_>>()
                .join("\n");
        }
        if folded(&text).contains(session.as_str()) {
            found.push(format!("{relative} holds {session:?}"));
        }
    }
    assert!(found.is_empty(), "{found:#?}");
    // The places that name an agent's log say so in these words.
    let sentences = [
        (
            ".github/ISSUE_TEMPLATE/bug_report.yml",
            "Please use synthetic input only and never paste a real trace or agent log.",
        ),
        (
            "CONTRIBUTING.md",
            "- Synthetic fixtures only. Never commit real traces, agent logs, transcripts, names, or paths from a working machine.",
        ),
        (
            "ROADMAP.md",
            "which covers Claude Code logs, Codex logs and saved API messages.",
        ),
        (
            "docs/bring-your-own-trace.md",
            "Westering reads OpenAI and Anthropic tool call logs directly, Claude Code and Codex logs among them,",
        ),
    ];
    for (path, sentence) in sentences {
        assert!(read(path).contains(sentence), "{path} lacks {sentence:?}");
    }
    let skill = read("skills/westering/SKILL.md");
    assert!(
        skill.lines().any(|line| line
            .starts_with("`intervene` runs a scripted scenario with its own test agent, not you.")),
        "SKILL.md lacks the line on the test agent"
    );
    let crate_docs = read("src/import.rs")
        .lines()
        .filter_map(|line| line.strip_prefix("//!"))
        .collect::<Vec<_>>()
        .join(" ");
    let crate_docs = crate_docs.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        crate_docs.contains("the shape of Claude Code logs and of streamed JSON output"),
        "{crate_docs}"
    );
}
