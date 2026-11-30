# westering documentation

These pages explain how westering reads a trace, what its detectors catch, how the rescue ladder escalates, and how recorded judgments enter a session. Every command on these pages runs from the repository root after `cargo build`, and every output block was captured from a real run of the binary.

| Page | What it covers |
| --- | --- |
| [Trace format](trace-format.md) | The JSON shape of a recorded trace and the refusals for a malformed one |
| [Detectors](detectors.md) | Stall windows and the rules behind the looping and tool fixation detections |
| [Ladder and scenarios](ladder.md) | The four rungs, their fixed order, and the six scripted sandbox scenarios |
| [Judgment fixtures](judgment-fixtures.md) | The severity and recovery points and how recorded answers are played back |
| [Examples](../examples/README.md) | The committed example traces and the script that checks them |
