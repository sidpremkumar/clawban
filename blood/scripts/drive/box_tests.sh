#!/bin/bash
# Builds and runs ahead_tests.m, avatar_tests.m, box_tests.m, copy_tests.m, crew_tests.m, lift_tests.m, medallion_tests.m, opening_tests.m, picture_tests.m, place_tests.m, playhead_tests.m, recess_tests.m,
# seam_tests.m, secret_tests.m, slot_tests.m and wave_tests.m. They open no window and take no focus.
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p build/drive
native=shell/native frameworks="-framework AVFoundation -framework Accelerate -framework AppKit -framework Carbon -framework CoreMedia -framework CoreVideo -framework ImageIO -framework Metal -framework QuartzCore -framework Speech -framework UniformTypeIdentifiers"
# shellcheck disable=SC2086 # the frameworks are a list
build() { clang -std=c23 -fobjc-arc -Wall -Wextra -Werror $frameworks "$@"; }
build -lz -Dgetmntinfo_r_np=disks -Dfstatfs=looked scripts/drive/picture_tests.m $native/picture.m -o build/drive/picture_tests & pictures=$!
build scripts/drive/slot_tests.m $native/{app,avatar,composer,crew,flair,medallion,menu,moving,slots,tray,voice,voice_wave}.m -o build/drive/slot_tests & slots=$!
build -DEnableSecureEventInput=keys_kept -DDisableSecureEventInput=keys_let_go scripts/drive/secret_tests.m $native/{app,avatar,composer,crew,flair,medallion,menu,moving,slots,tray,voice,voice_wave}.m -o build/drive/secret_tests & secret=$!
for one in lift playhead recess seam; do build -framework WebKit scripts/drive/${one}_tests.m $native/{app,avatar,composer,crew,flair,medallion,menu,moving,playhead,recess,slots,tray,voice,voice_wave}.m -o build/drive/${one}_tests; done & lift=$!
build scripts/drive/wave_tests.m $native/{app,avatar,composer,crew,flair,medallion,menu,moving,slots,tray,voice_wave}.m -o build/drive/wave_tests & wave=$!
build scripts/drive/avatar_tests.m $native/{app,composer,crew,flair,medallion,menu,moving,slots,tray,voice,voice_wave}.m -o build/drive/avatar_tests & avatar=$!
build scripts/drive/crew_tests.m $native/{app,avatar,composer,flair,medallion,menu,moving,slots,tray,voice,voice_wave}.m -o build/drive/crew_tests & crew=$!
build scripts/drive/medallion_tests.m $native/{app,avatar,composer,crew,flair,menu,moving,slots,tray,voice,voice_wave}.m -o build/drive/medallion_tests & medallion=$!
build -DNSBeep=beeped scripts/drive/opening_tests.m $native/opening.m $native/web.m -o build/drive/opening_tests & opening=$!
build scripts/drive/box_tests.m $native/app.m $native/composer.m $native/menu.m $native/tray.m $native/voice.m -o build/drive/box_tests
build -framework WebKit -framework Network scripts/drive/ahead_tests.m $native/page.m -o build/drive/ahead_tests
build -framework WebKit -framework Network scripts/drive/copy_tests.m $native/{page,pick}.m -o build/drive/copy_tests
# With an id of this run's, for its settings are its own, also beside another check's. They go at its end.
place="dev.clawban.blood.place-tests.$$"
echo "<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>$place</string></dict></plist>" >build/drive/place.plist
build -Wl,-sectcreate,__TEXT,__info_plist,build/drive/place.plist scripts/drive/place_tests.m $native/app.m $native/voice.m -o build/drive/place_tests
wait $pictures
wait $slots
wait $opening
wait $secret
wait $wave
wait $avatar
wait $crew
wait $medallion
wait $lift
failed=0 late=0; export LEFT_OUT; LEFT_OUT="$(scripts/facts.py left_out box)"
for one in avatar crew medallion picture place slot lift playhead recess seam opening secret box wave ahead copy; do
    echo "$one:"; code=0; "build/drive/${one}_tests" || code=$?
    case $code in 0) ;; 75) late=75 ;; *) failed=1 ;; esac
done
# macOS leaves an empty file of them.
rm -f "$HOME/Library/Preferences/$place.plist"
# With 75 only when nothing was wrong but a time limit: then check.sh runs it once more.
[ $failed = 1 ] || failed=$late
exit $failed
