#!/bin/bash
# Runs pack/publish.sh and pack/promote.sh in a made-up repo: with a stand-in for gh that keeps "releases" in a folder, an origin on this Mac, a key
# made for the run, eight programs that do nothing and a certificate that nobody has. The scripts are the real ones, but for three lines: the
# id is com.example.clawban, an app signed ad hoc counts as one of the team ABCDE12345, and what an update's signature needs is only that id.
# Nothing is started, and nothing leaves this Mac. Usage: publish_tests.sh
set -uo pipefail
cd "$(dirname "$0")/../../.." || exit 1
root="$PWD" failed=0
T="$(mktemp -d /tmp/clawban-publish.XXXXXX)" && T="$(cd "$T" && pwd -P)" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT
SHA1=0123456789ABCDEF0123456789ABCDEF01234567 NAME="Apple Development: Mara Muster (ZYXWV98765)" TEAM=ABCDE12345
ok() { echo "ok    $1"; }
no() { echo "FAIL  $1"; }
export CLAWBAN_ED25519_CACHE="$T/ed25519" GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=Mara GIT_AUTHOR_EMAIL=mara@example.invalid GIT_COMMITTER_NAME=Mara GIT_COMMITTER_EMAIL=mara@example.invalid
sparkle="$(blood/pack/sparkle.sh)" || exit 1

# The world that each case gets a copy of: repo/, origin/, bin/ first on the PATH, gh/ with what is published.
B="$T/base" R="$T/base/repo"
mkdir -p "$B/bin" "$B/gh" "$R/blood/scripts" "$R/blood/data" "$R/blood/build_id"
cp -R blood/pack "$R/blood/" && cp blood/scripts/check.sh "$R/blood/scripts/" || exit 1
# once FILE OLD NEW: that is there once.
once() { [ "$(grep -cF -- "$2" "$R/blood/pack/$1")" = 1 ] && OLD="$2" NEW="$3" perl -pi -e 's/\Q$ENV{OLD}\E/$ENV{NEW}/' "$R/blood/pack/$1" || { no "$1 has no one line with $2"; exit 1; }; }
once pack.sh "    id=com.sidpremkumar.clawban" "    id=com.example.clawban"
once pack.sh 'anchor apple generic and identifier \"$id\" and certificate 1[field.1.2.840.113635.100.6.2.1] exists and certificate leaf[field.1.2.840.113635.100.6.1.12] exists and certificate leaf[subject.OU] = \"${PACK_TEAM:-}\"' 'identifier \"$id\"'
once check.sh "*adhoc*) whose=none" "*adhoc*) whose=$TEAM"
# clawban-gate is in Swift, and has a script that builds it.
mkdir "$R/blood/link" && printf '#!/bin/bash\ncp %q "$2"\n' "$T/program" >"$R/blood/link/build.sh" && chmod +x "$R/blood/link/build.sh" || exit 1
echo build/ >"$R/blood/.gitignore"; echo 'pub const BUILD: str = "dev"' >"$R/blood/build_id/build_id.blood"
new_key() { head -c 32 /dev/urandom | base64 >"$1"; }
new_key "$B/key"; new_key "$B/other"
public="$(blood/pack/ed25519.sh public "$B/key")" || exit 1
# The same key in Sparkle's older form: what Ed25519 makes of the 32 bytes, and the public half.
{ base64 -d <"$B/key" | shasum -a 512 | perl -ne '@b = unpack "C*", pack "H128", $_; $b[0] &= 248; $b[31] = $b[31] & 127 | 64; print pack "C*", @b'; base64 -d <<<"$public"; } | base64 >"$B/older-form"
TEXT="- Cards <move> & stay"$'\n'"- Faster"
printf 'After v0.1.0\n%s\n' "$TEXT" >"$R/blood/pack/release.txt"
cat >"$R/project.yml" <<END
    SUFeedURL: https://example.invalid/stable.xml
    ClawbanBetaFeedURL: https://example.invalid/beta.xml
    SUPublicEDKey: $public
    CODE_SIGN_IDENTITY: "$NAME"
    DEVELOPMENT_TEAM: $TEAM
