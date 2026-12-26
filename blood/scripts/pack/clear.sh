#!/bin/bash
# Removes one of two things in the checkout of a job, and nothing else. It says what went. What it can't be sure of it leaves, says so and fails.
# blood/build: what an earlier run built, before the job looks at the disk and at its end. At the start of a job that stops nothing, for
# space.sh has the last word on room. It says how much is free before and after, and how much went.
# blood: what is in there and neither tracked nor ignored, right after the checkout. A job that was cancelled in its checkout leaves files of another
# branch, and Blood would build them with ours. So a job whose checkout can't be cleared has to end there.
# Usage: clear.sh blood | blood/build, with GITHUB_WORKSPACE set.
case "$#:${1:-}" in
    1:blood/build) what="$1"; leave() { echo "::warning::$what stays: $1"; exit 1; } ;;
    1:blood) what="$1"; leave() { echo "::error::What an earlier run left in blood/ can't be cleared, so this run ends here: $1"; exit 1; } ;;
    *) echo "::error::clear.sh clears blood or blood/build, and nothing else"; exit 1 ;;
esac
[ -n "${GITHUB_WORKSPACE:-}" ] || leave "GITHUB_WORKSPACE is empty"
free() { df -Pk "$GITHUB_WORKSPACE" 2>/dev/null | awk 'NR == 2 && $4 ~ /^[0-9]+$/ { printf "%.1f GB", $4 / 1048576; it = 1 } END { if (!it) printf "an unknown amount" }'; }
way="$GITHUB_WORKSPACE"
for part in ${what//\// }; do way="$way/$part"; [ ! -L "$way" ] || leave "${way#"$GITHUB_WORKSPACE/"} is a link"; done
if [ "$what" = blood ]; then
    top="$(git -C "$GITHUB_WORKSPACE" rev-parse --show-toplevel 2>/dev/null)" && [ "$top" = "$(cd "$GITHUB_WORKSPACE" && pwd -P)" ] || leave "GITHUB_WORKSPACE is no checkout"
    # This script is in the checkout that it clears, and git has it.
    own=blood/scripts/pack/clear.sh
    [ "$GITHUB_WORKSPACE/$own" -ef "$0" ] && git -C "$GITHUB_WORKSPACE" ls-files --error-unmatch -- "$own" >/dev/null 2>&1 || leave "GITHUB_WORKSPACE is another checkout than this script's"
    gone="$(git -C "$GITHUB_WORKSPACE" clean -ffd -- blood 2>&1)" || leave "git says ${gone:-nothing}"
    left="$(git -C "$GITHUB_WORKSPACE" ls-files -o --exclude-standard -- blood)" && [ -z "$left" ] || leave "these stay: ${left:-git names none}"
    echo "${gone:-Nothing was left in blood/}"
    exit 0
fi
was="$(free)"
[ -e "$way" ] || { echo "$what isn't there; $was is free"; exit 0; }
[ -d "$way" ] || leave "it is no folder"
tracked="$(git -C "$GITHUB_WORKSPACE" ls-files -- "$what")" && [ -z "$tracked" ] || leave "git tracks something in it"
git -C "$GITHUB_WORKSPACE" check-ignore -q "$what" || leave "git doesn't ignore it"
size="$(du -sk "$way" 2>/dev/null | awk '{ printf "%.1f GB", $1 / 1048576 }')"
rm -rf "$way" || leave "not all of it can be removed"
echo "$what is removed, $size; $was was free before, $(free) after"
