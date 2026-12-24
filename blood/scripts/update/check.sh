#!/bin/bash
# Updates by Sparkle in an app without a window (main.blood): what is offered, fetched, refused and put in. All of it is in a folder of its own, with
# an id, a key and a server on this Mac that are made for the run. Usage: check.sh [--reads]
# --reads stops before anything is unpacked. For all of it, Sparkle starts its installer, so that needs nobody at the Mac, as for a window
# (scripts/drive/play.sh), and ONCE, a file that isn't there yet: it is made as that part starts, and nobody starts it twice by mistake.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
if ! why="$(scripts/facts.py busy)"; then echo "FAIL  busy: $why"; exit 1; fi
scripts/facts.py build update.trial:update-trial || exit 1
[ build/usage -nt scripts/measure/usage.swift ] || swiftc -O scripts/measure/usage.swift -o build/usage || exit 1
sparkle="$(pack/sparkle.sh)" || exit 1
failed=0 id="dev.clawban.blood.updates.$(openssl rand -hex 6)"
[ ${#id} = 38 ] || exit 1
T="$(mktemp -d /tmp/clawban-update.XXXXXX)" && T="$(cd "$T" && pwd -P)" && [ -n "$T" ] || exit 1
# Sparkle writes under the id into the user's own Library. It says there what this run left, and only that goes.
left() {
    local in
    for in in Caches HTTPStorages Preferences Preferences/ByHost "Application Support" "Saved Application State" WebKit Cookies Logs; do ls -d "$HOME/Library/$in/$id"* 2>/dev/null; done
    launchctl list | awk -v id="$id" 'index($3, id) { print "job " $3 }'
}
# Sparkle's own programs of this run, by where they lie: in the app, or in the copy that Sparkle makes of them under the id.
helpers() { ps -axo pid=,comm= | while read -r pid at; do case "$at" in "$T"/*/Autoupdate | "$T"/*/Updater | "$HOME/Library/Caches/$id"/*/Autoupdate | "$HOME/Library/Caches/$id"/*/Updater) echo "$pid $at" ;; esac; done; }
# What macOS noted, since the start, of what this run asked leave for. A line that names the run gives a number, and the answer has only that. It
# ends with 1 when leave was refused or asked for, also by a banner that no process shows, and when the log can't be read.
leave() {
    /usr/bin/log show --start "$since" --style compact --predicate 'process == "tccd" OR process == "syspolicyd" OR subsystem == "com.apple.TCC"' >"$T/tcc" 2>&1 || { echo "the system log can't be read: $(tail -1 "$T/tcc")"; return 1; }
    /usr/bin/python3 -I - "$T/tcc" "$id" "$T" <<'END'
import re, sys
lines = open(sys.argv[1], errors="replace").read().splitlines()
own = sys.argv[2:] + [sys.argv[3].removeprefix("/private")]
asked = {n for line in lines if any(name in line for name in own) for n in re.findall(r"msgID=([\d.]+)", line)}
ours = [line for line in lines if any(name in line for name in own) or any(n in asked for n in re.findall(r"msgID=([\d.]+)", line))]
bad = [line for line in ours if re.search(r"authValue=[01]\b|prompt|den(y|ied)|prevented|refus", line, re.I)]
print(f"{len(ours)} of {len(lines)} lines name this run, {len(bad)} of them a refusal or a question")
print(*ours[:60], sep="\n")
sys.exit(bool(bad))
END
}
end() {
    local code=$? pid at job in
    trap - EXIT INT TERM
    [ -z "${run:-}" ] || kill -9 "$run" 2>/dev/null
    helpers | while read -r pid at; do echo "note  ends Sparkle's $(basename "$at"), $pid"; kill "$pid"; done
    left | sed -n 's/^job //p' | while read -r job; do launchctl remove "$job"; done
    for pid in ${server:-} ${watch:-} ${awake:-}; do kill "$pid" 2>/dev/null; done
    sleep 1
    if leave >"$T/leave"; then sed 's/^/note  leave: /' "$T/leave"; else code=1; echo "STOP  macOS refused or asked for something, or nobody can tell:"; sed 's/^/        /' "$T/leave"; fi
    # Whoever else works on this Mac starts programs too. They are only named.
    echo "note  programs that are new since the start, and not this run's: $(ps -axo pid=,comm= | awk 'NR == FNR { had[$1]; next } !($1 in had) { $1 = ""; print }' "$T/before" - | grep -vF "$T/" | sort | uniq -c | sort -rn | awk '{ $1 = $1; print }' | paste -sd ';' -)"
    echo "note  under the id at the end: $(left | tr '\n' ' ')"
    defaults delete "$id" >/dev/null 2>&1
    left | grep -v "^job " | while read -r in; do rm -rf "$in"; done
    rm -rf "$T"
    if [ -n "$(left; helpers)" ]; then echo "FAIL  something of this run is left:"; left; helpers; exit 1; fi
    echo "ok    nothing of this run is left"
    exit "${1:-$code}"
}
trap end EXIT; trap 'end 1' INT TERM
[ -z "$(left)" ] || { echo "FAIL  there is something under $id already"; trap - EXIT; rm -rf "$T"; exit 1; }
echo "note  under $id at the start: nothing"
ps -axo pid=,comm= >"$T/before"
since="$(date '+%Y-%m-%d %H:%M:%S')"
mkdir "$T/www"
swift -e 'import CryptoKit
let key = Curve25519.Signing.PrivateKey()
print(key.rawRepresentation.base64EncodedString(), key.publicKey.rawRepresentation.base64EncodedString())' >"$T/keys" || exit 1
read -r secret public <"$T/keys" && echo "$secret" >"$T/key"
/usr/bin/python3 -I -u -c 'import functools, http.server as h, os, sys, time
class Quiet(h.SimpleHTTPRequestHandler):
    def log_message(self, *_): pass
    def do_GET(self):
        print(self.path, file=sys.stderr, flush=True)
        if os.path.exists(sys.argv[1] + "/slow"): time.sleep(1.5)
        super().do_GET()
s = h.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=sys.argv[1])); print(s.server_port, flush=True); s.serve_forever()' "$T/www" >"$T/port" 2>"$T/asked" &
server=$!
for _ in {1..50}; do [ -s "$T/port" ] && break; sleep 0.1; done
at="http://127.0.0.1:$(cat "$T/port")"

