#!/bin/bash
# Whom an engine listens to, by who signed the programs beside it. Usage: signed.sh [--built] [CERTIFICATE TEAM]
# Without a certificate all of it is signed ad hoc, and the engine follows its rule for development. With the SHA-1 of one, and its team, the
# engine is signed as for a release: it takes what that certificate signed, and nobody else's. Neither is ever printed.
# The engine is that of trial/, with nothing outside, in a folder made for it. No bundle is made and no window opened.
# The folder is made in SIGNED_IN, /tmp without it, and goes at the end. Its two programs are built in there; with --built, which is for
# scripts/engine/check.sh, they are those in build/, which that has just built or found to be of the code that is here.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
from=""
if [ "${1:-}" = --built ]; then from=build; shift; fi
cert="${1:--}" team="${2:-ABCDE12345}" failed=0 engine="" n=0
[ $# = 0 ] || [[ $# = 2 && "$cert" =~ ^[0-9A-F]{40}$ && "$team" =~ ^[A-Z0-9]{10}$ ]] || { echo "FAIL  a certificate's SHA-1 and its team, or neither"; exit 1; }
# Not in TMPDIR: macOS takes no path to a socket longer than 103 letters, and the longest here is $T/data99/engine.sock. The workflow counts on it.
T="$(mktemp -d "${SIGNED_IN:-/tmp}/s.XXXXXX")" && [ -n "$T" ] || exit 1
[ ${#T} -le 84 ] || { rm -rf "$T"; echo "STOP  the path of the folder is too long for a socket in it"; exit 1; }
stop() { [ -z "$engine" ] || { kill "$engine"; wait "$engine"; } 2>/dev/null; engine=""; }
trap 'stop; rm -rf "$T"' EXIT
if [ -z "$from" ]; then
    from="$T" && mkdir -p build/db
    for one in rounds trial; do nice blood --db build/db/build build "engine.$one.main" -o "$T/engine-$one" </dev/null || { echo "STOP  engine.$one doesn't build"; exit 1; }; done
fi
# At most half a minute: a codesign that waits for an answer to a question of macOS's is ended, and with it the question.
sign() { perl -e 'alarm 30; exec @ARGV' codesign --force --timestamp=none "$@" 2>/dev/null || { echo "STOP  codesign doesn't sign, or macOS asks something"; exit 1; }; }
right() { echo "<plist version=\"1.0\"><dict><key>com.apple.security.$1</key><true/></dict></plist>" >"$T/right"; }
# What the program in the app's place, or the server's, asks: which boards there are. Both may, and no stranger.
asks='{"Read":{"0":"Boards"}}'
ours() { env -i HOME="$T" CLAWBAN_HOME="$data" "$1" say "$asks"; }
# macOS's own nc speaks no such words by itself, so it is told them, each once the engine has answered the one before.
# Ten seconds at most for each, and none once it was refused: the engine says no more then, and hangs up.
lines() {
    local from=$SECONDS
    until grep -q '"Refused"' "$T/heard" || [ "$(wc -l <"$T/heard")" -ge "$1" ] || [ $((SECONDS - from)) -ge 10 ]; do sleep 0.02; done
    echo "line $1 after $((SECONDS - from)) s" >>"$T/waited"
}
theirs() {
    : >"$T/heard"; : >"$T/waited"
    { lines 1; echo '{"v":1,"call":{"Hello":{"build":"dev"}}}'; lines 2; echo "{\"v\":1,\"call\":$asks}"; lines 3; } | ${as[@]+"${as[@]}"} "$1" -U "$data/engine.sock" >"$T/heard"
    tail -1 "$T/heard"
}
# macOS's nc is there for several kinds of processor, and an engine reads a file's code for one: that which macOS prefers. Which of them runs is macOS's to
# say, and from macOS 27 on a Mac may read one that its processor never runs. Then nc is refused for that, whoever signed it. Ours have one kind only.
# `as` is how nc has to be started to run as what is read, and `why` what there is to know when it can't be, or is refused all the same.
code_of() { codesign -dvvv "$1" 2>&1 | sed -n 's/^CDHash=//p'; }
is_hardened() { perl -e 'my $s = pack("L", 0); print syscall(169, 0 + $ARGV[0], 0, $s, 4) ? "unknown" : unpack("L", $s) & 0x10000 ? "yes" : "no"' "$1" 2>/dev/null; }
as=() why=""
nc_as_read() {
    local kind pid same kinds; kinds="$(lipo -archs /usr/bin/nc)"
    for kind in "" $kinds; do
        as=(); [ -z "$kind" ] || as=(/usr/bin/arch "-$kind")
        rm -f "$T/nc.sock"
        ${as[@]+"${as[@]}"} /usr/bin/nc -l -U "$T/nc.sock" >/dev/null 2>&1 & pid=$!
        for _ in {1..100}; do [ -S "$T/nc.sock" ] && break; kill -0 "$pid" 2>/dev/null || break; sleep 0.02; done
        same="$(code_of "+$pid")"; why="kinds of processor: $kinds; hardened: $(is_hardened "$pid"); runs as the kind that is read"
        { kill "$pid"; wait "$pid"; } 2>/dev/null
        [ -n "$same" ] && [ "$same" = "$(code_of /usr/bin/nc)" ] && why="$why: yes" && return
    done
    as=() why="$why: no"
}
# tries WHAT DEVELOPMENT RELEASE NAME HOW..: a fresh engine, and beside it a program of that name signed so, or macOS's own. It is taken or refused, or macOS doesn't let it run.
# What has to come of it is one of these, or two with " or " between them.
tries() {
    local what="$1" wants="$2" name="$4" by=ours said
    [ "$cert" = - ] || wants="$3"
    # An engine doesn't begin where boards were taken away, so each gets a folder nobody had.
    rm -rf "$T/app"; mkdir "$T/app"; data="$T/data$((n += 1))"
    cp "$from/engine-trial" "$T/app/clawban-engine"; sign --options runtime --identifier trial.engine --sign "$cert" "$T/app/clawban-engine"
    if [ "$5" = nc ]; then by=theirs; nc_as_read; ln -s /usr/bin/nc "$T/app/$name"; [[ "$why" = *": yes" ]] || wants=refused; else cp "$from/engine-rounds" "$T/app/$name"; sign --identifier "trial.$name" "${@:5}" "$T/app/$name"; fi
    env -i HOME="$T" CLAWBAN_HOME="$data" "$T/app/clawban-engine" >/dev/null 2>&1 & engine=$!
    for _ in {1..500}; do [ -S "$data/engine.sock" ] && break; sleep 0.02; done
    [ -S "$data/engine.sock" ] || { echo "STOP  the engine doesn't begin"; exit 1; }
    said="$($by "$T/app/$name" 2>&1)"
    [ $? != 137 ] || said="killed by macOS"
    stop
    case "$said" in *'"Page"'*) said=taken ;; *"take that from this program"*) said=refused ;; esac
    if [[ " or $wants or " = *" or $said or "* ]]; then echo "ok    $what: $said"; else echo "FAIL  $what: $(cut -c1-200 <<<"$said") instead of $wants"; failed=1; [[ $by = ours || "$why" = *": no" ]] || echo "note  $why"; fi
    [[ $by = ours || "$why" != *": no" ]] || echo "note  $why, so this Mac doesn't show whom that certificate gets in"
    [ $by = ours ] || echo "note  it was heard at: $(paste -sd ',' "$T/waited")"
}
hard=(--options runtime)
if [ "$cert" = - ]; then echo "note  an engine for development, everything signed ad hoc"; else echo "note  an engine signed for team $team"; fi
tries "its own app" taken taken Clawban "${hard[@]}" --sign "$cert"
tries "its own MCP server" taken taken clawban-mcp-server "${hard[@]}" --sign "$cert"
tries "an app that nobody's certificate signed" taken refused Clawban "${hard[@]}" --sign -
# Not every Mac ends this one. Where it runs, the engine has to refuse it.
tries "one that only says it is of the team $team" "killed by macOS" "killed by macOS or refused" Clawban "${hard[@]}" --team-identifier "$team" --sign -
tries "a program that Apple's certificate signed for somebody else, macOS's nc" taken refused Clawban nc
right cs.disable-library-validation
tries "its own app, which may load any library" taken refused Clawban "${hard[@]}" --entitlements "$T/right" --sign "$cert"
tries "its own MCP server, which may load any library" refused refused clawban-mcp-server "${hard[@]}" --entitlements "$T/right" --sign "$cert"
for one in get-task-allow cs.allow-dyld-environment-variables; do
    right "$one"
    tries "its own app with $one" refused refused Clawban "${hard[@]}" --entitlements "$T/right" --sign "$cert"
done
tries "its own app without the hardened runtime" refused refused Clawban --sign "$cert"
exit $failed
