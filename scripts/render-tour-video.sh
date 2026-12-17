#!/bin/bash
# Re-renders docs/getting-started.mp4 and .gif from the real Getting Started tour, so the README video can't
# drift from the app. Run it after changing the tour (Models/GettingStarted.swift, Views/GettingStartedView.swift).
#
#   scripts/render-tour-video.sh
#
# TourFilmTests draws every frame of GettingStartedView with its scenes pinned to a moment; ffmpeg joins the steps
# with a short cross-fade. Needs Xcode, xcodegen and ffmpeg (brew install xcodegen ffmpeg). Ad-hoc signing is fine.
set -euo pipefail
cd "$(dirname "$0")/.."

FRAMES="${TMPDIR:-/tmp}/clawban-tour-frames"
OUT="docs/getting-started.mp4"
GIF="docs/getting-started.gif"
FPS=24
FADE=0.3

rm -rf "$FRAMES" && mkdir -p "$FRAMES"
xcodegen generate -q
TEST_RUNNER_CLAWBAN_TOUR_FRAMES_DIR="$FRAMES" xcodebuild -project Clawban.xcodeproj -scheme Clawban test \
  -derivedDataPath build/DerivedData CODE_SIGN_IDENTITY="-" CODE_SIGN_STYLE=Manual DEVELOPMENT_TEAM="" \
  -only-testing:ClawbanTests/TourFilmTests -quiet

# One clip per step, then chain them with a cross-fade.
inputs=(); filter=""; prev="[0:v]"; elapsed=0; n=0
for f in "$FRAMES"/s*.frames; do
  step=$(basename "$f" .frames)
  frames=$(cat "$f")
  len=$(awk -v f="$frames" -v r="$FPS" 'BEGIN { printf "%.4f", f / r }')
  inputs+=(-framerate "$FPS" -i "$FRAMES/${step}_%04d.png")
  if [ "$n" -gt 0 ]; then
    elapsed=$(awk -v e="$elapsed" -v l="$prevlen" -v x="$FADE" 'BEGIN { printf "%.4f", e + l - x }')
    filter+="${prev}[$n:v]xfade=transition=fade:duration=$FADE:offset=$elapsed[v$n];"
    prev="[v$n]"
  fi
  prevlen=$len; n=$((n + 1))
done
filter+="${prev}format=yuv420p[out]"

ffmpeg -y -loglevel error "${inputs[@]}" -filter_complex "$filter" -map "[out]" -r "$FPS" \
  -c:v libx264 -crf 27 -preset slow -movflags +faststart "$OUT"
mkdir -p docs/tour
for s in "$FRAMES"/still_*.png; do cp "$s" "docs/tour/${s##*/still_}"; done
# GitHub strips <video> from a README, so the README plays this looping GIF inline and links the mp4 for controls.
ffmpeg -y -loglevel error -i "$OUT" -vf "fps=15,scale=600:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle" -loop 0 "$GIF"
ls -lh "$OUT" "$GIF" docs/tour
