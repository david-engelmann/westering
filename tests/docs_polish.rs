//! Docs polish slice, the handbook and the pages catch up. DOC-1 to
//! DOC-5.

mod common;

use common::root;

const GITHUB: &str = "https://github.com/david-engelmann/westering/blob/main/";
const RAW: &str = "https://raw.githubusercontent.com/david-engelmann/westering/main/";

/// Every link the README's documentation list held before this slice.
const DOCUMENTATION_LINKS: [&str; 20] = [
    "https://github.com/david-engelmann/westering/blob/main/docs/README.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/install.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/cli.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/mcp.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/import.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/observability.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/bring-your-own-trace.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/trace-format.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/detectors.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/ladder.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/judgment-fixtures.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/performance.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/demo.md",
    "https://github.com/david-engelmann/westering/blob/main/examples/README.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/faq.md",
    "https://github.com/david-engelmann/westering/blob/main/skills/westering/SKILL.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/agent-session.md",
    "https://github.com/david-engelmann/westering/blob/main/docs/contract.md",
    "https://github.com/david-engelmann/westering/blob/main/CONTRIBUTING.md",
    "https://github.com/david-engelmann/westering/blob/main/SECURITY.md",
];

fn read(relative: &str) -> String {
    std::fs::read_to_string(root().join(relative))
        .unwrap_or_else(|error| panic!("{relative} reads, {error}"))
}

/// The text of a page from a heading line to the next heading of the
/// same or a higher level, or the end.
fn section<'a>(page: &'a str, heading: &str) -> &'a str {
    let start = page
        .find(&format!("\n{heading}\n"))
        .unwrap_or_else(|| panic!("the page holds {heading}"))
        + 1;
    let level = heading.split(' ').next().unwrap();
    let rest = &page[start + heading.len()..];
    let end = rest
        .lines()
        .scan(0, |at, line| {
            let here = *at;
            *at += line.len() + 1;
            Some((here, line))
        })
        .find(|(_, line)| {
            let marks = line.split(' ').next().unwrap_or("");
            !marks.is_empty() && marks.chars().all(|c| c == '#') && marks.len() <= level.len()
        })
        .map_or(rest.len(), |(at, _)| at);
    &page[start..start + heading.len() + end]
}

#[test]
fn the_ladder_page_links_the_committed_session_record() {
    // DOC-1.
    let page = read("docs/ladder.md");
    assert!(page.contains(&format!(
        "[examples/scenarios/loop-clears-on-nudge.json]({GITHUB}examples/scenarios/loop-clears-on-nudge.json)"
    )));
    assert!(!page.contains("shows the full record"));
    assert!(page.contains("shows the ladder steps of `loop-clears-on-nudge`"));
}

#[test]
fn the_handbook_introduction_shows_the_figure_and_names_each_input() {
    // DOC-2.
    let page = read("book/src/introduction.md");
    let tail = format!("]({RAW}docs/media/how-it-works.svg)");
    let line = page
        .lines()
        .find(|line| line.starts_with("![") && line.ends_with(&tail))
        .expect("the introduction shows how-it-works.svg");
    let alt = &line[2..line.len() - tail.len()];
    assert!(alt.split_whitespace().count() >= 8, "{alt}");
    for input in [
        "a native trace",
        "an OpenAI or Anthropic tool call log",
        "an OpenTelemetry trace export",
    ] {
        assert!(page.contains(input), "the introduction names {input}");
    }
}

/// The pages the docs workflow checks after the build, in its order.
fn checked_pages(workflow: &str) -> Vec<String> {
    let line = workflow
        .lines()
        .find(|line| line.trim_start().starts_with("for page in "))
        .expect("the docs workflow loops over the pages");
    let list = line
        .trim_start()
        .strip_prefix("for page in ")
        .and_then(|rest| rest.strip_suffix("; do"))
        .expect("the loop reads for page in ...; do");
    list.split_whitespace().map(str::to_string).collect()
}

/// The html page of each Markdown file the summary links, with the
/// index page mdBook writes first.
fn built_pages(summary: &str) -> Vec<String> {
    let mut pages = vec!["index.html".to_string()];
    for part in summary.split("](").skip(1) {
        let target = part.split(')').next().unwrap();
        pages.push(target.replace(".md", ".html"));
    }
    pages
}

#[test]
fn the_docs_workflow_checks_every_page_the_handbook_builds() {
    // DOC-3. REG-6 amends it, so the handbook builds 18 pages, the
    // privacy page among them, and the count follows.
    let mut checked = checked_pages(&read(".github/workflows/docs.yml"));
    let mut built = built_pages(&read("book/src/SUMMARY.md"));
    assert_eq!(built.len(), 18, "{built:?}");
    checked.sort_unstable();
    built.sort_unstable();
    assert_eq!(checked, built);
    // Control. A page added to the summary and not to the loop shows.
    let more = built_pages("[Intro](introduction.md)\n- [New](new.md)\n");
    assert_eq!(more, ["index.html", "introduction.html", "new.html"]);
    assert_eq!(
        checked_pages("      for page in index.html a.html; do\n"),
        ["index.html", "a.html"]
    );
}

