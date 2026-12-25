#!/bin/bash
# The tools that pack/publish.sh and pack/promote.sh use: which certificate signs and whether copies take the app, the notes, the feed, and what is
# read of a key. And older_copies.sh, on releases that are made up. Certificates and keys are made for the run. The keychain isn't asked: `security`, `codesign` and `gh` are stand-ins. Usage: tools_tests.sh
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
pack="$PWD/pack" failed=0
T="$(mktemp -d /tmp/clawban-tools.XXXXXX)" && T="$(cd "$T" && pwd -P)" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT
export CLAWBAN_ED25519_CACHE="$T/ed25519" GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=Mara GIT_AUTHOR_EMAIL=mara@example.invalid GIT_COMMITTER_NAME=Mara GIT_COMMITTER_EMAIL=mara@example.invalid PATH="$T/bin:$PATH" T
mkdir "$T/bin" "$T/certs" "$T/out"
stand_in() { { echo '#!/bin/bash'; cat; } >"$T/bin/$1"; chmod +x "$T/bin/$1"; }
is() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1: $2 instead of $3"; failed=1; fi; }
has() { if [[ "$2" == *"$3"* ]]; then echo "ok    $1"; else echo "FAIL  $1: no $3 in $2"; failed=1; fi; }

# 1. Which certificate. `security` lists those in $LISTED, and gives the text of those in $GIVEN.
NAME="Apple Development: Mara Muster (ZYXWV98765)" TEAM=ABCDE12345
stand_in security <<'END'
case " ${FAIL:-} " in *" $1 "*) exit 1 ;; esac
case "$*" in
    "find-identity -v -p codesigning") n=0; for one in $LISTED; do n=$((n + 1)); echo "  $n) $(cat "$T/certs/$one.sha") \"$(cat "$T/certs/$one.name")\""; done; echo "     $n valid identities found" ;;
    "find-certificate -a -c "*" -p") for one in $GIVEN; do cat "$T/certs/$one"; done ;;
    *) exit 8 ;;
esac
END
# In AHEAD from now.
stand_in date <<<'if [ "$*" = +%s ]; then exec /bin/date "-v+${AHEAD:-0d}" +%s; fi; exec /bin/date "$@"'
# made CERTIFICATE DAYS NAME TEAM..
made() {
    local subject="/CN=$3" one; for one in "${@:4}"; do subject="/OU=$one$subject"; done
    /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -keyout /dev/null -days "$2" -subj "$subject" -out "$T/certs/$1" 2>/dev/null && echo "$3" >"$T/certs/$1.name" &&
        /usr/bin/openssl x509 -noout -fingerprint -sha1 -in "$T/certs/$1" | sed 's/.*=//' | tr -d ':\n' >"$T/certs/$1.sha" || { echo "FAIL  no certificate $1"; exit 1; }
}
made old 100 "$NAME" $TEAM & made new 200 "$NAME" $TEAM & made theirs 300 "$NAME" ZZZZZ99999 & made both 300 "$NAME" $TEAM ZZZZZ99999 & made other 300 "$NAME 2" $TEAM &
wait
# finds WHAT LISTED WANTED [GIVEN]: the certificate WANTED, or words of why none.
finds() {
    local said code=0; said="$(LISTED="$2" GIVEN="${4-$2}" "$pack/certificate.sh" find "$NAME" $TEAM 2>&1)" || code=$?
    if [ -e "$T/certs/$3" ]; then is "$1" "$code $said" "0 $(cat "$T/certs/$3.sha")"; else has "$1" "$code $said" "1 certificate: $3"; fi
    ! grep -qE "Muster|$TEAM" <<<"$said" || { echo "FAIL    it names whose: $said"; failed=1; }
}
finds "the one there is" "old" old
finds "of two the one that lasts longer" "old new" new
finds "  in whatever order" "new old" new
finds "one that is listed twice is one" "old old" old
for one in theirs both other; do finds "beside one that lasts longer, but of another team, of two teams or with another name: $one" "$one old" old; done
for one in theirs both; do finds "only that: none" "$one" "no signing identity with that name and team: 1 with that name, of another team or expired"; done
AHEAD=150d finds "in 150 days, when it has ended: none" old "no signing identity with that name and team: 1 with that name, of another team or expired"
AHEAD=150d finds "  then the other is still good" "old new" new
finds "only one with another name: none" other "no signing identity with that name and team"
finds "no certificate at all" "" "no signing identity with that name and team"
finds "one that can't be read: none, though another could sign" "old new" "a certificate with that name can't be read from the keychain" old
FAIL=find-certificate finds "none can be read" "old" "a certificate with that name can't be read from the keychain"
FAIL=find-identity finds "the keychain says nothing" "old" "the keychain doesn't say"

