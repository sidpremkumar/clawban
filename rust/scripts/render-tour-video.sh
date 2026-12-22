#!/bin/bash
# Films the Getting Started tour from the app's own view: the README's video and GIF, and a still per scene. Run it after
# changing the tour, look at the result, and commit it.
#
#   scripts/render-tour-video.sh             films into docs/: getting-started.mp4, getting-started.gif and tour/
#   scripts/render-tour-video.sh FOLDER      films into FOLDER instead
#   scripts/render-tour-video.sh --plan      only says how many frames each step gets
#
# The app draws the frames by itself, on a clock that only counts frames, with the demo's boards and no window. Needs
# ffmpeg (brew install ffmpeg). CLAWBAN_BIN films a build that is already there.
set -euo pipefail

FPS=24
FADE=0.3
# Seconds per step: one loop of its picture, and at least 4 so there is time to read. `tour::tests` holds these to the view.
SECONDS_EACH=(5.5 5 9 7 10 4 4 4 4 4)
STILLS=(welcome board captain minion mission)

frames_of() { awk -v s="$1" -v r="$FPS" 'BEGIN { printf "%d", s * r }'; }

if [ "${1:-}" = "--plan" ]; then
  for step in "${!SECONDS_EACH[@]}"; do echo "tour/film-$step $(frames_of "${SECONDS_EACH[$step]}")"; done
  for still in "${STILLS[@]}"; do echo "tour/$still still"; done
  exit 0
fi

command -v ffmpeg >/dev/null || { echo "ffmpeg isn't installed: brew install ffmpeg" >&2; exit 1; }
OUT=${1:-$(dirname "$0")/../../docs}
mkdir -p "$OUT/tour"
OUT=$(cd "$OUT" && pwd -P)
cd "$(dirname "$0")/.."

BIN="${CLAWBAN_BIN:-}"
if [ -z "$BIN" ]; then
  cargo build --locked -p clawban-mac
  BIN="${CARGO_TARGET_DIR:-target}/debug/clawban"
fi

WORK=$(mktemp -d "${TMPDIR:-/tmp}/clawban-tour-frames.XXXXXX")
trap 'rm -rf "$WORK"' EXIT

# One scene in its own folder: film NAME FRAMES. A still is the last frame of a scene that doesn't move.
film() {
  local name=$1 frames=$2 dir="$WORK/$1"
  mkdir -p "$dir/home"
  if ! CLAWBAN_HOME="$dir/home" "$BIN" --demo --snap "$dir/still.png" --scene "tour/$name" --size 600x620 --scale 2 \
    --fps "$FPS" --frames "$frames" --out "$dir" >"$dir/log" 2>&1; then
    echo "couldn't film tour/$name:" >&2
    cat "$dir/log" >&2
    return 1
  fi
  local drawn
  drawn=$(find "$dir" -name 'frame_*.png' | wc -l | tr -d ' ')
  [ "$drawn" -eq "$frames" ] || { echo "tour/$name has $drawn frames, not $frames" >&2; return 1; }
}

jobs=()
for step in "${!SECONDS_EACH[@]}"; do film "film-$step" "$(frames_of "${SECONDS_EACH[$step]}")" & jobs+=($!); done
for still in "${STILLS[@]}"; do film "$still" 1 & jobs+=($!); done
failed=0
for job in "${jobs[@]}"; do wait "$job" || failed=1; done
[ "$failed" -eq 0 ] || exit 1

# The steps one after the other, each fading into the next.
inputs=(); filter=""; last="[0:v]"; at=0; total=0
for step in "${!SECONDS_EACH[@]}"; do
  inputs+=(-framerate "$FPS" -i "$WORK/film-$step/frame_%04d.png")
  total=$((total + $(frames_of "${SECONDS_EACH[$step]}")))
  if [ "$step" -gt 0 ]; then
    at=$(awk -v a="$at" -v s="${SECONDS_EACH[$((step - 1))]}" -v f="$FADE" 'BEGIN { printf "%.4f", a + s - f }')
    filter+="${last}[$step:v]xfade=transition=fade:duration=$FADE:offset=$at[v$step];"
    last="[v$step]"
  fi
done
ffmpeg -y -loglevel error "${inputs[@]}" -filter_complex "${filter}${last}format=yuv420p[out]" -map "[out]" -r "$FPS" \
  -c:v libx264 -crf 27 -preset slow -movflags +faststart "$OUT/getting-started.mp4"

# The picture alone (the top 284 points), and a GIF for pages that don't play video. Side by side.
jobs=()
for still in "${STILLS[@]}"; do
  ffmpeg -y -loglevel error -i "$WORK/$still/still.png" -vf "crop=1200:568:0:0" "$OUT/tour/$still.png" & jobs+=($!)
done
ffmpeg -y -loglevel error -i "$OUT/getting-started.mp4" -loop 0 -vf "fps=15,scale=600:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle" \
  "$OUT/getting-started.gif" & jobs+=($!)
for job in "${jobs[@]}"; do wait "$job"; done

echo "$total frames of ${#SECONDS_EACH[@]} steps in $OUT"
ls -lh "$OUT"/getting-started.* "$OUT/tour"
