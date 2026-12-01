#!/bin/sh
# Rerun the detectors over each committed example trace and compare
# the output with the committed detection document beside it.
set -eu
cd "$(dirname "$0")/.."
out=$(mktemp)
trap 'rm -f "$out"' EXIT
for shape in looping fixation; do
  cargo run --quiet -- detect --trace "examples/${shape}_trace.json" > "$out"
  diff -u "examples/${shape}_detections.json" "$out"
  echo "examples/${shape}_trace.json matches examples/${shape}_detections.json"
done