# 2. Whether copies take the app. `codesign` says of it what is in $BY, $OF, $RULE, and of the program in it $HELPER; it refuses a rule with $REFUSE in it.
stand_in codesign <<'END'
case "$*" in
    *--verbose=2*/helper) printf 'Authority=%s\nTeamIdentifier=%s\n' "$NAME" "$HELPER" >&2 ;;
    *--verbose=2*) printf 'Authority=%s\nAuthority=Apple Root CA\nTeamIdentifier=%s\n' "$BY" "$OF" >&2 ;;
    *" -r- "*) echo "designated => $RULE" ;;
    *--verify*"$REFUSE"*) exit 3 ;;
esac
END
mkdir -p "$T/A.app/Contents/MacOS" && touch "$T/A.app/Contents/MacOS/helper"
own="identifier \"com.example.app\" and anchor apple generic and certificate leaf[subject.CN] = \"$NAME\" and certificate 1[field.1.2.840.113635.100.6.2.1] /* exists */"
# takes WHAT WANTED [NAME=VALUE..]
takes() {
    local said code=0; said="$(env NAME="$NAME" BY="$NAME" OF=$TEAM HELPER=$TEAM RULE="$own" REFUSE=nothing "${@:3}" "$pack/certificate.sh" check "$T/A.app" com.example.app "$NAME" $TEAM 2>&1)" || code=$?
    is "$1" "$code $said" "$2"
}
takes "an app as it has to be" "0 "
takes "one of another team" "1 certificate: A.app is signed by another team" OF=ZZZZZ99999
takes "one of no team" "1 certificate: A.app is signed by another team" "OF=not set"
takes "a program in it of another team" "1 certificate: helper is signed by another team" HELPER=ZZZZZ99999
takes "one by another certificate" "1 certificate: A.app is signed by another certificate" BY=Somebody
takes "one that the oldest copies refuse" "1 certificate: the oldest copies wouldn't take it, by the certificate's name" REFUSE=subject.CN
takes "one that copies refuse by its team" "1 certificate: copies wouldn't take it, by the team" REFUSE=subject.OU
takes "one whose own rule is another" "1 certificate: the app's own rule for its next update isn't what it was" 'RULE=cdhash H"00"'

# 3. What is read of a key: base64 of its 32 bytes, or of Sparkle's older 96, which end in the public half. Nothing prints it.
head -c 32 /dev/urandom | base64 >"$T/key"; head -c 32 /dev/urandom | base64 >"$T/other"
key() { "$pack/ed25519.sh" "$@" 2>&1; }
public="$(key public "$T/key")"
is "the public half of a key has 32 bytes" "$(base64 -d <<<"$public" | wc -c | tr -d ' ')" 32
{ head -c 64 /dev/zero; base64 -d <<<"$public"; } | base64 >"$T/older"
is "the older form has the same" "$(key public "$T/older")" "$public"
for one in "not a key=isn't base64" "$(head -c 31 /dev/zero | base64)=isn't an Ed25519 key"; do
    echo "${one%=isn*}" >"$T/bad"; said="$(key public "$T/bad")" && code=0 || code=$?
    has "what is no key: ${one##*=}" "$code $said" "isn"; is "  it fails, and doesn't print it" "$code $(grep -cF -- "${one%=isn*}" <<<"$said")" "1 0"
