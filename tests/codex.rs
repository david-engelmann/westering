//! Registry slice, the Codex manifest and the privacy page. REG-3 to
//! REG-8. The Codex manifest agrees with Cargo.toml and names the
//! links and assets the HOL scanner reads, the crate leaves the Codex
//! files out, the privacy page stands in the handbook and keeps to
//! what the code does, and the install pages give the Codex install.

mod common;

use common::root;

fn read(relative: &str) -> String {
    std::fs::read_to_string(root().join(relative))
        .unwrap_or_else(|error| panic!("{relative} reads, {error}"))
}

fn cargo_value(key: &str) -> String {
    let prefix = format!("{key} = ");
    read("Cargo.toml")
        .lines()
        .take_while(|line| !line.starts_with("[dependencies]"))
        .find_map(|line| line.strip_prefix(prefix.as_str()))
        .unwrap_or_else(|| panic!("Cargo.toml carries {key}"))
        .to_string()
}

fn manifest(relative: &str) -> westering::json::Value {
    westering::json::parse(&read(relative))
        .unwrap_or_else(|error| panic!("{relative} is JSON, {error:?}"))
}

#[test]
fn the_codex_manifest_agrees_with_cargo_and_names_its_links_and_assets() {
    // REG-3. The derived equality of objects is ordered, so the test
    // holds each field, its value and its place.
    let codex = format!(
        r#"{{
  "name": "westering",
  "version": {version},
  "description": {description},
  "author": {{"name": "david-engelmann", "url": "https://github.com/david-engelmann"}},
  "homepage": {homepage},
  "repository": {repository},
  "license": {license},
  "keywords": {keywords},
  "skills": "./skills/",
  "mcpServers": {{"westering": {{"command": "westering", "args": ["mcp"]}}}},
  "interface": {{
    "displayName": "westering",
    "shortDescription": "Find where an AI agent got stuck and test which rescue clears the stall",
    "longDescription": {description},
    "developerName": "david-engelmann",
    "category": "Developer Tools",
    "capabilities": ["Read"],
    "websiteURL": {homepage},
    "privacyPolicyURL": "https://david-engelmann.github.io/westering/privacy.html",
    "termsOfServiceURL": "https://david-engelmann.github.io/westering/privacy.html#terms-of-use",
    "defaultPrompt": [
      "Check your own log for looping or fixation stalls",
      "Find looping or tool fixation stalls in this trace",
      "Run the six westering rescue scenarios"
    ],
    "composerIcon": "./docs/media/icon.png",
    "logo": "./docs/media/icon.png",
    "screenshots": ["./assets/social-card.png"]
  }}
}}"#,
        version = cargo_value("version"),
        description = cargo_value("description"),
        homepage = cargo_value("homepage"),
        repository = cargo_value("repository"),
        license = cargo_value("license"),
        keywords = cargo_value("keywords"),
    );
    assert_eq!(
        manifest(".codex-plugin/plugin.json"),
        westering::json::parse(&codex).unwrap()
    );
    for asset in ["docs/media/icon.png", "assets/social-card.png"] {
        assert!(root().join(asset).is_file(), "{asset} is missing");
    }
}

#[test]
fn the_package_leaves_the_codex_files_out() {
    // REG-4. NAME-3 holds the dot paths, and this holds the entries
    // and the screenshot asset, which is no dot path.
    let cargo = read("Cargo.toml");
    for entry in [
        "  \".codex-plugin/**\",\n",
        "  \".codexignore\",\n",
        "  \"assets/**\",\n",
    ] {
        assert!(cargo.contains(entry), "Cargo.toml lacks {entry:?}");
    }
    let cargo_bin = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = std::process::Command::new(cargo_bin)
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
    let listed = String::from_utf8(output.stdout).unwrap();
    let files: Vec<String> = listed.lines().map(|line| line.replace('\\', "/")).collect();
    assert!(files.iter().any(|file| file == "src/lib.rs"), "{listed}");
    let codex: Vec<&String> = files
        .iter()
        .filter(|file| {
            file.starts_with("assets/")
                || file.starts_with(".codex-plugin/")
                || file.as_str() == ".codexignore"
        })
        .collect();
    assert!(codex.is_empty(), "{codex:?}");
}

