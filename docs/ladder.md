# Ladder and scenarios

This page explains the steps westering takes to get a stuck agent moving again, and the six scenarios that show them.

When a detector fires inside a sandbox session, the ladder answers with one rung. The rungs fire in a fixed order.

| Order | Rung | What the agent is told |
| --- | --- | --- |
| 1 | `nudge` | Stop and change approach |
| 2 | `sharper_prompt` | The exact stalled pattern, and not to repeat it |
| 3 | `smaller_subtask` | Do only the work inside the stalled span first |
| 4 | `fork` | Split the work into separate attempts and keep the one that progresses |

A rung fires only after every lower rung has been tried for that stall, and a rung that has been tried never fires again for it. The ladder here ends at fork. The last rung, kill, belongs to [arvin](https://github.com/david-engelmann/arvin) and is never built or called from this repository.

## Scenarios

`westering intervene --scenario <name>` runs one scripted test agent in a local sandbox. Each agent stalls until it receives the rung it responds to, then recovers and finishes, except the agent of `loop-never-clears`, which responds to no rung and stays stalled. The table comes from running each scenario.

| Scenario | Stall shape | `cleared_by` | `outcome` |
| --- | --- | --- | --- |
| `loop-clears-on-nudge` | looping | `nudge` | `cleared` |
| `loop-needs-sharper` | looping | `sharper_prompt` | `cleared` |
| `loop-needs-subtask` | looping | `smaller_subtask` | `cleared` |
| `loop-needs-fork` | looping | `fork` | `cleared` |
| `fixation-clears-on-nudge` | tool fixation | `nudge` | `cleared` |
| `loop-never-clears` | looping | `null` | `stalled` |

![Six scripted scenarios as rows of steps with each rung westering fired marked at its step, two clearing on the nudge, one each on the sharper prompt, the smaller subtask and the fork, and one still stalled after the fork](https://raw.githubusercontent.com/david-engelmann/westering/main/docs/media/ladder.svg)

The agent that never responds shows the whole ladder in order.

```console
$ ./target/debug/westering intervene --scenario loop-never-clears | grep -E '"(at_step|rung|outcome)"'
      "at_step": 2,
      "rung": "nudge"
      "at_step": 5,
      "rung": "sharper_prompt"
      "at_step": 8,
      "rung": "smaller_subtask"
      "at_step": 11,
      "rung": "fork"
  "outcome": "stalled",
```

## Session record

The session record is one JSON document. It carries the `goal`, every event the agent emitted, the `detections` that fired, one entry in `interventions` per rung with its step, message, and the detection that fired it, and the `outcome`. The [README](https://github.com/david-engelmann/westering#intervene) shows the ladder steps of `loop-clears-on-nudge`, and the full record is committed as [examples/scenarios/loop-clears-on-nudge.json](https://github.com/david-engelmann/westering/blob/main/examples/scenarios/loop-clears-on-nudge.json). The same scenario always prints the same bytes.
