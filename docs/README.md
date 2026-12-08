# westering documentation

These pages show how to use westering, a tool that tells you when an AI agent is stuck.

They explain how westering reads a trace, what its detectors catch, how the rescue ladder escalates, and how recorded judgments enter a scenario. Every command on these pages runs from the repository root after `cargo build`, and every output block was captured from a real run of the binary.

![How westering works, four input formats feeding the looping and tool fixation detectors, detections written as JSON or as OTLP stall spans, and the rescue ladder from nudge to fork](https://raw.githubusercontent.com/david-engelmann/westering/main/docs/media/how-it-works.svg)

| Page | What it covers |
| --- | --- |
| [Install](install.md) | Installing from crates.io, building from source, and the prebuilt archives each release carries |
| [Command line reference](cli.md) | The four subcommands, their flags, the version flag, and the exit codes 0, 1, 2 and 120 |
| [MCP server](mcp.md) | Serving detect and intervene as tools to an MCP client, with a client configuration |
| [Importing agent logs](import.md) | Reading OpenAI and Anthropic tool call logs with detect and import, the formats, and the progress rules |
| [Observability](observability.md) | Reading OpenTelemetry GenAI and OpenInference traces, and writing stalls, traces and sessions back as OTLP spans |
| [Bring your own trace](bring-your-own-trace.md) | Writing a trace by hand and running the detectors over it |
| [Trace format](trace-format.md) | The JSON shape of a recorded trace and the refusals for a malformed one |
| [Detectors](detectors.md) | Stall windows and the rules behind the looping and tool fixation detections |
| [Ladder and scenarios](ladder.md) | The four rungs, their fixed order, and the six scripted sandbox scenarios |
| [Judgment fixtures](judgment-fixtures.md) | The severity and recovery points and how recorded answers are played back |
| [Performance](performance.md) | How detect scales to a million events, the measured numbers, and the bounds behind them |
| [Examples](https://github.com/david-engelmann/westering/blob/main/examples/README.md) | The committed example traces and logs, the six session records, and the script that checks them |
| [Terminal demo](demo.md) | A captured session from a fresh build |
| [FAQ](faq.md) | Common questions about scope, input, and output |
| [Privacy and terms](privacy.md) | What westering does with your data, and the license it ships under |
| [An agent uses the skill](agent-session.md) | Three Claude Code sessions, two that load the Agent Skill and one that calls the MCP server, each tool call and result, and the answer the agent gave |
| [Reading the contract](contract.md) | How CONTRACT.md, the spec, is ordered, and every section in it with the obligations it holds |
