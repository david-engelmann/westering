//! Launch slice, launch polish. LAUNCH-1 to LAUNCH-4, LAUNCH-7 and
//! LAUNCH-8. The contract guide lists every section of the contract,
//! the homepage names the handbook, the social cards carry the real
//! output of one detect run, the terminal recording and the agent
//! session replay byte for byte against the built binary, and the
//! plugin manifests agree with Cargo.toml.

mod common;

use common::root;

fn read(relative: &str) -> String {
    std::fs::read_to_string(root().join(relative))
        .unwrap_or_else(|error| panic!("{relative} reads, {error}"))
}

/// The identifier an obligation paragraph opens with, capitals, a
/// dash, an optional capital, digits and an optional small letter,
/// followed by a full stop and a space.
fn obligation_id(line: &str) -> Option<&str> {
    let (head, _) = line.split_once(". ")?;
    let (prefix, number) = head.split_once('-')?;
    if prefix.is_empty() || !prefix.chars().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let number = number
        .strip_prefix(|c: char| c.is_ascii_uppercase())
        .unwrap_or(number);
    let number = number
        .strip_suffix(|c: char| c.is_ascii_lowercase())
        .unwrap_or(number);
    (!number.is_empty() && number.chars().all(|c| c.is_ascii_digit())).then_some(head)
}

/// The prefix an identifier groups under, the letters, the dash and
/// a capital that follows the dash, so PR-S1 and PR-1 group apart.
fn id_prefix(id: &str) -> &str {
    let dash = id.find('-').unwrap_or(id.len());
    let after = id.get(dash + 1..).unwrap_or("");
    let capital = after.starts_with(|c: char| c.is_ascii_uppercase());
    id.get(..dash + 1 + usize::from(capital)).unwrap_or(id)
}

/// One table row for each section of a contract text, its heading,
/// its identifiers grouped by prefix in order of first appearance as
/// the first and last of each group, and their count.
fn section_rows(contract: &str) -> Vec<String> {
    let mut sections: Vec<(String, Vec<String>)> = Vec::new();
    for line in contract.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            sections.push((heading.to_string(), Vec::new()));
        } else if let Some(id) = obligation_id(line)
            && let Some((_, ids)) = sections.last_mut()
        {
            ids.push(id.to_string());
        }
    }
    sections
        .into_iter()
        .map(|(heading, ids)| {
            let mut groups: Vec<(String, Vec<String>)> = Vec::new();
            for id in &ids {
                let prefix = id_prefix(id).to_string();
                match groups.iter_mut().find(|(seen, _)| *seen == prefix) {
                    Some((_, members)) => members.push(id.clone()),
                    None => groups.push((prefix, vec![id.clone()])),
                }
            }
            let named: Vec<String> = groups
                .iter()
                .map(|(_, members)| match members.as_slice() {
                    [only] => only.clone(),
                    [first, .., last] => format!("{first} to {last}"),
                    [] => String::new(),
                })
                .collect();
            let named = if named.is_empty() {
                "none".to_string()
            } else {
                named.join(", ")
            };
            format!("| {heading} | {named} | {} |", ids.len())
        })
        .collect()
}

#[test]
fn the_contract_guide_lists_every_section() {
    // LAUNCH-1.
    let rows = section_rows(&read("CONTRACT.md"));
    let guide = read("docs/contract.md");
    let table: Vec<String> = guide
        .split("| --- | --- | ---: |\n")
        .nth(1)
        .expect("the guide carries its table")
        .lines()
        .take_while(|line| line.starts_with("| "))
        .map(str::to_string)
        .collect();
    assert_eq!(table, rows);
    assert!(rows.len() >= 20, "{}", rows.len());
    assert_eq!(rows[0], "| Stub obligations | PR-S1 to PR-S5 | 5 |");
    let contract = read("CONTRACT.md");
    let opening: Vec<&str> = contract.split("\n\n").take(3).collect();
    assert!(
        opening[2]
            .starts_with("A reader new to this file can start with the guide at docs/contract.md"),
        "{opening:?}"
    );
    assert!(
        read("docs/README.md").contains(
            "| [Reading the contract](contract.md) | How CONTRACT.md, the spec, is ordered"
        )
    );
    assert!(read("book/src/SUMMARY.md").contains("\n- [Reading the contract](contract.md)\n"));
    assert_eq!(
        read("book/src/contract.md"),
        "{{#include ../../docs/contract.md}}\n"
    );
    assert!(read("README.md").contains(
        "[Reading the contract](https://github.com/david-engelmann/westering/blob/main/docs/contract.md)"
    ));
    // Control. The derivation groups by prefix, reads a lettered
    // identifier, skips prose that only looks like one, and counts
    // a section with no obligation.
    let sample = "# T\n\n## A\n\nPR-S1. x\n\nPR-S2. x\n\nPR-1. x\n\nNOTE-ish. x\n\nAPI-2. x\n\nPUB-7a. x\n\nPUB-7e. x\n\nPR-3. x\n\n## B\n\nprose. only\n";
    assert_eq!(
        section_rows(sample),
        vec![
            "| A | PR-S1 to PR-S2, PR-1 to PR-3, API-2, PUB-7a to PUB-7e | 7 |".to_string(),
            "| B | none | 0 |".to_string(),
        ]
    );
}

