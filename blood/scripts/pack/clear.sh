#!/bin/bash
# Removes blood/build in the checkout of a job, before the job looks at the disk and at its end. For now it takes two other names, of what CI
# built for a branch that is merged and for runs by hand, and no fourth. What it can't be sure of it leaves, says so and fails. At the start of a job that stops nothing, for
# space.sh has the last word on room. It says how much is free before and after, and how much went.
# Usage: clear.sh blood/build | rust/target/ci-feat-blood-port | rust/target/ci-clawban-blood-ci-checks, with GITHUB_WORKSPACE set.
case "$#:${1:-}" in 1:blood/build|1:rust/target/ci-feat-blood-port|1:rust/target/ci-clawban-blood-ci-checks) what="$1" ;; *) echo "::error::clear.sh removes blood/build, rust/target/ci-feat-blood-port or rust/target/ci-clawban-blood-ci-checks, and nothing else"; exit 1 ;; esac
leave() { echo "::warning::$what stays: $1"; exit 1; }
[ -n "${GITHUB_WORKSPACE:-}" ] || leave "GITHUB_WORKSPACE is empty"
free() { df -Pk "$GITHUB_WORKSPACE" 2>/dev/null | awk 'NR == 2 && $4 ~ /^[0-9]+$/ { printf "%.1f GB", $4 / 1048576; it = 1 } END { if (!it) printf "an unknown amount" }'; }
way="$GITHUB_WORKSPACE" was="$(free)"
for part in ${what//\// }; do way="$way/$part"; [ ! -L "$way" ] || leave "${way#"$GITHUB_WORKSPACE/"} is a link"; done
[ -e "$way" ] || { echo "$what isn't there; $was is free"; exit 0; }
[ -d "$way" ] || leave "it is no folder"
tracked="$(git -C "$GITHUB_WORKSPACE" ls-files -- "$what")" && [ -z "$tracked" ] || leave "git tracks something in it"
git -C "$GITHUB_WORKSPACE" check-ignore -q "$what" || leave "git doesn't ignore it"
size="$(du -sk "$way" 2>/dev/null | awk '{ printf "%.1f GB", $1 / 1048576 }')"
rm -rf "$way" || leave "not all of it can be removed"
echo "$what is removed, $size; $was was free before, $(free) after"