#[test]
fn the_pages_that_list_the_inputs_name_the_opentelemetry_reader() {
    // DOC-4.
    let observability = "[observability](observability.md)";
    let byot = read("docs/bring-your-own-trace.md");
    let sources = section(&byot, "## Where traces come from");
    assert!(sources.contains("OpenTelemetry"), "{sources}");
    assert!(sources.contains(observability), "{sources}");
    let faq = read("docs/faq.md");
    let answer = section(&faq, "## Where does the progress flag come from?");
    assert!(answer.contains("OpenTelemetry"), "{answer}");
    assert!(answer.contains(observability), "{answer}");
    assert!(answer.contains("under that rule"), "{answer}");
    assert!(
        answer.contains("status code 2 makes no progress"),
        "{answer}"
    );
    let skill = read("skills/westering/SKILL.md");
    let opening = skill
        .split("\n# westering\n\n")
        .nth(1)
        .and_then(|rest| rest.split("\n\n").next())
        .expect("SKILL.md opens below its title");
    assert!(opening.contains("`--format otel`"), "{opening}");
    // Control. The section reader stops at the next heading of its
    // level and not at a deeper one.
    let page = "# T\n\n## A\n\ntext\n\n### B\n\nmore\n\n## C\n\nlast\n";
    assert_eq!(section(page, "## A"), "## A\n\ntext\n\n### B\n\nmore\n\n");
    assert_eq!(section(page, "## C"), "## C\n\nlast\n");
}

#[test]
fn the_readme_reads_in_short_blocks() {
    // DOC-5.
    let readme = read("README.md");
    // What was tested opens a short paragraph, and the rest is a list.
    let at = readme
        .find("\nWhat was tested. ")
        .expect("the README says what was tested")
        + 1;
    let block = &readme[at..];
    let (opening, rest) = block.split_once("\n\n").unwrap();
    assert!(!opening.contains('\n'), "{opening}");
    assert!(opening.contains("Claude Code"));
    assert!(opening.contains(&format!("]({GITHUB}docs/agent-session.md)")));
    let sentences = |text: &str| text.matches(". ").count() + usize::from(text.ends_with('.'));
    assert!(sentences(opening) <= 3, "{opening}");
    let list: Vec<&str> = rest
        .lines()
        .take_while(|line| line.starts_with("- "))
        .collect();
    assert!(list.len() >= 3, "{rest}");
    // The intervene section opens with at most three sentences, and
    // the judgment fixtures follow in a paragraph of their own.
    let intervene = section(&readme, "### intervene");
    let first = intervene
        .split("\n\n")
        .nth(1)
        .expect("the intervene section opens with a paragraph");
    assert!(sentences(first) <= 3, "{first}");
    assert!(!first.contains("--fixtures"), "{first}");
    assert!(
        intervene
            .split("\n\n")
            .any(|paragraph| paragraph.starts_with("With `--fixtures <dir>`"))
    );
    // The documentation list stands in groups under bold labels and
    // keeps every link it held.
    let documentation = section(&readme, "## Documentation");
    let labels: Vec<&str> = documentation
        .lines()
        .filter(|line| line.starts_with("**") && line.ends_with("**"))
        .collect();
    assert!(labels.len() >= 3, "{labels:?}");
    let paragraphs: Vec<&str> = documentation.split("\n\n").skip(1).collect();
    for paragraph in &paragraphs {
        let is_label = paragraph.starts_with("**") && !paragraph.contains('\n');
        let is_list = paragraph
            .trim_end()
            .lines()
            .all(|line| line.starts_with("- ["));
        assert!(is_label || is_list, "{paragraph}");
    }
    assert!(paragraphs[0].starts_with("**"), "a label opens the list");
    for link in DOCUMENTATION_LINKS {
        assert!(
            documentation.contains(&format!("]({link})")),
            "the list keeps {link}"
        );
    }
    assert!(readme.contains("The binary lands at `target/debug/westering`,"));
    // The handbook lists bring your own trace before the trace format.
    let summary = read("book/src/SUMMARY.md");
    let byot = summary.find("(bring-your-own-trace.md)").unwrap();
    let format = summary.find("(trace-format.md)").unwrap();
    assert!(byot < format);
}

#[test]
fn readme_hero_carries_vector_lockups_badges_and_quick_nav() {
    // DOC-6, DOC-7 and DOC-8.
    let light = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("docs/media/westering-lockup-light.svg"),
    )
    .expect("read light lockup svg");
    let dark = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("docs/media/westering-lockup-dark.svg"),
    )
    .expect("read dark lockup svg");
    for svg in [&light, &dark] {
        assert!(svg.contains("viewBox=\"0 0 "));
        assert!(svg.contains("height=\"64\""));
        assert!(svg.contains("<title>westering</title>"));
        assert!(svg.contains("<path fill="));
        assert_eq!(svg.matches("<line ").count(), 7);
        assert!(
            !svg.contains("<text"),
            "lockup SVG must outline text as paths"
        );
    }
    assert!(light.contains("#b4532a") && light.contains("#151411"));
    assert!(dark.contains("#f08a5d") && dark.contains("#f2eee6"));

    let readme = read("README.md");
    assert!(readme.starts_with("<div align=\"center\">\n"));
    let hero = readme.split("</div>").next().expect("hero block");
    for needle in [
        "<picture>",
        "prefers-color-scheme: dark",
        "westering-lockup-dark.svg",
        "westering-lockup-light.svg",
        "height=\"58\"",
        "https://david-engelmann.github.io/westering/",
        "docs/install.md",
        "docs/observability.md",
        "docs/ladder.md",
        "docs/mcp.md",
        "examples/README.md",
        "hol.org/registry/plugins/david-engelmann%2Fwestering",
    ] {
        assert!(hero.contains(needle), "README hero lacks {needle}");
    }
    assert!(
        hero.contains("·"),
        "README quick-nav uses middle dot separator"
    );
}