#[test]
fn the_homepage_names_the_handbook() {
    // LAUNCH-2.
    let cargo = read("Cargo.toml");
    let homepage: Vec<&str> = cargo
        .lines()
        .filter(|line| line.starts_with("homepage"))
        .collect();
    assert_eq!(
        homepage,
        ["homepage = \"https://david-engelmann.github.io/westering/\""]
    );
}

/// The text of every text element of an SVG, in document order,
/// with the tags inside it dropped and its entities read.
fn svg_texts(svg: &str) -> Vec<String> {
    let mut texts = Vec::new();
    for piece in svg.split("<text").skip(1) {
        let inner = piece
            .split_once('>')
            .map(|(_, rest)| rest)
            .unwrap_or("")
            .split("</text>")
            .next()
            .unwrap_or("");
        texts.push(unescape(&strip_tags(inner)));
    }
    texts
}

fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in text.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

fn unescape(text: &str) -> String {
    text.replace("&#160;", " ")
        .replace('\u{a0}', " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&amp;", "&")
}

fn description() -> String {
    read("Cargo.toml")
        .lines()
        .find_map(|line| line.strip_prefix("description = "))
        .expect("Cargo.toml carries a description")
        .trim_matches('"')
        .to_string()
}

/// The width and height a PNG states in its header.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let signature = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if bytes.get(..8)? != signature || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let height = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    Some((width, height))
}

#[test]
fn each_social_card_carries_the_real_detect_output() {
    // LAUNCH-3.
    let description = description();
    let output: Vec<String> = read("examples/looping_detections.json")
        .lines()
        .map(str::to_string)
        .collect();
    assert!(output.len() > 10, "{output:?}");
    for theme in ["light", "dark"] {
        let svg = read(&format!("docs/media/social-card-{theme}.svg"));
        let title = svg
            .split("<title>")
            .nth(1)
            .and_then(|rest| rest.split("</title>").next())
            .map(unescape)
            .expect("the card carries a title");
        assert_eq!(title, format!("westering, {description}"));
        let texts = svg_texts(&svg);
        assert_eq!(texts.first().map(String::as_str), Some("westering"));
        let command = "$ westering detect --trace examples/looping_trace.json";
        let at = texts
            .iter()
            .position(|text| text == command)
            .unwrap_or_else(|| panic!("{theme} card lost the command"));
        assert_eq!(
            texts[1..at].join(" "),
            description,
            "{theme} card wraps the description"
        );
        assert_eq!(
            texts[at + 1..at + 1 + output.len()],
            output[..],
            "{theme} card shows the detect output line by line"
        );
        for rung in [
            "1  nudge",
            "2  sharper prompt",
            "3  smaller subtask",
            "4  fork",
            "kill, owned by arvin",
        ] {
            assert!(texts.iter().any(|text| text == rung), "{theme} lost {rung}");
        }
        let png =
            std::fs::read(root().join(format!("docs/media/social-card-{theme}.png"))).unwrap();
        assert_eq!(png_size(&png), Some((1280, 640)), "{theme} png");
    }
    // Control. The readers refuse what they should.
    assert_eq!(png_size(b"GIF89a"), None);
    assert_eq!(
        svg_texts("<svg><text x=\"1\">a&#160;<tspan fill=\"r\">&quot;b&quot;</tspan></text></svg>"),
        vec!["a \"b\"".to_string()]
    );
}