END
stand_in() { { echo '#!/bin/bash'; cat; } >"$1"; chmod +x "$1"; }
# Which certificate, and whether installed copies take the app. Both say more than may get into a log.
stand_in "$R/blood/pack/certificate.sh" <<END
echo "$NAME, $SHA1" >&2; case " \${FAIL:-} " in *" certificate-\$1 "*) exit 1 ;; esac; [ "\$1" != find ] || echo $SHA1
END
# Signs ad hoc for the certificate, and can only do that.
stand_in "$B/bin/codesign" <<END
for a in "\$@"; do
    if [ "\$a" = $SHA1 ]; then case " \${FAIL:-} " in *" codesign "*) echo 'Warning: no chain for signer "$NAME"' >&2; echo "$SHA1: errSecInternalComponent" >&2; exit 1 ;; esac; a=-; fi
    set -- "\$@" "\$a"; shift
done
exec /usr/bin/codesign "\$@"
END
stand_in "$B/bin/gh" <<'END'
printf '%q ' "$@" >>"$W/calls"; echo >>"$W/calls"
case " ${FAIL_ONCE:-} " in *" gh-$1-$2 "*) if [ ! -e "$W/failed-$1-$2" ]; then : >"$W/failed-$1-$2"; [ "$1 $2" != "release upload" ] || rm -f "$W/gh/$3/appcast.xml"; exit 1; fi ;; esac
case " ${FAIL:-} " in *" gh-$1-$2 "*) [ "$1 $2" != "release upload" ] || rm -f "$W/gh/$3/appcast.xml"; exit 1 ;; esac
G="$W/gh" tag="$3"; list() { for d in "$G"/*/; do [ ! -d "$d" ] || jq --arg has "$(ls "$d")" '.assets = [$has | split("\n")[] | {name: .}]' "$d/about.json"; done | jq -s 'sort_by(.n) | reverse'; }
set_to() { jq "${@:2}" "$G/$1/about.json" >"$G/new" && mv "$G/new" "$G/$1/about.json"; }
jq=. notes="" pre=false at="" pattern=()
for ((i = 1; i <= $#; i++)); do n=$((i + 1)); case "${!i}" in --jq) jq="${!n}" ;; --notes-file) notes="$(cat "${!n}")" ;; --prerelease) pre=true ;; --dir) at="${!n}" ;; --pattern) pattern+=("${!n}") ;; esac; done
case "$1 $2" in
    "auth status") ;;
    "api "*/latest) list | jq -e '[.[] | select(.prerelease | not)][0]' >"$W/latest" && jq -r "$jq" "$W/latest" ;;
    "api "*) list | jq -r "$jq" ;;
    "release view") [ -d "$G/$tag" ] ;;
    "release create" | "release upload")
        if [ "$2" = create ]; then mkdir "$G/$tag" && jq -n --arg t "$tag" --arg b "$notes" --argjson p $pre --argjson n "$(ls "$G" | wc -l)" '{tag_name: $t, body: $b, prerelease: $p, draft: false, n: $n}' >"$G/$tag/about.json"; fi
        for one in "${@:4}"; do case "$one" in --*) break ;; esac; cp "$one" "$G/$tag/" || exit 1; done ;;
    "release edit") set_to "$tag" --arg b "$notes" '.prerelease = false | .body = $b' ;;
    "release download") for one in "${pattern[@]}"; do cp "$G/$tag/$one" "$at/" || exit 1; done ;;
    *) exit 8 ;;
