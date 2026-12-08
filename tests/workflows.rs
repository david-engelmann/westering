//! REL-1 to REL-3 and REL-6 to REL-9. The workflows pin every action to
//! a commit with its version beside it, the release dry run repeats the
//! publish job's download and checksum steps in the same setting, and
//! Dependabot groups its version and security updates.

mod common;

use common::{job_lines, root};

/// The twelve actions REL-1, REL-9, HARD-22 and REG-12 name, at the commit each version tag names.
const PINNED: [(&str, &str, &str); 12] = [
    (
        "actions/checkout",
        "3d3c42e5aac5ba805825da76410c181273ba90b1",
        "v7.0.1",
    ),
    (
        "actions/upload-artifact",
        "cf430e030ddbb5b0abf93d22962f4752f3646cd9",
        "v7.0.2",
    ),
    (
        "actions/download-artifact",
        "9000827ccba6bdab643e8b6fd33ac0654aef8333",
        "v8.0.2",
    ),
    (
        "actions/attest-build-provenance",
        "4d101475d8b20a2381f78447822ac1eab6504dd8",
        "v4.2.2",
    ),
    (
        "softprops/action-gh-release",
        "88b783939ccdbabad21b9a37510aed7fad5f2e60",
        "v3.0.5",
    ),
    (
        "actions/configure-pages",
        "45bfe0192ca1faeb007ade9deae92b16b8254a0d",
        "v6.0.0",
    ),
    (
        "actions/upload-pages-artifact",
        "fc324d3547104276b827a68afc52ff2a11cc49c9",
        "v5.0.0",
    ),
    (
        "actions/deploy-pages",
        "368f82528645a54fb793d4d04e342629a3f51346",
        "v5.0.1",
    ),
    (
        "dtolnay/rust-toolchain",
        "683b588c487a69d01f6c6ddf40f036ff682cc2c8",
        "v1",
    ),
    (
        "Swatinem/rust-cache",
        "d1527c8f67ef9af357290475d4af4b0fab8f12e0",
        "v2.9.3",
    ),
    (
        "EmbarkStudios/cargo-deny-action",
        "bb119f768ea239e765aeaef5769558d4f21213aa",
        "v2.1.5",
    ),
    (
        "hashgraph-online/ai-plugin-scanner-action",
        "73376037d699497132dc1587f82e8abcbd426369",
        "v1.2.823",
    ),
];

/// Whether the word uses stands on the line as a key, bare or quoted,
/// before a colon.
fn names_uses_key(line: &str) -> bool {
    let mut from = 0;
    while let Some(at) = line.get(from..).and_then(|rest| rest.find("uses")) {
        let start = from + at;
        let end = start + "uses".len();
        let before = line.get(..start).and_then(|head| head.chars().last());
        let opens_key = before.is_none_or(|c| matches!(c, ' ' | '\t' | '{' | ',' | '"' | '\''));
        let after = line
            .get(end..)
            .unwrap_or("")
            .trim_start_matches(['"', '\''])
            .trim_start();
        if opens_key && after.starts_with(':') {
            return true;
        }
        from = end;
    }
    false
}

/// One uses line read as its action, its commit and its version
/// comment, or the reason it is refused.
fn read_uses(line: &str) -> Result<(String, String, String), String> {
    let trimmed = line.trim();
    let rest = trimmed
        .strip_prefix("- ")
        .unwrap_or(trimmed)
        .strip_prefix("uses: ")
        .ok_or_else(|| format!("not a uses line in the canonical form: {line}"))?;
    let (reference, comment) = rest
        .split_once(" # ")
        .ok_or_else(|| format!("no version comment: {line}"))?;
    let (action, sha) = reference
        .split_once('@')
        .ok_or_else(|| format!("no ref: {line}"))?;
    if action.is_empty() || action.contains(char::is_whitespace) {
        return Err(format!("no action name: {line}"));
    }
    if sha.len() != 40
        || !sha
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    {
        return Err(format!("not a forty character commit: {line}"));
    }
    let version = comment.trim();
    if !version.starts_with('v') || version.len() < 2 || version.contains(' ') {
        return Err(format!("the comment names no version: {line}"));
    }
    Ok((action.to_string(), sha.to_string(), version.to_string()))
}