/// The output a cast holds, the data of its output events joined, with
/// the carriage returns the terminal adds before each newline dropped.
#[cfg(unix)]
fn cast_output(cast: &str) -> String {
    let mut output = String::new();
    for line in cast.lines().skip(1) {
        let event = westering::json::parse(line).expect("a cast event parses");
        let event = event.as_list().expect("a cast event is a list");
        if event.get(1).and_then(|kind| kind.as_str()) == Some("o") {
            output.push_str(event.get(2).and_then(|data| data.as_str()).unwrap_or(""));
        }
    }
    output.replace("\r\n", "\n")
}

/// The commands of a recording and the output each printed, split at
/// each line that opens with the prompt.
#[cfg(unix)]
fn prompted_blocks(output: &str) -> Vec<(String, String)> {
    let mut blocks: Vec<(String, String)> = Vec::new();
    for line in output.split_inclusive('\n') {
        if let Some(command) = line.strip_prefix("$ ") {
            blocks.push((command.trim_end_matches('\n').to_string(), String::new()));
        } else if let Some((_, printed)) = blocks.last_mut() {
            printed.push_str(line);
        }
    }
    blocks
}

/// The commands demo.sh runs, in order.
#[cfg(unix)]
fn demo_commands() -> Vec<String> {
    read("scripts/media/demo.sh")
        .lines()
        .filter_map(|line| line.strip_prefix("run '"))
        .map(|rest| rest.trim_end_matches('\'').to_string())
        .collect()
}

