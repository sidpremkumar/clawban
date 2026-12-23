#!/bin/bash
# CPU, memory, frames and start time of one app, scene after scene, in a table.
#
#   data.py and prepare-rust.sh make what is measured; this measures it:
#   measure.sh --app APP [--scene A,B] [--rounds N] [--out DIR]
#
#   --app APP       the .app, or the program in it. Its id has to begin with dev.clawban.blood
#   --as KIND       whole for Clawban as a whole, screens for an app of the two screens. Told from the id when left out
#   --scene LIST    from: start idle hidden spinner scroll drag chat chat-scroll (all of them when left out), long, and both:
#                   the sidebar, the board and the captain's chat at rest, which "Rust two screens" doesn't have
#   --rounds N      5 when left out
#   --seconds N     how long each scene is measured, instead of its own time
#   --memory        only memory and frames at rest: idle, hidden and chat, on a Mac that is busy. README.md says what spoils these
#   --long          the 30 minutes in view, once, and nothing else
#   --takes-focus   the app gets the keyboard, as it would when someone uses it. Without it no scene takes the focus or moves the pointer
#   --try           measures although the Mac is busy, but not while someone uses it. Its runs are marked spoiled and stop no build
#   --out DIR       where results.tsv, the samples and the pictures go; more runs are added to the same table
#   --table         only prints the table of --out
#
# Both sides get a 1400 x 900 window that floats over the others, and the same events from usage.swift. probe.m counts their frames.
# Memory is phys_footprint, CPU user and system time, both of the app and every process it answers for.
# README.md says when a run is spoiled; it is run again at the end, once. Stopped with kill, this ends after the run it is in.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
usage() { sed -n '2,/^set -euo/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit "${1:-0}"; }
for each in "$@"; do
    # The builds' check looks for measure.sh and "usage run" among the processes, and waits. A try is no reason to.
    if [ "$each" = --try ] && [ -z "${MEASURE_TRY:-}" ]; then MEASURE_TRY=1 exec -a measure-try /bin/bash "$0" "$@"; fi
done
die() { echo "measure.sh: $*" >&2; exit 1; }

app="" kind="" scenes="start,idle,hidden,spinner,scroll,drag,chat,chat-scroll" rounds=5 again=() fixed="" out=/tmp/measure focus="" trying="" memory="" only_table=""
while [ $# -gt 0 ]; do
    case "$1" in
        --help|-h) usage ;;
        --app|--as|--scene|--rounds|--seconds|--out)
            [ $# -gt 1 ] || die "$1 needs a value"
            case "$1" in --app) app="$2" ;; --as) kind="$2" ;; --scene) scenes="$2" ;; --rounds) rounds="$2" ;; --seconds) fixed="$2" ;; --out) out="$2" ;; esac
            shift ;;
        --long) scenes=long rounds=1 ;;
        --memory) scenes=idle,hidden,chat memory=1; export MEASURE_MEMORY=1 ;;
        --takes-focus) focus=1 ;;
        --try) trying=1 ;;
        --table) only_table=1 ;;
        *) die "what is $1? See --help" ;;
    esac
    shift
done
[[ "$rounds" =~ ^[1-9][0-9]*$ && "$fixed" =~ ^[0-9]*$ ]] || die "--rounds and --seconds are whole numbers"
mkdir -p "$out/samples" "$out/bin" && out="$(cd "$out" && pwd)" results="$out/results.tsv"
if [ -n "$only_table" ]; then exec python3 "$here/table.py" "$results"; fi

