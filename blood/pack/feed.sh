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
# The key that signs releases, or it stops. It has to be the one that installed copies know.
the_release_key() {
    local public
    [ -f "$key_file" ] || die "the key that signs updates isn't on this Mac"
    public="$(blood/pack/ed25519.sh public "$key_file" 2>/dev/null)" || die "the key that signs updates can't be read"
    [ "$public" = "$(project SUPublicEDKey)" ] || die "that isn't the key of project.yml's SUPublicEDKey"
    echo "Updates are signed with the release key"
}
# Only a commit of main.
only_from_main() {
    gh auth status >/dev/null 2>&1 || die "gh isn't logged in"
    [ -z "$(git status --porcelain --untracked-files=no)" ] || die "there are changes that aren't committed"
    git fetch --quiet origin main || die "origin can't be reached"
    git merge-base --is-ancestor HEAD origin/main || die "HEAD isn't on origin/main, and nothing else is published"
}
sign_update() { "$sparkle/bin/sign_update" --ed-key-file "$key_file" "$@"; }
# signed PUBLIC SIGNATURE FILE. By Apple's own code, with the public key that the app itself has.
signed() { blood/pack/ed25519.sh verify "$1" "$2" "$3" 2>/dev/null; }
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
# The newest non-draft v* release on GitHub: reads it into $work/newest.json, and `newest FIELD` extracts tag, beta, text or sha.
read_newest() {
    gh api "repos/$repo/releases?per_page=30" --jq '[.[] | select(.draft | not) | select(.tag_name | startswith("v"))][0] // {} | {tag: (.tag_name // ""), beta: .prerelease, text: (.body // "")}' \
        >"$work/newest.json"
}
newest() {
    if [ "$1" = sha ]; then
        local text; text="$(plutil -extract text raw "$work/newest.json" 2>/dev/null | tr -d '\r')" || return 0
        sed -n '/Built from `[0-9a-f][0-9a-f]*`/{s/.*Built from `\([0-9a-f]*\)`.*/\1/p;q;}' <<<"$text"
    else
        plutil -extract "$1" raw "$work/newest.json" 2>/dev/null | tr -d '\r'
    fi
}
# Tries an idempotent gh write up to five times, waiting 2, 4, 8 and 16 s between them (CLAWBAN_RETRY_WAIT overrides the first).
# `gh release upload --clobber` removes the old file before uploading the new one, so a transient error in between leaves no feed at all.
retrying() {
    local wait="${CLAWBAN_RETRY_WAIT:-2}" try=1
    until "$@"; do
        [ "$try" -lt 5 ] || return 1
        echo "attempt $try failed; trying again in ${wait}s" >&2
        sleep "$wait"
        wait=$((wait * 2)) try=$((try + 1))
    done
}
