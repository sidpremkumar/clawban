# When check.sh may start something and has to stop, and how all that it started ends. Read by it with `.`, and by gate_tests.sh. $T is the run's own
# folder, $id its id, $locked is 1 for the run behind the locked screen, and `end` is the caller's.
# shellcheck shell=bash disable=SC2034
run="" watch="" awake="" is_open=""
askers() { ps -axo pid=,comm= | grep -E '/(SecurityAgent|UserNotificationCenter|coreautha|universalAccessAuthWarn)$' | sort; }
stop() { echo "STOP  $*"; sed 's/^/        /' "$T/run/log" 2>/dev/null; end 1; }
# What runs out of this run's folder, or out of the copy of its own programs that Sparkle makes under the id. By where a program lies, never by its name.
helpers() { ps -axo pid=,comm= | while read -r pid at; do case "$at" in "$T"/*/It.app/* | "$HOME/Library/Caches/$id"/*) echo "$pid $at" ;; esac; done; }
end_ours() {
    local pid at how
    [ -z "$run" ] || kill -9 "$run" 2>/dev/null
    # Nobody is there to see one of them end well, and one that is told twice is gone.
    for how in -15 -9; do
        helpers | while read -r pid at; do echo "note  ends $(basename "$at"), $pid"; kill $how "$pid"; done
        [ -n "$(helpers)" ] || break
        sleep 0.5
    done
}
# Once, for all of a run: nobody starts it twice by mistake.
open_gate() {
    local why
    [ -n "${ONCE:-}" ] && [ ! -e "$ONCE" ] || stop "this part ran already, or ONCE names no file"
    why="$(build/usage may ${locked:+--locked})" || stop "not now: $why"
    date >"$ONCE" || stop "$ONCE can't be written"
    asked="$(askers)"
    # Behind the lock the Mac only has to stay awake, and the display may sleep.
    if [ -n "$locked" ]; then caffeinate -i -w $$ & else caffeinate -d -w $$ & fi
    awake=$!
    build/usage touched ${locked:+--locked} $$ >"$T/touched" & watch=$!
    is_open=1
}
calm() {
    [ -n "$is_open" ] || return 0
    kill -0 "$watch" 2>/dev/null || stop "it may not go on: $(cat "$T/touched")"
    [ "$(askers)" = "$asked" ] || stop "macOS asks something. Nobody has answered it"
    ! grep -qiE "authoriz|not permitted|permission" "$T/run/log" 2>/dev/null || stop "macOS refused something"
}
# Behind the locked screen each start looks for itself once more, and doesn't rely on who watches.
before_a_start() { local why; calm; [ -z "$locked" ] || why="$(build/usage may --locked)" || stop "not now: $why"; }
# until_ WHAT COMMAND: waits for it for a bit more than a minute. rest SECONDS: waits, and looks all the time.
until_() { local from=$SECONDS; while ! "${@:2}"; do calm; [ $((SECONDS - from)) -lt 70 ] || stop "nothing moves: $1"; sleep 0.1; done; }
rest() { local from=$SECONDS; while [ $((SECONDS - from)) -lt "$1" ]; do calm; sleep 0.1; done; }
gone() { ! kill -0 "$run" 2>/dev/null; }
# it COMMAND: the copy in run/ does it, to its end. How it ended is in `how`.
begin() { before_a_start; "$T/run/It.app/Contents/MacOS/it" "$1" >/dev/null & run=$!; }
it() { begin "$1"; until_ "${what:-$1}" gone; wait "$run"; how=$?; run=""; }
# What of the system log in this file is about the run, and whether any of it is a refusal or a question: then it ends with 1.
judged() {
    /usr/bin/python3 -I - "$1" "$id" "$T" <<'END'
import re, sys
lines = open(sys.argv[1], errors="replace").read().splitlines()
own = sys.argv[2:] + [sys.argv[3].removeprefix("/private")]
# What AppKit and the system look up about Sparkle's own window in each run, without a question to anybody, all four facts of it on lines of one number:
# whether it might listen to keys, a preflight, which isn't decided. And that it can't send events to other apps. Then what macOS looks up about our own app as
# it opens the new build, with the same four facts: whether it is a developer's tool, a preflight, and it isn't. Nobody can be asked that. Only these pass.
its = "identifier=org.sparkle-project.Sparkle.Updater,"
def facts(n, *words): return any(f"msgID={n}," in line and all(word in line for word in words) for line in lines)
def is_known(line):
    if m := re.search(r"AUTHREQ_RESULT: msgID=([\d.]+), authValue=0, authReason=5,", line):
        n = m[1]
        return facts(n, "AUTHREQ_CTX", "service=kTCCServiceDeveloperTool, preflight=yes,") and facts(n, "AUTHREQ_SUBJECT", f"subject={sys.argv[2]},") and facts(n, "AUTHREQ_ATTRIBUTION", f"accessing={{TCCDProcess: identifier={sys.argv[2]},", "requesting={TCCDProcess: identifier=com.apple.syspolicyd,")
    if m := re.search(r"AUTHREQ_RESULT: msgID=([\d.]+), authValue=1, authReason=5,", line):
        n = m[1]
        return facts(n, "AUTHREQ_CTX", "service=kTCCServiceListenEvent, preflight=yes") and facts(n, "AUTHREQ_SUBJECT", "subject=org.sparkle-project.Sparkle.Updater,") and facts(n, "AUTHREQ_ATTRIBUTION", its, f"binary_path={sys.argv[3]}/")
    return "Prompting policy for hardened runtime; service: kTCCServiceAppleEvents requires entitlement" in line and f"missing for accessing={{TCCDProcess: {its}" in line and f"binary_path={sys.argv[3]}/" in line
asked = {n for line in lines if any(name in line for name in own) for n in re.findall(r"msgID=([\d.]+)", line)}
ours = [line for line in lines if any(name in line for name in own) or any(n in asked for n in re.findall(r"msgID=([\d.]+)", line))]
bad = [line for line in ours if re.search(r"authValue=[01]\b|prompt|den(y|ied)|prevented|refus", line, re.I)]
known = [line for line in bad if is_known(line)]
bad = [line for line in bad if line not in known]
print(f"{len(ours)} of {len(lines)} lines name this run, {len(bad)} of them a refusal or a question, and {len(known)} are known ones")
print(*bad, *ours[:60], sep="\n")
sys.exit(bool(bad))
END
}
