# Changelog

All notable changes to westering are listed here. The format follows Keep a Changelog, and the crate follows semantic versioning.

## Unreleased

## 0.2.1 - 2026-12-08

### Added

- The repository is a Cursor plugin as well. `.cursor-plugin/plugin.json` and `.cursor-plugin/marketplace.json` provide the metadata, skill, and MCP server links for the Cursor Marketplace, and `docs/install.md` and `README.md` document adding the marketplace and installing from `/plugin`.
- CI runs the pinned HOL AI plugin scanner on every push and pull request and fails below score 100 or on medium findings.
- The repository is a Codex plugin as well. `.codex-plugin/plugin.json` carries the skill, the MCP server and the interface links and assets that Codex and the HOL registry read, and the install page and the README give `codex plugin marketplace add david-engelmann/westering` and `codex plugin add westering@westering`.
- The handbook has a Privacy and terms page. westering collects no data, opens no network connection and writes only to standard output and standard error, and it ships under the MIT License. Tests hold the source to the page.
- The README carries a HOL Registry badge that shows the live release and scan status of the plugin and links to its listing, and the plugin manifest names the handbook as its documentation link.

### Changed

- The version is 0.2.1. The release carries the installer hardening, CI and release workflow hygiene, the centered README hero and lockups, the HOL Registry badge, the Codex and Cursor plugin manifests, the privacy and terms page, and the HOL CI scanner job, with no breaking library changes.
- Updated `SECURITY.md` to document OpenTelemetry trace id disclosure, inner fixture response field disclosures, and the 512 MiB stack warning on `import::load_log`, `import::import_log`, `import::sniff_file`, `import::load_auto`, and `otel::load_otel`.
- Updated `CONTRIBUTING.md` to list `python3 scripts/check_console_blocks.py` and `cargo package --locked` in the local gate commands.
- Hardened CI, release, and documentation workflows to run packaged crate documentation tests, run Clippy on macOS and Windows, schedule weekly advisory checks, check release archive lists and Windows PE imports on publish, accept hyphenated prerelease tags, preserve existing release notes on reruns, and pin all workflow actions across workflows.
- Upgraded the README opening to a centered hero with light and dark vector wordmark lockups, five centered badges including the HOL Registry badge, a quick-navigation bar, and a centered terminal recording.

### Fixed

- Hardened `install.sh` to enforce HTTPS and TLS 1.2 in the `wget` fallback, print diagnostic errors on metadata and checksum download failures, reject `.`, `..` and leading dashes in tag and target tokens, parse the first `"tag_name"` on single-line JSON, support `--flag=value` forms, strip trailing slashes on the install destination, pass `--` before directory operands, guard `$PATH` under `set -u`, and give Windows installation guidance under MSYS, MINGW and Cygwin.

## 0.2.0 - 2026-12-06

### Added

- `--format otel` reads an OpenTelemetry trace export in OTLP JSON, one request or JSON Lines of them, and finds the tool calls under the OpenTelemetry GenAI conventions or the OpenInference ones, with the goal and the declared tools of the trace. `auto` names it when no other reader finds a tool call, and the MCP detect tool takes it.
- `import::load_auto` reads a path once, sniffs its format from its parsed documents, and loads a native trace, a tool call log or an OpenTelemetry export without reopening the path, so `--format auto` and `westering import` work on FIFOs and other streams that cannot rewind.
- `--output otlp` on detect, import and intervene prints the answer as an OTLP JSON export request. A stall becomes a span with an error status in the input's own trace, linked to the tool spans that make it, a trace becomes a root span with one span per call, and a session adds its stalls and rescues, ready to post to a collector at `/v1/traces`. The otel format reads a trace westering wrote back as the trace it came from.
- The `otel` module of the library holds the reader and the three request writers, and examples/otel holds synthetic GenAI and OpenInference exports of one run with the detections and the stall requests detect prints for them. The observability page shows both directions.
- The README and the docs show five figures drawn by scripts/media/diagrams.py from the committed examples and the performance table, how westering works, what the two detectors catch, an OpenTelemetry trace with the stall span detect writes into it, which rung clears each scenario, and detect time against trace size before and after the performance slice. Each is a self contained SVG with a light and a dark palette, and CI fails when one differs from the data it draws.
- CODE_OF_CONDUCT.md adopts the Contributor Covenant 2.1 and says how to report a concern through GitHub, and CONTRIBUTING.md links to it.
- westering 0.1.0 is published on crates.io. The README and the install page give `cargo install westering --locked` and `cargo binstall westering`, and the README carries crates.io and docs.rs badges.

