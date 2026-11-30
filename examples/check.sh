#!/bin/sh
# Rerun the detectors over each committed example trace and compare
# the output with the committed detection document beside it.
set -eu
cd "$(dirname "$0")/.."
cargo build --quiet
for shape in looping fixation; do
  ./target/debug/westering detect --trace "examples/${shape}_trace.json" > "target/${shape}_detections.json"
  diff -u "examples/${shape}_detections.json" "target/${shape}_detections.json"
  echo "examples/${shape}_trace.json matches examples/${shape}_detections.json"
done
