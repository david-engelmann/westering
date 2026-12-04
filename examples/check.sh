#!/bin/sh
# Rerun the detectors over each committed example trace and example
# log and every scripted scenario, and compare the output with the
# committed document beside it.
set -eu
cd "$(dirname "$0")/.."
out=$(mktemp)
trap 'rm -f "$out"' EXIT
for shape in looping fixation bring_your_own; do
  cargo run --quiet --locked -- detect --trace "examples/${shape}_trace.json" > "$out"
  diff -u "examples/${shape}_detections.json" "$out"
  echo "examples/${shape}_trace.json matches examples/${shape}_detections.json"
done
for log in openai_chat.json codex_session.jsonl claude_code_session.jsonl; do
  stem="${log%.*}"
  cargo run --quiet --locked -- detect --trace "examples/logs/${log}" --format auto > "$out"
  diff -u "examples/logs/${stem}_detections.json" "$out"
  echo "examples/logs/${log} matches examples/logs/${stem}_detections.json"
done
for scenario in fixation-clears-on-nudge loop-clears-on-nudge loop-needs-fork \
  loop-needs-sharper loop-needs-subtask loop-never-clears; do
  cargo run --quiet --locked -- intervene --scenario "$scenario" > "$out"
  diff -u "examples/scenarios/${scenario}.json" "$out"
  echo "scenario ${scenario} matches examples/scenarios/${scenario}.json"
done