/// Run a shell command at the repository root with the built binary
/// first on the path, and answer its standard output.
#[cfg(unix)]
fn shell_output(command: &str) -> String {
    let binary = std::path::PathBuf::from(env!("CARGO_BIN_EXE_westering"));
    let dir = binary.parent().expect("the binary has a directory");
    let path = format!(
        "{}:{}",
        dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let output = std::process::Command::new("sh")
        .arg("-c")
        .arg(command)
        .env("PATH", path)
        .current_dir(root())
        .output()
        .expect("sh runs");
    assert!(output.status.success(), "{command} failed");
    String::from_utf8(output.stdout).expect("output is UTF-8")
}

#[cfg(unix)]
#[test]
fn the_terminal_recording_replays_against_the_binary() {
    // LAUNCH-4.
    let cast = read("docs/media/demo.cast");
    let header = westering::json::parse(cast.lines().next().unwrap()).unwrap();
    assert_eq!(header.get("version"), Some(&westering::json::Value::int(3)));
    assert_eq!(
        header
            .get("env")
            .and_then(|env| env.get("SHELL"))
            .and_then(|shell| shell.as_str()),
        Some("/bin/sh")
    );
    assert_eq!(
        header.get("command").and_then(|command| command.as_str()),
        Some("sh scripts/media/demo.sh")
    );
    let blocks = prompted_blocks(&cast_output(&cast));
    let commands: Vec<String> = blocks.iter().map(|(command, _)| command.clone()).collect();
    assert_eq!(commands, demo_commands());
    assert!(commands.len() >= 3, "{commands:?}");
    for (command, printed) in &blocks {
        assert_eq!(&shell_output(command), printed, "{command}");
    }
    let gif = std::fs::read(root().join("docs/media/demo.gif")).unwrap();
    assert!(gif.starts_with(b"GIF89a"));
    assert!(gif.len() <= 1024 * 1024, "{}", gif.len());
    // DOC-8 amends LAUNCH-4: README renders demo.gif as a centered HTML
    // <img> element below the hero, while docs/demo.md keeps Markdown.
    let raw_gif =
        "https://raw.githubusercontent.com/david-engelmann/westering/main/docs/media/demo.gif";
    for page in ["README.md", "docs/demo.md"] {
        let text = read(page);
        let alt = if page == "README.md" {
            let tag = text
                .lines()
                .find(|line| line.contains(raw_gif) && line.contains("<img "))
                .unwrap_or_else(|| panic!("{page} does not show the HTML recording"));
            tag.split("alt=\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or("")
                .to_string()
        } else {
            let image = format!("]({raw_gif})");
            text.split(&image)
                .next()
                .and_then(|head| head.rsplit("![").next())
                .filter(|_| text.contains(&image))
                .unwrap_or_else(|| panic!("{page} does not show the recording"))
                .to_string()
        };
        assert!(alt.len() > 10, "{page} gives the recording no alt text");
    }
    // Control. The splitter keeps each command with its own output.
    assert_eq!(
        prompted_blocks("$ a\none\ntwo\n$ b\nthree\n"),
        vec![
            ("a".to_string(), "one\ntwo\n".to_string()),
            ("b".to_string(), "three\n".to_string())
        ]
    );
}

/// One tool call an agent session page shows, the tool it names, the
/// input block, whether the client refused it, and the block of what
/// it returned.
#[derive(Debug, PartialEq)]
struct ShownCall {
    tool: String,
    input: String,
    refused: bool,
    result: String,
}

/// The fenced blocks of a page in order, each with the prose line
/// that stands before it and the heading it falls under.
fn fenced_blocks(page: &str) -> Vec<(String, String, String)> {
    let mut blocks = Vec::new();
    let mut heading = String::new();
    let mut before = String::new();
    let mut lines = page.lines();
    while let Some(line) = lines.next() {
        let ticks = line.len() - line.trim_start_matches('`').len();
        if ticks >= 3 {
            let close = "`".repeat(ticks);
            let body: Vec<&str> = lines.by_ref().take_while(|inner| *inner != close).collect();
            blocks.push((heading.clone(), before.clone(), body.join("\n")));
        } else if line.starts_with('#') {
            heading = line.to_string();
            before.clear();
        } else if !line.trim().is_empty() {
            before = line.to_string();
        }
    }
    blocks
}

/// The calls of a session page, read from each call heading, its
/// input block and the result block after it.
fn shown_calls(page: &str) -> Vec<ShownCall> {
    let blocks = fenced_blocks(page);
    let mut calls = Vec::new();
    let mut index = 0;
    while index < blocks.len() {
        let (heading, _, input) = &blocks[index];
        let Some(rest) = heading.strip_prefix("#### Call ") else {
            index += 1;
            continue;
        };
        let tool = rest
            .split_once(", ")
            .expect("a call heading names its tool")
            .1;
        let (result_heading, said, result) = &blocks[index + 1];
        assert_eq!(result_heading, heading, "a result follows its call");
        let refused = match said.as_str() {
            "It returned this." => false,
            "The client refused this call and returned this message." => true,
            other => panic!("{heading} is followed by {other}"),
        };
        calls.push(ShownCall {
            tool: tool.to_string(),
            input: input.clone(),
            refused,
            result: result.clone(),
        });
        index += 2;
    }
    calls
}

fn text_field(block: &str, name: &str) -> String {
    let value = westering::json::parse(block).expect("an input block parses");
    value
        .get(name)
        .and_then(|field| field.as_str())
        .unwrap_or_else(|| panic!("{block} has no {name}"))
        .to_string()
}

#[test]
fn the_agent_session_replays_against_the_committed_files() {
    // LAUNCH-7.
    let page = read("docs/agent-session.md");
    let calls = shown_calls(&page);
    assert_eq!(page.matches("\n#### Call ").count(), calls.len());

    // The trace the first agent wrote is the committed trace.
    let writes: Vec<&ShownCall> = calls.iter().filter(|call| call.tool == "Write").collect();
    assert_eq!(writes.len(), 1, "{calls:?}");
    assert_eq!(
        text_field(&writes[0].input, "file_path"),
        "/scratch/trace.json"
    );
    assert_eq!(
        text_field(&writes[0].input, "content"),
        read("docs/media/agent-session-trace.json")
    );

    // The log the second agent read is the synthetic example log.
    assert_eq!(
        std::fs::read(root().join("docs/media/earlier_session.jsonl")).unwrap(),
        std::fs::read(root().join("examples/logs/claude_code_session.jsonl")).unwrap()
    );

    // Each westering command the client ran prints today what the
    // page shows, over the committed file in place of the path the
    // page names.
    let committed = [
        ("/scratch/trace.json", "docs/media/agent-session-trace.json"),
        (
            "/work/shipyard/logs/earlier_session.jsonl",
            "docs/media/earlier_session.jsonl",
        ),
        (
            "logs/earlier_session.jsonl",
            "docs/media/earlier_session.jsonl",
        ),
    ];
    let file_for = |shown: &str| -> String {
        committed
            .iter()
            .find(|(path, _)| *path == shown)
            .map_or(shown, |(_, file)| *file)
            .to_string()
    };
    let mut ran = Vec::new();
    let mut others = Vec::new();
    for call in calls.iter().filter(|call| call.tool == "Bash") {
        let command = text_field(&call.input, "command");
        if call.refused {
            continue;
        }
        if !command.starts_with("westering ") {
            others.push(command);
            continue;
        }
        let words: Vec<String> = command.split(' ').map(file_for).collect();
        assert_eq!(words[0], "westering", "{command}");
        let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
        let output = common::run_cli_at_root(&args);
        assert_eq!(output.code, 0, "{command} {}", output.stderr);
        assert_eq!(
            output.stdout.trim_end_matches('\n'),
            call.result,
            "{command}"
        );
        ran.push(words[1].to_string());
    }
    assert_eq!(ran, ["detect", "detect", "import"]);
    // The two shell commands outside the allowed list that the client
    // ran without asking, as the page says.
    assert_eq!(
        others,
        [
            "ls -la; find . -type f | head -50",
            "wc -c /work/shipyard/logs/earlier_session.jsonl"
        ]
    );
    assert!(page.contains(
        "The client also ran a few shell commands outside that list without asking, a directory listing in session 1 and a byte count in session 2, and refused the others."
    ));
    let detections: Vec<&ShownCall> = calls
        .iter()
        .filter(|call| !call.refused && call.result.starts_with("{\n  \"detections\""))
        .collect();
    assert_eq!(detections.len(), 2);
    assert!(detections[0].result.contains("\"detections\": [],"));
    assert!(
        detections[1]
            .result
            .contains("\"shape\": \"tool_fixation\"")
    );
    assert_eq!(calls.iter().filter(|call| call.refused).count(), 2);

    // Each call of the server's two tools returned the document the
    // matching command prints today over the committed file.
    let mut served = Vec::new();
    for call in calls
        .iter()
        .filter(|call| call.tool.starts_with("mcp__westering__"))
    {
        assert!(!call.refused, "{call:?}");
        let args: Vec<String> = match call.tool.as_str() {
            "mcp__westering__detect" => vec![
                "detect".to_string(),
                "--trace".to_string(),
                file_for(&text_field(&call.input, "path")),
                "--format".to_string(),
                text_field(&call.input, "format"),
            ],
            "mcp__westering__intervene" => vec![
                "intervene".to_string(),
                "--scenario".to_string(),
                text_field(&call.input, "scenario"),
            ],
            other => panic!("the page shows a call of {other}"),
        };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = common::run_cli_at_root(&args);
        assert_eq!(output.code, 0, "{args:?} {}", output.stderr);
        assert_eq!(
            westering::json::parse(&output.stdout).expect("the command prints JSON"),
            westering::json::parse(&call.result).expect("the tool returned JSON"),
            "{args:?}"
        );
        served.push(call.tool.clone());
    }
    assert_eq!(
        served,
        ["mcp__westering__detect", "mcp__westering__intervene"]
    );
    assert!(page.contains(
        "reports the server `westering` as `connected`, with the tools `mcp__westering__detect` and `mcp__westering__intervene`."
    ));

    // The page names the client and changes nothing it does not say.
    assert!(page.contains("Claude Code 2.1.326, with the model claude-opus-5-5,"));
    for marker in [
        "/Users/",
        "/home/",
        "/private/",
        "/tmp/",
        "/var/folders/",
        "/Volumes/",
    ] {
        assert!(!page.contains(marker), "the page names {marker}");
    }
    // A letter followed by a colon and a backslash starts a path on a
    // drive, whatever the letter.
    let drive = |text: &str| {
        text.as_bytes()
            .windows(3)
            .any(|w| w[0].is_ascii_alphabetic() && w[1] == b':' && w[2] == b'\\')
    };
    assert!(!drive(&page), "the page names a path on a drive");
    assert!(drive("at D:\\work") && drive("c:\\x") && !drive("a: b"));
    assert!(page.contains(
        "`\\u2014` for an em dash and `\\u2013` for an en dash, in the result of call 9 in session 1 and in the final answer of session 2."
    ));
    assert_eq!(
        page.matches(
            "a line naming the folder of the skill, `Base directory for this skill: /work/shipyard/.claude/skills/westering`, and the text of SKILL.md below its frontmatter"
        )
        .count(),
        2
    );
    assert!(page.contains(
        "In call 1 the agent searches for the two tools with the client's ToolSearch tool, which loads them so the agent can call them. The allowed tools do not name ToolSearch, and the client ran it without asking."
    ));
    assert_eq!(page.matches("\\u2014").count(), 2);
    assert_eq!(page.matches("\\u2013").count(), 2);
    assert!(
        page.contains("(file state is current in your context \\u2014 no need to Read it back)")
    );

    // The owner column of the one directory listing shows owner, on
    // each of its seven lines, and the page says so.
    let owners: Vec<&str> = page
        .lines()
        .filter(|line| {
            let mut chars = line.chars();
            matches!(chars.next(), Some('d' | 'l' | '-'))
                && chars.take(9).all(|c| "rwxsStT-".contains(c))
                && line.len() > 12
        })
        .map(|line| line.split_whitespace().nth(2).unwrap_or(""))
        .collect();
    assert_eq!(owners, ["owner"; 7]);
    assert!(page.contains(
        "- A long directory listing names the login that owns each file. That column is shown as owner, in the result of call 2 in session 1."
    ));

    // The README line on what was tested names the client and links
    // the page, and the docs index and the handbook list it.
    let readme = read("README.md");
    let tested = readme
        .lines()
        .find(|line| line.starts_with("What was tested. "))
        .expect("the README says what was tested");
    assert!(tested.contains("Claude Code"), "{tested}");
    assert!(tested.contains(
        "](https://github.com/david-engelmann/westering/blob/main/docs/agent-session.md)"
    ));
    assert!(read("docs/README.md").contains("| [An agent uses the skill](agent-session.md) |"));
    assert!(
        read("book/src/SUMMARY.md").contains("\n- [An agent uses the skill](agent-session.md)\n")
    );
    assert_eq!(
        read("book/src/agent-session.md"),
        "{{#include ../../docs/agent-session.md}}\n"
    );

    // Control. The reader keeps each call with its own result, reads
    // a refusal, and takes a longer fence whole.
    let sample = "#### Call 1, Bash\n\n```json\n{\"command\": \"a\"}\n```\n\nThe client refused this call and returned this message.\n\n```text\nno\n```\n\n#### Call 2, Read\n\n```json\n{}\n```\n\nIt returned this.\n\n````text\n```\nx\n````\n";
    assert_eq!(
        shown_calls(sample),
        vec![
            ShownCall {
                tool: "Bash".to_string(),
                input: "{\"command\": \"a\"}".to_string(),
                refused: true,
                result: "no".to_string(),
            },
            ShownCall {
                tool: "Read".to_string(),
                input: "{}".to_string(),
                refused: false,
                result: "```\nx".to_string(),
            },
        ]
    );
}

/// The value of a `key = value` line of the package table of
/// Cargo.toml, as written. A string or an array of strings with no
/// escape in it is written the same in TOML and in JSON.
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

/// The binary first sentence, the shell command alone in its block,
/// and the session form, in this order with only blank lines between.
const PLUGIN_INSTALL: &str = "The plugin carries the skill and the MCP server but not the binary, so install the binary first.\n\n```sh\nclaude plugin install westering --marketplace david-engelmann/westering\n```\n\nInside a session the same step is `/plugin install westering --marketplace david-engelmann/westering`.";

#[test]
fn the_repository_is_a_claude_code_plugin_and_its_marketplace() {
    // LAUNCH-8. REG-1 amends it, so the manifest also gives the
    // handbook as documentationUrl right after the repository, and
    // the derived equality of objects holds the field and its place.
    let plugin = format!(
        r#"{{
  "name": "westering",
  "version": {},
  "description": {},
  "author": {{"name": "david-engelmann", "url": "https://github.com/david-engelmann"}},
  "homepage": {},
  "repository": {},
  "documentationUrl": "https://david-engelmann.github.io/westering/",
  "license": {},
  "keywords": {},
  "icon": "./docs/media/icon.png",
  "mcpServers": {{"westering": {{"command": "westering", "args": ["mcp"]}}}}
}}"#,
        cargo_value("version"),
        cargo_value("description"),
        cargo_value("homepage"),
        cargo_value("repository"),
        cargo_value("license"),
        cargo_value("keywords"),
    );
    assert_eq!(
        manifest(".claude-plugin/plugin.json"),
        westering::json::parse(&plugin).unwrap()
    );
    let marketplace = format!(
        r#"{{
  "name": "westering",
  "owner": {{"name": "david-engelmann", "url": "https://github.com/david-engelmann"}},
  "metadata": {{"description": "The westering plugin, listed from the repository that builds it."}},
  "plugins": [{{"name": "westering", "source": "./", "description": {}}}]
}}"#,
        cargo_value("description"),
    );
    assert_eq!(
        manifest(".claude-plugin/marketplace.json"),
        westering::json::parse(&marketplace).unwrap()
    );
    let icon = std::fs::read(root().join("docs/media/icon.png")).expect("the icon reads");
    assert_eq!(
        png_size(&icon),
        Some((512, 512)),
        "the icon is a 512 pixel square PNG"
    );
    for page in ["README.md", "docs/install.md", "docs/mcp.md"] {
        assert!(
            read(page).contains(PLUGIN_INSTALL),
            "{page} lacks the install sequence"
        );
    }
}

