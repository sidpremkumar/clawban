#!/bin/bash
# Writes what is new in a beta, for the commit HEAD. Usage: notes.sh VERSION BUILD FOLDER [REPO]
#   FOLDER/notes.html    for the window that offers the update: a part for each beta since the last release, the newest first. Sparkle marks the part
#                        of the build that a copy has, and the style hides that one and all older ones
#   FOLDER/notes.md      for its page on GitHub: only what is new since the beta before
# Which builds there are and what they were built from, the releases of REPO say. Without REPO nobody is asked, and it is the newest commit alone.
# A build whose commit isn't here, or isn't an ancestor of the one after it, is left out.
set -euo pipefail
die() { echo "notes: $*" >&2; exit 1; }
[ $# = 3 ] || [ $# = 4 ] || die "usage: notes.sh VERSION BUILD FOLDER [REPO]"
version="$1" build="$2" folder="$3" repo="${4:-}" releases="[]" first=""
upper="$(git rev-parse HEAD)"
if [ -n "$repo" ]; then
    releases="$(gh api "repos/$repo/releases?per_page=100")" || die "GitHub doesn't say which betas there are"
    # The first beta of this app has a few sentences in place of its commits. All later ones find one before them.
    jq -e 'any(.[]; .body // "" | gsub("\r"; "") | split("\n") | index("App: blood"))' <<<"$releases" >/dev/null || first="$(cat "$(dirname "$0")/first-beta.txt")"
    # The last release may lie behind more betas than one page has.
    if jq -e 'all(.[]; .prerelease or .draft)' <<<"$releases" >/dev/null && last="$(gh api "repos/$repo/releases/latest" 2>/dev/null)"; then releases="$(jq --argjson last "$last" '. + [$last]' <<<"$releases")"; fi
fi
# "VERSION COMMIT BUILD" for each beta back to the last release, and that one's line begins with "release". - for what it doesn't say.
builds="$(jq -r '[.[] | select((.draft | not) and (.tag_name | startswith("v")))] | .[:(map(.prerelease) | index(false) // length - 1) + 1][] | (.body // "") as $body |
    "\(if .prerelease then .tag_name[1:] else "release" end) \($body | capture("Built from `(?<is>[0-9a-f]+)`").is // "-") \($body | capture("build `(?<is>[0-9A-Za-z._-]+)`").is // "-")"' <<<"$releases")"
escaped() { sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' -e 's/"/\&quot;/g' -e "s/'/\&#x27;/g"; }
# part FROM..: what the part of $version consists of, which was built from $upper. FROM is what git log takes: the commits, or how many.
part() {
    local lines; lines="$(git log --no-merges --pretty=%s "$@")"
    [ -n "$lines" ] || lines="Rebuilt from $(git rev-parse --short "$upper")"
    if [ ! -e "$folder/notes.md" ]; then
        [ -z "$first" ] || lines="$(sed 's/^- //' <<<"$first")"
        sed 's/^/- /' <<<"$lines" >"$folder/notes.md"
    fi
    printf '<section class="release"%s>\n<h4>%s</h4>\n<ul>\n%s\n</ul>\n</section>\n' "$([ "$build" = - ] || echo " data-sparkle-version=\"$build\"")" "$version" "$(escaped <<<"$lines" | sed 's#.*#<li>&</li>#')" >>"$folder/notes.html"
}
older() { git merge-base --is-ancestor "$1" "$2" 2>/dev/null; }
rm -f "$folder/notes.md"
cat >"$folder/notes.html" <<'END'
<style>
.release.sparkle-installed-version, .release.sparkle-installed-version ~ .release { display: none; }
.release h4 { margin: 12px 0 4px; font-size: 1em; }
.release:first-of-type h4 { margin-top: 0; }
.release ul { margin: 0 0 6px; padding-left: 18px; }
</style>
END
floor="$(sed -n 's/^release \([0-9a-f]*\) .*/\1/p' <<<"$builds")"
[ -n "$floor" ] && floor="$(git rev-parse --verify --quiet "$floor^{commit}")" && older "$floor" "$upper" || floor=""
while read -r one sha its_build; do
    [ "${one:-release}" != release ] && sha="$(git rev-parse --verify --quiet "$sha^{commit}")" && older "$sha" "$upper" && { [ -z "$floor" ] || older "$floor" "$sha"; } || continue
    part -n 100 "$sha..$upper"
    version="$one" build="$its_build" upper="$sha"
done <<<"$builds"
if [ -n "$floor" ]; then part -n 100 "$floor..$upper"; else part -n 1 "$upper"; fi