esac
END
wanted="$(sed -n 's/^WANTED="\(.*\)"$/\1/p' blood/scripts/check.sh)"
stand_in "$B/bin/blood" <<<"case \"\$1\" in --version) echo '$wanted' ;; --db) cp '$T/program' \"\${!#}\" ;; esac"
echo 'int main(void) { return 0; }' >"$T/one.c" && clang -arch arm64 -mmacosx-version-min=15.0 "$T/one.c" -o "$T/program" || exit 1
# Sparkle's own, and with "feed" in FAIL one that changes a byte of the feed after it is signed, or with "offer" what it offers before that.
mkdir -p "$R/blood/build/sparkle/2.10.1/bin" && ln -s "$sparkle/Sparkle.framework" "$R/blood/build/sparkle/2.10.1/Sparkle.framework"
stand_in "$R/blood/build/sparkle/2.10.1/bin/sign_update" <<END
case " \${FAIL:-} \${!#}" in *" offer "*.xml) sed -i '' 's/Clawban-0.1.2.zip/Clawban-0.1.1.zip/' "\${!#}" ;; esac
'$sparkle/bin/sign_update' "\$@" || exit 1
case " \${FAIL:-} \${!#}" in *" feed "*.xml) sed -i '' 's/<title>Clawban</<title>Clawbam</' "\${!#}" ;; *" zip "*.zip) printf x >>"\${!#}" ;; esac
END
touch "$B/calls" && git init -q --bare -b main "$B/origin" && git -C "$R" init -q -b main && git -C "$R" add -A && git -C "$R" commit -qm "Earlier" && git -C "$R" commit -q --allow-empty -m "Boards <open> & close at once" &&
    git -C "$R" remote add origin ../origin && git -C "$R" push -q origin main || exit 1