/// The name of every file under .github/workflows, and every line of
/// those files on which uses stands as a key, with the file it is in.
fn workflow_files_and_uses_lines() -> (Vec<String>, Vec<(String, String)>) {
    let dir = root().join(".github/workflows");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    let mut names = Vec::new();
    let mut lines = Vec::new();
    for path in &paths {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        for line in std::fs::read_to_string(path).unwrap().lines() {
            if names_uses_key(line) {
                lines.push((name.clone(), line.to_string()));
            }
        }
        names.push(name);
    }
    (names, lines)
}

#[test]
fn every_action_is_pinned_to_a_commit_with_its_version() {
    // REL-1 and REL-9.
    let (files, lines) = workflow_files_and_uses_lines();
    assert_eq!(
        files,
        ["ci.yml", "docs.yml", "release.yml"],
        "a workflow file this pin does not read"
    );
    let with_uses: std::collections::BTreeSet<&str> =
        lines.iter().map(|(file, _)| file.as_str()).collect();
    assert_eq!(with_uses.len(), 3, "every workflow has a uses line");
    let mut seen = std::collections::BTreeMap::new();
    for (file, line) in &lines {
        let (action, sha, version) = read_uses(line).unwrap_or_else(|why| panic!("{file}: {why}"));
        seen.entry(action)
            .or_insert_with(std::collections::BTreeSet::new)
            .insert((sha, version));
    }
    for (action, sha, version) in PINNED {
        let pins = seen
            .get(action)
            .unwrap_or_else(|| panic!("no workflow uses {action}"));
        assert_eq!(
            pins.iter().cloned().collect::<Vec<_>>(),
            [(sha.to_string(), version.to_string())],
            "{action} is pinned elsewhere"
        );
    }
    assert_eq!(
        seen.len(),
        PINNED.len(),
        "every workflow action is listed in PINNED"
    );
    // Control. The key finder sees every spelling of the key and no
    // other word.
    for spelling in [
        "      - uses: a/b@c",
        "        uses: a/b@c",
        "      -   uses: a/b@c",
        "      - \"uses\": a/b@c",
        "      - 'uses' : a/b@c",
        "      - {uses: a/b@c}",
        "      - {name: x, uses: a/b@c}",
        "uses: a/b@c",
    ] {
        assert!(names_uses_key(spelling), "{spelling}");
    }
    for other in [
        "      # this step uses the cache",
        "      - name: reuses: x",
        "        run: echo uses",
        "        causes: x",
    ] {
        assert!(!names_uses_key(other), "{other}");
    }
    // Control. The reader refuses each way a line can fall short.
    let sha = "3d3c42e5aac5ba805825da76410c181273ba90b1";
    assert!(read_uses(&format!("      - uses: actions/checkout@{sha} # v7.0.1")).is_ok());
    assert!(read_uses(&format!("        uses: actions/checkout@{sha} # v7.0.1")).is_ok());
    for bad in [
        "      - uses: actions/checkout@v7".to_string(),
        "      - uses: actions/checkout@v7 # v7.0.1".to_string(),
        format!("      - uses: actions/checkout@{sha}"),
        format!("      - uses: actions/checkout@{} # v7.0.1", &sha[1..]),
        format!(
            "      - uses: actions/checkout@{} # v7.0.1",
            sha.to_uppercase()
        ),
        format!("      - uses: actions/checkout@{sha} # latest"),
        format!("      -   uses: actions/checkout@{sha} # v7.0.1"),
        format!("      - \"uses\": actions/checkout@{sha} # v7.0.1"),
        format!("      - {{uses: actions/checkout@{sha} # v7.0.1}}"),
    ] {
        assert!(read_uses(&bad).is_err(), "{bad}");
    }
}