# app NAME BUILD REQUIREMENT: one with only this program in it.
app() {
    local in="$T/$1/It.app/Contents" pair one
    mkdir -p "$in/MacOS" "$in/Frameworks" && cp build/update-trial "$in/MacOS/it" && ditto "$sparkle/Sparkle.framework" "$in/Frameworks/Sparkle.framework" || exit 1
    plutil -create xml1 "$in/Info.plist"
    for pair in CFBundleExecutable=it "CFBundleIdentifier=$id" CFBundleName=It CFBundlePackageType=APPL "CFBundleShortVersionString=0.1.$2" "CFBundleVersion=$2" \
        "SUFeedURL=$at/feed.xml" "ClawbanBetaFeedURL=$at/beta.xml" "SUPublicEDKey=$public" "ClawbanUpdateRequirement=$3"; do plutil -insert "${pair%%=*}" -string "${pair#*=}" "$in/Info.plist"; done
    for one in SUAllowsAutomaticUpdates SUEnableAutomaticChecks; do plutil -insert $one -bool false "$in/Info.plist"; done
    for one in LSBackgroundOnly SURequireSignedFeed SUVerifyUpdateBeforeExtraction; do plutil -insert $one -bool true "$in/Info.plist"; done
    plutil -insert SUSignedFeedFailureExpirationInterval -integer 0 "$in/Info.plist"
    plutil -insert NSAppTransportSecurity -json '{"NSAllowsLocalNetworking":true}' "$in/Info.plist"
    seal "$1"
}
seal() {
    local in="$T/$1/It.app/Contents"
    echo '<plist version="1.0"><dict><key>com.apple.security.cs.disable-library-validation</key><true/></dict></plist>' >"$T/rights"
    codesign --force --options runtime --sign - "$in/Frameworks/Sparkle.framework" 2>/dev/null && codesign --force --options runtime --entitlements "$T/rights" --sign - "$T/$1/It.app" 2>/dev/null || exit 1
}
# offer NAME BUILD: the feed has that app, both signed with the run's key.
offer() {
    local zip="$T/www/$1.zip" signed
    [ -e "$zip" ] || ditto -c -k --keepParent "$T/$1/It.app" "$zip"
    signed="$("$sparkle/bin/sign_update" --ed-key-file "$T/key" "$zip")" || exit 1
    echo "<rss version=\"2.0\" xmlns:sparkle=\"http://www.andymatuschak.org/xml-namespaces/sparkle\"><channel><item><title>It</title><sparkle:version>$2</sparkle:version><sparkle:shortVersionString>0.1.$2</sparkle:shortVersionString><enclosure url=\"$at/$1.zip\" type=\"application/octet-stream\" $signed/></item></channel></rss>" >"$T/www/feed.xml"
    "$sparkle/bin/sign_update" --ed-key-file "$T/key" "$T/www/feed.xml" >/dev/null || exit 1
}
# Starts a fresh old copy. `is` is how it has to end and what it has to have said.
old() { rm -rf "$T/run" && mkdir "$T/run" && ditto "$T/old/It.app" "$T/run/It.app"; }
is() { if [ "$1" = "$2" ] && grep -q "$3" "$T/run/log"; then echo "ok    $what"; else failed=1; echo "FAIL  $what: ended with $1"; sed 's/^/        /' "$T/run/log"; fi; }
build_is() { local has; has="$(plutil -extract CFBundleVersion raw "$T/run/It.app/Contents/Info.plist")"; if [ "$has" = "$1" ]; then echo "ok    $what"; else failed=1; echo "FAIL  $what: build $has"; fi; }

