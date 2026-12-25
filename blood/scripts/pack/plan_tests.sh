#!/bin/bash
# What scripts/ci-release-plan.sh counts as a change of the app, with the switch on and off, and when scripts/ci-promote-plan.sh releases. It runs the
# real scripts in a made-up repo with a stand-in for gh. That all files count which the five programs are built from is taken from the workspace itself. Usage: plan_tests.sh
set -uo pipefail
cd "$(dirname "$0")/../../.." || exit 1
root="$PWD" failed=0
T="$(mktemp -d /tmp/clawban-plan.XXXXXX)" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT
mkdir -p "$T/repo/scripts" "$T/repo/blood/pack" "$T/bin"
cp scripts/ci-release-plan.sh scripts/ci-promote-plan.sh "$T/repo/scripts/"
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
# From an entry's package.blood to those it names, and so on, but not those that are only for its tests. A file belongs to the package in the
# deepest folder above it.
cd blood || exit 1
packages=(mac engine/main mcp/server mcp/bridge rex/hook)
for ((i = 0; i < ${#packages[@]}; i++)); do
    [ -f "${packages[$i]}/package.blood" ] || { echo "FAIL  there is no package ${packages[$i]}"; exit 1; }
    while IFS= read -r one; do
        one="$(cd "${packages[$i]}/$one" && pwd)" && one="${one#"$PWD"/}" || exit 1
        case " ${packages[*]} " in *" $one "*) ;; *) packages+=("$one") ;; esac
    done < <(sed -e 's#//.*##' -e '/test_deps:.*\]$/d' -e '/test_deps:/,/^ *\]/d' "${packages[$i]}/package.blood" | sed -n 's/.*path: "\([^"]*\)".*/\1/p')
done
sed -n '/members:/,/\]/s/.*"\(.*\)".*/\1/p' workspace.blood >"$T/members"
{
    printf '%s\n' workspace.blood package.lock
    command git ls-files -co --exclude-standard | grep -Ev '_tests\.blood$|/samples/' |
        awk -v built="${packages[*]}" 'BEGIN { n = split(built, all, " "); for (i = 1; i <= n; i++) is[all[i]] = 1 } NR == FNR { member[$0] = 1; next }
            { at = $0; while (sub("/[^/]*$", "", at)) if (at in member) { if (at in is) print; break } }' "$T/members" -
} | sed 's#^#blood/#' | sort -u >"$T/built"
cd .. || exit 1
counts <"$T/built" | sort >"$T/counted"
missing="$(comm -23 "$T/built" "$T/counted")"
is "of $(wc -l <"$T/built" | tr -d ' ') files that the five programs are built from, those that wouldn't count" "${missing:-none}" none
# What else counts goes into the bundle, or makes it.
more="$(command git -C "$root" ls-files -co --exclude-standard blood | counts | sort | comm -13 "$T/built" - | tr '\n' ' ')"
is "what counts besides" "$more" "blood/pack/AppIcon.icns blood/pack/first-beta.txt blood/pack/info.sh blood/pack/pack.sh blood/pack/sparkle.sh blood/pack/switch blood/pack/toolchain.sh "

is "on, a change of the app" "$(plan on Change blood/mac/main.blood)" release
is "on, a change of the text for the captain" "$(plan on Change blood/prompts/captain.md)" release
is "on, docs, tests, scripts, proofs, spikes and the iPhone app" "$(plan on Change blood/PLAN.md blood/AGENTS.md blood/docs/a.md blood/mac/a_tests.blood blood/rex/samples/a.json \
    blood/scripts/check.sh blood/proofs/a/main.blood blood/spikes/a/main.blood blood/ios/main.blood blood/pack/check.sh blood/pack/publish.sh blood/pack/promote.sh blood/pack/certificate.sh blood/pack/notes.sh blood/pack/appcast.sh blood/pack/ed25519.sh blood/pack/ed25519.swift blood/.gitignore)" none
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

# Releasing. gh gives what GitHub would, out of these files: the page of the newest hundred, the latest release, and the merged PRs with the label.
cat >"$T/bin/gh" <<END
#!/bin/bash
for last in "\$@"; do :; done
case "\$*" in "api "*/releases/latest*) from=latest ;; "api "*) from=page ;; "pr list "*"--state merged --base main --label release "*) from=labelled ;; *) exit 8 ;; esac
jq -r "\$last" "$T/\$from"
END
# releases MARK: the latest release has it, behind a page full of betas that have none.
releases() {
    jq -n --arg mark "$1 at \`$(git rev-parse HEAD)\`." '{tag_name: "v0.1.1", draft: false, prerelease: false, body: "It\n\n\($mark)\n"}' >"$T/latest"
    jq -n '[range(200; 100; -1) | {tag_name: "v0.1.\(.)", draft: false, prerelease: true, body: ""}]' >"$T/page"; echo '[]' >"$T/labelled"
}
label() { jq -n --arg oid "$(git rev-parse HEAD)" '[{number: 5, title: "It", mergeCommit: {oid: $oid}}]' >"$T/labelled"; }
later() { git commit -q --allow-empty -m "$1"; }
promote() { (cd "$T/repo" && PATH="$T/bin:$PATH" scripts/ci-promote-plan.sh); }
releases "Promoted"; later "It"
is "a merged PR without the label" "$(promote)" none
label
is "one with the label" "$(promote)" promote
later "Its release failed, and this came after"
is "the label waits for the next push, however many betas came since the release" "$(promote)" promote
mv "$T/labelled" "$T/same"; releases "Promoted"; mv "$T/same" "$T/labelled"
is "once released, the same label does it no second time" "$(promote)" none
later "$(printf 'It\n\nRelease: stable')"
is "a commit that asks for it" "$(promote)" promote
exit $failed