/// The steps of a job, each as its lines from its opening dash to the
/// line before the next step.
fn steps<'a>(job: &[&'a str]) -> Vec<Vec<&'a str>> {
    let mut steps: Vec<Vec<&'a str>> = Vec::new();
    for line in job
        .iter()
        .skip_while(|line| line.trim() != "steps:")
        .skip(1)
    {
        if line.starts_with("      - ") {
            steps.push(vec![line]);
        } else if let Some(step) = steps.last_mut() {
            step.push(line);
        }
    }
    steps
}

/// The one step of a job whose lines hold the given text.
fn step_with<'a>(job: &[&'a str], text: &str) -> Vec<&'a str> {
    let found: Vec<_> = steps(job)
        .into_iter()
        .filter(|step| step.iter().any(|line| line.contains(text)))
        .collect();
    assert_eq!(found.len(), 1, "one step holds {text:?}");
    found.into_iter().next().unwrap()
}

fn line_of(job: &[&str], key: &str) -> String {
    let lines: Vec<&str> = job
        .iter()
        .map(|line| line.trim())
        .filter(|line| line.starts_with(key))
        .collect();
    assert_eq!(lines.len(), 1, "one {key} line in {:?}", job.first());
    lines[0].to_string()
}

/// The check step of the dry run, line for line.
const CHECK_STEP: &str = r#"      - name: Check the archive list
        shell: bash
        env:
          TAG: ${{ needs.check.outputs.tag }}
        run: |
          set -euo pipefail
          EXPECTED="$(printf '%s\n' \
            "westering-${TAG}-aarch64-apple-darwin.tar.gz" \
            "westering-${TAG}-aarch64-unknown-linux-musl.tar.gz" \
            "westering-${TAG}-x86_64-apple-darwin.tar.gz" \
            "westering-${TAG}-x86_64-pc-windows-msvc.zip" \
            "westering-${TAG}-x86_64-unknown-linux-musl.tar.gz")"
          LISTED="$(awk '{print $2}' artifacts/SHA256SUMS | LC_ALL=C sort)"
          if [[ "$LISTED" != "$EXPECTED" ]]; then
            echo "error: SHA256SUMS lists" >&2
            echo "$LISTED" >&2
            exit 1
          fi
          (cd artifacts && sha256sum -c SHA256SUMS)
"#;