app new 2 none
app old 1 "cdhash H\"$(codesign -dvvv "$T/new/It.app" 2>&1 | sed -n 's/^CDHash=//p')\""
app other 2 changed
offer new 2
what="a new build that the feed has is found"; old; "$T/run/It.app/Contents/MacOS/it" look >/dev/null; is $? 0 "^found 0.1.2"
what="the same build again is none"; offer new 1; old; "$T/run/It.app/Contents/MacOS/it" look >/dev/null; is $? 2 "^none"
offer new 2; sed -i '' 's/0\.1\.2/0.1.9/' "$T/www/feed.xml"
what="a feed that was changed after it was signed is refused"; old; "$T/run/It.app/Contents/MacOS/it" look >/dev/null; is $? 2 "^refused"
# Sparkle writes down since when a feed is wrong, and by itself takes one as it is after 20 days. The same app without our 0 shows that the day counts.
long() { defaults write "$id" SUInitialFailedFeedSigningValidationDate -date "$(date -u -v-400d '+%Y-%m-%d %H:%M:%S +0000')"; }
what="and still is after more than a year"; long; old; "$T/run/It.app/Contents/MacOS/it" look >/dev/null; is $? 2 "^refused"
what="which Sparkle by itself would offer"; long; old
plutil -remove SUSignedFeedFailureExpirationInterval "$T/run/It.app/Contents/Info.plist" && seal run
"$T/run/It.app/Contents/MacOS/it" look >/dev/null; is $? 0 "^found 0.1.9"
defaults delete "$id" >/dev/null
# The user's stored yes, a feed that asks for it, and Sparkle's own look. The archive isn't there, so that nothing could be unpacked even then.
what="nothing is fetched by itself, though a stored yes and the feed ask for it"
offer new 2; rm "$T/www/new.zip"
sed -i '' 's|<enclosure |<sparkle:criticalUpdate/><sparkle:automaticUpdate>yes</sparkle:automaticUpdate>&|' "$T/www/feed.xml"
"$sparkle/bin/sign_update" --ed-key-file "$T/key" "$T/www/feed.xml" >/dev/null || exit 1
for key in SUAutomaticallyUpdate ClawbanInstallsUpdates; do defaults write "$id" $key -bool true; done
defaults delete "$id" SULastCheckTime 2>/dev/null
old; "$T/run/It.app/Contents/MacOS/it" wait >/dev/null; is $? 0 "^found 0.1.2"
[ "$(grep -v "^ " "$T/run/log" | paste -sd ' ' -)" = "started found 0.1.2" ] && ! grep -q "zip" "$T/asked" || { failed=1; echo "FAIL  $what:"; cat "$T/run/log" "$T/asked"; }
[ "$(defaults read "$id" SUAutomaticallyUpdate)" = 1 ] || { failed=1; echo "FAIL  $what: the stored yes wasn't there"; }
defaults delete "$id" >/dev/null
# Sparkle says nothing of a look of its own that finds nothing. Its end is heard all the same, and nothing stays written down as skipped.
# pressed MODE CODE LINES LOOKS: what Sparkle told, and how often the feed was asked for.
pressed() {
    local before; before="$(grep -c "feed.xml" "$T/asked")"
    old; "$T/run/It.app/Contents/MacOS/it" "$1" >/dev/null; is $? "$2" "^started"
    before="$(grep -v "^ " "$T/run/log" | sed 's/^refused.*/refused/' | tr -d '\n' | tr -s ' ')$(($(grep -c "feed.xml" "$T/asked") - before))"
    [[ "$before" =~ ^$3$4$ ]] || { failed=1; echo "FAIL  $what: $before"; }
}
what="a press while Sparkle looks by itself gets one look of its own"
offer new 1; touch "$T/www/slow"; defaults write "$id" SUSkippedVersion 9
pressed press 2 "started ?busy checking none " 2
! defaults read "$id" SUSkippedVersion >/dev/null 2>&1 || { failed=1; echo "FAIL  $what: a version is still skipped"; }
what="and one while it only finds out when to look the next time"; pressed early 2 "started ?(busy )?checking none " 1
what="and one, too, when Sparkle's own ends in an error"
mv "$T/www/feed.xml" "$T/www/away.xml"; defaults delete "$id" >/dev/null; pressed press 2 "started ?busy checking refused ?" 2
mv "$T/www/away.xml" "$T/www/feed.xml"; rm "$T/www/slow"; defaults delete "$id" >/dev/null
[ "${1:-}" != --reads ] || exit $failed

