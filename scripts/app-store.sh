#!/bin/bash
# What scripts/testflight.sh asks App Store Connect. Usage, with DONZO_ASC_KEY_ID, _ISSUER_ID and _KEY_PATH set:
#   app-store.sh ios-signing                        the profile "Clawban iOS App Store" is installed; made or renewed 14 days before it ends
#   app-store.sh testflight-status --next-version MAJOR.MINOR
#   app-store.sh testflight-status BUILD            waits until testers can have it, 20 minutes at most (then it fails with 2)
# Only openssl reads the key. What it signs, the token, lasts 5 minutes and goes to curl through a pipe: neither is ever an argument, in a file
# or in the log. When a request fails, the log has its status and Apple's codes for the error, and nothing else of the answer.
set -euo pipefail
: "${DONZO_ASC_KEY_ID:?}" "${DONZO_ASC_ISSUER_ID:?}" "${DONZO_ASC_KEY_PATH:?}"
ID=com.sidpremkumar.clawban.ios PROFILE="Clawban iOS App Store" IDENTITY="Apple Distribution"
RENEW=$((14 * 86400)) who=ios-signing why=""
die() { echo "$who: $*" >&2; exit 1; }
T="$(mktemp -d "${TMPDIR:-/tmp}/app-store.XXXXXX")" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT
for one in curl jq openssl plutil xxd; do command -v "$one" >/dev/null || die "$one is missing on this Mac"; done

for_a_url() { openssl base64 -A | tr '+/' '-_' | tr -d '='; }

# Apple wants the two numbers of a signature as 32 bytes each. openssl gives them as DER, without the zeros in front.
token() {
    local now words numbers
    now="$(date +%s)"
    words="$(printf '{"alg":"ES256","kid":"%s","typ":"JWT"}' "$DONZO_ASC_KEY_ID" | for_a_url)"
    words+=".$(printf '{"iss":"%s","iat":%d,"exp":%d,"aud":"appstoreconnect-v1"}' "$DONZO_ASC_ISSUER_ID" "$now" $((now + 300)) | for_a_url)"
    numbers="$(printf %s "$words" | openssl dgst -sha256 -sign "$DONZO_ASC_KEY_PATH" 2>/dev/null | openssl asn1parse -inform DER 2>/dev/null |
        awk -F: '/INTEGER/ { printf "%64s", $4 }' | tr ' ' 0)" || return 1
    [ ${#numbers} = 128 ] || return 1
    printf '%s.%s' "$words" "$(printf %s "$numbers" | xxd -r -p | for_a_url)"
}

# ask METHOD PATH [BODY]: the answer is in $T/answer. When it fails, `why` says so.
ask() {
    local pass code what="$1 ${2%%\?*}"
    pass="$(token)" || { why="the key can't be read, or can't sign"; return 1; }
    : >"$T/answer"
    code="$(printf 'header = "Authorization: Bearer %s"\n' "$pass" |
        curl -q -sS --proto =https --max-time 60 -K - -X "$1" -H "Content-Type: application/json" ${3:+--data "$3"} -o "$T/answer" -w '%{http_code}' \
            "https://api.appstoreconnect.apple.com/v1/$2" 2>"$T/trouble")" || { why="$what failed: $(head -1 "$T/trouble")"; return 1; }
    case "$code" in 2??) jq empty "$T/answer" 2>/dev/null && return 0; why="$what: the answer can't be read"; return 1 ;; esac
    why="$what failed ($code)$(jq -r '.errors[]?.code | strings | select(test("^[A-Za-z0-9_.]+$")) | " " + .' "$T/answer" 2>/dev/null | tr -d '\n')"
    return 1
}
needs() { ask "$@" || die "$why"; }
answer() { jq -r "$@" "$T/answer" 2>/dev/null || die "the answer isn't what was expected"; }

# Whether the profile in FILE is ours. What it says is in $T/profile then.
ours() {
    security cms -D -i "$1" >"$T/profile" 2>/dev/null && [ "$(plutil -extract Name raw "$T/profile" 2>/dev/null)" = "$PROFILE" ]
}

