#!/bin/bash
# Runs the app's own shell/native/voice.m: how fast "Got it." begins, which keys it hears, pre-roll capture/flush and silent cancel on taps or
# shortcuts, zero open audio engines at rest, and what a hold does when macOS allows it, denies it or has no model. The microphone, the recognizer
# and the permissions are made up in voice.m beside this, and its voice is muted, so it needs nobody's answer and disturbs nobody. It isn't one of
# check.sh's steps: a busy Mac speaks later.      scripts/drive/voice.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
T="$(mktemp -d /tmp/clawban-voice.XXXXXX)"
trap 'rm -rf "$T"' EXIT
pack/info.sh "$T/Info.plist" dev.clawban.blood.voice 0.1.0 202601010000
clang -std=c23 -fobjc-arc -Wall -Wextra -Werror -O1 scripts/drive/voice.m -framework Accelerate -framework AppKit -framework QuartzCore -framework Speech -framework AVFoundation -Wl,-sectcreate,__TEXT,__info_plist,"$T/Info.plist" -o "$T/voice"
"$T/voice" "$T/data"
