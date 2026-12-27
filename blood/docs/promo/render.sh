#!/usr/bin/env bash
# Reproducible builder & renderer for the 60-second Clawban Launch Promo Film in anomalyco/bloodshot.
#
# Usage:
#   ./render.sh verify                          CPU verify all 3,600 frames (expects CLEAN)
#   ./render.sh params                          List tunable --set parameters as JSON
#   ./render.sh stills [out_dir] [flags...]     Render hero keyframe stills for all 5 scenes
#   ./render.sh preview [out.mp4] [flags...]    Render a fast 960x540@24fps preview clip (or range)
#   ./render.sh render [out.mp4] [flags...]     Render full 60s 1080p60 master MP4 with audio
#
# Environment:
#   BLOODSHOT_DIR   Path to an existing anomalyco/bloodshot checkout (reused as-is).
#                   Defaults to blood/docs/promo/.cache/bloodshot (cloned at pinned SHA & set up automatically).
#   BLOODSHOT_SHA   Pinned anomalyco/bloodshot commit SHA (default: ee299a0ba59cfd6c7579005c0f724c6f5e64d5a6).
set -euo pipefail

PROMO_DIR="$(cd "$(dirname "$0")" && pwd)"
FILM_SRC="$PROMO_DIR/film"
FILM_NAME="clawban_launch"
BLOODSHOT_REPO="${BLOODSHOT_REPO:-https://github.com/anomalyco/bloodshot.git}"
BLOODSHOT_SHA="${BLOODSHOT_SHA:-ee299a0ba59cfd6c7579005c0f724c6f5e64d5a6}"
BLOODSHOT_DIR="${BLOODSHOT_DIR:-$PROMO_DIR/.cache/bloodshot}"

CALLER_PWD="$(pwd)"

abs_path() {
  case "$1" in
    /*) printf '%s\n' "$1" ;;
    *)  printf '%s/%s\n' "$CALLER_PWD" "$1" ;;
  esac
}

usage() {
  cat <<'EOF'
Clawban Obsidian Forge Launch Promo (anomalyco/bloodshot)
Usage:
  ./render.sh verify                           Verify all 3,600 frames on CPU
  ./render.sh params                           Print film --set parameters
  ./render.sh stills [out_dir] [flags...]      Render curated 5-scene keyframe stills
  ./render.sh preview [out.mp4] [flags...]     Render fast 960x540 preview MP4
  ./render.sh render [out.mp4] [flags...]      Render full 60s 1080p60 master MP4
EOF
}

ensure_bloodshot() {
  if [[ ! -d "$BLOODSHOT_DIR/.git" ]]; then
    echo "Cloning anomalyco/bloodshot at $BLOODSHOT_SHA into $BLOODSHOT_DIR..." >&2
    mkdir -p "$(dirname "$BLOODSHOT_DIR")"
    git clone "$BLOODSHOT_REPO" "$BLOODSHOT_DIR"
    git -C "$BLOODSHOT_DIR" checkout "$BLOODSHOT_SHA"
  fi
  if [[ ! -d "$BLOODSHOT_DIR/pkg" ]]; then
    echo "Running bloodshot setup (downloads pinned Blood 0.0.23 + Metal OIDN)..." >&2
    (cd "$BLOODSHOT_DIR" && ./scripts/bloodshot setup)
  fi
}

stage_film() {
  local dst="$BLOODSHOT_DIR/src/examples/flagship/$FILM_NAME"
  mkdir -p "$dst"
  rm -f "$dst"/*.blood
  cp "$FILM_SRC"/*.blood "$dst/"
}

ensure_built() {
  ensure_bloodshot
  stage_film
  (cd "$BLOODSHOT_DIR" && ./scripts/bloodshot build "$FILM_NAME")
}

cmd="${1:-help}"
shift || true

case "$cmd" in
  help|-h|--help)
    usage
    ;;
  verify)
    ensure_bloodshot
    stage_film
    (cd "$BLOODSHOT_DIR" && ./scripts/bloodshot verify "$FILM_NAME" "$@")
    ;;
  params)
    ensure_bloodshot
    stage_film
    (cd "$BLOODSHOT_DIR" && ./scripts/bloodshot params "$FILM_NAME" "$@")
    ;;
  stills)
    out_dir="$PROMO_DIR/out/stills"
    if [[ $# -gt 0 && "${1:-}" != --* ]]; then
      out_dir="$(abs_path "$1")"
      shift
    fi
    mkdir -p "$out_dir"
    ensure_built
    # Hero frames across all 5 scenes:
    #   f300  (05.0s) Scene 1: Quiet caught-up Command Center
    #   f1110 (18.5s) Scene 2: Sculpted 3D Option (⌥) keycap pressed + Vermilion voice wave
    #   f1770 (29.5s) Scene 3a: Workshop `Try it` live glass lift
    #   f2100 (35.0s) Scene 3b: Workshop `Compare` split-pane reveal
    #   f2688 (44.8s) Scene 4: Time Strip tactile playhead locked on HELD retry bar
    #   f3330 (55.5s) Scene 5: Clawban 3D Obsidian Forge logo & tagline finale
    (cd "$BLOODSHOT_DIR" && "./target/$FILM_NAME" --stills "$out_dir" --at f300,f1110,f1770,f2100,f2688,f3330 "$@")
    echo "Wrote keyframe stills to $out_dir"
    ;;
  preview)
    out_mp4="$PROMO_DIR/out/clawban-launch-preview.mp4"
    if [[ $# -gt 0 && "${1:-}" != --* ]]; then
      out_mp4="$(abs_path "$1")"
      shift
    fi
    mkdir -p "$(dirname "$out_mp4")"
    ensure_built
    (cd "$BLOODSHOT_DIR" && ./scripts/bloodshot render "$FILM_NAME" "$out_mp4" --size 960x540 --scale 1 --fps 24 --set spp=12 "$@")
    echo "Wrote preview video to $out_mp4"
    ;;
  render)
    out_mp4="$PROMO_DIR/out/clawban-launch-1080p60.mp4"
    if [[ $# -gt 0 && "${1:-}" != --* ]]; then
      out_mp4="$(abs_path "$1")"
      shift
    fi
    mkdir -p "$(dirname "$out_mp4")"
    ensure_built
    (cd "$BLOODSHOT_DIR" && ./scripts/bloodshot render "$FILM_NAME" "$out_mp4" --preset print "$@")
    echo "Wrote master video to $out_mp4"
    ;;
  *)
    echo "Unknown command: $cmd" >&2
    usage >&2
    exit 2
    ;;
esac