done
echo "It" >"$T/file"
sparkle="$("$pack/sparkle.sh")" || exit 1
signature="$("$sparkle/bin/sign_update" --ed-key-file "$T/key" -p "$T/file")"
key verify "$public" "$signature" "$T/file"; is "a signature that Sparkle made is right" $? 0
echo "It." >"$T/changed"
for one in "$public $signature $T/changed" "$(key public "$T/other") $signature $T/file" "$public $(head -c 64 /dev/zero | base64) $T/file" "$public $signature $T/nothing" "x $signature $T/file"; do
    # shellcheck disable=SC2086 # three words
    key verify $one >/dev/null; is "another file, key or signature, or none: not right" $? 1
done
is "what is compiled lies in the folder it is told, once" "$(find "$T/ed25519" -type f | wc -l | tr -d ' ')" 1

# 4. The notes, in a repo with commits of its own. `gh` gives $T/page and $T/latest.
R="$T/repo" && mkdir -p "$R" && cd "$R" && git init -q -b main || exit 1
stand_in gh <<'END'
case "$*" in "api repos/o/r/releases?per_page=100") cat "$T/page" ;; "api repos/o/r/releases/latest") cat "$T/latest" ;; *) exit 8 ;; esac
END
commit() { git commit -q --allow-empty -m "$1" && git rev-parse HEAD; }
# release VERSION COMMIT BUILD PRERELEASE [DRAFT]
release() { jq -nc --arg v "$1" --arg c "$2" --arg b "$3" --argjson p "$4" --argjson d "${5:-false}" '{tag_name: "v\($v)", draft: $d, prerelease: $p, body: "- Old\r\n\r\nApp: blood\r\nBuilt from `\($c)`\(if $b == "" then "" else " (build `\($b)`)" end)."}'; }
page() { cat | jq -s . >"$T/page"; }
notes() { "$pack/notes.sh" 0.1.14 202612200300 "$T/out" "$@"; }
# shows: each part as "BUILD VERSION: item, item".
shows() { perl -0ne 'while (m{<section class="release"(?: data-sparkle-version="(.*?)")?>\n<h4>(.*?)</h4>\n<ul>\n(.*?)\n</ul>\n</section>\n}sg) { my ($b, $v, $i) = ($1 // "-", $2, $3); $i =~ s{</li>\n<li>}{, }g; $i =~ s{</?li>}{}g; print "$b $v: $i;" }' "$T/out/notes.html"; }
before="$(commit "Before the release")" released="$(commit Released)"; commit "Of 12, a" >/dev/null; twelve="$(commit "Of 12, b")"
git switch -q -c side "$released"; elsewhere="$(commit "Not on main")"; git switch -q main
thirteen="$(commit "Of 13 <xml> & \"it's\" ]]>")"; commit "Of 14" >/dev/null
echo '{"tag_name":"beta-feed","draft":false,"prerelease":true,"body":"Always there"}' >"$T/feed"
{ cat "$T/feed"; release 0.1.15 "$thirteen" 1 true true; release 0.1.13 "$thirteen" 202612200200 true; release 0.1.11 "$elsewhere" 5 true; release 0.1.10 0123456 6 true; release 0.1.12 "$twelve" 202612200100 true; release 0.1.9 "$released" "" false; release 0.1.8 "$before" 4 true; release 0.1.7 "$before" "" false; } | page
notes o/r
is "a part for each beta since the last release, without drafts and what isn't an ancestor" "$(shows)" "202612200300 0.1.14: Of 14;202612200200 0.1.13: Of 13 &lt;xml&gt; &amp; &quot;it&#x27;s&quot; ]]&gt;;202612200100 0.1.12: Of 12, b, Of 12, a;"
is "  for its page only what is new" "$(cat "$T/out/notes.md")" "- Of 14"
"$pack/appcast.sh" 0.1.14 202612200300 https://example.invalid/a.zip 'sparkle:edSignature="abc" length="1"' "$T/out/notes.html" >"$T/feed.xml"
field() { xmllint --xpath "string(//*[name()='$1'])" "$T/feed.xml"; }
is "the feed is whole, for macOS 15 and Apple silicon" "$(field sparkle:version) $(field sparkle:shortVersionString) $(field sparkle:minimumSystemVersion) $(field sparkle:hardwareRequirements)" "202612200300 0.1.14 15.0 arm64"
is "  the notes are in it as they are" "$(field description)" "$(cat "$T/out/notes.html")"
"$pack/appcast.sh" 0.1.14 1 https://example.invalid/a.zip "" "$T/out/notes.html" >/dev/null 2>&1; is "  without a signature there is none" $? 1
# As Sparkle shows them: its web view marks the build that the copy has.
cat >"$T/visible.js" <<'END'
ObjC.import("WebKit");
function run([path, installed]) {
  const html = $.NSString.stringWithContentsOfFileEncodingError(path, $.NSUTF8StringEncoding, null);
  const script = `document.querySelectorAll('[data-sparkle-version="${installed}"]').forEach(one => one.classList.add('sparkle-installed-version'));
    document.title = "visible:" + Array.from(document.querySelectorAll('section.release')).filter(one => getComputedStyle(one).display !== 'none').map(one => one.querySelector('h4').textContent).join(' ');`;
  const content = $.WKUserContentController.alloc.init;
  content.addUserScript($.WKUserScript.alloc.initWithSourceInjectionTimeForMainFrameOnly(script, 1, true));
  const config = $.WKWebViewConfiguration.alloc.init;
  config.userContentController = content;
  const view = $.WKWebView.alloc.initWithFrameConfiguration($.NSMakeRect(0, 0, 480, 320), config);
  view.loadHTMLStringBaseURL(html, $());
  for (let i = 0; i < 300; i++) {
    $.NSRunLoop.currentRunLoop.runUntilDate($.NSDate.dateWithTimeIntervalSinceNow(0.1));
    const title = ObjC.unwrap(view.title) || "";
    if (title.startsWith("visible:")) return title.slice(8);
  }
  throw new Error("the page never loaded");
}
END
for one in "202612200200=0.1.14" "202612200100=0.1.14 0.1.13" "202612190000=0.1.14 0.1.13 0.1.12"; do is "a copy of ${one%%=*} sees ${one#*=}" "$(osascript -l JavaScript "$T/visible.js" "$T/out/notes.html" "${one%%=*}")" "${one#*=}"; done
# The last release behind a page full of betas, and one whose build isn't said.
release 0.1.13 "$thirteen" "" true | page; release 0.1.9 "$released" "" false >"$T/latest"; notes o/r
is "the last release is found behind more betas than a page has" "$(shows)" "202612200300 0.1.14: Of 14;- 0.1.13: Of 13 &lt;xml&gt; &amp; &quot;it&#x27;s&quot; ]]&gt;, Of 12, b, Of 12, a;"
rm "$T/latest"; notes o/r; has "no release at all: the oldest beta has its last commit" "$(shows)" "]]&gt;;"
{ release 0.1.13 "$(git rev-parse HEAD)" 7 true; release 0.1.9 "$released" "" false; } | page; notes o/r
has "built once more from the same commit" "$(shows) $(cat "$T/out/notes.md")" "202612200300 0.1.14: Rebuilt from $(git rev-parse --short HEAD);7 0.1.13: Of 14, "
for ((i = 0; i < 101; i++)); do git commit -q --allow-empty -m "Many $i"; done; notes o/r
is "no more than a hundred commits in a part" "$(wc -l <"$T/out/notes.md" | tr -d ' ')" 100
sed 's/App: blood/App: other/' "$T/page" >"$T/new" && mv "$T/new" "$T/page"; notes o/r
is "the first beta of this app: its few sentences, in both" "$(cat "$T/out/notes.md") $(sed -n 's#^<li>\(.*\)</li>$#- \1#p' "$T/out/notes.html" | head -1)" "$(cat "$pack/first-beta.txt") $(head -1 "$pack/first-beta.txt")"
rm "$T/page"; said="$(notes o/r 2>&1 | grep -v "^cat")"; is "GitHub says nothing: no notes" "$? $said" "1 notes: GitHub doesn't say which betas there are"
notes; is "without a repo nobody is asked, and it is the last commit" "$(shows) $(cat "$T/out/notes.md")" "202612200300 0.1.14: Many 100; - Many 100"

