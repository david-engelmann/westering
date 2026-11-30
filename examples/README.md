# Examples

Two synthetic traces and the detection documents a run over them produces.

| File | What it holds |
| --- | --- |
| `looping_trace.json` | A trace where one `grep` call repeats with no progress |
| `looping_detections.json` | The output of `detect` over the looping trace |
| `fixation_trace.json` | A trace of five varied `grep` calls while the other tools go unused |
| `fixation_detections.json` | The output of `detect` over the fixation trace |
| `check.sh` | Builds the binary, reruns both traces, and diffs each output against its committed document |

Run the check from the repository root.

```console
$ sh examples/check.sh
examples/looping_trace.json matches examples/looping_detections.json
examples/fixation_trace.json matches examples/fixation_detections.json
```

The script exits with a nonzero status and prints the diff if a detection document no longer matches. The test suite pins the same match in `tests/cli_e2e.rs`.
