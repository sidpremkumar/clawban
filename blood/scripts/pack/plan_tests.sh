#!/bin/bash
# What scripts/ci-release-plan.sh counts as a change of the app, with the switch on and off. It runs the real script in a made-up repo with a
# stand-in for gh. That all files count which the five programs are built from is taken from the workspace itself. Usage: plan_tests.sh
set -uo pipefail
cd "$(dirname "$0")/../../.." || exit 1
root="$PWD" failed=0
T="$(mktemp -d /tmp/clawban-plan.XXXXXX)" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT
mkdir -p "$T/repo/scripts" "$T/repo/blood/pack" "$T/bin"
cp scripts/ci-release-plan.sh "$T/repo/scripts/"
printf '#!/bin/bash\necho "Built from \\`$(cat "%s/base")\\`"\n' "$T" >"$T/bin/gh" && chmod +x "$T/bin/gh"
git() { command git -C "$T/repo" -c user.name=Mara -c user.email=mara@example.invalid -c commit.gpgsign=false "$@"; }
git init -q -b main && git commit -q --allow-empty -m Base || exit 1
# plan SWITCH MESSAGE FILE..: the plan for one commit that changes these.
plan() {
    local switch="$1" message="$2" one; shift 2
    echo "$switch" >"$T/repo/blood/pack/switch"; git add -A; git commit -q --allow-empty -m Switch; git rev-parse HEAD >"$T/base"
    for one in "$@"; do mkdir -p "$T/repo/$(dirname "$one")"; echo "$RANDOM$RANDOM" >>"$T/repo/$one"; done
    git add -A; git commit -q --allow-empty -m "$message"
    (cd "$T/repo" && PATH="$T/bin:$PATH" scripts/ci-release-plan.sh)
}
is() { if [ "$2" = "$3" ]; then echo "ok    $1: $2"; else echo "FAIL  $1: $2 instead of $3"; failed=1; fi; }
# Each alone would take long, so the script's own two patterns are asked, as it asks them.
patterns="$(sed -n '/^if .*blood\/pack\/switch/,/^fi/p' scripts/ci-release-plan.sh | sed '1d;$d')" && [ -n "$patterns" ] || exit 1
counts() { (eval "$patterns"; /usr/bin/grep -E "$APP" | /usr/bin/grep -Ev "$NOT_APP"); }
/usr/bin/python3 -I - blood/scripts >"$T/built" <<'END' || exit 1
import sys
sys.path.insert(0, sys.argv[1])
import facts
have, used, more = facts.packages(), set(), ["mac", "engine.main", "mcp.server", "mcp.bridge", "rex.hook"]
while more:
    one = more.pop()
    if one in have and one not in used:
        used.add(one)
        more += have[one][2]
for f in ["workspace.blood", "package.lock", *facts.files()]:
    if (facts.owner(f, have) in used and not f.endswith("_tests.blood") and "/samples/" not in f) or f in ("workspace.blood", "package.lock"): print("blood/" + f)
END
sort -u "$T/built" -o "$T/built"
counts <"$T/built" | sort >"$T/counted"
missing="$(comm -23 "$T/built" "$T/counted")"
is "of $(wc -l <"$T/built" | tr -d ' ') files that the five programs are built from, those that wouldn't count" "${missing:-none}" none
# What else counts goes into the bundle, or makes it.
more="$(command git -C "$root" ls-files -co --exclude-standard blood | counts | sort | comm -13 "$T/built" - | tr '\n' ' ')"
is "what counts besides" "$more" "blood/pack/AppIcon.icns blood/pack/info.sh blood/pack/pack.sh blood/pack/sparkle.sh blood/pack/switch blood/pack/toolchain.sh "

is "on, a change of the app" "$(plan on Change blood/mac/main.blood)" release
is "on, a change of the text for the captain" "$(plan on Change blood/prompts/captain.md)" release
is "on, docs, tests, scripts, proofs, spikes and the iPhone app" "$(plan on Change blood/PLAN.md blood/AGENTS.md blood/docs/a.md blood/mac/a_tests.blood blood/rex/samples/a.json \
    blood/scripts/check.sh blood/proofs/a/main.blood blood/spikes/a/main.blood blood/ios/main.blood blood/pack/check.sh blood/pack/publish.sh blood/pack/promote.sh blood/.gitignore)" none
is "on, a change in rust/" "$(plan on Change rust/crates/a.rs)" none
is "on, a change that opts out" "$(plan on 'Change [skip release]' blood/mac/main.blood)" none
is "off, a change in blood/" "$(plan off Change blood/mac/main.blood blood/package.lock)" none
is "off, a change in rust/" "$(plan off Change rust/crates/a.rs)" release
is "misspelt, a change in blood/" "$(plan On Change blood/mac/main.blood)" none
is "misspelt, a change in rust/" "$(plan On Change rust/crates/a.rs)" release
echo off >"$T/repo/blood/pack/switch"; git add -A; git commit -qm Off; git rev-parse HEAD >"$T/base"; echo on >"$T/repo/blood/pack/switch"; git commit -qam On
is "the merge that turns it on" "$(cd "$T/repo" && PATH="$T/bin:$PATH" scripts/ci-release-plan.sh)" release
git rev-parse HEAD >"$T/base"; echo off >"$T/repo/blood/pack/switch"; git commit -qam Off
is "the merge that turns it off" "$(cd "$T/repo" && PATH="$T/bin:$PATH" scripts/ci-release-plan.sh)" none
exit $failed