#[test]
fn the_readme_shows_the_recording_under_its_badges() {
    // LAUNCH-4 amended by DOC-8: the centered demo.gif block immediately
    // follows the closing </div> of the hero containing the badges.
    let readme = read("README.md");
    let (hero, after_hero) = readme
        .split_once("</div>")
        .expect("the README has a closing hero </div>");
    assert!(hero.contains("https://hol.org/registry/plugins/david-engelmann%2Fwestering"));
    let first_line_after = after_hero
        .lines()
        .find(|line| !line.trim().is_empty())
        .expect("a block follows the hero");
    assert_eq!(first_line_after.trim(), "<p align=\"center\">");
    let next_block = after_hero
        .trim_start()
        .split("\n\n")
        .next()
        .expect("demo block follows hero");
    assert!(
        next_block.contains(
            "https://raw.githubusercontent.com/david-engelmann/westering/main/docs/media/demo.gif"
        ),
        "{next_block}"
    );
}

#[test]
fn the_package_leaves_the_media_scripts_out() {
    // LAUNCH-3. POL-1 widens the exclusion from scripts/media/** to
    // scripts/**, so this pin holds the wider entry, which still
    // leaves scripts/media out.
    assert!(read("Cargo.toml").contains("\n  \"scripts/**\",\n"));
}

