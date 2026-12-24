#!/bin/bash
# Plays beside.sh with made-up lines of `ps`, a made-up clock and a made-up lock: whom it follows, what it adds up, and that no other program's name comes out.
set -uo pipefail
cd "$(dirname "$0")" || exit 1
place="$(mktemp -d)" && [ -n "$place" ] || exit 1
trap 'rm -rf "$place"' EXIT
fail() { echo "FAIL  $*"; exit 1; }
# Each look at the programs takes the next file; the last one stays.
cat >"$place/ps" <<'P'
#!/bin/bash
here="$(dirname "$0")"
[ "$2" = %cpu= ] && { echo " 50.0"; echo " 100.4"; exit; }
[ "$*" = "-axo pid=,rss=,time=,comm=" ] || { echo "asked for more: $*" >>"$here/asked"; exit 1; }
n="$(cat "$here/n")"; echo $((n + 1)) >"$here/n"
[ -e "$here/look$n" ] || n=2
cat "$here/look$n"
P
chmod +x "$place/ps"
app="/Applications/My Garden.app"
cat >"$place/look0" <<END
   10 102400   1:00.50 $app/Contents/MacOS/garden
   11  10240   0:01.00 $app/Contents/MacOS/garden-mcp
   12  20480   0:02.00 $app/Contents/MacOS/garden-mcp
   13  99999   9:09.00 /Applications/Secret.app/Contents/MacOS/secret
   14  99999   9:09.00 /tmp$app/Contents/MacOS/garden
   16  99999   9:09.00 /Users/ada/.blood/toolchains/v1/blood
END
# One ends, one comes, and another program gets a number that was one of them.
cat >"$place/look1" <<END
   10 204800   1:02.50 $app/Contents/MacOS/garden
   11  10240   0:01.50 $app/Contents/MacOS/garden-mcp
   12  77777   0:00.10 /usr/bin/other
   15  77777   0:00.10 $app/Contents/MacOS/garden-mcp
END
cat >"$place/look2" <<END
   10 153600 1-01:00:00.50 $app/Contents/MacOS/garden
   11  10240   0:02.00 $app/Contents/MacOS/garden-mcp
END
# The clock goes a minute further at each question for the seconds, and says the day that stands in its file.
cat >"$place/date" <<'P'
#!/bin/bash
here="$(dirname "$0")"
[ "$1" = +%s ] || { cat "$here/day"; exit; }
t=$(($(cat "$here/t") + $(cat "$here/step"))); echo $t | tee "$here/t"
P
# Whether the screen is locked, a word for each question: yes, no, or midnight, which is a no on the next day.
cat >"$place/usage" <<'P'
#!/bin/bash
here="$(dirname "$0")"
[ "$*" = locked ] || { echo "asked for more: $*" >>"$here/asked"; exit 2; }
read -r word rest <"$here/locks"; echo "$rest" >"$here/locks"
[ "$word" != midnight ] || echo 2026-01-02 >"$here/day"
[ "$word" = yes ]
P
chmod +x "$place/date" "$place/usage"
runs() {
    echo 0 >"$place/n"; echo 0 >"$place/t"; echo 60 >"$place/step"; echo 2026-01-01 >"$place/day"; [ -z "${STEP:-}" ] || echo "$STEP" >"$place/step"
    BESIDE_PS="$place/ps" BESIDE_PAUSE=0 BESIDE_DATE="$place/date" BESIDE_USAGE="$place/usage" ./beside.sh "$@" 2>&1
}
said="$(runs "$app" 2)" || fail "it ended with $?: $said"
has() { grep -qxF -- "$1" <<<"$said" || fail "no line \"$1\" in: $said"; }
has "$(printf '0\t150\t1\t10\t102400\t60.50\tgarden')"
has "| garden | 1 | 150.0 | 100.0 to 200.0 | 89940.0 | 0 |"
has "| garden-mcp | 2 | 10.0 | 10.0 to 30.0 | 1.0 | 1 |"
has "| all | 3 | 160.0 | 130.0 to 210.0 | 89941.0 | |"
has "2 min, all the Mac at 150% of a core on average, builds at 1 of 3 looks"
[ ! -e "$place/locks" ] || fail "it asked for the lock"
grep -qiE "secret|other|77777|ada" <<<"$said" && fail "it told of another program: $said"
[ "$(grep -c garden-mcp <<<"$said")" = 5 ] || fail "it followed one that came later: $said"
said="$(STEP=700 runs "$app" 1)"; has "1 min, all the Mac at 150% of a core on average, builds at 1 of 2 looks, the Mac slept or stood still for 700 s"
# Locked only later, and cut short once: then the next stretch, which is whole.
echo "no no yes no no yes yes yes no" >"$place/locks"
said="$(runs "$app" 2 --locked)" || fail "it ended with $?: $said"
[ "$(grep -c "of a core on average" <<<"$said")" = 2 ] && [[ "$said" == *", unlocked after 1 min"* && "$said" == *"2 min, all the Mac"*"looks" ]] || fail "not one cut short and one whole: $said"
[ "$(cat "$place/locks")" = no ] || fail "it asked once more after its end"
echo "no no midnight" >"$place/locks"
[ "$(runs "$app" 2 --locked)" = "no whole locked stretch before midnight" ] || fail "it didn't end at midnight"
[ ! -e "$place/asked" ] || fail "$(cat "$place/asked")"
[ "$(runs /Applications/None.app 1)" = "nothing runs from that bundle" ] || fail "a bundle of which nothing runs"
for args in "" "$app" "relative.app 3" "/a.app 0" "/a.app x" "/a.app 3 --unlocked"; do
    # shellcheck disable=SC2086
    [[ "$(runs $args)" == usage:* ]] || fail "it took \"$args\""
done
echo "ok    beside.sh"