ios_signing() {
    local dir="$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles" now file ends serials="" cert bundle content one uuid
    now="$(date +%s)"
    for file in "$dir"/*.mobileprovision; do
        [ -f "$file" ] && ours "$file" || continue
        ends="$(date -j -u -f %Y-%m-%dT%H:%M:%SZ "$(plutil -extract ExpirationDate raw "$T/profile")" +%s 2>/dev/null)" || continue
        [ $((ends - now)) -le $RENEW ] || return 0
    done

    security find-certificate -a -c "$IDENTITY" -p 2>/dev/null | awk -v to="$T/cert" '/BEGIN CERTIFICATE/ { n++ } n { print >(to n) }' || true
    for file in "$T"/cert*; do
        [ -f "$file" ] || die "no \"$IDENTITY\" certificate in the login keychain"
        serials+="$(openssl x509 -noout -serial -in "$file" | sed 's/.*=0*//') "
    done
    needs GET "certificates?filter%5BcertificateType%5D=DISTRIBUTION,IOS_DISTRIBUTION&limit=200"
    cert="$(answer --arg ours "$serials" '[.data[] | select(.attributes.serialNumber | ascii_upcase | sub("^0+"; "") | IN($ours | split(" ")[] | select(. != "")))][0].id // empty')"
    [ -n "$cert" ] || die "none of the keychain's \"$IDENTITY\" certificates is on the Apple Developer account"

    # One that is good for longer is taken, and all others of that name go: Apple makes no second one with it.
    needs GET "profiles?filter%5Bname%5D=${PROFILE// /%20}"
    answer --arg name "$PROFILE" --argjson until $((now + RENEW)) '[.data[] | select(.attributes.name == $name)]
        | (map(select(.attributes | .profileState == "ACTIVE" and (.expirationDate | sub("\\.[0-9]+"; "") | sub("[+]00:?00$"; "Z") | (try fromdate catch 0)) > $until))[0]) as $good
        | ($good.attributes.profileContent // ""), (.[] | select(.id != $good.id) | .id)' >"$T/found"
    { read -r content; while read -r one; do needs DELETE "profiles/$one"; done; } <"$T/found"
    if [ -z "$content" ]; then
        needs GET "bundleIds?filter%5Bidentifier%5D=$ID"
        bundle="$(answer --arg id "$ID" '[.data[] | select(.attributes.identifier == $id)][0].id // empty')"
        [ -n "$bundle" ] || die "$ID isn't registered on the Apple Developer account"
        echo "ios-signing: creating profile \"$PROFILE\""
        needs POST profiles "$(jq -nc --arg name "$PROFILE" --arg bundle "$bundle" --arg cert "$cert" '{data: {type: "profiles",
            attributes: {name: $name, profileType: "IOS_APP_STORE"},
            relationships: {bundleId: {data: {type: "bundleIds", id: $bundle}}, certificates: {data: [{type: "certificates", id: $cert}]}}}}')"
        content="$(answer '.data.attributes.profileContent // empty')"
    fi
    printf %s "$content" | openssl base64 -d -A >"$T/new"
    ours "$T/new" && uuid="$(plutil -extract UUID raw "$T/profile")" || die "what Apple sent isn't the profile \"$PROFILE\""
    mkdir -p "$dir"
    cp "$T/new" "$dir/$uuid.mobileprovision"
    echo "ios-signing: installed \"$PROFILE\" ($uuid)"
}

# The id of the app in App Store Connect, in `app`.
find_app() {
    needs GET "apps?filter%5BbundleId%5D=$ID"
    app="$(answer --arg id "$ID" '[.data[] | select(.attributes.bundleId == $id)][0].id // empty')"
    [ -n "$app" ] || die "no App Store Connect app for $ID"
}

next_version() {
    find_app
    needs GET "preReleaseVersions?filter%5Bapp%5D=$app&limit=200"
    answer --arg base "$1" '[.data[].attributes.version | split(".") | select(length <= 3 and (.[:2] | join(".")) == $base) | (.[2] // "0" | tonumber)]
        | $base + "." + (if . == [] then 0 else max + 1 end | tostring)'
}

wait_for() {
    local build="$1" state id version
    find_app
    for _ in {1..60}; do
        if ! ask GET "builds?filter%5Bapp%5D=$app&filter%5Bversion%5D=$build"; then state="check failed: $why"
        else
            state="$(answer '.data[0].attributes.processingState // "not listed yet"')" id="$(answer '.data[0].id // empty')"
            if [ "$state" = VALID ]; then
                if ask GET "builds/$id/preReleaseVersion" && version="$(answer '.data.attributes.version // "?"')" && ask GET "builds/$id/buildBetaDetail"; then
                    state="$(answer '.data.attributes.internalBuildState // "unknown"')"
                    case "$state" in IN_BETA_TESTING | READY_FOR_BETA_TESTING) echo "TestFlight: $version ($build) $state"; return 0 ;; esac
                else state="check failed: $why"; fi
            fi
        fi
        case "$state" in FAILED | INVALID | MISSING_EXPORT_COMPLIANCE | PROCESSING_EXCEPTION) die "build $build $state" ;; esac
        sleep 20
    done
    echo "TestFlight: build $build still not ready after 20 minutes ($state)" >&2
    return 2
}

case "$#:$*" in
    1:ios-signing) ios_signing ;;
    3:"testflight-status --next-version "*) who=TestFlight; next_version "$3" ;;
    2:"testflight-status "*) who=TestFlight; wait_for "$2" ;;
    *) echo "usage: app-store.sh ios-signing | testflight-status [--next-version MAJOR.MINOR | BUILD]" >&2; exit 1 ;;
esac
