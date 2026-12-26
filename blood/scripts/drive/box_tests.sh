#!/bin/bash
# Builds and runs box_tests.m, lift_tests.m, opening_tests.m, picture_tests.m, playhead_tests.m, seam_tests.m, secret_tests.m, slot_tests.m and wave_tests.m. They open no window and take no focus.
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p build/drive
native=shell/native frameworks="-framework AVFoundation -framework Accelerate -framework AppKit -framework Carbon -framework CoreMedia -framework CoreVideo -framework ImageIO -framework Metal -framework QuartzCore -framework Speech -framework UniformTypeIdentifiers"
# shellcheck disable=SC2086 # the frameworks are a list
build() { clang -std=c23 -fobjc-arc -Wall -Wextra -Werror $frameworks "$@"; }
build -lz -Dgetmntinfo_r_np=disks -Dfstatfs=looked scripts/drive/picture_tests.m $native/picture.m -o build/drive/picture_tests & pictures=$!
build scripts/drive/slot_tests.m $native/{app,composer,menu,moving,slots,tray,voice,voice_wave}.m -o build/drive/slot_tests & slots=$!
build -DEnableSecureEventInput=keys_kept -DDisableSecureEventInput=keys_let_go scripts/drive/secret_tests.m $native/{app,composer,menu,moving,slots,tray,voice,voice_wave}.m -o build/drive/secret_tests & secret=$!
for one in lift playhead seam; do build -framework WebKit scripts/drive/${one}_tests.m $native/{app,composer,menu,moving,playhead,slots,tray,voice,voice_wave}.m -o build/drive/${one}_tests; done & lift=$!
build scripts/drive/wave_tests.m $native/{app,composer,menu,moving,slots,tray,voice_wave}.m -o build/drive/wave_tests & wave=$!
build -DNSBeep=beeped scripts/drive/opening_tests.m $native/opening.m $native/web.m -o build/drive/opening_tests & opening=$!
build scripts/drive/box_tests.m $native/app.m $native/composer.m $native/menu.m $native/tray.m $native/voice.m -o build/drive/box_tests
wait $pictures
wait $slots
wait $opening
wait $secret
wait $wave
wait $lift
build/drive/picture_tests
build/drive/slot_tests
for one in lift playhead seam; do build/drive/${one}_tests; done
build/drive/opening_tests
build/drive/secret_tests
build/drive/box_tests
build/drive/wave_tests
