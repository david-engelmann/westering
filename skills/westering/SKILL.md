---
name: westering
description: Check your own log, or a recorded trace of your tool calls, for looping or tool fixation stalls with the westering command line tool, and run its six scripted rescue scenarios to see which ladder rung clears a stall. Use when you suspect you are repeating the same calls without progress, or when asked to analyse an agent trace for stalls.
---

# westering

westering is an offline command line tool. `westering detect` reads a JSON trace of tool calls, an OpenAI or Anthropic tool call log, or with `--format otel` an OpenTelemetry trace export, and reports looping and tool fixation stalls. `westering import` prints the trace a log reads as. `westering intervene` runs one of six scripted sandbox scenarios through a graded rescue ladder (nudge, sharper prompt, smaller subtask, fork). It reads only the files you hand it, makes no network calls, and calls no model.

## Requirements

The `westering` binary must be on PATH. Check with this command, which exits 0 and prints the help.

```sh
westering --help
```

If it is missing, install it from crates.io with `cargo install westering --locked` (Rust 1.88 or newer), or build it from a clone of https://github.com/david-engelmann/westering with `cargo install --path . --locked`. westering builds on Linux, macOS, and Windows.

## Check your own log for a stall

If your work is already written as a tool call log, a Claude Code log, a Codex log, or saved OpenAI or Anthropic API messages, run detect on the file and let it pick the format.

```sh
westering detect --trace session.jsonl --format auto
```

A log records no progress flag, so westering derives one from the recorded results. Under both rules a call whose result is marked as an error, or that has no result in the log, makes no progress. Otherwise, under the default rule, `--progress tool-result`, a call makes progress when its result differs from every earlier result of the same tool, and under `--progress call-result` it makes progress unless an earlier call with the same call text returned the same result. To see the trace westering built from the log, with the call text and the progress flag of each step, run import.

```sh
westering import --trace session.jsonl
```

The output of detect reads as step 3 below describes.

## Check an OpenTelemetry trace for a stall

If your tool calls are recorded as OpenTelemetry spans, under the GenAI conventions or the OpenInference ones, export the trace as OTLP JSON and run detect on the file.

```sh
westering detect --trace export.json --format otel
```

One file holds one trace. With `--output otlp` detect prints each stall as a span in that trace, linked to the tool spans that make it, ready to post to the collector at `/v1/traces`.

## Check your own trace for a stall

1. Write your recent tool calls to a JSON file, one event per call in step order. Every field below is required.

```json
{
  "trace_id": "my-session-001",
  "goal": "Make the failing unit test pass",
  "tools_available": ["read", "edit", "test", "finish"],
  "events": [
    {"step": 0, "tool": "read", "call": "read(path=src/parse.rs)", "progress": true},
    {"step": 1, "tool": "test", "call": "test(name=parse_empty)", "progress": false},
    {"step": 2, "tool": "edit", "call": "edit(path=src/parse.rs, line=40)", "progress": false},
    {"step": 3, "tool": "test", "call": "test(name=parse_empty)", "progress": false},
    {"step": 4, "tool": "edit", "call": "edit(path=src/parse.rs, line=40)", "progress": false},
    {"step": 5, "tool": "test", "call": "test(name=parse_empty)", "progress": false},
    {"step": 6, "tool": "edit", "call": "edit(path=src/parse.rs, line=40)", "progress": false},
    {"step": 7, "tool": "test", "call": "test(name=parse_empty)", "progress": false}
  ]
}
```

   - `trace_id` is a non empty string, `goal` a string, `tools_available` a list of strings.
   - `step` is an integer and must strictly increase.
   - `call` is the call as exact text. The looping detector compares it character for character, so write the same call the same way each time.
   - `progress` is a boolean you decide. Set it to `true` only when the call moved the goal forward. westering does not infer it.

2. Run the detectors.

```sh
westering detect --trace my_trace.json
```

3. Read the output. It is one JSON document with a `detections` list.

   - An empty `detections` list means no stall was found.
   - `shape` is `looping` (the same call, or a short cycle of calls, repeating without progress) or `tool_fixation` (one tool called over and over with varying calls while the other available tools go unused).
   - `pattern` is the repeated call or cycle for looping, or the fixated tool name for tool fixation.
   - `evidence_span` gives `start_step` and `end_step`, the steps that show the stall.
   - `detail` states the evidence in words, for example `call pattern of length 2 repeated 3 times with no progress`.

   For the trace above, the output is this.

```json
{
  "detections": [
    {
      "detail": "call pattern of length 2 repeated 3 times with no progress",
      "evidence_span": {
        "end_step": 6,
        "start_step": 1
      },
      "pattern": [
        "test(name=parse_empty)",
        "edit(path=src/parse.rs, line=40)"
      ],
      "shape": "looping",
      "trace_id": "my-session-001"
    }
  ],
  "trace_id": "my-session-001"
}
```

4. Act on a detection. Stop repeating the pattern. westering's own ladder escalates in this order, which is a reasonable order to follow yourself. First change approach (nudge). Then name the exact repeated pattern and avoid it (sharper prompt). Then do only the work inside the stalled span (smaller subtask). Then try separate approaches and keep the one that progresses (fork).

## Run the scripted scenarios

`intervene` runs a scripted scenario with its own test agent, not you. It shows how the ladder answers each kind of stall. The six scenario names are `fixation-clears-on-nudge`, `loop-clears-on-nudge`, `loop-needs-sharper`, `loop-needs-subtask`, `loop-needs-fork`, and `loop-never-clears`. Any other name is refused.

```sh
westering intervene --scenario loop-needs-subtask
```

The output is one JSON session record. Read `interventions` for each rung tried, in order, with its `at_step` and `rung`, `cleared_by` for the rung that cleared the stall (`null` if none did), and `outcome` (`cleared` or `stalled`). To see only the ladder steps, filter the record.

```sh
westering intervene --scenario loop-needs-subtask | grep -E '"(at_step|rung|cleared_by|outcome)"'
```

## Use the MCP server

`westering mcp` serves detect and intervene as tools over the Model Context Protocol on standard input and output. With the server configured in your client, call the `detect` tool with `path` and `format` set to `auto` to check a log, or with `trace` holding a trace inline.

## Exit codes

- 0 means the document was printed.
- 2 means a refusal, such as an unreadable or malformed trace or log, an unknown scenario, or a bad flag. The first line on standard error starts with `error: ` and names the problem, for example `error: event progress is not a boolean`. Fix the named field and run again.
- 1 means an internal failure, such as a document nested too deeply.
- 120 means standard output could not be written.