# 5. What older copies read, by older_copies.sh, in a repo and with releases of its own. `gh` gives the files in $T/gh/TAG, and "body" there is its page.
O="$T/older-repo" && mkdir -p "$O/blood/scripts/pack" "$O/blood/pack" "$O/scripts/rune" && cp "$pack"/ed25519.* "$O/blood/pack/" && cp "$pack/../scripts/pack/older_copies.sh" "$O/blood/scripts/pack/" || exit 1
printf '    SUPublicEDKey: %s\n' "$public" >"$O/project.yml"; printf '# A key\n%s\n' "$public" >"$O/scripts/rune/manifest-key.pub"
stand_in gh <<'END'
echo "$1 $2" >>"$T/asked"
case "$*" in
    "release view --repo o/r --json tagName --jq .tagName") echo v0.1.9 ;;
    "release view "*" --repo o/r --json body --jq .body") cat "$T/gh/$3/body" ;;
    "release download "*" --repo o/r --pattern "*" --dir "*) cp "$T/gh/$3/$7" "$9/" ;;
    *) exit 8 ;;
esac
END
mkdir -p "$T/gh/beta-feed" "$T/app/Clawban.app/Contents"
# build VERSION BUILD KEY: its release, with an app that is only its Info.plist.
build() {
    mkdir -p "$T/gh/v$1" && printf 'It\r\n\r\nApp: blood\r\n' >"$T/gh/v$1/body" && plutil -create xml1 "$T/app/Clawban.app/Contents/Info.plist" && plutil -insert CFBundleShortVersionString -string "$1" "$T/app/Clawban.app/Contents/Info.plist" &&
        plutil -insert CFBundleVersion -string "$2" "$T/app/Clawban.app/Contents/Info.plist" && plutil -insert SUPublicEDKey -string "$3" "$T/app/Clawban.app/Contents/Info.plist" && rm -f "$T/gh/v$1/Clawban-$1.zip" && (cd "$T/app" && zip -qr "$T/gh/v$1/Clawban-$1.zip" Clawban.app)
}
# manifest CHANNEL TAG VERSION BUILD [KEY]: what TAG has for the channel, signed as the app in rust/ checks it.
manifest() {
    local zip="$T/gh/v$3/Clawban-$3.zip" size sum; size="$(stat -f %z "$zip")" sum="$(shasum -a 256 "$zip" | cut -d' ' -f1)"
    printf 'rune-update-v1\0target\0clawban\0mac\0%s\0%s\0%s\0darwin-aarch64\0%s\0sha256:%s\0' "$1" "$4" "$3" "$size" "$sum" >"$T/message"
    jq -n --arg c "$1" --argjson q "$4" --arg v "$3" --argjson z "$size" --arg h "$sum" --arg s "$("$sparkle/bin/sign_update" --ed-key-file "${5:-$T/key}" -p "$T/message")" '{schema: 1, app: "clawban", artifact: "mac", channel: $c, sequence: $q,
        release: {version: $v, rollout_percent: 100, targets: {"darwin-aarch64": {url: "https://github.com/o/r/releases/download/v\($v)/Clawban-\($v).zip", size: $z, sha256: $h, signature: $s}}}}' >"$T/gh/$2/$1.json"
}
whole() { rm -rf "$T"/gh/v*; build 0.1.9 202612200300 "$public"; build 0.1.10 202612200400 "$public"; manifest beta beta-feed 0.1.10 202612200400; manifest stable v0.1.9 0.1.9 202612200300; }
older() { CLAWBAN_RELEASES_REPO=o/r "$O/blood/scripts/pack/older_copies.sh" "$@" 2>&1; }
whole; : >"$T/asked"; said="$(older)"; is "what older copies read is right on both tracks" "$? $(grep -c '^ok .*the signature holds' <<<"$said")" "0 2"
is "  it only looked and downloaded" "$(sort -u "$T/asked" | paste -sd ';' -)" "release download;release view"
said="$(older v0.1.10)"; is "  a release without a stable.json" "$? $(tail -1 <<<"$said")" "1 FAIL  v0.1.10 has no stable.json"
# wrong WHAT WORDS: after a change to what is there. It ends with these words.
wrong() { local said code=0; said="$(older)" || code=$?; has "  $1" "$code $(tail -1 <<<"$said")" "1 FAIL  $2"; whole; }
edit() { jq "$2" "$T/gh/$1" >"$T/new" && mv "$T/new" "$T/gh/$1"; }
echo "It" >"$T/gh/v0.1.9/body"; wrong "a build that isn't of this app" "stable.json names v0.1.9, which isn't one of this app"
rm -r "$T/gh/v0.1.10"; wrong "a release that is deleted" "beta.json names v0.1.10, which isn't there"
rm "$T/gh/v0.1.10/Clawban-0.1.10.zip"; wrong "a zip that is deleted" "v0.1.10 has no Clawban-0.1.10.zip"
printf x >>"$T/gh/v0.1.9/Clawban-0.1.9.zip"; wrong "another zip" "Clawban-0.1.9.zip isn't the file that stable.json names"
manifest stable v0.1.9 0.1.9 202612200300 "$T/other"; wrong "another key" "stable.json isn't signed with the key that copies have"
for one in '.sequence += 1' '.release.targets["darwin-aarch64"].size += 1' '.release.targets["darwin-aarch64"].sha256 |= "0" + .[1:]' '.release.targets["darwin-aarch64"].signature = ""'; do
    if [[ "$one" = *sha256* ]] && jq -e '.release.targets["darwin-aarch64"].sha256 | startswith("0")' "$T/gh/v0.1.9/stable.json" >/dev/null; then one="${one/\"0\"/\"1\"}"; fi
    edit v0.1.9/stable.json "$one"; wrong "signed, and then $one" "stable.json isn't signed with the key that copies have"
done
cp "$T/gh/beta-feed/beta.json" "$T/gh/v0.1.9/stable.json"; wrong "the beta track's file on the release track" "stable.json isn't the one for all copies on stable"
edit beta-feed/beta.json '.release.rollout_percent = 5'; wrong "one that isn't for all copies" "beta.json isn't the one for all copies on beta"
edit beta-feed/beta.json '.release.targets["darwin-aarch64"].url = "https://example.invalid/a.zip"'; wrong "an address elsewhere" "beta.json names no build of ours by its address"
build 0.1.9 7 "$public"; manifest stable v0.1.9 0.1.9 202612200300; wrong "an app of another build" "the app in Clawban-0.1.9.zip has another CFBundleVersion"
build 0.1.9 202612200300 "$(key public "$T/other")"; manifest stable v0.1.9 0.1.9 202612200300; wrong "an app that knows another key" "the app in Clawban-0.1.9.zip has another SUPublicEDKey"
echo x >"$O/scripts/rune/manifest-key.pub"; wrong "two different keys in the repo" "scripts/rune/manifest-key.pub and project.yml name different keys"
exit $failed
