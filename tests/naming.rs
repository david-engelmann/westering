//! Naming slice, plain description and package contents. NAME-1 to
//! NAME-3.

mod common;

use std::path::{Path, PathBuf};

use common::root;

/// The description NAME-1 restates.
const DESCRIPTION: &str = "Finds where an AI agent got stuck in a recorded trace or tool call log, looping on the same calls or fixated on one tool, and replays scripted scenarios offline to show which rescue, from a nudge to a fork, clears each stall.";

fn read(relative: &str) -> String {
    std::fs::read_to_string(root().join(relative))
        .unwrap_or_else(|error| panic!("{relative} reads, {error}"))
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
        ("README.md", DESCRIPTION.to_string()),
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
        let lower = text.to_lowercase();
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
    for dot in [".gitattributes", ".gitignore"] {
        assert!(!files.iter().any(|file| file == dot), "{listed}");
    }
}