### Changed

- The version is 0.2.0. The observability slice marks `import::Format` non exhaustive and gives it a variant, which breaks an exhaustive match in a library user's code, so the minor version moves, and every text that names the version follows Cargo.toml under a test.
- `import::Format` gains `Otel` and is marked non exhaustive, so a library match on it needs a wildcard arm, and a later format is no break.
- Every page of the docs and the handbook opens with a sentence in plain words that says what the page is for, and the README, the docs index, the FAQ and the handbook intro use one name for each thing. A trace is the native JSON file, a log is the tool call log an agent wrote, a session record is the JSON that intervene prints, and a scenario is one of the six scripted sandbox runs.
- The Agent Skill, the judgment fixtures page, the importing agent logs page and the examples index use the same names, so a file an agent wrote is a log, a run of one scripted sandbox scenario is a scenario, and the JSON it prints is a session record.
- The security policy covers the MCP server, which reads the files and directories its tool calls name, and says what a result and a refusal can show of them.
- The release workflow refuses a tag pushed while the Unreleased section of the changelog holds an entry, a dry run warns of one, and CONTRIBUTING.md adds publishing the crate from the tag to the order of a release.
- The Agent Skill tells an agent to install a missing binary from crates.io.
- The README opens with a summary in plain words. Its Try it section installs the published crate and fetches the example trace, its agent section installs the binary and the skill the way the Agent Skill does, and the full scenario record it printed now stands as a link to the committed example it matched.
- The roadmap describes the released 0.1.0 and the open directions the repository names, and no longer speaks of build stages.
- The description that crates.io, the crate docs, `westering --help`, the plugin manifest, the marketplace entry and the social cards show says in plain words what westering does and that the scenarios test which rescue clears a stall, since in one of them none does, and the README no longer restates it. The keywords are agents, llm, mcp, claude-code and stall-detection.
- The Agent Skill's description is two sentences again, what the skill does and then when to use it. The bug report template, the contributing guide, the roadmap, the bring your own trace page and the docs of the import module call a file an agent wrote a log.
- The handbook introduction shows how westering works and names the three inputs detect reads, the docs workflow checks every page the handbook builds, the ladder page links the committed session record, the bring your own trace page, the FAQ and the Agent Skill name the OpenTelemetry reader, and the README splits its long blocks and groups its documentation list.

### Removed

- The crate package no longer carries scripts/check_console_blocks.py, the checker that reruns the console blocks of the README and the docs pages, which cannot run from the package.
- The crate package no longer carries .gitignore, .gitattributes or the plugin and marketplace manifests under .claude-plugin, so a package built from a git checkout lists the same files as one built from a fresh extraction, but for the commit record Cargo writes itself.

### Fixed

- A token that begins with two dashes and an equals sign, such as `--=x`, is refused at status 2 where the command line reaches it, at the root and after every subcommand, so a help or version token behind it no longer fires, as the argparse the command line follows refuses it.
- Closed standard error no longer panics when writing refusals or clap displays, preserving exit status 1 on an internal failure such as the MCP server and status 120 on output flush failures, and a worker thread panic exits with status 1 instead of 2.
- Judgment evaluation checks request depth before cloning, unknown judgment points are refused before reading abstention or kind, confidences above 1.0 are no longer trusted, an existing unreadable fixtures directory is refused, the MCP server releases line buffers past 64 KiB between calls, and the capability hygiene check scans recursively across character quotes, byte quotes, raw strings and nested block comments.
- OpenAI Responses JSONL records carrying array `output` or `input` stay unwrapped, Anthropic tool declarations read plain string tool names, OpenTelemetry imports fall back past empty null attributes and blank goal texts, `otel::detect_request` checks `spans` length before joining, and integer-float equality, duplicate-key object equality, object construction and OpenTelemetry and importer deduplication avoid quadratic work.

## 0.1.0 - 2026-12-05

### Changed

