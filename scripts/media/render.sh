#!/bin/sh
# Render the social preview cards, the plugin icon, the figures of the
# README and the docs, and the terminal demo under docs/media, and copy
# the dark card to assets for the Codex manifest.
# Needs python3, Google Chrome or Chromium for the PNGs (set CHROME to
# its binary), and asciinema 3 and agg for the demo. Run it from any
# directory. It builds the binary first, so the demo shows the output
# of this tree.
set -eu
cd "$(dirname "$0")/../.."
cargo build --locked --quiet
mkdir -p docs/media
python3 scripts/media/social_card.py docs/media
python3 scripts/media/diagrams.py
chrome="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
for theme in light dark; do
  "$chrome" --headless=new --disable-gpu --hide-scrollbars \
    --force-device-scale-factor=1 --window-size=1280,640 \
    --screenshot="docs/media/social-card-${theme}.png" \
    "file://$(pwd)/docs/media/social-card-${theme}.svg" >/dev/null 2>&1
done
# The Codex manifest names this card as its screenshot, under assets.
mkdir -p assets
cp docs/media/social-card-dark.png assets/social-card.png
"$chrome" --headless=new --disable-gpu --hide-scrollbars \
  --force-device-scale-factor=1 --window-size=512,512 \
  --screenshot=docs/media/icon.png "file://$(pwd)/docs/media/icon.svg" >/dev/null 2>&1
PATH="$(pwd)/target/debug:$PATH" SHELL=/bin/sh \
  asciinema rec --headless --window-size 100x30 --overwrite --quiet \
  --command "sh scripts/media/demo.sh" docs/media/demo.cast
agg --theme asciinema --font-size 16 --idle-time-limit 2 \
  --last-frame-duration 4 docs/media/demo.cast docs/media/demo.gif
