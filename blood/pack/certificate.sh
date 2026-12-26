#!/bin/bash
# Which of the certificates on this Mac signs the app, and whether installed copies take what it signed. Neither names it: the log is public.
#   certificate.sh find NAME TEAM            its SHA-1. The name has to be NAME, its one team TEAM, and of several the one that lasts longest is taken
#   certificate.sh check APP ID NAME TEAM    fails unless every program in APP is signed by it, and by the rules that installed copies have
set -euo pipefail
die() { echo "certificate: $*" >&2; exit 1; }
find_one() {
    local name="$1" team="$2" listed pems line pem="" about sha1 ends now named=" " known=" " count=0 best=""
    listed="$(security find-identity -v -p codesigning)" || die "the keychain doesn't say which certificates it has"
    while IFS= read -r line; do
        [[ "$line" =~ ^\ *[0-9]+\)\ ([0-9A-F]{40})\ \"(.*)\"$ && "${BASH_REMATCH[2]}" = "$name" && "$named" != *" ${BASH_REMATCH[1]} "* ]] || continue
        named+="${BASH_REMATCH[1]} " count=$((count + 1))
    done <<<"$listed"
    [ $count -gt 0 ] || die "no signing identity with that name and team"
    pems="$(security find-certificate -a -c "$name" -p)" || die "a certificate with that name can't be read from the keychain"
    now="$(date +%s)"
    while IFS= read -r line; do
        pem+="$line"$'\n'
        [ "$line" = "-----END CERTIFICATE-----" ] || continue
        about="$(/usr/bin/openssl x509 -noout -fingerprint -sha1 -enddate -subject -nameopt multiline <<<"$pem")" || die "a certificate with that name can't be read from the keychain"
        pem="" sha1="$(sed -n 's/^[Ss][Hh][Aa]1 Fingerprint=//p' <<<"$about" | tr -d :)" ends="$(sed -n 's/^notAfter=//p' <<<"$about")"
        ends="$(LC_ALL=C date -j -u -f '%b %d %T %Y GMT' "$ends" +%s 2>/dev/null)" || die "it can't be read from the keychain when a certificate with that name ends"
        known+="$sha1 "
        # Two teams are two lines, so neither is it.
        [[ "$named" = *" $sha1 "* && "$ends" -gt "$now" ]] && [ "$(sed -n 's/^ *organizationalUnitName *= //p' <<<"$about")" = "$team" ] || continue
        best="$(printf '%s\n' "$best" "$ends $sha1" | sort -n | tail -1)"
    done <<<"$pems"
    for sha1 in $named; do [[ "$known" = *" $sha1 "* ]] || die "a certificate with that name can't be read from the keychain"; done
    [ -n "$best" ] || die "no signing identity with that name and team: $count with that name, of another team or expired"
    echo "${best#* }"
}
check() {
    local app="$1" id="$2" name="$3" team="$4" one about apple='certificate 1[field.1.2.840.113635.100.6.2.1]' rule
    for one in "$app" "$app"/Contents/MacOS/*; do
        about="$(codesign --display --verbose=2 "$one" 2>&1)" || die "${one##*/} isn't signed"
        [ "$(sed -n 's/^TeamIdentifier=//p' <<<"$about")" = "$team" ] || die "${one##*/} is signed by another team"
        [ "$(sed -n 's/^Authority=//p' <<<"$about" | head -1)" = "$name" ] || die "${one##*/} is signed by another certificate"
    done
    rule="identifier \"$id\" and anchor apple generic and certificate leaf[subject.CN] = \"$name\" and $apple"
    codesign --verify --strict --deep "-R=$rule exists" "$app" 2>/dev/null || die "the oldest copies wouldn't take it, by the certificate's name"
    codesign --verify --strict --deep "-R=anchor apple generic and identifier \"$id\" and $apple exists and certificate leaf[field.1.2.840.113635.100.6.1.12] exists and certificate leaf[subject.OU] = \"$team\"" "$app" 2>/dev/null ||
        die "copies wouldn't take it, by the team"
    about="$(codesign --display -r- "$app" 2>/dev/null)" && [ "$(sed -n 's/^\(# \)\{0,1\}designated => //p' <<<"$about")" = "$rule /* exists */" ] || die "the app's own rule for its next update isn't what it was"
}
case "${1:-} $#" in "find 3") find_one "$2" "$3" ;; "check 5") check "${@:2}" ;; *) die "usage: certificate.sh find NAME TEAM | check APP ID NAME TEAM" ;; esac