# Which app it is. The installed Clawban's id is refused, as is every other that isn't ours.
[ -n "$app" ] || usage 1
case "$app" in *.app|*.app/) app="${app%/}" ;; */Contents/MacOS/*) app="${app%/Contents/MacOS/*}" ;; *) die "$app isn't in an .app, so it has no id" ;; esac
key() { plutil -extract "$1" raw "$app/Contents/Info.plist" 2>/dev/null; }
id="$(key CFBundleIdentifier)" || die "no app at $app"
[[ "$id" == dev.clawban.blood* ]] || die "$id isn't a measuring build's id (dev.clawban.blood...)"
app="$(cd "$app" && pwd)" program="$app/Contents/MacOS/$(key CFBundleExecutable)" source="$(key MeasuredSource || echo unknown)"
[ -n "$kind" ] || { [[ "$id" == *whole ]] && kind=whole || kind=screens; }
[[ "$kind" == whole || "$kind" == screens ]] || die "--as is whole or screens"
[[ "$id" != *rust-two-screens || ",$scenes," != *,both,* ]] || die "Rust two screens shows one screen at a time; measure both with Rust whole"

# seconds, the screen, and what happens to it
scene() {
    local wheel_board=roll:400,400 hand=drag:400,141,640 wheel_chat=roll:700,400,up
    [ "$kind" = whole ] && wheel_board=roll:640,450 hand=drag:640,200,880 wheel_chat=roll:1170,450,up
    case "$1" in
        start) echo 0 board none ;; idle) echo 20 board none ;; hidden) echo 20 board hide ;; spinner) echo 15 spinner none ;;
        scroll) echo 12 board "$wheel_board" ;; drag) echo 12 board "$hand" ;; chat) echo 15 chat none ;;
        chat-scroll) echo 12 chat "$wheel_chat" ;; long) echo 1800 board none ;; both) echo 20 both none ;;
        *) die "no scene $1; see --help" ;;
    esac
}
settle=6 total=0
IFS=, read -ra list <<< "$scenes"
for each in "${list[@]}"; do
    read -r seconds _ <<< "$(scene "$each")" && [ -n "$seconds" ] || exit 1
    if [ "$each" = start ]; then total=$((total + 9)); else total=$((total + ${fixed:-$seconds} + settle + 3)); fi
done

lock=/tmp/clawban-measure.lock
if ! mkdir "$lock" 2>/dev/null; then
    held="$(cat "$lock/pid" 2>/dev/null || echo none)"
    if kill -0 "$held" 2>/dev/null; then die "another measurement runs (process $held)"; fi
fi
echo $$ > "$lock/pid"
place="$(mktemp -d /tmp/clawban-measure.XXXXXX)"
caffeinate -d -w $$ &
trap 'rm -f "$lock/pid"; rmdir "$lock"; rm -rf "${place:?}"' EXIT
trap 'exit 1' INT TERM

# The build's own check for the Rust check and other measurements. A try would spoil them too.
running="$(python3 "$here/../facts.py" busy "$([ -n "$trying" ] && echo window || echo measurement)")" || die "${running:-facts.py busy failed}"
# Asked before each start of the whole app: 47822 is every development build's first choice, and the update lab is one.
in_its_way() {
    [ "$kind" = whole ] || return 1
    lsof -nP -iTCP:47822 -sTCP:LISTEN >/dev/null || ps -axo command= | grep -qE '^([^ ]*/)?(ba|z)?sh ([^ ]*/)?update-lab\.sh( |$)|^[^ ]*/update-lab/'
}
if in_its_way; then die "something listens on 47822, or the update lab runs"; fi

usage="$out/bin/usage" stamp="$(cat "$here"/{usage.swift,probe.m,../drive/eyes.swift} | shasum | cut -c1-12)"
if [ "$(cat "$out/bin/stamp" 2>/dev/null)" != "$stamp" ]; then
    swiftc -O "$here/usage.swift" -o "$out/bin/usage"
    swiftc -O "$here/../drive/eyes.swift" -o "$out/bin/eyes"
    clang -O2 -fobjc-arc -dynamiclib -framework AppKit -framework QuartzCore "$here/probe.m" -o "$out/bin/probe.dylib"
    echo "$stamp" > "$out/bin/stamp"
fi
[ -d "$out/data/whole/both" ] || python3 "$here/data.py" "$out/data"
others="$("$usage" check | paste -sd' ' -)"
# Whatever else keeps the Mac busy, but for the window server: a leftover screen recorder, a search.
others+="$(ps -Aceo pcpu=,comm= | awk '$1 > 100 && $2 != "WindowServer" || $1 > 20 && /replayd|(shot|eyes)$/ { load = $1; $1 = ""; printf "%s (%d%% of a core) ", $0, load }')"
if [ -n "$others" ] && [ -z "$trying$memory" ]; then die "$others runs; wait for it, or --try"; fi
[ -z "$focus" ] || export MEASURE_FOCUS=1
why="$("$usage" may)" || die "$why"