# in_world SCRIPT ARGS..: runs it in this case's world, $W. What it says is in $W/said.
in_world() { local script="$1"; shift; (cd "$W/repo" && W="$W" PATH="$W/bin:$PATH" TMPDIR="$W/tmp" BLOOD="$W/bin/blood" CLAWBAN_RETRY_WAIT=0 CLAWBAN_SPARKLE_KEY_FILE="$W/${KEY:-key}" "blood/pack/$script" "$@") >"$W/said" 2>&1; }
writes() { grep -E '^release (create|upload|edit) ' "$W/calls" 2>/dev/null | cut -d' ' -f1-3; }
# Nothing of whose certificate it is, nothing of the key, and nothing left behind.
clean() {
    ! grep -qiE "Muster|ZYXWV98765|$SHA1" "$W/said" && ! grep -qF -e "$(cat "$W/key")" -e "$(cat "$W/other")" "$W/said" "$W/calls" && [ -z "$(find "$W/tmp" -mindepth 1 -maxdepth 1 -not -name 'xcrun*')" ] && [ -z "$(find "$W" -name '*.app' -not -path '*/sparkle/*')" ]
}
# state: every release with its files, the branches and tags here and at the origin, and what changed in the repo.
state() { (cd "$W" && find gh -type f -exec shasum {} + | sort; git -C origin for-each-ref; git -C repo for-each-ref; git -C repo status --porcelain); }
# fine WHAT COMMAND..: all of it is so. stops WORDS COMMAND..: it ends with them, nothing was uploaded, and all is as before.
says() { if "${@:2}"; then ok "$1"; else no "$1"; sed 's/^/        /' "$W/said"; writes; fi; }
fine() { "$@" && clean; }
stops() { local words="$1" was; was="$(state)"; shift; if in_world "$@"; then return 1; fi; grep -q -- "$words" "$W/said" && [ -z "$(writes)" ] && [ "$(state)" = "$was" ] && clean; }
at() { git -C "$W/repo" "$@" >/dev/null 2>&1; }
# copy FROM TO: a world of its own, whose programs are links to those of FROM. macOS looks at a program's file the first time it starts, for up to a
# second on a busy Mac, and a copy is a new file to it: with a link that is once for all cases. No case writes into one, as the end looks.
copy() { cp -Rc "$1" "$2" && (cd "$1" && find . -type f -perm -u+x -not -path '*/hooks/*') | while IFS= read -r one; do ln -f "$1/$one" "$2/$one" || exit 1; done; }
programs() { (cd "$1" && find . -type f -perm -u+x -not -path '*/hooks/*' -exec shasum {} + | sort); }
n=0 running=()
# case_of WHAT COMMAND..: in a copy of the world $B, four at a time: the next begins as soon as one of them ends, not when all four have. What they
# say comes in this order.
case_of() {
    n=$((n + 1)); local mine="$T/$n" one left
    (copy "$B" "$mine" && mkdir "$mine/tmp" && W="$mine" && says "$@" >"$T/said$n"; [ -s "$T/said$n" ] || no "$1: said nothing" >"$T/said$n"; rm -rf "$mine") &
    running+=($!)
    while [ ${#running[@]} -ge 4 ]; do
        left=()
        for one in "${running[@]}"; do ! kill -0 "$one" 2>/dev/null || left+=("$one"); done
        running=(${left[@]+"${left[@]}"})
        [ ${#running[@]} -lt 4 ] || sleep 0.1
    done
}

signed_by() { local f="$2" l s; l="$(sed -n 's/^length: //p' "$f")" s="$(sed -n 's/^edSignature: //p' "$f")"; head -c "$l" "$f" >"$W/first" && "$root/blood/pack/ed25519.sh" verify "$1" "$s" "$W/first"; }
signed_by_app() { signed_by "$public" "$1"; }
beta() {
    in_world publish.sh && [ "$(writes | paste -sd ';' -)" = "release create v0.1.2;release create beta-feed;release upload beta-feed" ] && [ "$(ls "$W/gh/v0.1.2" | paste -sd ' ' -)" = "Clawban-0.1.2.zip about.json appcast.xml" ] &&
        [ "$(ls "$W/gh/beta-feed" | paste -sd ' ' -)" = "about.json appcast.xml" ] && cmp "$W/gh/v0.1.2/appcast.xml" "$W/gh/beta-feed/appcast.xml" && signed_by_app "$W/gh/beta-feed/appcast.xml" &&
        jq -r .body "$W/gh/v0.1.2/about.json" | grep -qx "App: blood" && jq -r .body "$W/gh/v0.1.2/about.json" | grep -q "Built from \`$(git -C "$W/repo" rev-parse HEAD)\`" && [ "$(jq .prerelease "$W/gh/v0.1.2/about.json")" = true ]
}
# text LINES: what the next release says of itself, on main.
text() { printf '%s\n' "$@" >"$W/repo/blood/pack/release.txt" && at add -A && at commit -qm Text && at push -q origin main; }
# The same world with a release and a beta in it, made once. The beta before it is of the time when older copies got files of their own, as is what they read on the beta track.
base_programs="$(programs "$B")"
P="$T/published" && copy "$B" "$P" && mkdir "$P/tmp" "$P/gh/v0.1.0" "$P/gh/v0.1.1" "$P/gh/beta-feed" &&
    jq -n --arg b "App: blood"$'\r\n'"Built from \`$(git -C "$R" rev-parse HEAD^)\`." '{tag_name: "v0.1.0", body: $b, prerelease: false, draft: false, n: -1}' >"$P/gh/v0.1.0/about.json" && echo '{"tag_name":"v0.1.1","body":"It\r\nApp: blood\r\n","prerelease":true,"draft":false,"n":0}' >"$P/gh/v0.1.1/about.json" &&
    echo '{"tag_name":"beta-feed","body":"","prerelease":true,"draft":false,"n":-9}' >"$P/gh/beta-feed/about.json" && echo '{"channel": "beta",  "sequence": 1}' | tee "$P/older.beta" >"$P/gh/beta-feed/beta.json" &&
    echo '{"channel": "stable",  "sequence": 1, "signature": "x"}' | tee "$P/older" >"$P/gh/v0.1.1/stable.json" && W="$P" in_world publish.sh && : >"$P/calls" && rm -r "$P/tmp" || { no "no beta to begin with: $(cat "$P/said")"; exit 1; }
published_programs="$(programs "$P")"
case_of "a beta: its prerelease first, the feed of the beta track last, and its app takes the feed" fine beta
# told WORDS NOT: the page of the beta and both feeds have these words, and not those.
told() { local f; for f in v0.1.2/about.json v0.1.2/appcast.xml beta-feed/appcast.xml; do grep -qF "$1" "$W/gh/$f" && ! grep -qF "$2" "$W/gh/$f" || return 1; done; }
first() { in_world publish.sh && told "To go back to the older app" "close at once" && signed_by_app "$W/gh/v0.1.2/appcast.xml"; }
case_of "the first one says what it is and how to go back, in place of its commits" fine first
B="$P" case_of "  one after it lists its commits" told "close at once" "To go back to the older app"
untouched() { cmp "$W/older.beta" "$W/gh/beta-feed/beta.json" && ! ls "$W"/gh/v0.1.2/*.json | grep -v about; }
B="$P" case_of "  what older copies read on the beta track stays as it is, and the beta has nothing for them" untouched
unknown() { FAIL="gh-api-repos/sidpremkumar/clawban/releases?per_page=100" stops "which betas there are" publish.sh; }
case_of "GitHub doesn't say whether there was one: no beta" unknown
in_zip() { in_world publish.sh && mkdir "$W/look" && ditto -x -k "$W/gh/v0.1.2/Clawban-0.1.2.zip" "$W/look" && for pair in "CFBundleIdentifier=com.example.clawban" "CFBundleDisplayName=Clawban" "CFBundleURLTypes.0.CFBundleURLSchemes.0=clawban" "SUPublicEDKey=$public" "SUFeedURL=https://example.invalid/stable.xml"; do
    [ "$(plutil -extract "${pair%%=*}" raw "$W/look/Clawban.app/Contents/Info.plist")" = "${pair#*=}" ] || return 1; done || return 1; [ "$(codesign -d --entitlements - --xml "$W/look/Clawban.app" 2>/dev/null | grep -o '<key>[^<]*')" = "<key>com.apple.security.device.audio-input" ] && rm -rf "$W/look"; }
case_of "it has the release's name, links, feeds and key, and may only hear" fine in_zip
# dry TEAM FILES: without the release key on this Mac, and nothing gets to its place. The app in the zip is one for development, and takes the feed by a key that isn't the release's.
dry() {
    KEY=nothing in_world publish.sh --dry-run --out "$W/out" --team "$1" && [ ! -e "$W/nothing" ] && [ -z "$(writes)" ] && [ "$(ls "$W/out" | paste -sd ' ' -)" = "$2" ] && ditto -x -k "$W"/out/*.zip "$W/look" || return 1
    has() { plutil -extract "$1" raw "$W/look/Clawban.app/Contents/Info.plist"; }
    [ "$(has CFBundleIdentifier) $(has CFBundleURLTypes.0.CFBundleURLSchemes.0)" = "dev.clawban.blood.pack clawban-pack" ] && [ "$(has SUPublicEDKey)" != "$public" ] && signed_by "$(has SUPublicEDKey)" "$W/out/appcast.xml" && rm -rf "$W/look"
}
# The real check.sh whole, for such an app does have an entitlement more.
# Into a file of its own: the one there is a link.
without_one() { rm "$W/repo/blood/pack/check.sh" && cp "$root/blood/pack/check.sh" "$W/repo/blood/pack/" && at commit -qam Check && dry none "Clawban-0.1.3.zip appcast.xml"; }
case_of "a dry run without a certificate: an app for development and a signed feed, with a key of its own" fine without_one
with_certificate() { export PACK_SIGN=$SHA1; dry $TEAM "Clawban-0.1.2.zip appcast.xml"; }
case_of "a dry run with one: the same" fine with_certificate
dirty() { echo >>"$W/repo/project.yml"; stops "aren't committed" "$1"; }
ahead() { at commit --allow-empty -qm Mine; stops "isn't on origin/main" "$1"; }
no_login() { FAIL=gh-auth-status stops "isn't logged in" "$1"; }
no_key() { KEY=nothing stops "isn't on this Mac" publish.sh; }
for one in publish.sh promote.sh; do
    case_of "$one with something not committed: nothing" dirty $one
    case_of "$one from a commit that isn't on main: nothing" ahead $one
    case_of "$one without a login at GitHub: nothing" no_login $one
done
export FAIL="" KEY=""
case_of "without the key: no beta" no_key
older_key() { mv "$W/older-form" "$W/key" && beta; }
case_of "with the key in Sparkle's older form: a beta, and its app takes the feed" fine older_key
wrong_key() { KEY=other stops "isn't the key of" publish.sh; }
case_of "with another key: no beta" wrong_key
again() { at tag v0.1.2 && at push -q origin v0.1.2 && stops "published already" publish.sh; }
B="$P" case_of "a second time: no beta" again
beta_retry() {
    FAIL_ONCE=gh-release-upload in_world publish.sh && [ "$(writes | paste -sd ';' -)" = "release create v0.1.2;release create beta-feed;release upload beta-feed;release upload beta-feed" ] &&
        cmp "$W/gh/v0.1.2/appcast.xml" "$W/gh/beta-feed/appcast.xml" && signed_by_app "$W/gh/beta-feed/appcast.xml"
}
case_of "a transient error while replacing beta-feed is retried and leaves the feed intact" fine beta_retry
beta_recover() {
    ! FAIL=gh-release-upload in_world publish.sh && [ ! -e "$W/gh/beta-feed/appcast.xml" ] && [ -e "$W/gh/v0.1.2/appcast.xml" ] &&
        at tag v0.1.2 && at push -q origin v0.1.2 && : >"$W/calls" && in_world publish.sh &&
        [ "$(writes | paste -sd ';' -)" = "release upload beta-feed" ] && cmp "$W/gh/v0.1.2/appcast.xml" "$W/gh/beta-feed/appcast.xml" && signed_by_app "$W/gh/beta-feed/appcast.xml"
}
case_of "when beta-feed upload failed after creating the tag, re-running publish.sh finishes beta-feed" fine beta_recover
no_downgrade() {
    at tag v0.1.2 && at push -q origin v0.1.2 && at commit -q --allow-empty -m Newer && at push -q origin main && in_world publish.sh &&
        at checkout -q HEAD^ && : >"$W/calls" && stops "published already" publish.sh && cmp "$W/gh/v0.1.3/appcast.xml" "$W/gh/beta-feed/appcast.xml"
}
B="$P" case_of "re-running publish.sh on an older commit never downgrades beta-feed" no_downgrade
fails() { FAIL="$1" stops "$2" publish.sh; }
case_of "no usable certificate: no beta" fails certificate-find "no certificate that"
case_of "codesign refuses: no beta, and it isn't said whose certificate it is" fails codesign "codesign refused .*the certificate"
case_of "installed copies wouldn't take it: no beta" fails certificate-check "wouldn't take"
case_of "a byte of the feed changed after it was signed: no beta" fails feed "signature of the feed"
case_of "the zip changed after it was signed: no beta" fails zip "signature of its own zip"
case_of "a feed that offers another zip: no beta" fails offer "the feed offers something else"
other_team() { export PACK_SIGN=$SHA1; stops "isn't the team of project.yml" publish.sh --dry-run --out "$W/out" --team ZZZZZ99999; }
case_of "a dry run for another team: nothing" other_team

B="$P"
released() {
    at tag v0.1.2 && at push -q origin v0.1.2 && at commit -q --allow-empty -m Later && at push -q origin main && in_world promote.sh && [ "$(writes | paste -sd ';' -)" = "release upload v0.1.2;release edit v0.1.2" ] && signed_by_app "$W/gh/v0.1.2/appcast.xml" &&
        [ "$(jq .prerelease "$W/gh/v0.1.2/about.json")" = false ] && jq -r .body "$W/gh/v0.1.2/about.json" | grep -q "Promoted at \`$(git -C "$W/repo" rev-parse HEAD)\`" &&
        jq -r .body "$W/gh/v0.1.2/about.json" | grep -qx "App: blood" && cmp "$W/older" "$W/gh/v0.1.2/stable.json" && : >"$W/calls" && in_world promote.sh && grep -q "released already" "$W/said" && [ -z "$(writes)" ]
}
case_of "a release: the feed first, signed again with the new notes, then the release; a second time does nothing" fine released
half() { ! FAIL=gh-release-edit in_world promote.sh && [ "$(jq .prerelease "$W/gh/v0.1.2/about.json")" = true ] && in_world promote.sh && signed_by_app "$W/gh/v0.1.2/appcast.xml" && [ "$(jq .prerelease "$W/gh/v0.1.2/about.json")" = false ]; }
case_of "one that ended between the uploads is done by the next run" fine half
promote_retry() {
    FAIL_ONCE=gh-release-upload in_world promote.sh && [ "$(writes | paste -sd ';' -)" = "release upload v0.1.2;release upload v0.1.2;release edit v0.1.2" ] &&
        signed_by_app "$W/gh/v0.1.2/appcast.xml" && [ "$(jq .prerelease "$W/gh/v0.1.2/about.json")" = false ]
}
case_of "promote retries a transient error while replacing the feed" fine promote_retry
# notes_are TAG LINES: the page and the feed have exactly these.
notes_are() {
    [ "$(jq -r .body "$W/gh/$1/about.json" | sed '/^$/,$d')" = "$2" ] && cmp "$W/older" "$W/gh/$1/stable.json" && signed_by_app "$W/gh/$1/appcast.xml" &&
        [ "$(sed -n 's|^<li>\(.*\)</li>$|- \1|p' "$W/gh/$1/appcast.xml")" = "$(sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' <<<"$2")" ]
}
promote_recover() {
    ! FAIL=gh-release-upload in_world promote.sh && [ ! -e "$W/gh/v0.1.2/appcast.xml" ] && [ "$(jq .prerelease "$W/gh/v0.1.2/about.json")" = true ] &&
        : >"$W/calls" && in_world promote.sh && [ "$(writes | paste -sd ';' -)" = "release upload v0.1.2;release edit v0.1.2" ] &&
        signed_by_app "$W/gh/v0.1.2/appcast.xml" && [ "$(jq .prerelease "$W/gh/v0.1.2/about.json")" = false ] && notes_are v0.1.2 "$TEXT"
}
case_of "when promote failed after clobbering the tag's feed, re-running recovers from beta-feed" fine promote_recover
by_hand() { in_world promote.sh && notes_are v0.1.2 "$TEXT"; }
case_of "a release has its text by hand as its notes, and none of its commits" fine by_hand
# After that release comes another beta, and the text is still the one from before.
used() { by_hand && at tag v0.1.2 && at push -q origin v0.1.2 && at commit -q --allow-empty -m Later && at push -q origin main && in_world publish.sh && : >"$W/calls" && stops 'begins with "After v0.1.0" and not with "After v0.1.2"' promote.sh; }
case_of "a text left over from the release before: no release" used
renewed() { used && text "After v0.1.2" "" "- Lists <open> & close" "- Quicker" && in_world promote.sh && notes_are v0.1.3 "- Lists <open> & close"$'\n'"- Quicker" && [ "$(jq .prerelease "$W/gh/v0.1.3/about.json")" = false ]; }
case_of "  with a new one: a release" fine renewed
none() { at rm -q blood/pack/release.txt && at commit -qm Text && at push -q origin main && stops 'has no text for this release: write "After v0.1.0"' promote.sh; }
case_of "no text: no release" none
# wrong WORDS LINES: with that text it ends with these words.
wrong() { text "${@:2}" && stops "$1" promote.sh; }
case_of "  an empty one: no release" wrong "has no text for this release" ""
case_of "  only blanks below its first line: no release" wrong "has no text for this release" "After v0.1.0" "  " ""
case_of "  one that doesn't say what it is for: no release" wrong "isn't for this release" "- Cards" "- Lists"
case_of "  a line that is no point of a list: no release" wrong "has to begin with" "After v0.1.0" "- Cards" "Lists"
silent() { FAIL="gh-api-repos/sidpremkumar/clawban/releases/latest" stops "what the latest release is" promote.sh; }
case_of "GitHub doesn't say what the latest release is: no release" silent
stays() { "${@:2}" && stops "$1" promote.sh; }
changed() { sed -i '' "$1" "$W/gh/v0.1.2/$2"; }
case_of "the newest isn't one of this app: no release" stays "isn't one of this app" changed 's/App: blood/App: other/' about.json
case_of "a feed changed by a byte since the beta: no release" stays "isn't signed as it was" changed 's/<title>Clawban</<title>Clawbam</' appcast.xml
swapped() { printf x >>"$W/gh/v0.1.2/Clawban-0.1.2.zip"; }
case_of "another zip: no release" stays "offers something else" swapped
gone() { rm "$W/gh/v0.1.2/appcast.xml" "$W/gh/beta-feed/appcast.xml"; }
case_of "a file is missing: no release" stays "can't be fetched" gone
bad_fallback() { rm "$W/gh/v0.1.2/appcast.xml" && sed -i '' 's/<title>Clawban</<title>Clawbam</' "$W/gh/beta-feed/appcast.xml"; }
case_of "  fallback from beta-feed still refuses a tampered feed" stays "isn't signed as it was" bad_fallback
# goes_along: a release has what older copies read, byte for byte as in $W/older.
goes_along() { "$@" && in_world promote.sh && cmp "$W/older" "$W/gh/v0.1.2/stable.json"; }
its_own() { echo '{"channel":"stable", "sequence": 2}' | tee "$W/older" >"$W/gh/v0.1.2/stable.json"; }
case_of "what older copies read: a build that has one keeps it" fine goes_along its_own
several() { cp -R "$W/gh/v0.1.1" "$W/gh/v0.1.0" && echo '{"channel":"stable", "sequence": 0}' >"$W/gh/v0.1.0/stable.json" && jq '.n = -1 | .prerelease = false | .tag_name = "v0.1.0"' "$W/gh/v0.1.1/about.json" >"$W/gh/v0.1.0/about.json"; }
case_of "  of several the newest goes along" fine goes_along several
from_release_on() {
    goes_along true && at commit -q --allow-empty -m Later && at push -q origin main && in_world publish.sh && [ ! -e "$W/gh/v0.1.3/stable.json" ] && rm "$W/gh/v0.1.1/stable.json" && text "After v0.1.2" "- Quicker" && in_world promote.sh && cmp "$W/older" "$W/gh/v0.1.3/stable.json"
}
case_of "  the release after it takes it from that one" fine from_release_on
nowhere() { rm "$W/gh/v0.1.1/stable.json"; }
case_of "  no build has one: no release" stays "no build has a stable.json" nowhere
not_it() { echo '{"channel":"beta"}' >"$W/gh/v0.1.1/stable.json"; }
case_of "  it is something else: no release" stays "stable.json of v0.1.1 can't be read" not_it
elsewhere() { changed 's/Built from `[0-9a-f]*/Built from `0123456/' about.json; }
case_of "built from a commit that isn't here: no release" stays "isn't here" elsewhere
by_other_key() { KEY=other stops "isn't the key of" promote.sh; }
case_of "with another key: no release" by_other_key
unsigned_again() { FAIL=feed stops "wouldn't take the new signature" promote.sh; }
case_of "a byte of the feed changed after it was signed again: no release" unsigned_again
other_offer() { FAIL=offer stops "offers something else than before" promote.sh; }
case_of "the feed offers another zip once it is signed again: no release" other_offer
case_of "a release has no dry run" stops "no dry run" promote.sh --dry-run
wait
if [ "$(programs "$T/base")" = "$base_programs" ] && [ "$(programs "$P")" = "$published_programs" ]; then ok "no case wrote into a program of the worlds' that it had as a link"; else no "a case wrote into a program it had as a link"; fi >"$T/said$((n + 1))"
for ((i = 1; i <= n + 1; i++)); do cat "$T/said$i"; done >"$T/all"
cat "$T/all"
! grep -q '^FAIL' "$T/all" || failed=1
exit $failed
