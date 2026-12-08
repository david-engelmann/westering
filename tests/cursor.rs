//! Registry slice, the Cursor manifest and HOL CI scan. REG-9 to
//! REG-12. The Cursor manifests agree with Cargo.toml and pass schema
//! boundaries, the crate leaves `.cursor-plugin/**` out, and the
//! install pages give the Cursor install.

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
fn the_cursor_manifests_agree_with_cargo_and_hold_required_paths() {
    // REG-9. The derived equality of objects is ordered, so the test
    // holds each field, its value and its place, and rejects disallowed
    // keys such as `url` under author or owner.
    let plugin = format!(
        r#"{{
  "name": "westering",
  "displayName": "westering",
  "version": {version},
  "description": {description},
  "author": {{"name": "david-engelmann"}},
  "homepage": {homepage},
  "repository": {repository},
  "license": {license},
  "logo": "./docs/media/icon.png",
  "keywords": {keywords},
  "category": "developer-tools",
  "skills": "./skills/",
  "mcpServers": {{"westering": {{"command": "westering", "args": ["mcp"]}}}}
}}"#,
        version = cargo_value("version"),
        description = cargo_value("description"),
        homepage = cargo_value("homepage"),
        repository = cargo_value("repository"),
        license = cargo_value("license"),
        keywords = cargo_value("keywords"),
    );
    assert_eq!(
        manifest(".cursor-plugin/plugin.json"),
        westering::json::parse(&plugin).unwrap()
    );

    let marketplace = format!(
        r#"{{
  "name": "westering",
  "owner": {{"name": "david-engelmann"}},
  "metadata": {{
    "description": "The westering plugin, listed from the repository that builds it."
  }},
  "plugins": [
    {{
      "name": "westering",
      "source": "./",
      "description": {description}
    }}
  ]
}}"#,
        description = cargo_value("description"),
    );
    assert_eq!(
        manifest(".cursor-plugin/marketplace.json"),
        westering::json::parse(&marketplace).unwrap()
    );

    assert!(
        root().join("docs/media/icon.png").is_file(),
        "docs/media/icon.png is missing"
    );
    assert!(
        root().join("skills/westering/SKILL.md").is_file(),
        "skills/westering/SKILL.md is missing"
    );
}

#[test]
fn the_package_leaves_the_cursor_manifest_out() {
    // REG-10. NAME-3 holds the dot paths, and this holds the exclude
    // entry and checks cargo package --list directly.
    let cargo = read("Cargo.toml");
    assert!(
        cargo.contains("  \".cursor-plugin/**\",\n"),
        "Cargo.toml lacks .cursor-plugin/** exclude"
    );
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
    let cursor: Vec<&String> = files
        .iter()
        .filter(|file| file.starts_with(".cursor-plugin/"))
        .collect();
    assert!(cursor.is_empty(), "{cursor:?}");
}

const CURSOR_INSTALL: &str = "```sh\ncursor-agent plugin marketplace add https://github.com/david-engelmann/westering.git\n```\n";

#[test]
fn the_install_pages_give_the_cursor_install() {
    // REG-11, as amended by REL-21 for the two-step Cursor install.
    let install = read("docs/install.md");
    let codex = install
        .find("\n## As a Codex plugin\n")
        .expect("the Codex plugin section");
    let cursor = install
        .find("\n## As a Cursor plugin\n\nCursor installs the same repository from its marketplace in two steps once the binary is installed. Add the marketplace with the command below, then install `westering` from the Marketplace tab of `/plugin` in a `cursor-agent` session.\n\n")
        .expect("the Cursor plugin section");
    assert!(codex < cursor);
    let cursor_section = install[cursor + 1..]
        .split("\n## ")
        .next()
        .expect("cursor section bounded");
    assert!(cursor_section.contains(CURSOR_INSTALL));

    let readme = read("README.md");
    let codex_block = "```sh\ncodex plugin marketplace add david-engelmann/westering\ncodex plugin add westering@westering\n```\n\nIn Cursor the repository installs in two steps. Add its marketplace with the command below, then install the plugin from the Marketplace tab of `/plugin` in a `cursor-agent` session.\n\n";
    assert!(
        readme.contains(&format!("{codex_block}{CURSOR_INSTALL}")),
        "the README gives the Cursor install right after the Codex block"
    );
}
