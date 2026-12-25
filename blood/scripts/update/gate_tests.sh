#!/bin/bash
# Plays gate.sh for the run behind the locked screen, with made-up facts and a program that does nothing in the app's place. Sparkle isn't there, and
# no app is started. Usage: gate_tests.sh. Exit 75: only a time limit was missed, which a busy Mac may be the reason for.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
[ build/usage -nt scripts/measure/usage.swift ] || swiftc -O scripts/measure/usage.swift -o build/usage || exit 1
A="$(mktemp -d /tmp/clawban-gate.XXXXXX)" && A="$(cd "$A" && pwd -P)" && [ -n "$A" ] || exit 1
trap 'rm -rf "$A"' EXIT
failed=0 late=0 n=0
# It starts its helper as launchd starts Sparkle's: as nobody's child, and it stays when the app goes. `quick` ends by itself.
cat >"$A/it.c" <<'END'
#include <string.h>
#include <unistd.h>
int main(int n, char **a) {
    if (n > 1 && !strcmp(a[1], "quick")) return 7;
    if (n > 1 && fork() == 0) { setsid(); if (fork() == 0) execl(a[0], a[0], (char *)0); _exit(0); }
    sleep(60);
}
END
clang "$A/it.c" -o "$A/it" || exit 1
# plays WHAT WORDS CODE STEPS..: with the facts in $facts these run, in a shell of their own. It has to end so, say so, and leave nothing running.
plays() {
    local what="$1" words="$2" wants="$3" code; shift 3
    n=$((n + 1)); T="$A/$n" id="dev.clawban.blood.gate.$$.$n"
    mkdir -p "$T/run/It.app/Contents/MacOS" && cp "$A/it" "$T/run/It.app/Contents/MacOS/it" && echo "$facts" >"$T/facts" || exit 1
    (
        export MEASURE_FAKE="$T/facts" ONCE="${ONCE:-$T/once}"; locked=1
        . scripts/update/gate.sh
        end() { end_ours; ps -o command= -p "${awake:-0}" >"$T/awake"; for pid in $watch $awake; do kill "$pid"; done 2>/dev/null; exit "$1"; }
        "$@"; end 0
    ) >"$T/said" 2>&1
    code=$?
    if [ $code = "$wants" ] && grep -q -- "$words" "$T/said" && ! grep -q "never" "$T/said" && [ -z "$(ps -axo comm= | grep -F "$T/")" ]; then echo "ok    $what"; else failed=1; echo "FAIL  $what: ended with $code"; sed 's/^/        /' "$T/said"; ps -axo pid=,comm= | grep -F "$T/"; fi
}
nothing() { open_gate; begin stay; echo never; }
for one in "locked 0 since 400=the screen isn't locked" "locked ? since 400=nobody can tell whether" "locked 1 since 299=locked for 299 s" "locked 1 since ?=nobody can tell since when" "locked 1 since 400 mic 1=a microphone"; do
    facts="${one%%=*}"; plays "at the start \"$facts\": nothing starts" "STOP  not now: .*${one#*=}" 1 nothing
    [ ! -e "$T/once" ] || { failed=1; echo "FAIL  and it counts as the one run"; }
done
facts="locked 1 since 400"
whole() { open_gate; it quick; echo "it ended with $how"; rest 1; }
plays "locked for long enough: it runs to its end" "it ended with 7" 0 whole
case "$(cat "$T/awake")" in "caffeinate -i -w $$"*) echo "ok    and only the Mac is kept awake, for as long as the script runs" ;; *) failed=1; echo "FAIL  what keeps it awake: $(cat "$T/awake")" ;; esac
ONCE="$T/once" plays "a second time: nothing starts" "ran already" 1 nothing
# In the middle: the app runs, and its helper, which isn't its child any more.
middle() {
    local now="$1"; shift; open_gate; begin stay
    until_ "both run" both
    { sleep 0.5; echo "$now" >"$T/facts.new"; mv "$T/facts.new" "$T/facts"; date +%s >"$T/unlocked"; } &
    "$@"; echo never
}
both() { [ "$(helpers | wc -l)" -ge 2 ]; }
for one in "locked 0 since 400=the screen isn't locked" "locked ? since 400=nobody can tell whether" "locked 1 since 400 mic 1=a microphone"; do
    plays "\"${one%%=*}\" while the app runs: the app and its helper are ended" "STOP  it may not go on: ${one#*=}" 1 middle "${one%%=*}" until_ "its end" gone
