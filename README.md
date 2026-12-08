<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/david-engelmann/westering/main/docs/media/westering-lockup-dark.svg">
    <img alt="westering" src="https://raw.githubusercontent.com/david-engelmann/westering/main/docs/media/westering-lockup-light.svg" height="58">
  </picture>
  <p><strong>Finds where an AI agent got stuck in a recorded trace or tool call log, looping on the same calls or fixated on one tool, and replays scripted scenarios offline to test which rescue, from a nudge to a fork, clears a stall.</strong></p>
  <p>
    <a href="https://github.com/david-engelmann/westering/actions/workflows/ci.yml"><img src="https://github.com/david-engelmann/westering/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
    <a href="https://github.com/david-engelmann/westering/blob/main/LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow.svg" alt="License: MIT"></a>
    <a href="https://crates.io/crates/westering"><img src="https://img.shields.io/crates/v/westering.svg" alt="crates.io"></a>
    <a href="https://docs.rs/westering"><img src="https://img.shields.io/docsrs/westering" alt="docs.rs"></a>
    <a href="https://hol.org/registry/plugins/david-engelmann%2Fwestering"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fhol.org%2Fapi%2Fregistry%2Fbadges%2Fplugin%3Fslug%3Ddavid-engelmann%252Fwestering%26metric%3Drelease" alt="HOL Registry"></a>
  </p>
  <p>
    <a href="https://david-engelmann.github.io/westering/">Handbook</a> ·
    <a href="https://github.com/david-engelmann/westering/blob/main/docs/install.md">Install</a> ·
    <a href="https://github.com/david-engelmann/westering/blob/main/docs/observability.md">Observability</a> ·
    <a href="https://github.com/david-engelmann/westering/blob/main/docs/ladder.md">Rescue ladder</a> ·
    <a href="https://github.com/david-engelmann/westering/blob/main/docs/mcp.md">MCP and Claude plugin</a> ·
    <a href="https://github.com/david-engelmann/westering/blob/main/examples/README.md">Examples</a>
  </p>
</div>

<p align="center">
  <img src="https://raw.githubusercontent.com/david-engelmann/westering/main/docs/media/demo.gif" alt="A terminal recording of westering finding a loop in a trace, a tool fixation in a trace and in a Claude Code log, and the ladder clearing a stall at the smaller subtask rung" width="880">
</p>

Hand it a log of the tool calls an agent made, and it reports whether the agent kept repeating the same call or kept calling one tool that found nothing, with the steps where that happened. It also runs six scripted scenarios that test which kind of prompt, from a short nudge up to splitting the work, gets a stuck agent moving again, and one where nothing does. It works offline on the files you give it. It never calls a model and never touches a running agent.