- The install page, the security policy and the README speak of the published release, and the install page gives the two steps that fetch install.sh and run it.
- The release workflow refuses a tag pushed on a UTC day other than the one the changelog heading of its version names, and CONTRIBUTING.md gives the order of a release.
- README rebuilt around one first screen, the mechanism, a run with real captured output, the scope table, the sibling tools, and the docs index. The status section no longer carries a round ledger.
- AGENTS.md now carries plain contributor guidance.
- CI runs once per pull request push instead of twice, and runs on main are never cancelled.
- Links in the docs pages that leave docs/ are absolute, so they resolve in the handbook.
- The console block check reads tilde fences and refuses to run when Cargo builds outside target, and the docs link check reads reference definitions, root relative links and nested pages.
- The trace format page documents negative steps and the depth refusal, SECURITY.md says which readers run on the sized stack, and the FAQ describes the capability test as the marker scan it is.
- Source comments describe what the code does, without reference to an earlier implementation.
- The command line corpus in tests/cli_corpus.json drops the final files map from every case whose final files equal the setup files overlaid by its seeds, which takes the file from 47.9 MB to 2.4 MB with no case changed, and its harness runs the cases on several threads and names every failing case with the fields that differed.
- Library API settled before the first release, so no released version breaks. The renames and removals below would be breaking changes after a release, and the additions would not.
  - `detect` takes the trace alone and returns the detections the detect command prints. The form with a from step is now `detect_from`.
  - The JSON layer is the `json` module, with `Value`, `ParseError`, `parse`, `to_compact_string`, and `to_pretty_string`. The `pyjson` module is hidden from the documentation and is internal to the test suite and the binary, with no stability promise.
  - `py_repr_str`, `py_str`, `py_path_display`, `parse_with_depth`, and `MAX_DEPTH` in pyjson, `severity_request` and `recovery_request` in judgment, `MAX_STEPS` in sandbox, and the six detector threshold constants in detect are no longer public.
  - The crate root also re-exports `detect_from`, `LoadTraceError`, `RunSessionError`, `FixtureLoadError`, and `JudgmentSource`.
- `Value::set` returns whether it set the entry, and a value that is not an object is left unchanged where it panicked before. Integer text that is not digits after an optional minus sign now equals no float under the internal value equality, where it could overflow before.
- The eight workflow actions that ran on Node 20, directly or inside a composite action, move to releases that run on Node 24. Every action is pinned to a commit with its version beside it. Dependabot sends each ecosystem's version updates as one pull request and its security updates as another. A rerun of the publish job now replaces generated release notes, hand edits included, where it used to add a second set.
- The looping search gathers a stall window's calls once and the fixation search finds each candidate end by a binary search, so `detect` runs in O(n log n) time for a fixed list of available tools where two trace shapes made it quadratic before, and its output is byte identical.
- Every link in the README is an absolute address, so it resolves on GitHub, crates.io and docs.rs, and the README shows the terminal recording under its badges and links the performance, demo, agent session and contract guide pages.
- The terminal demo also runs detect over the Claude Code example log.

### Added

