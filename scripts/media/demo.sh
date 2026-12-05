#!/bin/sh
# The terminal demo that scripts/media/render.sh records into
# docs/media/demo.cast. Each command is printed after a prompt and then
# run against the committed examples, so the cast holds the real output
# of the binary on PATH. Run it from the repository root.
set -eu

pause() {
  sleep "${DEMO_PAUSE:-1}"
}

run() {
  printf '$ %s\n' "$1"
  pause
  sh -c "$1"
  pause
  pause
}

run 'westering detect --trace examples/looping_trace.json'
run 'westering detect --trace examples/fixation_trace.json | grep -E "\"(detail|shape)\""'
run 'westering detect --trace examples/logs/claude_code_session.jsonl --format auto | grep -E "\"(detail|shape)\""'
run 'westering intervene --scenario loop-needs-subtask | grep -E "\"(at_step|rung|cleared_by|outcome)\""'