# one SCENE ROUND: a fresh start of the app, on a fresh copy of its data
one() {
    local seconds screen action line wait=$settle picture="$out/$kind-$1.png" name="$kind-$1-$2-$(date +%H%M%S)"
    read -r seconds screen action <<< "$(scene "$1")"
    if [ "$1" = start ]; then wait=1; else seconds="${fixed:-$seconds}"; fi
    # A picture leaves macOS's own recorder busy for a while, so there is one a scene.
    if [ "$1" = hidden ] || [ "$1" = start ] || [ "$2" != 1 ]; then picture=-; fi
    until why="$("$usage" may)"; do echo "waiting: $why"; sleep "${MEASURE_WAIT:-30}"; done
    local own="$(mktemp -d "$place/run.XXXXXX")"
    local with=(MEASURE_SCENE="$screen" MEASURE_DATA="$out/data") command=("$program")
    if [ "$kind" = whole ]; then
        cp -R "$out/data/whole/$screen/" "$own/"
        with=(HOME="$own/home" CLAWBAN_HOME="$own/clawban" CLAWBAN_REOPEN=off)
    fi
    if [ "$1" = drag ] && [[ "$(key MeasuredStandIns)" == *board* ]]; then echo "drag round $2 not started: this app's board is a stand-in and can't drag" >&2; return 1; fi
    if in_its_way; then echo "$1 round $2 not started: 47822 is taken, or the update lab runs" >&2; return 1; fi
    line="$(env "${with[@]}" MEASURE_SHARED="$own/shared" MEASURE_PROBE="$out/bin/probe.dylib" "$usage" "$([ -n "$trying" ] && echo try || echo run)" "$own/shared" \
        "$out/samples/$name.tsv" "$out/samples/$name.log" "$wait" "$seconds" "$action" "$picture" -- "${command[@]}")" || { echo "$1 round $2 failed; see $out/samples/$name.log" >&2; return 1; }
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$(date +%F' '%T)" "$kind" "$source" "$1" "$call" "$2" "$seconds" "${focus:-0}" "$line" >> "$results"
    printf '%-12s round %s  %s\n' "$1" "$2" "$line" | expand -t 10
    if [ "${line##*$'\t'}" = "thrown away" ]; then one "$@"; else [ "${line##*$'\t'}" = - ]; fi
}

heads="$(printf 'when\tapp\tsource\tscene\tcall\tround\tseconds\tfocus\tstart\tcpu\tcpu_peak\tmemory\tmemory_peak\tframes\tprocesses\twindow_server\tothers\tbusy\tsize\tpictures\tpictures_mb\tframes_before\tspoiled')"
[ -s "$results" ] || echo "$heads" > "$results"
[ "$(head -1 "$results")" = "$heads" ] || die "$results is from another version of this script; give another --out"
# Runs added later are rounds of their own.
call=$(($(cut -f5 "$results" | sed 1d | sort -n | tail -1) + 1))
echo "$(key CFBundleName) ($source); $(sysctl -n hw.model), $(sysctl -n machdep.cpu.brand_string), macOS $(sw_vers -productVersion) ($(sw_vers -buildVersion)), $(date +%F)" | tee -a "$out/runs.txt"
echo "$rounds rounds of ${list[*]}: about $(((total * rounds + 59) / 60)) minutes"
for ((round = 1; round <= rounds; round++)); do
    for each in "${list[@]}"; do
        times=1
        [ "$each" != start ] || times=3
        for ((i = 0; i < times; i++)); do one "$each" "$round" || again+=("$each $round"); done
    done
done
if [ ${#again[@]} -gt 0 ] && [ -z "$trying" ]; then
    echo "${#again[@]} runs again, for the spoiled ones:"
    for each in "${again[@]}"; do one ${each% *} ${each#* } || echo "spoiled twice: $each"; done
fi
python3 "$here/table.py" "$results"