![How westering works, four input formats feeding the looping and tool fixation detectors, detections written as JSON or as OTLP stall spans, and the rescue ladder from nudge to fork](https://raw.githubusercontent.com/david-engelmann/westering/main/docs/media/how-it-works.svg)

## Try it

Install the binary from crates.io, fetch the example trace from the v0.2.1 tag, and run the looping detector over it.

```sh
cargo install westering --locked
curl -fsSL --create-dirs -o examples/looping_trace.json https://raw.githubusercontent.com/david-engelmann/westering/v0.2.1/examples/looping_trace.json
westering detect --trace examples/looping_trace.json
```

The last command prints one looping detection with the repeated call and the steps it spans.

```console
$ westering detect --trace examples/looping_trace.json
{
  "detections": [
    {
      "detail": "call pattern of length 1 repeated 4 times with no progress",
      "evidence_span": {
        "end_step": 4,
        "start_step": 1
      },
      "pattern": [
        "grep(pattern=config, path=src)"
      ],
      "shape": "looping",
      "trace_id": "trace-loop-001"
    }
  ],
  "trace_id": "trace-loop-001"
}
```

Detect reads an agent's tool call log too. The example Claude Code style log shows a fixation, Grep called under new patterns that find nothing while Glob and Read go unused.

```sh
curl -fsSL --create-dirs -o examples/logs/claude_code_session.jsonl https://raw.githubusercontent.com/david-engelmann/westering/v0.2.1/examples/logs/claude_code_session.jsonl
```

```console
$ westering detect --trace examples/logs/claude_code_session.jsonl --format auto
{
  "detections": [
    {
      "detail": "tool Grep made 4 of 4 calls with no progress while Glob, Read went unused",
      "evidence_span": {
        "end_step": 6,
        "start_step": 3
      },
      "pattern": [
        "Grep"
      ],
      "shape": "tool_fixation",
      "trace_id": "claude_code_session"
    }
  ],
  "trace_id": "claude_code_session"
}
```

Detect reads the traces an OpenTelemetry stack records too, under the GenAI or the OpenInference conventions, with `--format otel`. With `--output otlp` it writes each stall back as a span in the agent's own trace, linked to the calls that make it, and import and intervene write a trace or a session as spans the same way. The [observability page](https://github.com/david-engelmann/westering/blob/main/docs/observability.md) shows both directions.

## Scope

| Area | Westering does | Westering does not |
| --- | --- | --- |
| Input | Reads recorded traces, OpenAI and Anthropic tool call logs, and OpenTelemetry trace exports, and runs six scripted sandbox scenarios | Watch or touch a live agent |
| Detection | Catches looping and tool fixation, each with an evidence span | Decide with a model whether a stall happened |
| Rescue | Escalates through nudge, sharper prompt, smaller subtask, and fork in that order | Build or call the kill rung |
| Judgment | Plays back recorded severity and recovery answers from fixture files | Call a model or the network |
| Record | Prints every scenario as one JSON session record, and any answer as OpenTelemetry spans on request | Record rescues only a human could make |

## Related tools

- [arvin](https://github.com/david-engelmann/arvin) is the staged cutoff for agent runs and owns the last rung of the ladder.
- [cavalry](https://github.com/david-engelmann/cavalry) records the rescues only a human could make. Westering never writes that record.

## Documentation

**Start here**

- [Documentation index](https://github.com/david-engelmann/westering/blob/main/docs/README.md)
- [Install](https://github.com/david-engelmann/westering/blob/main/docs/install.md), from crates.io, from a clone, or from a release archive
- [Terminal demo](https://github.com/david-engelmann/westering/blob/main/docs/demo.md), a captured session from a fresh build
- [FAQ](https://github.com/david-engelmann/westering/blob/main/docs/faq.md)

**Run it**

- [Command line reference](https://github.com/david-engelmann/westering/blob/main/docs/cli.md), the four subcommands, the version flag and the exit codes
- [Importing agent logs](https://github.com/david-engelmann/westering/blob/main/docs/import.md), detect and import on OpenAI and Anthropic tool call logs
- [Observability](https://github.com/david-engelmann/westering/blob/main/docs/observability.md), reading OpenTelemetry traces and writing stalls, traces and sessions back as OTLP spans
- [Bring your own trace](https://github.com/david-engelmann/westering/blob/main/docs/bring-your-own-trace.md), writing a trace by hand and running detect on it
- [Trace format](https://github.com/david-engelmann/westering/blob/main/docs/trace-format.md), the JSON shape detect reads and its refusals
- [Examples](https://github.com/david-engelmann/westering/blob/main/examples/README.md), the committed traces and logs, the six session records, and the script that checks them

**How it decides**

- [Detectors](https://github.com/david-engelmann/westering/blob/main/docs/detectors.md), the looping and tool fixation rules
- [Ladder and scenarios](https://github.com/david-engelmann/westering/blob/main/docs/ladder.md), the four rungs and the six scripted scenarios
- [Judgment fixtures](https://github.com/david-engelmann/westering/blob/main/docs/judgment-fixtures.md), how recorded answers enter a scenario
- [Performance](https://github.com/david-engelmann/westering/blob/main/docs/performance.md), how detect scales to a million events and the measured numbers

**With an AI agent**

- [MCP server](https://github.com/david-engelmann/westering/blob/main/docs/mcp.md), detect and intervene as tools for an MCP client
- [Agent Skill](https://github.com/david-engelmann/westering/blob/main/skills/westering/SKILL.md), for running westering from an AI agent
- [An agent uses the skill](https://github.com/david-engelmann/westering/blob/main/docs/agent-session.md), three Claude Code sessions that use the skill and the MCP server, step by step

**The project**

- [Reading the contract](https://github.com/david-engelmann/westering/blob/main/docs/contract.md), how CONTRACT.md, the spec, is ordered
- [Contributing](https://github.com/david-engelmann/westering/blob/main/CONTRIBUTING.md) and [security policy](https://github.com/david-engelmann/westering/blob/main/SECURITY.md)
- [Privacy and terms](https://github.com/david-engelmann/westering/blob/main/docs/privacy.md), what westering does with your data and the license it ships under

## Use with an AI agent

[skills/westering/SKILL.md](https://github.com/david-engelmann/westering/blob/main/skills/westering/SKILL.md) is an Agent Skill, a plain Markdown file with `name` and `description` frontmatter. It teaches an agent to run `westering detect` on its own log or on a trace of its recent tool calls, read the detections, run `westering intervene` on the six scripted scenarios, and reach the same tools through `westering mcp`.

Install the binary from crates.io and copy the skill into the personal skills folder Claude Code reads. Other clients that read Agent Skills take the same file in their own skills directory.

```sh
cargo install westering --locked
mkdir -p ~/.claude/skills/westering
curl -fsSL -o ~/.claude/skills/westering/SKILL.md https://raw.githubusercontent.com/david-engelmann/westering/main/skills/westering/SKILL.md
```

From a clone, `cargo install --path . --locked` installs the binary, as SKILL.md also says, and `mkdir -p ~/.claude/skills && cp -R skills/westering ~/.claude/skills/` copies the skill.

In Claude Code the repository also installs as a plugin that brings the skill and the [MCP server](https://github.com/david-engelmann/westering/blob/main/docs/mcp.md) together. The plugin carries the skill and the MCP server but not the binary, so install the binary first.

```sh
claude plugin install westering --marketplace david-engelmann/westering
```

Inside a session the same step is `/plugin install westering --marketplace david-engelmann/westering`.

In Codex the repository installs as a plugin from its marketplace in two steps.

```sh
codex plugin marketplace add david-engelmann/westering
codex plugin add westering@westering
```

In Cursor the repository installs in two steps. Add its marketplace with the command below, then install the plugin from the Marketplace tab of `/plugin` in a `cursor-agent` session.

```sh
cursor-agent plugin marketplace add https://github.com/david-engelmann/westering.git
```

What was tested. The skill was loaded and used inside Claude Code 2.1.326, and [An agent uses the skill](https://github.com/david-engelmann/westering/blob/main/docs/agent-session.md) shows each session step by step, every westering command and tool call the agent made with what it returned.

- The steps above were run in an empty directory, with the binary installed from crates.io and the skill copied into a temporary home folder instead of a real one, and every command in SKILL.md printed the output the skill shows.
- Before the release, with a build of westering from this repository first on the path, two print mode sessions in a synthetic project used the skill, and a third reached the same tools through `westering mcp`.
- The plugin manifests pass `claude plugin validate --strict` on Claude Code 2.1.326, and a print session given the plugin with `--plugin-dir` reported its server connected with both tools and its skill loaded.
- The Codex install was run with codex-cli 0.153.4 under a scratch Codex home, which listed westering 0.2.0 as enabled with its server run as `westering mcp` and its skill in place.

## Install

Westering is published on [crates.io](https://crates.io/crates/westering), and cargo builds and installs it with Rust 1.88 or newer.

```sh
cargo install westering --locked
```

With cargo-binstall installed, `cargo binstall westering` fetches the release archive for the machine, where a release carries one, instead of building from source.

Prebuilt binaries for Linux, macOS and Windows are attached to each [release](https://github.com/david-engelmann/westering/releases), and the [install page](https://github.com/david-engelmann/westering/blob/main/docs/install.md) gives the script that fetches one and checks its sum.

From a clone, cargo builds it in place.

```sh
git clone https://github.com/david-engelmann/westering.git
cd westering
cargo build
```

The binary lands at `target/debug/westering`, and the test suite runs with `cargo test`.

## Usage

The examples below run from the root of a clone, where the example files live, with `westering` installed as above. A clone built with `cargo build` and not installed runs the same commands as `./target/debug/westering`.

### detect

`westering detect --trace <file>` runs the stall detectors over a recorded trace file and prints the detections as JSON, with the shape and the pattern and the evidence span of each catch. The committed examples carry a looping trace and a fixation trace beside the detection documents a run over them produces.

```console
$ westering detect --trace examples/fixation_trace.json
{
  "detections": [
    {
      "detail": "tool grep made 4 of 4 calls with no progress while read, edit, test, finish went unused",
      "evidence_span": {
        "end_step": 3,
        "start_step": 0
      },
      "pattern": [
        "grep"
      ],
      "shape": "tool_fixation",
      "trace_id": "trace-fixation-001"
    }
  ],
  "trace_id": "trace-fixation-001"
}
```

### intervene

`westering intervene --scenario <name>` runs one of the committed scenarios in a sandbox and prints the session record as JSON, the whole rescue with every rung tried and the outcome of the stall. The scenarios cover stalls that clear on each rung and a stall that never clears.

With `--fixtures <dir>` the scenario also consults the recorded judgment fixtures in that directory at the two judgment points, severity and recovery. A trusted severity answer records its score on the intervention under the name severity, and a trusted recovery answer records its choice under the name recovery. An abstention, a malformed answer, or an answer whose confidence falls below the trust threshold records nothing at that point, and at that point the scenario runs exactly as it runs without the flag. The committed fixtures live in the fixtures directory at the repository root, and `westering intervene --scenario loop-clears-on-nudge --fixtures fixtures` runs the nudge scenario against them.

The ladder steps of the nudge scenario read like this.

```console
$ westering intervene --scenario loop-clears-on-nudge | grep -E '"(at_step|rung|cleared_by|outcome)"'
  "cleared_by": "nudge",
      "at_step": 2,
      "rung": "nudge"
  "outcome": "cleared",
```

The full session record, with every event, the detection that fired the rung and the message it sent, is committed as [examples/scenarios/loop-clears-on-nudge.json](https://github.com/david-engelmann/westering/blob/main/examples/scenarios/loop-clears-on-nudge.json), and the five other session records stand beside it.

![Six scripted scenarios as rows of steps with each rung westering fired marked at its step, two clearing on the nudge, one each on the sharper prompt, the smaller subtask and the fork, and one still stalled after the fork](https://raw.githubusercontent.com/david-engelmann/westering/main/docs/media/ladder.svg)

Every command reads only the files it is handed. A trace or fixture file that is malformed or cannot be read refuses with one error line and exit code 2, and a malformed invocation exits with status 2. A document nested past the reader ceiling refuses with one error line at exit status 1.

## Status

The detectors, the four rung ladder, and the recorded fixture seam are built and tested, and every run happens against scripted scenarios in a local sandbox. Nothing here touches a live agent. The kill rung is not built here and never will be, because that rung belongs to arvin. Changes are listed in [CHANGELOG.md](https://github.com/david-engelmann/westering/blob/main/CHANGELOG.md).

## License

MIT. See [LICENSE](https://github.com/david-engelmann/westering/blob/main/LICENSE).
