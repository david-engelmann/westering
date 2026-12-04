# Command line reference

Westering has three subcommands. detect and intervene each print one JSON document to standard output and read only the files they are handed, and mcp serves both as tools to an MCP client.

```console
$ ./target/debug/westering --help
An offline policy lab for a graded stall rescue ladder. It reads recorded traces of agent work, detects looping and fixation stalls, and replays scripted scenarios against the ladder, recording which rung clears the stall.

Usage: westering <COMMAND>

Commands:
  detect     Run the stall detectors over a trace file
  intervene  Run a scripted sandbox session
  mcp        Serve the Model Context Protocol over standard input and output

Options:
  -h, --help  Print help
```

## detect

```console
$ ./target/debug/westering detect --help
Run the stall detectors over a trace file

Usage: westering detect --trace <TRACE>

Options:
      --trace <TRACE>  Path to a synthetic trace JSON file
  -h, --help           Print help
```

`detect` reads one trace file, runs the looping and tool fixation detectors over it, and prints the detections. The [trace format](trace-format.md) page describes the input and the [detectors](detectors.md) page describes the rules.

## intervene

```console
$ ./target/debug/westering intervene --help
Run a scripted sandbox session

Usage: westering intervene [OPTIONS] --scenario <SCENARIO>

Options:
      --scenario <SCENARIO>  The scripted scenario to run [possible values: fixation-clears-on-nudge, loop-clears-on-nudge, loop-needs-fork, loop-needs-sharper, loop-needs-subtask, loop-never-clears]
      --fixtures <FIXTURES>  Path to a directory of recorded judgment fixtures
  -h, --help                 Print help
```

`intervene` runs one of the six committed scripted scenarios in a local sandbox and prints the session record. With `--fixtures <dir>` the session also consults recorded judgment answers, as the [judgment fixtures](judgment-fixtures.md) page describes. Any other scenario name is refused.

```console
$ ./target/debug/westering intervene --scenario no-such-scenario; echo "exit $?"
error: invalid value 'no-such-scenario' for '--scenario <SCENARIO>'
  [possible values: fixation-clears-on-nudge, loop-clears-on-nudge, loop-needs-fork, loop-needs-sharper, loop-needs-subtask, loop-never-clears]

For more information, try '--help'.
exit 2
```

## mcp

```console
$ ./target/debug/westering mcp --help
Serve the Model Context Protocol over standard input and output

Usage: westering mcp

Options:
  -h, --help  Print help
```

`mcp` serves detect and intervene as tools over the Model Context Protocol on standard input and output until its input ends, and then exits 0. The [MCP server](mcp.md) page describes the tools, the protocol versions, and a client configuration.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | The command ran and printed its document, or help was printed |
| 1 | An internal failure outside the tool's own refusals, such as a document nested past the reader ceiling, or a write failure on a large output |
| 2 | A refusal, a malformed or unreadable trace or fixture file, an unknown scenario, or a malformed invocation |
| 120 | Standard output could not take a small output, discovered when the output buffer is flushed at exit |

Each code below was captured from a real run.

```console
$ ./target/debug/westering detect --trace examples/looping_trace.json > /dev/null; echo "exit $?"
exit 0
```

```console
$ ./target/debug/westering detect --trace target/missing_trace.json; echo "exit $?"
error: trace file cannot be read, target/missing_trace.json
exit 2
```

```console
$ python3 -c "print('[' * 10000 + ']' * 10000)" > target/deep_trace.json && ./target/debug/westering detect --trace target/deep_trace.json; echo "exit $?"
error: trace file is nested too deeply, target/deep_trace.json
exit 1
```

Exit code 120 needs a standard output that refuses writes. A pipe whose reader has already closed is one.

```console
$ python3 -c "import os, subprocess; r, w = os.pipe(); os.close(r); print('exit', subprocess.run(['./target/debug/westering', 'detect', '--trace', 'examples/looping_trace.json'], stdout=w).returncode)"
error: stdout: Broken pipe (os error 32)
exit 120
```

A refusal of a trace or fixture file prints exactly one line that starts with `error: ` on standard error, and prints nothing to standard output. A malformed invocation, such as an unknown scenario name or a flag with no value, is refused by the argument parser, which prints its error line and then a usage hint, as the unknown scenario example above shows, also at exit status 2.