- A manual dispatch of the release workflow runs a dry run job that downloads every archive the way the publish job does, with the download's digest check, writes SHA256SUMS, checks that it lists the five archives, and checks that `sha256sum -c` reads it.
- Windows support. The crate builds and its suite passes on Windows, CI runs the suite there, and the release workflow builds a Windows zip, which a dry run of that workflow has built and checked. A path that is not valid Unicode shows with one escape per stray byte on Unix, as before, and one escape per unpaired surrogate on Windows. Usage lines name the binary westering on every platform, including a Windows build or a renamed copy. The Windows release binary links the C runtime statically, so it needs no Visual C++ redistributable, and the release workflow refuses a binary that imports a C runtime DLL.
- Agent logs. `westering detect` takes `--format` with the values `trace`, `openai`, `anthropic` and `auto`, and `--progress` with `tool-result` and `call-result`, so it reads OpenAI Chat Completions and Responses logs, Codex session files, Anthropic Messages logs and Claude Code transcripts as well as the native trace. With no `--format` it reads the native trace exactly as before, and `auto` names a log format only when that format's reader finds a tool call in the file. A log records no progress, so the importer derives it from the recorded results under the named rule. The `import` module of the library holds the importer.
- `westering import`, which prints the native trace a trace file or a tool call log reads as, with `--format` defaulting to `auto`. Detect reads the printed trace back to the same detections.
- `westering --version` and `-V`, which print the package version.
- Three synthetic example logs under examples/logs, a Chat Completions request, a Codex style session and a Claude Code style transcript, each with the detections it gives, checked by examples/check.sh and described in docs/import.md.
- `westering mcp`, a Model Context Protocol server on standard input and output that serves detect and intervene as tools. It answers clients that open with `initialize` and clients that name the 2026-07-28 revision on each request, returns each command's document as structured content and as the text the command prints, and returns each refusal as a tool result. Its detect tool reads through the reader the detect command uses, so its refusal texts are the command's own. A legacy client that asks for 2025-11-25 or 2025-06-18 gets that version back, and any other request, 2025-03-26 among them, gets 2025-11-25, since 2025-03-26 requires batches the server does not take. docs/mcp.md shows a captured conversation and a client configuration.
- An Agent Skill at skills/westering/SKILL.md and a README section on using westering from an AI agent.
- docs/agent-session.md, three Claude Code sessions, two that load the Agent Skill and one that reaches the tools through `westering mcp`, rendered step by step from the client's own output, with the trace the agent wrote and the log it read committed under docs/media and a test that reruns each westering command the page shows.
- docs/contract.md, a guide to reading CONTRACT.md with a table of every section and the obligations it holds, which a test derives from the contract.
- The homepage field names the handbook, and docs/media holds social preview cards in light and dark and a terminal recording, rendered by scripts/media/render.sh.
- The repository is a Claude Code plugin and the marketplace that lists it, so `claude plugin install westering --marketplace david-engelmann/westering` adds the Agent Skill and the MCP server in one step once the binary is installed. A test holds both manifests to the name, version, description and links of Cargo.toml.
- Documentation pages under docs/, install, command line reference with exit codes, bring your own trace, terminal demo, and FAQ, plus an mdBook handbook under book/ built from the same pages.
- Session records for all six scripted scenarios under examples/scenarios/, checked by examples/check.sh.
- Crate level documentation with a runnable example.
- A doc comment on every public item, enforced by the missing_docs lint, and crate doc tests that load a trace, detect, run a session, and print JSON.
- The package carries examples/looping_trace.json, the one example trace a crate doc test opens, so `cargo test --doc` passes in the published crate. Every other example stays out of the package.
- Tests that pin the public surface and use it alone, tests/public_api.rs and tests/api_surface.rs.
- The compact printer's doc names every escape it writes, and `load_trace`, `load_fixture_file`, and `FixturePlayer::new` state the thread stack a deeply nested document needs. The panic fuzz pass also runs the ladder with histories drawn from the scenario records.
- The panic lints `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, `clippy::indexing_slicing`, and `clippy::unreachable` at the library and binary crate roots, with every site rewritten to a checked form or kept under a narrow allow naming its invariant, and tests/panic_surface.rs, a seeded fuzz pass of 20000 inputs over the reader, the trace builder, the detectors, and the trace loader, and runs of the binary over mutated trace files and fixture directories.
- Package metadata for crates.io and cargo binstall, with the test corpus and contract kept out of the package.
- CONTRIBUTING.md, SECURITY.md, and issue and pull request templates.
- Release plumbing drafts, install.sh, a release workflow for macOS and Linux archives with SHA256SUMS and build provenance, a handbook workflow, dependabot, and cargo-deny configuration.
- CI runs with --locked and adds a docs build, the examples check, a package check, a minimum Rust version job, a macOS test job, and cargo-deny.
- scripts/check_console_blocks.py reruns every console block in the README, the docs, and the examples page, and CI runs it on every pull request.
- Tests for install.sh that run it against stand ins for curl and uname, covering archive selection, the version sources, the curl flags, checksum refusal, the runtime probe and the install directory. install.sh now works without HOME when --to is given, and refuses with one line when neither is set.
- Release archives for Linux are static musl builds that run on any distribution. A release tag must match the Cargo.toml version, and a tag with a prerelease suffix publishes a prerelease.
- A performance measurement at examples/perf that writes synthetic traces in eight shapes and times a release binary over them, and a performance page with the numbers from a thousand to a million events and the bounds behind them. Unit tests pin the work the detector does on the two adversarial shapes exactly, and the new detector is checked against the old one on all eight shapes.
