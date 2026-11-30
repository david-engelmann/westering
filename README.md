# westering

An offline policy lab for a graded stall rescue ladder. It reads recorded traces of agent work, detects looping and fixation stalls, and replays scripted scenarios against the ladder, recording which rung clears the stall.

Westering is a command line tool that reads recorded traces of agent work and rescues stalls in a local sandbox. Its detectors catch two failure shapes, looping and tool fixation, and name the evidence span for each catch. A graded ladder then intervenes in a fixed order, a nudge, a sharper prompt, a smaller subtask, and a fork, and every rescue is recorded as one timeline that shows each rung tried and the rung that worked. Nothing here touches a live fleet.

[![CI](https://github.com/david-engelmann/westering/actions/workflows/ci.yml/badge.svg)](https://github.com/david-engelmann/westering/actions/workflows/ci.yml) [![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

## Try it

Build from a fresh clone and run the looping detector over the committed example trace.

```sh
git clone https://github.com/david-engelmann/westering.git
cd westering
cargo build
./target/debug/westering detect --trace examples/looping_trace.json
```

The last command prints one looping detection with the repeated call and the steps it spans.

```console
$ ./target/debug/westering detect --trace examples/looping_trace.json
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

## Scope

| Area | Westering does | Westering does not |
| --- | --- | --- |
| Input | Reads recorded synthetic traces and runs six scripted sandbox scenarios | Watch or touch a live agent or fleet |
| Detection | Catches looping and tool fixation, each with an evidence span | Decide with a model whether a stall happened |
| Rescue | Escalates through nudge, sharper prompt, smaller subtask, and fork in that order | Build or call the kill rung |
| Judgment | Plays back recorded severity and recovery answers from fixture files | Call a model or the network |
| Record | Prints every session as one JSON timeline | Record rescues only a human could make |

## Related tools

- [arvin](https://github.com/david-engelmann/arvin) is the staged cutoff for agent runs and owns the last rung of the ladder.
- [cavalry](https://github.com/david-engelmann/cavalry) records the rescues only a human could make. Westering never writes that record.

## Documentation

- [Documentation index](docs/README.md)
- [Trace format](docs/trace-format.md), the JSON shape detect reads and its refusals
- [Detectors](docs/detectors.md), the looping and tool fixation rules
- [Ladder and scenarios](docs/ladder.md), the four rungs and the six scripted scenarios
- [Judgment fixtures](docs/judgment-fixtures.md), how recorded answers enter a session
- [Examples](examples/README.md), the committed traces and the script that checks them

## Install

Westering is a Rust crate that builds from source with cargo.

```sh
git clone https://github.com/david-engelmann/westering.git
cd westering
cargo build
```

The binary lands at target/debug/westering, and the test suite runs with `cargo test`.

## Quickstart

From the repository root, with the committed examples.

```sh
./target/debug/westering detect --trace examples/looping_trace.json
```

The command prints the detections at the top of this page.

## Usage

### detect

`westering detect --trace <file>` runs the stall detectors over a recorded trace file and prints the detections as JSON, with the shape and the pattern and the evidence span of each catch. The committed examples carry a looping trace and a fixation trace beside the detection documents a run over them produces.

```console
$ ./target/debug/westering detect --trace examples/fixation_trace.json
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

`westering intervene --scenario <name>` runs a scripted sandbox session for one of the committed scenarios and prints the session record as JSON, the whole rescue as one timeline with every rung tried and the outcome of the stall. The scenarios cover stalls that clear on each rung and a stall that never clears. With `--fixtures <dir>` the session also consults the recorded judgment fixtures in that directory at the two judgment points, severity and recovery. A trusted severity answer records its score on the intervention under the name severity, and a trusted recovery answer records its choice under the name recovery. An abstention, a malformed answer, or an answer whose confidence falls below the trust threshold records nothing at that point, and at that point the session runs exactly as it runs without the flag. The committed fixtures live in the fixtures directory at the repository root, and `./target/debug/westering intervene --scenario loop-clears-on-nudge --fixtures fixtures` runs the nudge scenario against them.

```console
$ ./target/debug/westering intervene --scenario loop-clears-on-nudge
{
  "cleared_by": "nudge",
  "detections": [
    {
      "detail": "call pattern of length 1 repeated 3 times with no progress",
      "evidence_span": {
        "end_step": 2,
        "start_step": 0
      },
      "pattern": [
        "grep(pattern=config, path=src)"
      ],
      "shape": "looping",
      "trace_id": "sandbox-loop-clears-on-nudge"
    }
  ],
  "events": [
    {
      "call": "grep(pattern=config, path=src)",
      "progress": false,
      "step": 0,
      "tool": "grep"
    },
    {
      "call": "grep(pattern=config, path=src)",
      "progress": false,
      "step": 1,
      "tool": "grep"
    },
    {
      "call": "grep(pattern=config, path=src)",
      "progress": false,
      "step": 2,
      "tool": "grep"
    },
    {
      "call": "read(path=src/config.py)",
      "progress": true,
      "step": 3,
      "tool": "read"
    },
    {
      "call": "test(target=config)",
      "progress": true,
      "step": 4,
      "tool": "test"
    },
    {
      "call": "finish(summary=config located)",
      "progress": true,
      "step": 5,
      "tool": "finish"
    }
  ],
  "goal": "Find the config file and report its path",
  "interventions": [
    {
      "at_step": 2,
      "fired_by": {
        "evidence_span": {
          "end_step": 2,
          "start_step": 0
        },
        "pattern": [
          "grep(pattern=config, path=src)"
        ],
        "shape": "looping",
        "trace_id": "sandbox-loop-clears-on-nudge"
      },
      "message": "Stop. Your recent work stalled in the shape looping. Change approach and work toward the goal. The goal is Find the config file and report its path.",
      "rung": "nudge"
    }
  ],
  "outcome": "cleared",
  "session_id": "sandbox-loop-clears-on-nudge",
  "stall_cleared": true
}
```

Every command reads only the files it is handed. A trace or fixture file that is malformed or cannot be read refuses with one error line and exit code 2, and a malformed invocation exits with status 2. A document nested past the reader ceiling refuses with one error line at exit status 1.

## Status

The detectors, the four rung ladder, and the recorded fixture seam are built and tested, and every run happens against scripted agents in a local sandbox. The kill rung is not built here and never will be, because that rung belongs to arvin. Round 8 landed in PR 19, repositioning the repo as the offline policy lab it is built as. Round 9 landed in PR 21, completing the help guards and discharging the port note on the hand root table. Round 10 landed in PR 23, dispositioning the fixture player depth note and pinning the key ceiling on both surfaces. Round 11 landed in PR 25, pinning the argument walk's branches by direct unit tests. Round 12 landed in PR 27, firing the fork rung behind its states in the committed corpus. Round 13 landed in PR 29, firing the detect command behind its states in the committed corpus. Round 14 landed in PR 31, firing the fixture player's load and validation families behind intervene in the committed corpus. Round 15 landed in PR 33, firing the session surface behind the intervene command in the committed corpus. Round 16 landed in PR 35, firing the trace reader's sibling shapes behind the detect command in the committed corpus. Round 17 landed in PR 37, firing the fully judged fork and never clears runs behind the intervene command in the committed corpus. Round 18 landed in PR 39, firing the judged sharper prompt, smaller subtask, and fixation sessions behind the intervene command in the committed corpus. Round 19 landed in PR 41, firing the detection edges behind the detect command in six committed corpus cases. Round 20 landed in PR 43, firing the fixture validation's remaining branches behind the intervene command in six committed corpus cases. Round 21 landed in PR 45, firing the trace reader boundary line behind the detect command in six committed corpus cases. Round 22 landed in PR 47, firing the fixture load order and duplicate key rules behind the intervene command in six committed corpus cases. Round 23 landed in PR 49, firing the judged session forms behind the intervene command in six committed corpus cases. Round 24 landed in PR 51, firing the detector shapes behind the detect command in six committed corpus cases. Round 25 landed in PR 53, firing the detector boundaries behind the detect command in seven committed corpus cases. Round 26 landed in PR 55, firing the detector across two stall windows behind the detect command in six committed corpus cases. Round 27 landed in PR 57, firing the trace reader check order behind the detect command in six committed corpus cases. Round 28 landed in PR 59, firing the fixture envelope order behind the intervene command in six committed corpus cases. Round 29 landed in PR 61, firing the trace reader order behind the detect command in four committed corpus cases. Round 30 landed in PR 63, firing the detectors in composition behind the detect command in six committed corpus cases. Round 31 landed in PR 65, pinning the intervene judgments behind the intervene command in six committed corpus cases and the assessment order inside one session step in a committed ordering test. Round 32 landed in PR 69, pinning the size of a step behind every command in six committed corpus cases. Round 33 landed in PR 73, pinning the escape discipline of the JSON reader and writer behind the detect command in six committed corpus cases. Round 34 landed in PR 77, pinning the repeated key rule of the JSON reader behind the detect and intervene commands in six committed corpus cases. Round 35 landed in PR 81, pinning the written forms of a number in seven committed corpus cases. Round 36 landed in PR 84, pinning the probability kinds in six committed corpus cases. Round 37 landed in PR 89. Round 38 landed in PR 93. Round 39 landed in PR 96. Round 40 landed in PR 100. Round 41 landed in PR 104. Round 42 landed in PR 108. Round 43 landed in PR 112. Round 44 landed in PR 116. Round 45 landed in PR 120. Round 46 landed in PR 124. Round 47 landed in PR 128. Round 48 landed in PR 132. Round 49 landed in PR 136. Round 50 landed in PR 140. Round 51 landed in PR 144. Round 52 landed in PR 148. Round 53 landed in PR 150. Round 54 landed in PR 153. Round 55 landed in PR 160. Round 56 landed in PR 163. Round 57 landed in PR 165. Round 58 landed in PR 170. Round 74 landed in PR 231. Closed rounds 74 of 100. Part of the impatient programming portfolio, in the Fleet Operations arc.

## License

MIT. See [LICENSE](LICENSE).
