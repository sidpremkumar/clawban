#!/bin/bash
# Builds and runs ahead_tests.m, box_tests.m, copy_tests.m, opening_tests.m, picture_tests.m, secret_tests.m and slot_tests.m. They open no window and take no focus.
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p build/drive
native=shell/native frameworks="-framework AVFoundation -framework Accelerate -framework AppKit -framework Carbon -framework CoreMedia -framework CoreVideo -framework ImageIO -framework QuartzCore -framework UniformTypeIdentifiers"
# shellcheck disable=SC2086 # the frameworks are a list
build() { clang -std=c23 -fobjc-arc -Wall -Wextra -Werror $frameworks "$@"; }
build -lz -Dgetmntinfo_r_np=disks -Dfstatfs=looked scripts/drive/picture_tests.m $native/picture.m -o build/drive/picture_tests & pictures=$!
build scripts/drive/slot_tests.m $native/{app,composer,menu,moving,slots,tray}.m -o build/drive/slot_tests & slots=$!
build -DEnableSecureEventInput=keys_kept -DDisableSecureEventInput=keys_let_go scripts/drive/secret_tests.m $native/{app,composer,menu,moving,slots,tray}.m -o build/drive/secret_tests & secret=$!
build -DNSBeep=beeped scripts/drive/opening_tests.m $native/opening.m $native/web.m -o build/drive/opening_tests & opening=$!
build scripts/drive/box_tests.m $native/app.m $native/composer.m $native/menu.m $native/tray.m -o build/drive/box_tests
build -framework WebKit -framework Network scripts/drive/ahead_tests.m $native/page.m -o build/drive/ahead_tests
build -framework WebKit -framework Network scripts/drive/copy_tests.m $native/{page,pick}.m -o build/drive/copy_tests
wait $pictures
wait $slots
wait $opening
wait $secret
failed=0; export LEFT_OUT; LEFT_OUT="$(scripts/facts.py left_out box)"
for one in picture slot opening secret box ahead copy; do echo "$one:"; "build/drive/${one}_tests" || failed=1; done
exit $failed
