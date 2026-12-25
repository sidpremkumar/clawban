#!/bin/bash
# What scripts/ci-release-plan.sh counts as a change of the app, and when scripts/ci-promote-plan.sh releases. It runs the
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
# plan MESSAGE FILE..: the plan for one commit that changes these.
plan() {
    local message="$1" one; shift
    git rev-parse HEAD >"$T/base"
    for one in "$@"; do mkdir -p "$T/repo/$(dirname "$one")"; echo "$RANDOM$RANDOM" >>"$T/repo/$one"; done
    git add -A; git commit -q --allow-empty -m "$message"
    (cd "$T/repo" && PATH="$T/bin:$PATH" scripts/ci-release-plan.sh)
}
is() { if [ "$2" = "$3" ]; then echo "ok    $1: $2"; else echo "FAIL  $1: $2 instead of $3"; failed=1; fi; }
# Each alone would take long, so the script's own two patterns are asked, as it asks them.
patterns="$(grep -E '^(NOT_)?APP\+?=' scripts/ci-release-plan.sh)" && [ -n "$patterns" ] || exit 1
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
is "what counts besides" "$more" "blood/pack/AppIcon.icns blood/pack/info.sh blood/pack/pack.sh blood/pack/sparkle.sh blood/pack/toolchain.sh "

is "a change of the app" "$(plan Change blood/mac/main.blood)" release
is "a change of the text for the captain" "$(plan Change blood/prompts/captain.md)" release
is "docs, tests, scripts, proofs, spikes and the iPhone app" "$(plan Change blood/PLAN.md blood/AGENTS.md blood/docs/a.md blood/mac/a_tests.blood blood/rex/samples/a.json \
    blood/scripts/check.sh blood/proofs/a/main.blood blood/spikes/a/main.blood blood/ios/main.blood blood/pack/check.sh blood/pack/publish.sh blood/pack/promote.sh blood/pack/certificate.sh blood/pack/notes.sh blood/pack/appcast.sh blood/pack/ed25519.sh blood/pack/ed25519.swift blood/.gitignore)" none
is "the texts of the first beta and the first release" "$(plan Change blood/pack/first-beta.txt blood/pack/first-release.txt)" none
is "a change beside blood/" "$(plan Change scripts/a.sh docs/a.md project.yml .github/workflows/a.yml)" none
is "a change that opts out" "$(plan 'Change [skip release]' blood/mac/main.blood)" none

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
releases "Promoted"; echo "- It" >"$T/repo/blood/pack/first-release.txt"; git add -A; later "Its text"
is "a merged PR that brings only the text of the first release, without the label" "$(promote)" none
label
is "  with the label: the newest beta is released" "$(promote)" promote
releases "Promoted"; later "$(printf 'It\n\nRelease: stable')"
is "a commit that asks for it" "$(promote)" promote

# What uploads a build of the iPhone app, beside what builds the Mac app. That the plan and ios.yml name all it is made of is for the tests of the facts.
cp "$root/scripts/ci-ios-plan.sh" "$T/repo/scripts/"; git add -A; later "The iPhone's plan"
is "iPhone: no build yet" "$(cd "$T/repo" && scripts/ci-ios-plan.sh)" testflight
# uploaded NUMBER: a build of what there is now, at noon of the day before. The clock stands at noon and SINCE seconds.
noon=1767268800 since=0
uploaded() { GIT_COMMITTER_DATE="$((noon - 86400)) +0000" git commit -q --allow-empty -m Uploaded; git tag -f "ios-build-$1" >/dev/null; }
printf '#!/bin/bash\n[ "$*" = +%%s ] && cat "%s/clock" || exec /bin/date "$@"\n' "$T" >"$T/bin/date"; chmod +x "$T/bin/date"
iphone() { echo $((noon + since)) >"$T/clock"; (cd "$T/repo" && PATH="$T/bin:$PATH" TZ=UTC scripts/ci-ios-plan.sh "$@" 2>&1 | tail -2); }
# both MESSAGE FILE..: what the two plans say to one commit.
both() {
    uploaded 1; printf '#!/bin/bash\necho "Built from \\`$(cat "%s/base")\\`"\n' "$T" >"$T/bin/gh"
    echo "Mac $(plan "$@"), iPhone $(iphone)"
}
is "a change of the iPhone's own" "$(both Change blood/ios/main.blood blood/ios/app/PageView.m)" "Mac none, iPhone testflight"
is "of what both apps are built from" "$(both Change blood/kit/a.blood)" "Mac release, iPhone testflight"
is "  the pages' rule too" "$(both Change blood/shell/native/ahead.h)" "Mac release, iPhone testflight"
is "of the Mac's own" "$(both Change blood/shell/native/page.m blood/mac/main.blood)" "Mac release, iPhone none"
is "of the iPhone app before this one, and of what uploads" "$(both Change rust/apps/ios/src/lib.rs rust/crates/a/src/lib.rs rust/Cargo.toml rust/Cargo.lock rust/xtask/src/main.rs \
    Sources/ClawbanIOS/Assets.xcassets/Contents.json project.yml scripts/testflight.sh docs/ios.md)" "Mac none, iPhone none"
is "of the tests of both" "$(both Change blood/ios/a_tests.blood blood/ios/app/PhoneTests.swift blood/kit/a_tests.blood)" "Mac none, iPhone none"
is "one that opts out of the upload" "$(both 'Change [skip testflight]' blood/kit/a.blood)" "Mac release, iPhone none"
uploaded 9; plan Change blood/ios/a.blood >/dev/null; plan Change docs/a.md >/dev/null
is "an upload that failed is tried again by the next push" "$(iphone)" testflight
since=-1
is "a second under a day after the last upload" "$(iphone)" none
is "  it says why, and until when" "$(iphone -v)" "At most one build a day, and ios-build-9 is 23 h old: this waits for the first push after 2026-01-01 12:00:00 UTC
none"
plan Change docs/b.md >/dev/null; since=0
is "  what waited goes along with the first push after it" "$(iphone)" testflight
since=-86401
is "an upload in the future holds nothing up" "$(iphone)" testflight
since=-1; git tag ios-build-10 "$(git hash-object -w "$T/clock")"
is "nor does one that can't be read, though the one before it is young" "$(iphone)" testflight
git tag -d ios-build-10 >/dev/null; since=86000; noon=$((noon + 86400)) uploaded 10; plan Change blood/ios/a.blood >/dev/null
is "the highest number counts, 10 and not 9" "$(iphone)" none
# The step of the workflow itself, on a push and started by hand with its switch.
step="$(ruby -ryaml -e 'puts YAML.load_file(ARGV[0])["jobs"]["testflight"]["steps"].find { |one| one["id"] == "plan" }["run"]' "$root/.github/workflows/ios.yml")"
for force in "" true; do (cd "$T/repo" && PATH="$T/bin:$PATH" FORCE=$force GITHUB_OUTPUT="$T/force$force" GITHUB_STEP_SUMMARY=/dev/null bash -ec "$step" 2>/dev/null); done
is "started by hand with \`force\` it goes past the day" "$(cat "$T/force" "$T/forcetrue" | paste -sd ' ' -)" "plan=none plan=testflight"
exit $failed
