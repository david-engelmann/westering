//! REL-1, REL-2 and REL-3. The workflows pin every action to a commit
//! with its version beside it, the release dry run repeats the publish
//! job's download and checksum steps, and Dependabot groups its updates.

mod common;

use common::root;

/// The eight actions REL-1 names, at the commit each version tag names.
const PINNED: [(&str, &str, &str); 8] = [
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
];

/// One uses line read as its action, its commit and its version
/// comment, or the reason it is refused.
fn read_uses(line: &str) -> Result<(String, String, String), String> {
    let rest = line
        .trim()
        .trim_start_matches("- ")
        .strip_prefix("uses: ")
        .ok_or_else(|| format!("not a uses line: {line}"))?;
    let (reference, comment) = rest
        .split_once(" # ")
        .ok_or_else(|| format!("no version comment: {line}"))?;
    let (action, sha) = reference
        .split_once('@')
        .ok_or_else(|| format!("no ref: {line}"))?;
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

/// Every uses line of every workflow, with the file it stands in.
fn uses_lines() -> Vec<(String, String)> {
    let dir = root().join(".github/workflows");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "yml"))
        .collect();
    files.sort();
    let mut lines = Vec::new();
    for path in &files {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        for line in std::fs::read_to_string(path).unwrap().lines() {
            let trimmed = line.trim().trim_start_matches("- ");
            if trimmed.starts_with("uses:") {
                lines.push((name.clone(), line.to_string()));
            }
        }
    }
    lines
}

#[test]
fn every_action_is_pinned_to_a_commit_with_its_version() {
    // REL-1.
    let lines = uses_lines();
    let files: std::collections::BTreeSet<&str> =
        lines.iter().map(|(file, _)| file.as_str()).collect();
    assert_eq!(
        files.into_iter().collect::<Vec<_>>(),
        ["ci.yml", "docs.yml", "release.yml"],
        "every workflow has a uses line"
    );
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
    // Control. The reader refuses each way a line can fall short.
    let good = "      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1";
    assert!(read_uses(good).is_ok());
    for bad in [
        "      - uses: actions/checkout@v7",
        "      - uses: actions/checkout@v7 # v7.0.1",
        "      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1",
        "      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b # v7.0.1",
        "      - uses: actions/checkout@3D3C42E5AAC5BA805825DA76410C181273BA90B1 # v7.0.1",
        "      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # latest",
    ] {
        assert!(read_uses(bad).is_err(), "{bad}");
    }
}

/// The lines of a job of a workflow, from its name line to the line
/// before the next job.
fn job_lines<'a>(workflow: &'a str, job: &str) -> Vec<&'a str> {
    let opening = format!("  {job}:");
    let is_job_line = |line: &str| line.starts_with("  ") && !line.starts_with("   ");
    let mut lines = workflow.lines().skip_while(|line| *line != opening);
    let first = lines
        .next()
        .unwrap_or_else(|| panic!("the workflow has no job {job:?}"));
    std::iter::once(first)
        .chain(lines.take_while(|line| !is_job_line(line)))
        .collect()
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

#[test]
fn the_dry_run_repeats_the_publish_downloads_and_sums_on_a_dispatch() {
    // REL-2.
    let workflow = std::fs::read_to_string(root().join(".github/workflows/release.yml")).unwrap();
    let dry = job_lines(&workflow, "dry-run");
    let publish = job_lines(&workflow, "publish");
    for text in ["actions/download-artifact@", "name: Generate SHA256SUMS"] {
        assert_eq!(
            step_with(&dry, text),
            step_with(&publish, text),
            "the dry run's step {text:?} differs from the publish job's"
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
    // The dry run never gains the publish job's write permissions.
    assert!(!dry.iter().any(|line| line.contains("write")), "{dry:?}");

    // The archive list names one archive for each build target, a zip
    // for Windows and a tarball otherwise.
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
    let check = step_with(&dry, "name: Check the archive list");
    let listed: Vec<String> = check
        .iter()
        .map(|line| line.trim().trim_end_matches(" \\").trim_end_matches(")\""))
        .filter(|line| line.starts_with("\"westering-"))
        .map(str::to_string)
        .collect();
    assert_eq!(listed, expected, "the list is in C order and names each");
    let trimmed: Vec<&str> = check.iter().map(|line| line.trim()).collect();
    for line in [
        "set -euo pipefail",
        "LISTED=\"$(awk '{print $2}' artifacts/SHA256SUMS | LC_ALL=C sort)\"",
        "if [[ \"$LISTED\" != \"$EXPECTED\" ]]; then",
        "exit 1",
        "(cd artifacts && sha256sum -c SHA256SUMS)",
    ] {
        assert!(trimmed.contains(&line), "the check step lost {line}");
    }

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
fn dependabot_sends_each_ecosystem_as_one_group() {
    // REL-3.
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
        assert_eq!(
            block[at + 1..],
            [format!("{group}:").as_str(), "patterns:", "- \"*\""],
            "{ecosystem} sends every update in one group"
        );
    }
}