/// The sentences of the privacy page that state what westering does
/// with data and the terms it ships under.
const PRIVACY: [&str; 4] = [
    "westering collects no data about you or your runs. It runs on your own machine, reads only the files it is given and its standard input, and writes only to its standard output and standard error. It opens no network connection, sends no telemetry, keeps no log of its own, and never calls a model or touches a running agent. The MCP server that `westering mcp` starts speaks only over standard input and output to the client that started it.",
    "Tests in the suite hold the code to this page. One scans the crate source for sockets, the system clock, spawned processes, environment reads, sleeps and random number sources and fails when one appears, another fails when the source calls the file system for anything but reading a file or a directory, and a third fails when the crate depends on anything but anyhow, clap and thiserror.",
    "Fetching westering is another matter. `cargo install` downloads the crate from crates.io, the install script and the release archives download from GitHub, and GitHub Pages serves this handbook, so those services see the requests you make to them under their own privacy policies.",
    "westering is free software under the [MIT License](https://github.com/david-engelmann/westering/blob/main/LICENSE). You may use, copy, change and share it under that license, which provides it as is, without warranty of any kind. There is no account, no hosted service and no fee.",
];

#[test]
fn the_privacy_page_says_what_westering_does_and_stands_in_the_handbook() {
    // REG-5.
    let page = read("docs/privacy.md");
    assert!(page.starts_with("# Privacy and terms\n"), "{page}");
    let privacy = page.find("\n## Privacy\n").expect("a Privacy section");
    let terms = page
        .find("\n## Terms of use\n")
        .expect("a Terms of use section");
    assert!(privacy < terms);
    for (at, sentence) in PRIVACY.iter().enumerate() {
        let found = page
            .find(&format!("\n{sentence}\n"))
            .unwrap_or_else(|| panic!("the page lacks paragraph {at}"));
        // The last paragraph stands under Terms of use, the rest
        // under Privacy, each after its own heading.
        assert!(found > privacy, "paragraph {at} stands above Privacy");
        assert_eq!(found > terms, at == PRIVACY.len() - 1, "paragraph {at}");
    }
    assert_eq!(
        read("book/src/privacy.md"),
        "{{#include ../../docs/privacy.md}}\n"
    );
    let summary = read("book/src/SUMMARY.md");
    assert!(
        summary.contains("- [FAQ](faq.md)\n- [Privacy and terms](privacy.md)\n"),
        "{summary}"
    );
    assert!(
        read("docs/README.md")
            .contains("| [Privacy and terms](privacy.md) | What westering does with your data, and the license it ships under |\n")
    );
    assert!(read("README.md").contains(
        "\n- [Privacy and terms](https://github.com/david-engelmann/westering/blob/main/docs/privacy.md), what westering does with your data and the license it ships under\n"
    ));
}

/// The file system calls in a source text other than reading a file
/// or a directory, each named by what follows `fs::` or `File::`.
fn file_system_writes(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (marker, allowed) in [("fs::", &["read(", "read_dir("][..]), ("File::", &[][..])] {
        for (at, _) in source.match_indices(marker) {
            let rest = &source[at + marker.len()..];
            if !allowed.iter().any(|call| rest.starts_with(call)) {
                found.push(format!(
                    "{marker}{}",
                    rest.chars().take(12).collect::<String>()
                ));
            }
        }
    }
    for name in ["OpenOptions", "create_dir", "remove_file"] {
        if source.contains(name) {
            found.push(name.to_string());
        }
    }
    // The module brought in under another name, as in `use std::fs as
    // disk;` or `use std::{fs as disk};`, hides its calls from the
    // markers above, so the renaming itself shows.
    for (at, _) in source.match_indices("fs as ") {
        let before = source[..at].chars().next_back();
        if !before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            found.push(format!(
                "fs as {}",
                source[at + 6..].chars().take(12).collect::<String>()
            ));
        }
    }
    found
}