done
plays "unlocked while it only waits: the same" "STOP  it may not go on: the screen isn't locked" 1 middle "locked 0 since 400" rest 30
[ $(($(date +%s) - $(cat "$T/unlocked"))) -le 5 ] || { late=75; echo "FAIL  that took longer than 5 s"; }
# Even with nobody watching, a start looks for itself.
unwatched() { open_gate; kill "$watch"; sleep 30 & watch=$!; echo "locked 0 since 400" >"$T/facts"; begin stay; echo never; }
plays "unlocked right before a start: it doesn't start" "STOP  not now: the screen isn't locked" 1 unwatched
# What macOS looks up about the new build as it opens it passes, and it alone: with any one part of it another, the run counts as asked or refused.
. scripts/update/gate.sh
T="$A/log" id=dev.clawban.blood.updates.0a1b2c; mkdir "$T"
line() { echo "2026-03-01 09:00:00.000 Df tccd[650:1] [com.apple.TCC:access] $*"; }
{
    line "REQUEST: tccd_uid=0, sender_pid=394, sender_uid=0, sender_auid=-1, function=TCCAccessRequest, msgID=394.8"
    line "AUTHREQ_CTX: msgID=394.8, function=<private>, service=kTCCServiceDeveloperTool, preflight=yes, query=1, client_dict=(null), daemon_dict=<private>"
    line "AUTHREQ_ATTRIBUTION: msgID=394.8, attribution={accessing={TCCDProcess: identifier=$id, pid=95, auid=501, euid=501, binary_path=/private$T/run/It.app/Contents/MacOS/it}, requesting={TCCDProcess: identifier=com.apple.syspolicyd, pid=394, auid=0, euid=0, binary_path=/usr/libexec/syspolicyd}, },"
    line "AUTHREQ_SUBJECT: msgID=394.8, subject=$id,"
    line "AUTHREQ_RESULT: msgID=394.8, authValue=0, authReason=5, authVersion=1, desired_auth=0, error=(null),"
} >"$T/as-it-is"
# knows WHAT CODE WORDS SED: the same lines after that change.
knows() {
    sed "$4" "$T/as-it-is" >"$T/tcc"
    [ -z "$4" ] || ! cmp -s "$T/as-it-is" "$T/tcc" || { failed=1; echo "FAIL  $1: nothing is changed"; return; }
    judged "$T/tcc" >"$T/said"
    if [ $? = "$2" ] && grep -q "$3" "$T/said"; then echo "ok    $1"; else failed=1; echo "FAIL  $1:"; sed 's/^/        /' "$T/said"; fi
}
knows "macOS looks whether the new build is a developer's tool: it passes" 0 " 0 of them a refusal or a question, and 1 are" ""
while IFS="|" read -r part change; do knows "but not with $part" 1 " 1 of them a refusal or a question, and 0 are" "$change"; done <<'END'
another who asks|s/requesting={TCCDProcess: identifier=com.apple.syspolicyd,/requesting={TCCDProcess: identifier=com.apple.other,/
another service|s/kTCCServiceDeveloperTool/kTCCServiceSystemPolicyAllFiles/
a question instead of a look|s/preflight=yes/preflight=no/
another subject|s/subject=[^,]*,/subject=com.example.other,/
another run's app as the subject|s/subject=\([^,]*\),/subject=\1.more,/
another answer|s/authValue=0/authValue=1/
another reason|s/authReason=5/authReason=4/
the subject said under another number|/AUTHREQ_SUBJECT/s/394\.8/394.88/
the service said under another number|/AUTHREQ_CTX/s/394\.8/394.88/
END
# What the app answers when another track was chosen during the look that found this: Sparkle isn't there, and it is asked as Sparkle asks it.
cat >"$A/found.m" <<'END'
#import "update/native/sparkle.m"
@interface Found : NSObject <State>
@property Stage stage;
@end
@implementation Found
@end
int main(void) {
    for (Stage stage = StageFound; stage <= StageInstalling; stage++) @autoreleasepool {
        ClawbanDriver *driver = [ClawbanDriver new];
        Found *state = [Found new];
        driver.moved = true, state.stage = stage;
        __block Choice said = ChoiceInstall;
        [driver showUpdateFoundWithAppcastItem:nil state:state reply:^(Choice choice) { said = choice; }];
        bool waits = stage == StageInstalling;
        if (said != (waits ? ChoiceSkip : ChoiceDismiss) || driver.let_go != waits) return 1;
    }
}
END
if clang -fobjc-arc -I. -framework AppKit -framework Security -framework ServiceManagement "$A/found.m" -o "$A/found" && "$A/found"; then echo "ok    one that waits already is let go when the track changes meanwhile"; else failed=1; echo "FAIL  what the app answers when the track changes during the look"; fi
exit $((failed ? 1 : late))
