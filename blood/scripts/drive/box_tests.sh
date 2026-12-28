#!/bin/bash
# Builds and runs ahead_tests.m, avatar_tests.m, box_tests.m, copy_tests.m, crew_tests.m, forge_tests.m, lift_tests.m, medallion_tests.m, opening_tests.m, picture_tests.m, place_tests.m, playhead_tests.m, recess_tests.m,
# seam_tests.m, secret_tests.m, slot_tests.m and wave_tests.m. They open no window and take no focus.
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p build/drive
native=shell/native frameworks="-framework AVFoundation -framework Accelerate -framework AppKit -framework Carbon -framework CoreMedia -framework CoreVideo -framework ImageIO -framework Metal -framework QuartzCore -framework Speech -framework UniformTypeIdentifiers"
# shellcheck disable=SC2086 # the frameworks are a list
build() { clang -std=c23 -fobjc-arc -Wall -Wextra -Werror $frameworks "$@"; }
# The programs named, or all of them. check.sh names those that were late, for their second run.
all="avatar crew forge medallion picture place slot lift playhead recess seam opening secret box wave ahead copy"
wanted="${*:-$all}"
for one in $wanted; do [[ " $all " = *" $one "* ]] || { echo "box_tests.sh: no program $one" >&2; exit 2; }; done
made() {
    case "$1" in
        picture) build -lz -Dgetmntinfo_r_np=disks -Dfstatfs=looked scripts/drive/picture_tests.m $native/picture.m -o build/drive/picture_tests ;;
        slot) build scripts/drive/slot_tests.m $native/{app,avatar,composer,crew,flair,forge,medallion,menu,moving,slots,tray,voice,voice_wave}.m -o build/drive/slot_tests ;;
        secret) build -DEnableSecureEventInput=keys_kept -DDisableSecureEventInput=keys_let_go scripts/drive/secret_tests.m $native/{app,avatar,composer,crew,flair,forge,medallion,menu,moving,slots,tray,voice,voice_wave}.m -o build/drive/secret_tests ;;
        lift | playhead | recess | seam) build -framework WebKit "scripts/drive/$1_tests.m" $native/{app,avatar,composer,crew,flair,forge,medallion,menu,moving,playhead,recess,slots,tray,voice,voice_wave}.m -o "build/drive/$1_tests" ;;
        wave) build scripts/drive/wave_tests.m $native/{app,avatar,composer,crew,flair,forge,medallion,menu,moving,slots,tray,voice_wave}.m -o build/drive/wave_tests ;;
        avatar) build scripts/drive/avatar_tests.m $native/{app,composer,crew,flair,forge,medallion,menu,moving,slots,tray,voice,voice_wave}.m -o build/drive/avatar_tests ;;
        crew) build scripts/drive/crew_tests.m $native/{app,avatar,composer,flair,forge,medallion,menu,moving,slots,tray,voice,voice_wave}.m -o build/drive/crew_tests ;;
        forge) build scripts/drive/forge_tests.m $native/{app,avatar,composer,crew,flair,medallion,menu,moving,slots,tray,voice,voice_wave}.m -o build/drive/forge_tests ;;
        medallion) build scripts/drive/medallion_tests.m $native/{app,avatar,composer,crew,flair,forge,menu,moving,slots,tray,voice,voice_wave}.m -o build/drive/medallion_tests ;;
        opening) build -DNSBeep=beeped scripts/drive/opening_tests.m $native/opening.m $native/web.m -o build/drive/opening_tests ;;
        box) build scripts/drive/box_tests.m $native/app.m $native/composer.m $native/menu.m $native/tray.m $native/voice.m -o build/drive/box_tests ;;
        ahead) build -framework WebKit -framework Network scripts/drive/ahead_tests.m $native/page.m -o build/drive/ahead_tests ;;
        copy) build -framework WebKit -framework Network scripts/drive/copy_tests.m $native/{page,pick}.m -o build/drive/copy_tests ;;
        place) build -Wl,-sectcreate,__TEXT,__info_plist,build/drive/place.plist scripts/drive/place_tests.m $native/app.m $native/voice.m -o build/drive/place_tests ;;
    esac
}
# A program built before from the same files, flags and clang, by any check, is taken from KEPT as it is: a hard link, so that macOS, which looks
# through each new program at its first start, doesn't again. Its key has all of shell/native, still.h, its own tests, how it is built and all that
# clang says of itself (version, SDK, target). place has this run's id in it, so it is always built. Used ones stay for 7 days.
kept="${CLAWBAN_BOX_KEPT:-$HOME/Library/Caches/clawban-blood-kept/box}"
world="$(clang --version 2>&1; clang -### -x c -c /dev/null 2>&1)" || world=""
key() { { echo "box 1 $1"; echo "$world"; declare -f build made; echo "$frameworks"; cat "scripts/drive/$1_tests.m" scripts/drive/still.h; for f in $native/*; do echo "$f"; cat "$f"; done; } | shasum -a 256 | cut -c1-64; }
got() {
    local key at
    if [ "$1" = place ] || [ -z "$world" ] || ! mkdir -p "$kept" 2>/dev/null; then made "$1"; return; fi
    key="$(key "$1")" at="$kept/$1-$key"
    if [ -f "$at" ] && ln -f "$at" "build/drive/$1_tests" 2>/dev/null; then touch "$at"; echo "$1: as built before" >&2; return 0; fi
    made "$1" || return
    cp -c "build/drive/$1_tests" "$at.$$" 2>/dev/null && mv -f "$at.$$" "$at" || rm -f "$at.$$"
}
[ ! -d "$kept" ] || find "$kept" -type f -mtime +7 -delete 2>/dev/null || true
# With an id of this run's, for its settings are its own, also beside another check's. They go at its end.
place="dev.clawban.blood.place-tests.$$"
echo "<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>$place</string></dict></plist>" >build/drive/place.plist
# The four with WebKit and all of the shell one after the other, as before; each of the others beside them.
pids=() webkit=()
for one in $wanted; do case "$one" in lift | playhead | recess | seam) webkit+=("$one") ;; *) got "$one" & pids+=($!) ;; esac; done
for one in ${webkit[@]+"${webkit[@]}"}; do got "$one"; done
for pid in ${pids[@]+"${pids[@]}"}; do wait "$pid"; done
failed=0 late=0; export LEFT_OUT; LEFT_OUT="$(scripts/facts.py left_out box)"
slow=""
for one in $all; do
    [[ " $wanted " = *" $one "* ]] || continue
    echo "$one:"; code=0; "build/drive/${one}_tests" || code=$?
    case $code in 0) ;; 75) late=75 slow="$slow $one" ;; *) failed=1 ;; esac
done
# Only these get a second run.
[ -z "$slow" ] || echo "to run again:$slow"
# macOS leaves an empty file of them.
rm -f "$HOME/Library/Preferences/$place.plist"
# With 75 only when nothing was wrong but a time limit: then check.sh runs it once more.
[ $failed = 1 ] || failed=$late
exit $failed
