#!/bin/bash
# Updates by Sparkle in an app without a window (main.blood): what is offered, fetched, refused and put in. All of it is in a folder of its own, with
# an id, a key and a server on this Mac that are made for the run. Usage: check.sh [--reads | --locked]
# --reads stops before anything is unpacked. For all of it, Sparkle starts its installer, so that needs nobody at the Mac, as for a window
# (scripts/drive/play.sh), and ONCE, a file that isn't there yet: it is made as that part starts, and nobody starts it twice by mistake.
# --locked is all of it behind the locked screen, where Sparkle's window takes the focus from nobody: it begins, from the first app on, only when the
# screen has been locked for five minutes, ends all that it started when somebody unlocks it, and stops at the first thing that isn't as expected.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
locked=""
case "${1:-}" in "" | --reads) ;; --locked) locked=1 ;; *) echo "usage: check.sh [--reads | --locked]"; exit 2 ;; esac
[ -z "${MEASURE_FAKE:-}" ] || { echo "FAIL  made-up facts are for a test's script, not for this"; exit 1; }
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
. scripts/update/gate.sh
# The installed Clawban: how many files each of its places has, and a sum of their names, times and sizes. None of them is opened. It may be running,
# and then it writes to its own folder and defaults itself.
theirs() {
    local its=com.sidpremkumar.clawban at
    for at in /Applications/Clawban.app "$HOME/Applications/Clawban.app" "$HOME/Library/Application Support/Clawban" "$HOME/Library/Preferences/$its.plist" "$HOME/Library/Caches/$its" "$HOME/Library/HTTPStorages/$its"; do
        [ ! -e "$at" ] || echo "${at/#$HOME/~}: $(find "$at" 2>/dev/null | wc -l | tr -d ' ') files, $(find "$at" -exec stat -f '%m %z %N' {} + 2>/dev/null | sort | shasum | cut -c1-12)"
    done
    launchctl list | awk -v id="$its" 'index($3, id) { print "job " $3 }' | sort
}
# What macOS noted, since the start, of what this run asked leave for. A line that names the run gives a number, and the answer has only that. It
# ends with 1 when leave was refused or asked for, also by a banner that no process shows, and when the log can't be read.
leave() {
    /usr/bin/log show --start "$since" --style compact --predicate 'process == "tccd" OR process == "syspolicyd" OR subsystem == "com.apple.TCC"' >"$T/tcc" 2>&1 || { echo "the system log can't be read: $(tail -1 "$T/tcc")"; return 1; }
    judged "$T/tcc"
}
end() {
    local code=$? pid at job in
    trap - EXIT INT TERM
    end_ours
    left | sed -n 's/^job //p' | while read -r job; do launchctl remove "$job"; done
    for pid in ${server:-} $watch $awake; do kill "$pid" 2>/dev/null; done
    sleep 1
    if leave >"$T/leave"; then sed 's/^/note  leave: /' "$T/leave"; else code=1; echo "STOP  macOS refused or asked for something, or nobody can tell:"; sed 's/^/        /' "$T/leave"; fi
    if [ -n "$is_open" ]; then
        # A question that is still there is the user's, and nobody here answers it.
        if [ "$(askers)" = "$asked" ]; then echo "note  no question of macOS's is on the screen that wasn't there at the start"; else code=1; echo "STOP  macOS's programs that ask are others than at the start: $(askers | tr '\n' ';')"; fi
    fi
    theirs >"$T/theirs-after"
    if cmp -s "$T/theirs" "$T/theirs-after"; then echo "note  the installed Clawban is as at the start"; else echo "note  of the installed Clawban this is different, < before and > after:"; diff "$T/theirs" "$T/theirs-after" | grep '^[<>]' | sed 's/^/        /'; fi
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
theirs >"$T/theirs"; echo "note  the installed Clawban at the start:"; sed 's/^/        /' "$T/theirs"
since="$(date '+%Y-%m-%d %H:%M:%S')"
[ -z "$locked" ] || open_gate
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
        # Once the feed was read, it is another one, or none.
        for one in ("next.xml", "none.xml"):
            if self.path.startswith("/feed.xml") and os.path.exists(sys.argv[1] + "/" + one): os.replace(sys.argv[1] + "/" + one, sys.argv[1] + ("/feed.xml" if one == "next.xml" else "/away.xml")); one == "none.xml" and os.remove(sys.argv[1] + "/feed.xml")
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
bad() { failed=1; echo "FAIL  $what: $*"; [ -z "$locked" ] || stop "nothing more is tried"; sed 's/^/        /' "$T/run/log"; }
is() {
    if [ "$1" != "$2" ] || ! grep -q "$3" "$T/run/log"; then bad "ended with $1"
    elif grep -E "^(left too early|a notice would have come)" "$T/run/log"; then bad "it ended before the installer did"
    else echo "ok    $what"; fi
}
build_is() { local has; has="$(plutil -extract CFBundleVersion raw "$T/run/It.app/Contents/Info.plist")"; if [ "$has" = "$1" ]; then echo "ok    $what"; else bad "build $has"; fi; }

app new 2 none
app old 1 "cdhash H\"$(codesign -dvvv "$T/new/It.app" 2>&1 | sed -n 's/^CDHash=//p')\""
app other 2 changed
offer new 2
what="a new build that the feed has is found"; old; it look; is $how 0 "^found 0.1.2"
what="the same build again is none"; offer new 1; old; it look; is $how 2 "^none"
offer new 2; sed -i '' 's/0\.1\.2/0.1.9/' "$T/www/feed.xml"
what="a feed that was changed after it was signed is refused"; old; it look; is $how 2 "^refused"
# Sparkle writes down since when a feed is wrong, and by itself takes one as it is after 20 days. The same app without our 0 shows that the day counts.
long() { defaults write "$id" SUInitialFailedFeedSigningValidationDate -date "$(date -u -v-400d '+%Y-%m-%d %H:%M:%S +0000')"; }
what="and still is after more than a year"; long; old; it look; is $how 2 "^refused"
what="which Sparkle by itself would offer"; long; old
plutil -remove SUSignedFeedFailureExpirationInterval "$T/run/It.app/Contents/Info.plist" && seal run
it look; is $how 0 "^found 0.1.9"
defaults delete "$id" >/dev/null
# The user's stored yes, a feed that asks for it, and Sparkle's own look. The archive isn't there, so that nothing could be unpacked even then.
what="nothing is fetched by itself, though a stored yes and the feed ask for it"
offer new 2; rm "$T/www/new.zip"
sed -i '' 's|<enclosure |<sparkle:criticalUpdate/><sparkle:automaticUpdate>yes</sparkle:automaticUpdate>&|' "$T/www/feed.xml"
"$sparkle/bin/sign_update" --ed-key-file "$T/key" "$T/www/feed.xml" >/dev/null || exit 1
for key in SUAutomaticallyUpdate ClawbanInstallsUpdates; do defaults write "$id" $key -bool true; done
defaults delete "$id" SULastCheckTime 2>/dev/null
old; it wait; is $how 0 "^found 0.1.2"
[ "$(grep -v "^ " "$T/run/log" | paste -sd ' ' -)" = "started found 0.1.2" ] && ! grep -q "zip" "$T/asked" || bad "this was asked for: $(tr '\n' ' ' <"$T/asked")"
[ "$(defaults read "$id" SUAutomaticallyUpdate)" = 1 ] || bad "the stored yes wasn't there"
defaults delete "$id" >/dev/null
# Sparkle says nothing of a look of its own that finds nothing. Its end is heard all the same, and nothing stays written down as skipped.
# pressed MODE CODE LINES LOOKS: what Sparkle told, and how often the feed was asked for.
pressed() {
    local before; before="$(grep -c "feed.xml" "$T/asked")"
    old; it "$1"; is $how "$2" "^started"
    before="$(grep -v "^ " "$T/run/log" | sed 's/^refused.*/refused/' | tr -d '\n' | tr -s ' ')$(($(grep -c "feed.xml" "$T/asked") - before))"
    [[ "$before" =~ ^$3$4$ ]] || bad "$before"
}
what="a press while Sparkle looks by itself gets one look of its own"
offer new 1; touch "$T/www/slow"; defaults write "$id" SUSkippedVersion 9
pressed press 2 "started ?busy checking none " 2
! defaults read "$id" SUSkippedVersion >/dev/null 2>&1 || bad "a version is still skipped"
what="and one while it only finds out when to look the next time"; pressed early 2 "started ?(busy )?checking none " 1
what="and one, too, when Sparkle's own ends in an error"
mv "$T/www/feed.xml" "$T/www/away.xml"; defaults delete "$id" >/dev/null; pressed press 2 "started ?busy checking refused ?left" 2
mv "$T/www/away.xml" "$T/www/feed.xml"; rm "$T/www/slow"; defaults delete "$id" >/dev/null
# Of the newer build there is no archive, so that nothing could be unpacked.
what="a press after one was found gets the newer one that is out by then"
offer new 3; mv "$T/www/feed.xml" "$T/www/next.xml"; offer new 2; mv "$T/www/new.zip" "$T/away.zip"
pressed again 2 "started ?checking found 0.1.2checking found 0.1.3downloading 0(downloading 100)?refused ?left" 2
what="  the same one when there is no other"; offer_same() { mv "$T/away.zip" "$T/www/new.zip"; offer new 2; mv "$T/www/new.zip" "$T/away.zip"; }
offer_same; pressed again 2 "started ?checking found 0.1.2checking found 0.1.2downloading 0(downloading 100)?refused ?left" 2
# zips NUMBER: how often the archive was asked for since the last time.
zips() { local n; n="$(grep -c zip "$T/asked")"; [ $((n - asked)) = "$1" ] || bad "an archive was asked for $((n - asked)) times"; asked=$n; }
asked="$(grep -c zip "$T/asked")"
what="  the one from before when the feed can't be read by then, fetched once"
: >"$T/www/none.xml"; pressed again 2 "started ?checking found 0.1.2checking found 0.1.2downloading 0(downloading 100)?refused ?left" 2; zips 1
what="  the same when somebody changed the feed after it was signed"
offer_same; sed 's/0\.1\.2/0.1.9/' "$T/www/feed.xml" >"$T/www/next.xml"; pressed again 2 "started ?checking found 0.1.2checking found 0.1.2downloading 0(downloading 100)?refused ?left" 2; zips 1
what="  and none when the feed has none any more"
offer new 1; mv "$T/www/feed.xml" "$T/www/next.xml"; offer_same; pressed again 2 "started ?checking found 0.1.2checking none " 2; zips 0
what="  and that also when Sparkle looks by itself first"
offer new 1; mv "$T/www/feed.xml" "$T/www/next.xml"; offer_same; pressed busy 2 "started ?checking found 0.1.2busy checking none " 3; zips 0
what="  and the one from before when neither look can read the feed"
offer_same; : >"$T/www/none.xml"; pressed busy 2 "started ?checking found 0.1.2busy checking found 0.1.2downloading 0(downloading 100)?refused ?left" 3; zips 1
mv "$T/away.zip" "$T/www/new.zip"; defaults delete "$id" >/dev/null 2>&1
[ "${1:-}" != --reads ] || exit $failed

# From here on Sparkle's installer runs. All of it ends when somebody touches the Mac, when macOS asks something, or when nothing moves any more.
[ $failed = 0 ] || stop "not as expected, so nothing is put in"
[ -n "$locked" ] || open_gate
said() { grep -q "$1" "$T/run/log" 2>/dev/null; }
# go COMMAND: a fresh old copy does it.
go() { old; it "$1"; }

offer new 2; echo more >>"$T/www/new.zip"
what="an archive that was changed after it was signed is refused"; go fetch; is $how 2 "^refused"
rm "$T/www/new.zip"; offer other 2
what="an app that somebody else signed is refused, though the feed and the archive are right"; go fetch; is $how 2 "it isn't signed by the maker of this app"
idle() { [ -z "$(helpers)" ]; }
until_ "Sparkle's installer without its archive" idle; rest 5; what="and doesn't go in when the app has ended"; build_is 1
# An update is looked at before it is unpacked. ends_so COMMAND CODE WORDS: the app ends in that way, and the old build stays.
ends_so() { go "$1"; is $how "$2" "$3"; until_ "$what" idle; rest 5; build_is 1; }
what="nor when the app ends at once"; ends_so now 2 "it isn't signed by the maker of this app"
what="nor with only the look after unpacking"; ends_so second 2 "it isn't signed by the maker of this app"
what="nor when the app ends during the look"; go midway; is $how 137 "^killed while we look"
idle && ! left | grep -q "^job" || bad "the installer had begun: $(helpers) $(left | grep "^job")"
rest 10; build_is 1
what="and it is never unpacked"; ends_so killed 2 "it isn't signed by the maker of this app"
! said "^killed" || bad "it was unpacked"
[ $failed = 0 ] || stop "not as expected, so nothing is put in"
offer new 2
what="the right one is put in, and opened"; go install; until_ "$what" said "^opened"; is 0 0 "^ready"
what="it takes the old one's place"; build_is 2
# The user pressed, stayed when the app was to quit, and went to the other track: Sparkle's installer has to let go of what it was told to put in. It is
# told so by the same reply that told it to.
what="one that is taken back while it waits for the app to quit"; defaults delete "$id" >/dev/null 2>&1; go back; is $how 0 "^quits"
[ "$(grep -cE "^(ready|asked to quit|quits)" "$T/run/log")" = 3 ] || bad "it wasn't ready, asked and let go, each once"
rest 10; what="and doesn't go in when the app has ended"; build_is 1
! said "^opened" && [ -z "$(helpers)" ] || bad "a new app was opened, or this is left: $(helpers)"
what="nor when the app ends as soon as it is taken back"; defaults delete "$id" >/dev/null 2>&1; ends_so leaves 0 "^asked to quit"
defaults delete "$id" >/dev/null 2>&1
# All the way from a press while Sparkle is busy by itself: "Checking for updates" doesn't stay.
what="a press while Sparkle is busy leads to the new one, too"; defaults delete "$id" >/dev/null 2>&1; touch "$T/www/slow"
go press; until_ "$what" said "^opened"; is 0 0 "^busy"; build_is 2; rm "$T/www/slow"
defaults delete "$id" >/dev/null 2>&1
exit $failed