# From here on Sparkle's installer runs. All of it ends when somebody touches the Mac, when macOS asks something, or when nothing moves any more.
askers() { ps -axo pid=,comm= | grep -E '/(SecurityAgent|UserNotificationCenter|coreautha|universalAccessAuthWarn)$' | sort; }
stop() { echo "STOP  $*"; sed 's/^/        /' "$T/run/log" 2>/dev/null; end 1; }
[ -n "${ONCE:-}" ] && [ ! -e "$ONCE" ] || stop "this part ran already, or ONCE names no file"
why="$(build/usage may)" || stop "not now: $why"
date >"$ONCE" || stop "$ONCE can't be written"
asked="$(askers)"
caffeinate -d -w $$ & awake=$!
build/usage touched $$ >"$T/touched" & watch=$!
calm() {
    kill -0 "$watch" 2>/dev/null || stop "it may not go on: $(cat "$T/touched")"
    [ "$(askers)" = "$asked" ] || stop "macOS asks something. Nobody has answered it"
    ! grep -qiE "authoriz|not permitted|permission" "$T/run/log" 2>/dev/null || stop "macOS refused something"
}
# until_ WHAT COMMAND: waits for it for a minute.
until_() { local from=$SECONDS; while ! "${@:2}"; do calm; [ $((SECONDS - from)) -lt 60 ] || stop "nothing moves: $1"; sleep 0.1; done; }
gone() { ! kill -0 "$run" 2>/dev/null; }
said() { grep -q "$1" "$T/run/log" 2>/dev/null; }
# go COMMAND: a fresh old copy does it, to its end. How it ended is in `how`.
go() { calm; old; "$T/run/It.app/Contents/MacOS/it" "$1" >/dev/null & run=$!; until_ "$what" gone; wait "$run"; how=$?; run=""; }

offer new 2; echo more >>"$T/www/new.zip"
what="an archive that was changed after it was signed is refused"; go fetch; is $how 2 "^refused"
rm "$T/www/new.zip"; offer other 2
what="an app that somebody else signed is refused, though the feed and the archive are right"; go fetch; is $how 2 "it isn't signed by the maker of this app"
sleep 5; what="and doesn't go in when the app has ended"; build_is 1
[ $failed = 0 ] || stop "not as expected, so nothing is put in"
offer new 2
what="the right one is put in, and opened"; go install; until_ "$what" said "^opened"; is 0 0 "^ready"
what="it takes the old one's place"; build_is 2
# All the way from a press while Sparkle is busy by itself: "Checking for updates" doesn't stay.
what="a press while Sparkle is busy leads to the new one, too"; defaults delete "$id" >/dev/null 2>&1; touch "$T/www/slow"
go press; until_ "$what" said "^opened"; is 0 0 "^busy"; build_is 2; rm "$T/www/slow"
# The user pressed, stayed when the app was to quit, and went to the other track: Sparkle's installer has to let go of what it was told to put in.
what="one that is taken back while it waits for the app to quit"; go back; is $how 0 "^quits"
[ "$(grep -cE "^(ready|asked to quit|quits)" "$T/run/log")" = 3 ] || { failed=1; echo "FAIL  $what: it wasn't ready, asked and let go, each once"; }
sleep 10; calm; what="and doesn't go in when the app has ended"; build_is 1
! said "^opened" && [ -z "$(helpers)" ] || { failed=1; echo "FAIL  $what: a new app was opened, or this is left: $(helpers)"; }
defaults delete "$id" >/dev/null 2>&1
# Whoever kills the app between Sparkle's unpacking and our look at the new one: what happens then is only told, not judged.
what="the kill"; offer other 2; calm; old; "$T/run/It.app/Contents/MacOS/it" hold >/dev/null & run=$!
until_ "$what" said "^unpacking"
kill -9 "$run"; wait "$run" 2>/dev/null; run=""
sleep 10; calm
echo "note  the app was killed after: $(grep -v "^ " "$T/run/log" | tail -1). Build $(plutil -extract CFBundleVersion raw "$T/run/It.app/Contents/Info.plist") is there now (1 is the old one)"
exit $failed