#[test]
fn the_package_carries_no_script() {
    // POL-1. Cargo lists the package files from git in a checkout
    // and by walking the tree in a fresh extraction, which leaves
    // the dot files out and on Windows may print backslashes, so
    // each listed path is read with forward slashes. Either list
    // names src/lib.rs, and neither may name a file under scripts.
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
    let listed = String::from_utf8(output.stdout).unwrap();
    let files: Vec<String> = listed.lines().map(|line| line.replace('\\', "/")).collect();
    assert!(files.iter().any(|file| file == "src/lib.rs"), "{listed}");
    let scripts: Vec<&String> = files
        .iter()
        .filter(|file| file.starts_with("scripts/"))
        .collect();
    assert!(scripts.is_empty(), "{scripts:?}");
    // The wider entry stands in place of the narrower one.
    assert!(!read("Cargo.toml").contains("\"scripts/media/**\""));
}

/// Every file under a directory, at any depth.
fn files_under(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(files_under(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[test]
fn no_test_names_a_nameless_reference_implementation() {
    // LAUNCH-6. The phrase is assembled from pieces so this pin does
    // not itself carry it.
    let phrase = concat!("reference", " implementation");
    let files = files_under(&root().join("tests"));
    assert!(files.iter().any(|path| path.ends_with("cli_surface.rs")));
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes).to_lowercase();
        assert!(!text.contains(phrase), "{} says {phrase}", path.display());
    }
}
