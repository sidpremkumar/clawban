# What publish.sh and promote.sh both need. Read by them with `.`, in the repo's own folder, after `die`.
# project.yml stays the one place that names the feeds, their public key, the certificate and its team. The key is a file on the build Mac.
# No name, SHA-1 or secret is printed: what a tool says of them stays in the variable or is thrown away.
# shellcheck shell=bash
repo="${CLAWBAN_RELEASES_REPO:-sidpremkumar/clawban}" beta_feed=beta-feed
key_file="${CLAWBAN_SPARKLE_KEY_FILE:-$HOME/.clawban-release/sparkle-ed25519.key}"
project() {
    local value; value="$(sed -n "s/^ *$1: *//p" project.yml | head -1 | sed 's/^"\(.*\)"$/\1/')"
    [ -n "$value" ] || die "project.yml has no $1"
    echo "$value"
}
# The key that signs releases, or it stops. It has to be the one that installed copies know, by both of the places that name it.
the_release_key() {
    local about
    [ -f "$key_file" ] || die "the key that signs updates isn't on this Mac"
    about="$(scripts/rune/manifest-key.sh "$key_file" 2>/dev/null)" || die "the key that signs updates can't be read, or can't sign all the feeds"
    case "$about" in "release key "*) ;; *) die "that isn't the key of scripts/rune/manifest-key.pub" ;; esac
    [ "$(rust/scripts/ed25519.sh public "$key_file")" = "$(project SUPublicEDKey)" ] || die "that isn't the key of project.yml's SUPublicEDKey"
    echo "Updates are signed with the $about"
}
# Only the switch, and only a commit of main.
only_from_main() {
    [ "$(cat blood/pack/switch 2>/dev/null)" = on ] || die "blood/pack/switch isn't on"
    gh auth status >/dev/null 2>&1 || die "gh isn't logged in"
    [ -z "$(git status --porcelain --untracked-files=no)" ] || die "there are changes that aren't committed"
    git fetch --quiet origin main || die "origin can't be reached"
    git merge-base --is-ancestor HEAD origin/main || die "HEAD isn't on origin/main, and nothing else is published"
}
sign_update() { "$sparkle/bin/sign_update" --ed-key-file "$key_file" "$@"; }
# signed PUBLIC SIGNATURE FILE. By Apple's own code, with the public key that the app itself has.
signed() { rust/scripts/ed25519.sh verify "$1" "$2" "$3" 2>/dev/null; }
# signed_feed PUBLIC FEED: Sparkle signs the first bytes, and says at the end how many they are. Nothing else may stand after them.
signed_feed() {
    local length signature
    length="$(sed -n 's/^length: \([0-9]*\)$/\1/p' "$2")" signature="$(sed -n 's/^edSignature: \([A-Za-z0-9+\/=]*\)$/\1/p' "$2")"
    [[ "$length" =~ ^[0-9]+$ && -n "$signature" && "$signature" != *$'\n'* ]] || return 1
    [ "$(tail -c "+$((length + 1))" "$2")" = "$(printf '<!-- sparkle-signatures:\nedSignature: %s\nlength: %s\n-->' "$signature" "$length")" ] || return 1
    head -c "$length" "$2" >"$work/signed" && signed "$1" "$signature" "$work/signed"
}
# What a feed offers: version, build, address, length and signature, a line each. It has to be one build.
offers() {
    local item='/rss/channel/item' one
    [ "$(xmllint --xpath "count($item) + count($item/enclosure)" "$1" 2>/dev/null)" = 2 ] || return 1
    for one in "$item/*[name()='sparkle:shortVersionString']" "$item/*[name()='sparkle:version']" "$item/enclosure/@url" "$item/enclosure/@length" "$item/enclosure/@*[name()='sparkle:edSignature']"; do
        xmllint --xpath "string($one)" "$1" || return 1
    done
}