fn rs_files_under(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(rs_files_under(&path));
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
    files
}

#[test]
fn the_source_reads_the_file_system_and_writes_nothing_to_it() {
    // REG-5. The privacy page says westering writes only to its
    // standard output and standard error.
    let mut offenders = Vec::new();
    let files = rs_files_under(&root().join("src"));
    assert!(files.iter().any(|path| path.ends_with("trace.rs")));
    for path in files {
        for call in file_system_writes(&std::fs::read_to_string(&path).unwrap()) {
            offenders.push(format!("{} {call}", path.display()));
        }
    }
    assert!(offenders.is_empty(), "{offenders:#?}");
    // Controls. A read passes, and so does a name that only ends in
    // fs, and a write, an import of the module's functions, an opened
    // file, a created directory and the module renamed each show.
    assert!(file_system_writes("let b = std::fs::read(path)?; std::fs::read_dir(d)?;").is_empty());
    assert!(file_system_writes("let refs as_ref = 1; let x = prefs as u8;").is_empty());
    for source in [
        "std::fs::write(path, bytes)?;",
        "use std::fs::{read, write};",
        "let f = std::fs::File::create(path)?;",
        "let f = File::open(path)?;",
        "std::fs::OpenOptions::new();",
        "fs::create_dir_all(dir)?;",
        "use std::fs as disk; disk::write(path, bytes)?;",
        "use std::{fs as disk, io};",
    ] {
        assert!(!file_system_writes(source).is_empty(), "{source}");
    }
}

const CODEX_INSTALL: &str = "```sh\ncodex plugin marketplace add david-engelmann/westering\ncodex plugin add westering@westering\n```\n";

#[test]
fn the_install_pages_give_the_codex_install() {
    // REG-7.
    let install = read("docs/install.md");
    let claude = install
        .find("\n## As a Claude Code plugin\n")
        .expect("the Claude Code plugin section");
    let codex = install
        .find("\n## As a Codex plugin\n\nCodex installs the same repository as a plugin that brings the skill and the MCP server, once the binary is installed.\n\n")
        .expect("the Codex plugin section");
    assert!(claude < codex);
    assert!(install[codex..].contains(CODEX_INSTALL));
    let readme = read("README.md");
    let session = "Inside a session the same step is `/plugin install westering --marketplace david-engelmann/westering`.\n\nIn Codex the repository installs as a plugin from its marketplace in two steps.\n\n";
    assert!(
        readme.contains(&format!("{session}{CODEX_INSTALL}")),
        "the README gives the Codex install after the session form"
    );
    assert!(readme.contains(
        "\n- The Codex install was run with codex-cli 0.153.4 under a scratch Codex home, which listed westering 0.2.0 as enabled with its server run as `westering mcp` and its skill in place.\n"
    ));
}

#[test]
fn the_codex_screenshot_is_the_social_card_and_the_ignore_file_names_the_build() {
    // REG-8.
    let card = std::fs::read(root().join("docs/media/social-card-dark.png")).unwrap();
    let asset = std::fs::read(root().join("assets/social-card.png")).unwrap();
    assert!(
        card == asset,
        "assets/social-card.png differs from the card"
    );
    let ignore = read(".codexignore");
    let lines: Vec<&str> = ignore.lines().collect();
    assert!(
        lines.first().is_some_and(|line| line.starts_with("# ")),
        "{ignore}"
    );
    assert!(lines.contains(&"target/"), "{ignore}");
    assert!(
        read("scripts/media/render.sh")
            .contains("\ncp docs/media/social-card-dark.png assets/social-card.png\n"),
        "render.sh copies the card"
    );
}