#[test]
fn the_dry_run_repeats_the_publish_downloads_and_sums_on_a_dispatch() {
    // REL-2, REL-6 and REL-7.
    let workflow = std::fs::read_to_string(root().join(".github/workflows/release.yml")).unwrap();
    let dry = job_lines(&workflow, "dry-run");
    let publish = job_lines(&workflow, "publish");
    let trim_step = |mut lines: Vec<&str>| -> Vec<String> {
        while lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
        lines.into_iter().map(str::to_string).collect()
    };
    for text in [
        "actions/download-artifact@",
        "name: Generate SHA256SUMS",
        "name: Check the archive list",
    ] {
        assert_eq!(
            trim_step(step_with(&dry, text)),
            trim_step(step_with(&publish, text)),
            "the dry run's step {text:?} differs from the publish job's"
        );
    }
    let download = step_with(&dry, "actions/download-artifact@");
    for line in [
        "path: artifacts",
        "pattern: release-*",
        "merge-multiple: true",
        "digest-mismatch: error",
    ] {
        assert!(
            download.iter().any(|held| held.trim() == line),
            "the download step lost {line}"
        );
    }
    // HARD-19. Release workflow uses concurrency, preserves existing notes on
    // reruns, and enables fail_on_unmatched_files on gh-release.
    assert!(workflow.contains(
        "concurrency:\n  group: release-${{ github.ref }}\n  cancel-in-progress: false\n"
    ));
    let release_state =
        step_with(&publish, "name: Check whether the release already exists").join("\n");
    for expected in [
        "GH_REPO: ${{ github.repository }}",
        "gh release view \"$TAG\"",
        "release not found",
        "echo \"is_new=false\"",
        "echo \"is_new=true\"",
        "exit 1",
    ] {
        assert!(
            release_state.contains(expected),
            "release_state step lacks {expected}"
        );
    }
    let publish_release = step_with(&publish, "softprops/action-gh-release@");
    for expected in [
        "generate_release_notes: ${{ steps.release_state.outputs.is_new == 'true' }}",
        "fail_on_unmatched_files: true",
    ] {
        assert!(
            publish_release.iter().any(|line| line.trim() == expected),
            "publish release step lacks {expected}"
        );
    }
    assert_eq!(
        line_of(&dry, "if:"),
        "if: github.event_name == 'workflow_dispatch'"
    );
    assert_eq!(line_of(&dry, "needs:"), "needs: [check, build]");
    assert_eq!(
        line_of(&publish, "if:"),
        "if: github.event_name == 'push' && startsWith(github.ref, 'refs/tags/v')"
    );
    for job in [&dry, &publish] {
        assert_eq!(line_of(job, "runs-on:"), "runs-on: ubuntu-latest");
    }
    // The dry run never gains the publish job's write permissions.
    assert!(!dry.iter().any(|line| line.contains("write")), "{dry:?}");
    // Nothing lets a failed step pass or moves where a step runs.
    assert!(!workflow.contains("continue-on-error"));
    assert!(
        !workflow
            .lines()
            .any(|line| line.trim_start().starts_with("defaults:")),
        "release.yml sets defaults"
    );

    // The dry run holds the download, the sums and the check, in that
    // order and nothing else, and the check stands line for line.
    let dry_steps = steps(&dry);
    assert_eq!(dry_steps.len(), 3, "{dry_steps:?}");
    assert!(dry_steps[0][0].contains("actions/download-artifact@"));
    assert_eq!(dry_steps[1][0], "      - name: Generate SHA256SUMS");
    let check: String = dry_steps[2]
        .iter()
        .map(|line| format!("{line}\n"))
        .collect::<String>()
        .trim_end()
        .to_string();
    assert_eq!(check, CHECK_STEP.trim_end());

    // The archive list names one archive for each build target, a zip
    // for Windows and a tarball otherwise, in C order.
    let build = job_lines(&workflow, "build");
    let mut expected: Vec<String> = build
        .iter()
        .filter_map(|line| line.trim().strip_prefix("- target: "))
        .map(|target| {
            let ext = if target.contains("windows") {
                "zip"
            } else {
                "tar.gz"
            };
            format!("\"westering-${{TAG}}-{target}.{ext}\"")
        })
        .collect();
    assert_eq!(expected.len(), 5, "{expected:?}");
    expected.sort();
    let listed: Vec<String> = CHECK_STEP
        .lines()
        .map(|line| line.trim().trim_end_matches(" \\").trim_end_matches(")\""))
        .filter(|line| line.starts_with("\"westering-"))
        .map(str::to_string)
        .collect();
    assert_eq!(listed, expected, "the list is in C order and names each");

    // Control. The step reader splits at each opening dash.
    let job = [
        "  a:",
        "    steps:",
        "      - uses: x@y",
        "        with:",
        "      - name: b",
    ];
    assert_eq!(
        steps(&job),
        vec![
            vec!["      - uses: x@y", "        with:"],
            vec!["      - name: b"]
        ]
    );
}

