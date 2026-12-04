# Examples

Synthetic traces, the detection documents a run over them produces, and the session record of every scripted scenario.

| File | What it holds |
| --- | --- |
| `looping_trace.json` | A trace where one `grep` call repeats with no progress |
| `looping_detections.json` | The output of `detect` over the looping trace |
| `fixation_trace.json` | A trace of five varied `grep` calls while the other tools go unused |
| `fixation_detections.json` | The output of `detect` over the fixation trace |
| `bring_your_own_trace.json` | A hand written trace with a two call cycle, used by the [bring your own trace](../docs/bring-your-own-trace.md) walkthrough |
| `bring_your_own_detections.json` | The output of `detect` over that trace |
| `scenarios/<name>.json` | The output of `intervene --scenario <name>` for each of the six scenarios |
| `check.sh` | Builds the binary, reruns every trace and scenario, and diffs each output against its committed document |
| `perf/` | The performance measurement, a Rust example that writes synthetic traces in eight shapes and times a release binary over them, described on the [performance page](../docs/performance.md) |

Run the check from the repository root.

```console
$ sh examples/check.sh
examples/looping_trace.json matches examples/looping_detections.json
examples/fixation_trace.json matches examples/fixation_detections.json
examples/bring_your_own_trace.json matches examples/bring_your_own_detections.json
scenario fixation-clears-on-nudge matches examples/scenarios/fixation-clears-on-nudge.json
scenario loop-clears-on-nudge matches examples/scenarios/loop-clears-on-nudge.json
scenario loop-needs-fork matches examples/scenarios/loop-needs-fork.json
scenario loop-needs-sharper matches examples/scenarios/loop-needs-sharper.json
scenario loop-needs-subtask matches examples/scenarios/loop-needs-subtask.json
scenario loop-never-clears matches examples/scenarios/loop-never-clears.json
```

The script exits with a nonzero status and prints the diff if a committed document no longer matches. The test suite pins the looping and fixation documents in `tests/cli_e2e.rs`.

## The six scenarios

| Scenario | Rungs tried | `cleared_by` | `outcome` |
| --- | --- | --- | --- |
| `fixation-clears-on-nudge` | nudge | `nudge` | `cleared` |
| `loop-clears-on-nudge` | nudge | `nudge` | `cleared` |
| `loop-needs-sharper` | nudge, sharper_prompt | `sharper_prompt` | `cleared` |
| `loop-needs-subtask` | nudge, sharper_prompt, smaller_subtask | `smaller_subtask` | `cleared` |
| `loop-needs-fork` | nudge, sharper_prompt, smaller_subtask, fork | `fork` | `cleared` |
| `loop-never-clears` | nudge, sharper_prompt, smaller_subtask, fork | `null` | `stalled` |

Each row was read from the committed record. For example, the fork scenario.

```console
$ grep -E '"(rung|cleared_by|outcome)"' examples/scenarios/loop-needs-fork.json
  "cleared_by": "fork",
      "rung": "nudge"
      "rung": "sharper_prompt"
      "rung": "smaller_subtask"
      "rung": "fork"
  "outcome": "cleared",
```