#[test]
fn workflow_hygiene_covers_pe_imports_crate_doctests_cross_clippy_and_triggers() {
    // HARD-20, HARD-21, HARD-22.
    let release = std::fs::read_to_string(root().join(".github/workflows/release.yml")).unwrap();
    let build = job_lines(&release, "build");
    let crt_step = step_with(&build, "Check the Windows binary needs no C runtime DLL");
    let crt_body = crt_step.join("\n");
    for needle in [
        "dumpbin.exe",
        "llvm-objdump",
        "vcruntime140(_1)?\\.dll",
        "ucrtbase\\.dll",
        "api-ms-win-crt-",
    ] {
        assert!(crt_body.contains(needle), "Windows CRT step lacks {needle}");
    }

    let ci = std::fs::read_to_string(root().join(".github/workflows/ci.yml")).unwrap();
    assert!(ci.contains("schedule:\n    - cron: \"0 8 * * 1\""));
    let gate = job_lines(&ci, "gate");
    let package_step = step_with(&gate, "name: Check package").join("\n");
    assert!(package_step.contains("cargo package --locked"));
    assert!(package_step.contains(
        "cargo test --manifest-path \"$PKG_DIR\"/westering-*/Cargo.toml --doc --offline --locked"
    ));

    let cross = job_lines(&ci, "cross-platform");
    assert!(cross.iter().any(|l| l.trim() == "components: clippy"));
    assert!(
        cross
            .iter()
            .any(|l| l.trim()
                == "run: cargo clippy --locked --workspace --all-targets -- -D warnings")
    );

    let docs = std::fs::read_to_string(root().join(".github/workflows/docs.yml")).unwrap();
    assert!(docs.contains("\n  merge_group:\n"));
}

#[test]
fn ci_runs_hol_plugin_scan_and_omits_inactive_hol_report() {
    // REG-12 as amended by REL-22, running the HOL scanner with read-only permissions.
    let ci = std::fs::read_to_string(root().join(".github/workflows/ci.yml")).unwrap();
    let plugin_scan = job_lines(&ci, "plugin-scan");
    for line in [
        "runs-on: ubuntu-latest",
        "permissions:",
        "contents: read",
        "- uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1",
        "- uses: hashgraph-online/ai-plugin-scanner-action@73376037d699497132dc1587f82e8abcbd426369 # v1.2.823",
        "min_score: \"100\"",
        "fail_on_severity: \"medium\"",
        "pr_comment: \"off\"",
    ] {
        assert!(
            plugin_scan.iter().any(|l| l.trim() == line),
            "plugin-scan job lacks exact line {line}"
        );
    }
    for absent in ["id-token", "report_to_hol"] {
        assert!(
            !plugin_scan.iter().any(|l| l.contains(absent)),
            "plugin-scan job unexpectedly contains {absent}"
        );
    }
}

#[test]
fn dependabot_sends_each_ecosystem_as_one_group_of_each_kind() {
    // REL-3 and REL-8.
    let text = std::fs::read_to_string(root().join(".github/dependabot.yml")).unwrap();
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("- package-ecosystem:") {
            blocks.push(vec![line.trim()]);
        } else if let Some(block) = blocks.last_mut()
            && !line.trim().starts_with('#')
            && !line.trim().is_empty()
        {
            block.push(line.trim());
        }
    }
    assert_eq!(blocks.len(), 2, "{blocks:?}");
    for (ecosystem, group) in [("cargo", "cargo"), ("github-actions", "actions")] {
        let block = blocks
            .iter()
            .find(|block| block[0] == format!("- package-ecosystem: {ecosystem}"))
            .unwrap_or_else(|| panic!("no {ecosystem} block"));
        let at = block
            .iter()
            .position(|line| *line == "groups:")
            .unwrap_or_else(|| panic!("{ecosystem} has no groups"));
        let versions = format!("{group}:");
        let security = format!("{group}-security:");
        assert_eq!(
            block[at + 1..],
            [
                versions.as_str(),
                "applies-to: version-updates",
                "patterns:",
                "- \"*\"",
                security.as_str(),
                "applies-to: security-updates",
                "patterns:",
                "- \"*\"",
            ],
            "{ecosystem} sends every update of each kind in one group"
        );
    }
}
