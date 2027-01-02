#!/bin/bash
# What scripts/ci-release-plan.sh counts as a change of the app, and when scripts/ci-promote-plan.sh releases. It runs the
# real scripts in a made-up repo with a stand-in for gh. That all files count which the seven programs are built from is taken from the workspace itself. Usage: plan_tests.sh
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
# ci-gives-way.sh: main's keeping ends when another run waits for a runner, which a PR's check does while both runners are taken, before it can
# ask for the place. A stand-in for gh runs the real filters on made-up runs and jobs.
# They wait for their clock most of the time: they run first, beside all the rest of this file, in a folder of their own, and what they say comes at its end.
(
W="$T/gives" && mkdir -p "$W/bin" || { echo "FAIL  ci-gives-way.sh: no folder for its cases"; exit 1; }
cat >"$W/bin/gh" <<'GH'
#!/bin/bash
[ -e "$W/down" ] && exit 1
path="$2" filter="$4"
case "$path" in */jobs*) id="${path#*runs/}"; id="${id%%/*}"; jq -r "$filter" "$W/jobs-$id.json" 2>/dev/null || echo '{"jobs":[]}' | jq -r "$filter" ;; *) jq -r "$filter" "$W/runs.json" ;; esac
GH
chmod +x "$W/bin/gh"
gives() {  # gives RUNS JOBS-OF-20 [--any]: what the watch did to a program that runs 3 s, and why
    rm -f "$W"/jobs-*.json "$W/why" "$W/down"; echo "{\"workflow_runs\":$1}" >"$W/runs.json"; [ -z "${2:-}" ] || echo "{\"jobs\":$2}" >"$W/jobs-20.json"
    sleep 3 & local it=$!
    env PATH="$W/bin:$PATH" W="$W" GITHUB_REPOSITORY=a/b GITHUB_RUN_ID=10 EVERY=1 scripts/ci-gives-way.sh ${3:-} $it "$W/why"
    if wait $it; then echo "ran to its end $(cat "$W/why" 2>/dev/null)"; else echo "ended: $(cat "$W/why")"; fi
}
mine='{"id":10,"name":"Slow steps","status":"in_progress"}' release='{"id":20,"name":"Release","status":"in_progress"}' done='{"id":30,"name":"CI","status":"completed"}'
waiting='{"id":40,"name":"CI","status":"queued"}' later='{"id":50,"name":"CI","status":"queued"}' self='{"id":10,"name":"Slow steps","status":"queued"}'
is "nothing else runs: keeping runs to its end" "$(gives "[$mine,$done]")" "ran to its end "
is "a check that waits for a runner: keeping ends at once" "$(gives "[$mine,$waiting]")" "ended: another run waits for a runner: 40 CI queued"
is "Release only runs: keeping goes on beside it" "$(gives "[$mine,$release]" '[{"name":"check","status":"in_progress"}]')" "ran to its end "
is "a run in progress whose job waits for a runner: keeping ends" "$(gives "[$mine,$release]" '[{"name":"check","status":"completed"},{"name":"release","status":"queued"}]')" "ended: another run waits for a runner: 20 Release a job queued"
is "its own run waiting counts for nothing" "$(gives "[$self]")" "ran to its end "
# --any, for the slow steps and the sanitizers: any other run that is only running is enough, and its own still isn't.
is "--any: Release that only runs ends it at once" "$(gives "[$mine,$release]" '[{"name":"check","status":"in_progress"}]' --any)" "ended: another run runs or waits: 20 Release in progress"
is "  as does one that waits" "$(gives "[$mine,$waiting]" "" --any)" "ended: another run runs or waits: 40 CI queued"
is "  but its own run, and one that is done, count for nothing" "$(gives "[$self,$done]" "" --any)" "ran to its end "
: >"$W/down"
is "GitHub can't be asked: keeping goes on, and asks again" "$(rm -f "$W/why"; sleep 3 & it=$!; env PATH="$W/bin:$PATH" W="$W" GITHUB_REPOSITORY=a/b GITHUB_RUN_ID=10 EVERY=1 scripts/ci-gives-way.sh $it "$W/why"; wait $it && echo "ran to its end")" "ran to its end"
# A run that comes to wait later is seen within EVERY seconds.
echo "{\"workflow_runs\":[$mine]}" >"$W/runs.json"; rm -f "$W/down" "$W/why"
sleep 6 & it=$!; (sleep 2; echo "{\"workflow_runs\":[$mine,$later]}" >"$W/runs.json") &
started=$SECONDS; env PATH="$W/bin:$PATH" W="$W" GITHUB_REPOSITORY=a/b GITHUB_RUN_ID=10 EVERY=1 scripts/ci-gives-way.sh $it "$W/why"; wait $it; code=$?
is "  one that comes to wait later ends it within a few seconds" "$code $([ $((SECONDS - started)) -le 4 ] && echo soon)" "143 soon"
# --after, for keeping that has its turn: whoever waits, it goes on until its time is over.
is "--after: a check that waits doesn't end keeping that has its turn" "$(gives "[$mine,$waiting]" "" "--after 60")" "ran to its end "
is "  and when its time is over it ends" "$(gives "[$mine]" "" "--after 1")" "ended: its turn of 0 minutes is over"
# ci-turn.sh: when keeping has its turn. turn FRESH-HOURS-AGO TURN-HOURS-AGO, each empty for none: what it says and leaves.
turn() {
    local k="$W/kept" now; now="$(date +%s)"; rm -rf "$k"; mkdir -p "$k/now"
    [ -z "$1" ] || echo $((now - $1 * 3600)) >"$k/now/fresh"
    [ -z "$2" ] || echo $((now - $2 * 3600)) >"$k/turn"
    if KEPT="$k" scripts/ci-turn.sh; then [ $(($(cat "$k/turn") - now)) -ge 0 ] && echo "noted"; else echo "no turn"; fi | paste -sd ' ' -
}
is "a fill from nothing that is due, but not overdue, has no turn" "$(turn 23 "")" "no turn"
is "  after 24 hours it has one, and that is noted" "$(turn 25 "")" "what is kept began from nothing 25 hours ago noted"
is "  not again within 6 hours, whatever became of it" "$(turn 30 5)" "no turn"
is "  but after them" "$(turn 32 7)" "what is kept began from nothing 32 hours ago noted"
is "  nothing kept: it has its turn" "$(turn "" "")" "nothing is kept noted"
is "  nor that twice within 6 hours" "$(turn "" 1)" "no turn"
# The step of slow.yml itself, with stand-ins for what it starts: with a turn the place isn't given away, and without one it is.
step="$(ruby -ryaml -e 'puts YAML.load_file(".github/workflows/slow.yml")["jobs"]["check"]["steps"].find { |s| s["id"] == "keep" }["run"]')"
mkdir -p "$W/step/scripts"
printf '#!/bin/bash\necho "watch $*" | sed "s/ [0-9]* file$/ PID file/" >"$SAID"\n' >"$W/step/scripts/ci-gives-way.sh"
printf '#!/bin/bash\nwhile [ ! -s "$SAID" ]; do sleep 0.1; done; echo "$1 ${CLAWBAN_CHECK_GIVES_WAY:-nobody}; $(cat "$SAID")"\n' >"$W/step/scripts/ci-bundle.sh"
keeps() {  # keeps HOW TURN-CODE
    printf '#!/bin/bash\necho overdue; exit %s\n' "$2" >"$W/step/scripts/ci-turn.sh"; chmod +x "$W/step/scripts/"*; rm -f "$W/step/said"
    (cd "$W/step" && SAID="$W/step/said" HOW="$1" CLAWBAN_CHECK_GIVES_WAY=file bash -e -c "$step" | tail -1)
}
is "slow.yml: keeping with its turn gives way to nobody, for 50 minutes" "$(keeps --keep 0)" "--keep nobody; watch --after 3000 PID file"
is "  without one it gives way as before" "$(keeps --keep 1)" "--keep file; watch PID file"
is "  and only taking an offer never has one" "$(keeps --adopt 0)" "--adopt file; watch PID file"
) >"$T/gives.said" 2>&1 &
gives_at=$!
# Each alone would take long, so the script's own two patterns are asked, as it asks them.
patterns="$(grep -E '^(NOT_)?APP\+?=' scripts/ci-release-plan.sh)" && [ -n "$patterns" ] || exit 1
counts() { (eval "$patterns"; /usr/bin/grep -E "$APP" | /usr/bin/grep -Ev "$NOT_APP"); }
# From an entry's package.blood to those it names, and so on, but not those that are only for its tests. A file belongs to the package in the
# deepest folder above it.
cd blood || exit 1
packages=(mac engine/main mcp/server mcp/bridge recover/beside rex/hook workshop/main)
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
is "of $(wc -l <"$T/built" | tr -d ' ') files that the seven programs are built from, those that wouldn't count" "${missing:-none}" none
# What else counts goes into the bundle, or makes it.
# clawban-gate, the eighth program, is in Swift, and all of it but its trials, tests and relay counts.
more="$(command git -C "$root" ls-files -co --exclude-standard blood | counts | grep -vE '^blood/link/(Package\.swift|build\.sh|Sources/(ClawbanLink|GateCore|clawban-gate)/[A-Za-z0-9]+\.swift)$' | sort | comm -13 "$T/built" - | tr '\n' ' ')"
is "what counts besides" "$more" "blood/pack/AppIcon.icns blood/pack/info.sh blood/pack/pack.sh blood/pack/sparkle.sh blood/pack/toolchain.sh "

is "a change of the app" "$(plan Change blood/mac/main.blood)" release
is "a change of the gate for the iPhone" "$(plan Change blood/link/Sources/GateCore/Gate.swift)" release
is "a change of the relay and the link's trials" "$(plan Change blood/link/relay/relay.sh blood/link/check.sh blood/link/trial-app/App.swift)" none
is "a change of the text for the captain" "$(plan Change blood/prompts/captain.md)" release
is "docs, tests, scripts and the iPhone app" "$(plan Change blood/PLAN.md blood/AGENTS.md blood/docs/a.md blood/mac/a_tests.blood blood/rex/samples/a.json \
    blood/scripts/check.sh blood/ios/main.blood blood/pack/check.sh blood/pack/publish.sh blood/pack/promote.sh blood/pack/certificate.sh blood/pack/notes.sh blood/pack/appcast.sh blood/pack/ed25519.sh blood/pack/ed25519.swift blood/.gitignore)" none
is "the texts of the first beta and of a release" "$(plan Change blood/pack/first-beta.txt blood/pack/release.txt)" none
is "a change beside blood/" "$(plan Change scripts/a.sh docs/a.md project.yml .github/workflows/a.yml)" none
is "a change that opts out" "$(plan 'Change [skip release]' blood/mac/main.blood)" none
cat >"$T/bin/gh" <<END
#!/bin/bash
case "\$*" in *releases/tags/beta-feed*) echo "\$FEED" ;; *) echo "Built from \\\`\$(cat "$T/base")\\\`" ;; esac
END
chmod +x "$T/bin/gh"
is "nothing changed, and beta-feed has appcast.xml" "$(FEED=true plan Docs docs/b.md)" none
is "nothing changed, but beta-feed is missing appcast.xml" "$(FEED=false plan Docs docs/c.md)" release
printf '#!/bin/bash\necho "Built from \\`$(cat "%s/base")\\`"\n' "$T" >"$T/bin/gh" && chmod +x "$T/bin/gh"

# Releasing. gh gives what GitHub would, out of these files: the page of the newest hundred, the latest release, and the merged PRs with the label.
cat >"$T/bin/gh" <<END
#!/bin/bash
for last in "\$@"; do :; done
case "\$*" in "api "*/releases/latest*) from=latest ;; "api "*) from=page ;; "pr list "*"--base "*) exit 8 ;; "pr list "*"--state merged --label release "*) from=labelled ;; *) exit 8 ;; esac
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
releases "Promoted"; echo "- It" >"$T/repo/blood/pack/release.txt"; git add -A; later "Its text"
is "a merged PR that brings only the text of a release, without the label" "$(promote)" none
label
is "  with the label: the newest beta is released" "$(promote)" promote
releases "Promoted"; later "$(printf 'It\n\nRelease: stable')"
is "a commit that asks for it" "$(promote)" promote

# PRs that reach main together: each a branch with one commit, merged into a bundle's branch, which is merged into main. Nothing of one may be left
# out because of another. together MESSAGE "SUBJECT FILE".. merges them so, with MESSAGE for the bundle's own merge, and the last build was of main
# before it. It keeps the heads, by their place, in $T/heads.
together() {
    local message="$1" from one file; shift
    from="$(git rev-parse HEAD)"; echo "$from" >"$T/base"; : >"$T/heads"
    git checkout -q -b together
    for one in "$@"; do
        file="${one##* }"; git checkout -q --detach "$from"; mkdir -p "$T/repo/$(dirname "$file")"; echo "$RANDOM$RANDOM" >>"$T/repo/$file"
        git add -A; git commit -q -m "${one% *}"; git rev-parse HEAD >>"$T/heads"
        git checkout -q together; git merge -q --no-ff --no-edit "$(tail -1 "$T/heads")"
    done
    git checkout -q main; git merge -q --no-ff -m "$message" together; git branch -q -D together
}
release_plan() { (cd "$T/repo" && PATH="$T/bin:$PATH" scripts/ci-release-plan.sh); }
plan_gh() { printf '#!/bin/bash\necho "Built from \\`$(cat "%s/base")\\`"\n' "$T" >"$T/bin/gh"; }
cp "$T/bin/gh" "$T/gh-releases"; plan_gh
together "Merge pull request #9: a bundle" "One [skip release] blood/mac/a.blood" "Two blood/mac/b.blood"
is "a bundle: one PR's [skip release] doesn't hold back the other's change" "$(release_plan)" release
together "Merge pull request #9: a bundle" "One blood/mac/a.blood" "$(printf 'Two\n\nRelease: none') blood/mac/b.blood" "Three docs/a.md"
is "  nor does a 'Release: none' of a later one" "$(release_plan)" release
together "Merge pull request #9: a bundle [skip release]" "One blood/mac/a.blood" "Two docs/a.md"
is "  nor the [skip release] of the bundle's own merge" "$(release_plan)" release
together "Merge pull request #9: a bundle" "One [skip release] blood/mac/a.blood" "Two docs/a.md"
is "  when all that changes the app opts out, there is none" "$(release_plan)" none
git rev-parse HEAD >"$T/base"; echo "$RANDOM" >>"$T/repo/blood/mac/d.blood"; git add -A; later "A change of the app, whose release run was cancelled or replaced"
later "Then docs only"
is "a release run that was cancelled or replaced: the next one builds what it would have" "$(release_plan)" release

# The label on one PR of a bundle. GitHub gives such a PR its head as its merge commit, or none.
cp "$T/gh-releases" "$T/bin/gh"
releases "Promoted"
together "Merge pull request #9: a bundle" "One blood/mac/a.blood" "Two docs/a.md"
labelled() { jq -n --arg oid "$1" --arg head "$2" '[{number: 7, title: "One of the bundle", mergeCommit: (if $oid == "" then null else {oid: $oid} end), headRefOid: $head}]' >"$T/labelled"; }
labelled "$(sed -n 1p "$T/heads")" "$(sed -n 1p "$T/heads")"
is "the label on one PR of a bundle, merged with the bundle: it is released" "$(promote)" promote
labelled "" "$(sed -n 2p "$T/heads")"
is "  also when GitHub gives no merge commit: its head counts" "$(promote)" promote
labelled "$(git commit-tree -m Elsewhere "HEAD^{tree}")" ""
is "  but not a head that isn't in main" "$(promote)" none
labelled "$(git rev-parse HEAD^2)" ""
is "  a PR merged into the bundle's branch, not main, counts too (the list isn't of main's PRs alone)" "$(promote)" promote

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
is "of what uploads" "$(both Change Sources/a.swift project.yml scripts/app-store.sh scripts/testflight.sh docs/ios.md blood/pack/release.txt)" "Mac none, iPhone none"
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
since=0; uploaded 11
together "Merge pull request #9: a bundle" "One [skip testflight] blood/ios/a.blood" "Two blood/ios/b.blood"
is "iPhone: one PR's [skip testflight] in a bundle doesn't hold back the other's" "$(iphone)" testflight
uploaded 12; together "Merge pull request #9: a bundle [skip testflight]" "One blood/ios/a.blood"
is "  nor the [skip testflight] of the bundle's own merge" "$(iphone)" testflight
uploaded 13; together "Merge pull request #9: a bundle" "One [skip testflight] blood/ios/a.blood" "Two docs/a.md"
is "  when all of the iPhone's changes opt out, there is none" "$(iphone)" none

# The bundle of ci.yml: scripts/ci-bundle.sh, in a checkout of a made-up repo whose origin is a bare one. What it calls is a stand-in that notes the
# tree it was called on. The check fails when the tree has a PR's file that says "bad", and says so as check.sh would.
B="$T/bundle" && mkdir -p "$B/seed/scripts" "$B/seed/blood/scripts/pack" "$B/seed/blood/pack" || exit 1
# Blood stays from one run to the next: here in the folder that each case makes anew.
export CLAWBAN_BLOODS="$B/folder/bloods"
cp scripts/ci-bundle.sh scripts/ci-blood.sh "$B/seed/scripts/" && cp blood/scripts/pack/clear.sh "$B/seed/blood/scripts/pack/" || exit 1
stub() { printf '#!/bin/bash\n%s\n' "$2" >"$B/seed/$1" && chmod +x "$B/seed/$1"; }
stub blood/scripts/check.sh 'echo "check $* $(git rev-parse HEAD) $(cat blood/prs/* 2>/dev/null | tr "\n" " ")with $(command -v blood)" >>"$CALLS"
echo "reach ${CLAWBAN_CHECK_REACH:-}" >>"$CALLS.reach"
# Whether the Blood it runs with is held while it runs: space.sh gives up only one that it gets alone.
for one in "${CLAWBAN_BLOODS:-/none}"/blood-*.using; do [ -e "$one" ] || continue; if lockf -k -t 0 "$one" true 2>/dev/null; then echo free; else echo held; fi; done >>"$CALLS.using"
# What --keep leaves in blood/build, --slow names: it has to begin from nothing.
[ "$1" != --keep ] || mkdir -p blood/build/db/check; [ "$1" != --slow ] || ls blood/build/db >>"$CALLS" 2>/dev/null
grep -qs slow blood/prs/* && { trap "echo told >>\"\$CALLS\"; exit 143" TERM; sleep 30 & wait; }
grep -qs once blood/prs/* && printf "ok    test, alone: 1 that came too late passed: a.b\nfailed once, right alone: a.b\nlate  box, not seen: it goes down, as this Mac was too busy to look, also alone\n"
if grep -qs bad blood/prs/*; then printf "FAIL  test\n        FAIL  a.late: Timeout\nok    test, alone: it passed\nFAIL  box\n        FAIL it goes down: 0 steps\n      exit 1\n"; exit 1; fi'
# The stand-in for facts, with its name quoted: the test that the release needs no such language looks for the name. What a PR's own files choose:
# the tests, and box for one that says "bad". Blind, it can't tell.
stub blood/scripts/facts."py" '[ "$1 $2 $4" != "chosen --base --of" ] || { [ ! -e "$CALLS.blind" ] || exit 9; echo "run test"; git diff --name-only "$3...$5" | grep -q . || exit 9
  for f in $(git diff --name-only "$3...$5"); do git show "$5:$f" | grep -q bad && echo "run box"; done; exit 0; }
[ "$1 $2" != "kept adopt" ] || { echo "adopt ${#3} ${#4}${5:+ $5}" >>"$CALLS"; [ -e "$CALLS.offered" ] && echo "kept: the green check of a PR" || echo "nothing taken"; exit; }
[ "$1 $2" = "concerns --base" ] || exit 9; [ -n "$(git diff --name-only "$3" HEAD -- blood)" ] && echo yes || echo no'
stub blood/scripts/pack/space.sh 'echo "space $*" >>"$CALLS"; [ ! -e "$CALLS.full" ]'
stub blood/pack/toolchain.sh 'echo "toolchain $(grep -o "new$" blood/pack/toolchain.sh)" >>"$CALLS"; mkdir "$1" && mkdir "$1/bin" && printf "#!/bin/bash\n" >"$1/bin/blood" && chmod +x "$1/bin/blood"'
printf '/build/\n' >"$B/seed/blood/.gitignore"; echo shared >"$B/seed/blood/shared"
bgit() { command git -C "$B/$1" -c user.name=Mara -c user.email=mara@example.invalid -c commit.gpgsign=false "${@:2}"; }
command git init -q --bare -b main "$B/remote.git" && bgit remote.git config uploadpack.allowAnySHA1InWant true || exit 1
bgit seed init -q -b main && bgit seed add -A && bgit seed commit -qm Base && bgit seed remote add origin "$B/remote.git" && bgit seed push -q origin main || exit 1
# pr NUMBER TEXT [FILE]: a branch off main whose PR adds blood/prs/NUMBER, or writes TEXT into FILE. It prints NUMBER:HEAD.
pr() {
    bgit seed checkout -q -B "pr$1" origin/main && mkdir -p "$B/seed/blood/prs" && echo "$2" >"$B/seed/${3:-blood/prs/$1}" &&
        bgit seed add -A && bgit seed commit -qm "PR $1" && bgit seed push -q -f origin "pr$1" && echo "$1:$(bgit seed rev-parse HEAD)"
}
# bundle LIST: runs the script on these in a fresh checkout. The results are in $B/results, the calls in $B/calls.
bundle() {
    rm -rf "$B/work" "$B/folder" "$B/calls"* && command git clone -q "$B/remote.git" "$B/work" && mkdir "$B/folder" && : >"$B/calls" || exit 1
    (cd "$B/work" && env GITHUB_WORKSPACE="$B/work" CALLS="$B/calls" FOLDER="$B/folder" LIST="$1" BASE_REF=main ${BUNDLE_FULL:+CALLS_FULL=1} ${BUNDLE_BLIND:+CALLS_BLIND=1} \
        bash -c '[ -z "${CALLS_FULL:-}" ] || : >"$CALLS.full"; [ -z "${CALLS_BLIND:-}" ] || : >"$CALLS.blind"; scripts/ci-bundle.sh' >"$B/log" 2>&1)
    code=$?; cp "$B/folder/results" "$B/results" 2>/dev/null || : >"$B/results"
}
got() { jq -r "$1" "$B/results" | tr '\n' ' ' | sed 's/ *$//'; }
checks() { grep -c '^check ' "$B/calls"; }
base="$(bgit seed rev-parse origin/main)"
one="$(pr 1 good)" two="$(pr 2 good)" three="$(pr 3 good)" four="$(pr 4 good)"
bundle "$one"
is "bundle: one PR is checked alone, against main" "$code $(checks) $(got '"\(.number) \(.conclusion) \(.title)"')" "0 1 1 success Passed"
is "  with main as its base, and Blood fetched once" "$(cut -d' ' -f1-3 "$B/calls" | tr '\n' '|')" "space 12 this|toolchain |check --base $base|"
is "  on the PR merged into main" "$(bgit work rev-parse HEAD^1 HEAD^2 | tr '\n' ' ')" "$base ${one#*:} "
is "  its text names its head" "$(got .text)" "- Checked alone, as #1 (${one:2:7}), on main at ${base:0:7}: passed."
bundle "$four $two $one $three $one"
is "four that wait: one check, and each has its result" "$code $(checks) $(got '"\(.number):\(.sha)=\(.conclusion)"')" "0 1 $one=success $two=success $three=success $four=success"
is "  merged in the order of their numbers, all four in the tree" "$(grep -o 'good good good good' "$B/calls")" "good good good good"
is "  each text names all four heads" "$(jq -s '[.[] | .text | test("together: #1 .*, #2 .*, #3 .*, #4 \\(")] | all' "$B/results")" true
with_main="$(pr 5 other blood/shared)"
bgit seed checkout -q main && echo changed >"$B/seed/blood/shared" && bgit seed commit -qam "Main moves" && bgit seed push -q origin main
base="$(bgit seed rev-parse origin/main)"
bgit seed checkout -q -B pr6 origin/main && echo six >"$B/seed/blood/shared" && bgit seed commit -qam "PR 6" && bgit seed push -q -f origin pr6 && six="6:$(bgit seed rev-parse HEAD)"
bgit seed checkout -q -B pr7 origin/main && echo seven >"$B/seed/blood/shared" && mkdir -p "$B/seed/blood/prs" && echo good >"$B/seed/blood/prs/7" && bgit seed add -A && bgit seed commit -qm "PR 7" && bgit seed push -q -f origin pr7 && seven="7:$(bgit seed rev-parse HEAD)"
bundle "$one $with_main $six $seven $two"
is "one conflicts with main, one with a PR before it" "$code $(got '"\(.number)=\(.conclusion)"')" "0 5=failure 7=later 1=success 2=success 6=success"
is "  the first fails without a check, the other has no result in this run, so the rest have theirs at once" "$(checks) $(got 'select(.number == 5) | .title')" "1 Conflicts with main"
is "  it is for the next check" "$(cat "$B/folder/later") $(grep -c 'For the next check: #7.' "$B/log")" "$seven 1"
is "  and its story says why" "$(sed 's/: it conflicts .*//' "$B/folder/story/7")" "- Left out of the bundle of #1 (${one:2:7}), #2 (${two:2:7}), #6 (${six:2:7})"
bundle "$seven"
is "  the next check takes it alone" "$code $(checks) $(got '"\(.number) \(.conclusion) \(.title)"')" "0 1 7 success Passed"
bad="$(pr 3 bad)"
bundle "$one $two $bad $four"
is "one of four fails in a step that only its own files choose: it is taken out, the others are checked once more, then it alone" "$code $(checks) $(got '"\(.number)=\(.conclusion)"')" "0 3 1=success 2=success 4=success 3=failure"
is "  the others, without it, run only what it reaches; it alone all that it needs" "$(cut -d' ' -f2- "$B/calls.reach" | tr '\n' '|')" "|${bad#*:}||"
is "  the others' texts say why they were checked again" "$(jq -r 'select(.number == 4) | .text' "$B/results" | sed -n 2p)" "- Its own files choose none of box: so it is checked once more without #3 (${bad:2:7})."
is "  and that of it only what #3 reaches ran" "$(jq -r 'select(.number == 4) | .text' "$B/results" | sed -n 3p | sed 's/.*passed\. //')" "Of it only what #3 reaches ran: all else had passed with them."
is "  its own, why it was taken out" "$(jq -r 'select(.number == 3) | .text' "$B/results" | sed -n 2p | cut -d: -f1)" "- Its own files choose box, which failed"
is "  and nothing is for the next check" "$(grep -c . "$B/folder/later")" "0"
bad2="$(pr 5 bad)"
bundle "$one $bad $bad2"
is "two of three fail so: the other is checked once more, then the two by the same rule, which halves them" "$code $(checks) $(got '"\(.number)=\(.conclusion)"')" "0 4 1=success 5=later 3=failure"
is "  only the second round runs less" "$(cut -d' ' -f2- "$B/calls.reach" | tr '\n' '|')" "|${bad#*:} ${bad2#*:}|||"
BUNDLE_BLIND=1 bundle "$one $two $bad $four"
is "one of four fails, and what its own files choose can't be told: only its first half is checked again, and the other is for the next check" "$code $(checks) $(got '"\(.number)=\(.conclusion)"')" "0 2 3=later 4=later 1=success 2=success"
is "  each text names what failed, but not what passed alone" "$(jq -r 'select(.number == 3) | .text' "$B/results" | head -1 | sed 's/.*failed with: //')" "FAIL box; FAIL it goes down: 0 steps."
is "  and says what comes next" "$(jq -r 'select(.number == 4) | .text' "$B/results" | sed -n 2p | cut -d, -f1)" "- So its first half"
is "  which the report starts" "$(tr '\n' ' ' <"$B/folder/later")" "$bad $four "
BUNDLE_BLIND=1 bundle "$bad $four"
is "  the next check: again a half, and so the oldest has a result" "$code $(checks) $(got '"\(.number)=\(.conclusion)"')" "0 2 4=later 3=failure"
is "  its text says how it got there" "$(jq -r 'select(.number == 3) | .text' "$B/results" | sed 's/ (.*//' | grep . | tr '\n' '|')" "- Checked together: #3|- Checked alone, as #3|"
bundle "$four"
is "  and the one after it passes" "$code $(got '"\(.number)=\(.conclusion) \(.title)"')" "0 4=success Passed"
once="$(pr 8 once)"
bundle "$once"
is "one that passed as a test failed once and was right alone: its title says so" "$code $(got '"\(.number) \(.conclusion) \(.title)"')" "0 8 success Passed, but 1 failed once and was right alone"
is "  and its text names it, and what box didn't see" "$(got .text | cut -d: -f2-)" " passed. - failed once, right alone: a.b - late box, not seen: it goes down, as this Mac was too busy to look, also alone"
bundle "$bad"
is "one alone fails, as it would today" "$code $(checks) $(got '"\(.conclusion) \(.title)"')" "0 1 failure Failed"
old="$one"; bgit seed checkout -q pr1 && echo bad >"$B/seed/blood/prs/1" && bgit seed commit -qam "Pushed late" && bgit seed push -q origin pr1
bundle "$old $two"
is "a head pushed after the bundle began isn't in it: the head it was given is checked" "$code $(got '"\(.sha)=\(.conclusion)"')" "0 ${old#*:}=success ${two#*:}=success"
bundle "9:0123456789abcdef0123456789abcdef01234567 $two"
is "a head that is gone has no result, and the others do" "$code $(got .number)" "0 2"
docs="$(pr 8 docs docs.md)"
bundle "$docs"
is "nothing in blood/ changed: passed, with nothing fetched or checked" "$code $(got .title) $(grep -c . "$B/calls")" "0 Nothing to check 0"
bgit seed checkout -q -B pr10 origin/main && echo "# new" >>"$B/seed/blood/pack/toolchain.sh" && mkdir -p "$B/seed/blood/prs" && echo bad >"$B/seed/blood/prs/10"
bgit seed add -A && bgit seed commit -qm "PR 10" && bgit seed push -q -f origin pr10 && ten="10:$(bgit seed rev-parse HEAD)"
BUNDLE_BLIND=1 bundle "$two $ten"
is "a PR that wants another Blood: each tree is checked with the Blood it wants, the bundle and then its first half" "$(grep '^toolchain' "$B/calls" | tr '\n' '|')" "toolchain new|toolchain |"
is "  and each check with the Blood that was fetched last" "$(awk '/^toolchain/ { n++ } /^check/ { print n }' "$B/calls" | tr '\n' ' ')" "1 2 "
bgit seed checkout -q -B next origin/main && echo next >"$B/seed/blood/next" && bgit seed add -A && bgit seed commit -qm Next && bgit seed push -q origin next
bgit seed checkout -q -B pr11 next && mkdir -p "$B/seed/blood/prs" && echo good >"$B/seed/blood/prs/11" && bgit seed add -A && bgit seed commit -qm "PR 11" && bgit seed push -q -f origin pr11 && eleven="11:$(bgit seed rev-parse HEAD)"
bundle "$eleven:71:next $two:72:main $four:73"
is "PRs to two branches: a bundle for each, one after the other, each on its own branch" "$code $(checks) $(got '"\(.number)=\(.conclusion)"')" "0 2 2=success 4=success 11=success"
is "  main's first, as it has the lowest number" "$(grep -o 'check --base [0-9a-f]*' "$B/calls" | cut -d' ' -f3 | tr '\n' ' ')" "$(bgit seed rev-parse origin/main) $(bgit seed rev-parse origin/next) "
slow="$(pr 12 slow)"
rm -rf "$B/work" "$B/folder" "$B/calls"* && command git clone -q "$B/remote.git" "$B/work" && mkdir "$B/folder" && : >"$B/calls" || exit 1
(cd "$B/work" && exec env GITHUB_WORKSPACE="$B/work" CALLS="$B/calls" FOLDER="$B/folder" LIST="$slow" scripts/ci-bundle.sh >"$B/log" 2>&1) & stopped=$!
for ((i = 0; i < 100; i++)); do grep -q '^check' "$B/calls" && break; sleep 0.1; done; sleep 0.5; kill -TERM $stopped; wait $stopped; code=$?
is "told to stop, as a cancelled job is: it tells check.sh, and stops without a result" "$code $(grep -c told "$B/calls") $(grep -c . "$B/folder/results")" "143 1 0"
# The remote says which head each PR has now, as GitHub's refs/pull/NUMBER/head do. One that has another has no result: its new head has a check of its own.
late="$(bgit seed rev-parse pr1)"
bgit remote.git update-ref refs/pull/1/head "$late" && bgit remote.git update-ref refs/pull/2/head "${two#*:}" || exit 1
bundle "$old $two"
is "a PR whose head was replaced before its round has no result, and the others are checked without it" "$code $(checks) $(got .number) $(grep -c '^check .* good with' "$B/calls")" "0 1 2 1"
is "  and the log says why" "$(grep -c '^#1 (.*) has a newer head, which has a check of its own' "$B/log")" "1"
bgit remote.git update-ref refs/pull/2/head "$late" || exit 1
bundle "$old $two"
is "  all of them replaced: nothing is checked, and none has a result" "$code $(checks) $(grep -c . "$B/results")" "0 0 0"
# While a round runs: when all of its heads were replaced, it ends at once, and the run goes on.
bgit remote.git update-ref refs/pull/12/head "${slow#*:}" || exit 1
rm -rf "$B/work" "$B/folder" "$B/calls"* && command git clone -q "$B/remote.git" "$B/work" && mkdir "$B/folder" && : >"$B/calls" || exit 1
(cd "$B/work" && exec env GITHUB_WORKSPACE="$B/work" CALLS="$B/calls" FOLDER="$B/folder" LIST="$slow" CI_BUNDLE_EVERY=0.2 scripts/ci-bundle.sh >"$B/log" 2>&1) & running=$!
for ((i = 0; i < 100; i++)); do grep -q '^check' "$B/calls" && break; sleep 0.1; done
sleep 0.5; is "  a round whose heads are still theirs runs on" "$(kill -0 $running 2>/dev/null && echo runs)" "runs"
bgit remote.git update-ref refs/pull/12/head "$late" || exit 1
started=$SECONDS; wait $running; code=$?
is "  one whose heads were all replaced while it ran ends at once: check.sh is told, and none has a result" "$code $(grep -c told "$B/calls") $(grep -c . "$B/folder/results") $((SECONDS - started < 10))" "0 1 0 1"
is "  and the log says why" "$(grep -c 'have newer heads, each with a check of its own: this check ended' "$B/log")" "1"
# Its output ends with its check, as a job's step waits for that: the watch beside a round ends its sleep too (30 s here), and holds no output.
quick="$(pr 13 quick)" && bgit remote.git update-ref refs/pull/13/head "${quick#*:}" || exit 1
rm -rf "$B/work" "$B/folder" "$B/calls"* && command git clone -q "$B/remote.git" "$B/work" && mkdir "$B/folder" && : >"$B/calls" || exit 1
started=$SECONDS
(cd "$B/work" && exec env GITHUB_WORKSPACE="$B/work" CALLS="$B/calls" FOLDER="$B/folder" LIST="$quick" scripts/ci-bundle.sh 2>&1) | cat >"$B/log"
is "  a round's watch ends with it: what reads the output has its end with the check's" "$((SECONDS - started < 10)) $(grep -c . "$B/folder/results")" "1 1"
for one in 1 2 12 13; do bgit remote.git update-ref -d "refs/pull/$one/head" || exit 1; done
BUNDLE_FULL=1 bundle "$two"
is "no room: no result, and the run fails" "$([ $code != 0 ] && echo failed) $(got .number)$(grep -c '^check' "$B/calls")" "failed 0"
for how in --all --slow --sanitizers; do
    rm -rf "$B/work" "$B/folder" "$B/calls"* && command git clone -q "$B/remote.git" "$B/work" && mkdir "$B/folder" && : >"$B/calls" || exit 1
    (cd "$B/work" && exec env GITHUB_WORKSPACE="$B/work" CALLS="$B/calls" FOLDER="$B/folder" scripts/ci-bundle.sh $how >"$B/log" 2>&1); code=$?
    is "$how: room, Blood, and check.sh $how on what is checked out" "$code $(cut -d' ' -f1-3 "$B/calls" | tr '\n' '|')" "0 space 12 this|toolchain |check $how $(bgit work rev-parse HEAD)|"
done
rm -rf "$B/work" "$B/folder" "$B/calls"* && command git clone -q "$B/remote.git" "$B/work" && mkdir "$B/folder" && : >"$B/calls" || exit 1
# As slow.yml runs them: two steps of one job, with one FOLDER, and its step between them that clears what keeping built. The second takes the
# Blood that the first fetched, and begins from nothing.
code=0; for how in --keep --slow; do
    [ "$how" = --keep ] || (cd "$B/work" && GITHUB_WORKSPACE="$B/work" exec blood/scripts/pack/clear.sh blood/build >/dev/null) || code=$?
    (cd "$B/work" && exec env GITHUB_WORKSPACE="$B/work" CALLS="$B/calls" FOLDER="$B/folder" scripts/ci-bundle.sh $how >>"$B/log" 2>&1) || code=$?
done
at="$(bgit work rev-parse HEAD)"
is "--keep, then --slow with the same FOLDER: one Blood for both" "$code $(cut -d' ' -f1-3 "$B/calls" | tr '\n' '|')" "0 space 12 this|toolchain |adopt 40 40|check --keep $at|space 12 this|check --slow $at|"
# A green PR check of exactly this tree, offered: --keep takes it and fills nothing; --adopt only ever takes, also one of a commit behind (--behind),
# and is green without one.
for how in "--keep offered" "--adopt offered" "--adopt none"; do
    behind="" && [ "${how% *}" = --keep ] || behind=" --behind"
    rm -rf "$B/work" "$B/folder" "$B/calls"* && command git clone -q "$B/remote.git" "$B/work" && mkdir "$B/folder" && : >"$B/calls" || exit 1
    [ "${how#* }" = none ] || : >"$B/calls.offered"
    (cd "$B/work" && exec env GITHUB_WORKSPACE="$B/work" CALLS="$B/calls" FOLDER="$B/folder" scripts/ci-bundle.sh ${how% *} >"$B/log" 2>&1); code=$?
    is "$how: it takes what was offered, and nothing is checked" "$code $(cut -d' ' -f1-3 "$B/calls" | tr '\n' '|') $(grep -c 'kept: \|nothing taken' "$B/log") $(grep '^adopt' "$B/calls")" "0 space 12 this|toolchain |adopt 40 40| 1 adopt 40 40$behind"
done
# A fetch that was begun and not finished is taken away, and Blood is fetched again.
rm -f "$B/folder"/bloods/blood-*.done && : >"$B/calls" && (cd "$B/work" && exec env GITHUB_WORKSPACE="$B/work" CALLS="$B/calls" FOLDER="$B/folder" scripts/ci-bundle.sh --slow >>"$B/log" 2>&1); code=$?
is "  and one that wasn't finished is fetched again" "$code $(cut -d' ' -f1-3 "$B/calls" | tr '\n' '|')" "0 space 12 this|toolchain |check --slow $at|"
# A PR that changes workspace.blood, as one that adds a package, wants the same Blood: its folder is named after toolchain.sh and package.lock.
is "a Blood's folder is named after toolchain.sh and package.lock alone" "$(grep -c 'git ls-tree HEAD blood/pack/toolchain.sh blood/package.lock | git hash-object --stdin' scripts/ci-bundle.sh)" "1"
# Two runs, each with a FOLDER of its own, and two at once: Blood is fetched once and stays where it was, for Blood keeps its verdicts by where it is.
shared="$T/bloods" && rm -rf "$shared" && : >"$B/calls" && : >"$B/calls.using"
for one in 1 2; do rm -rf "$B/folder$one" && mkdir "$B/folder$one" || exit 1; done
two=(); for one in 1 2; do (cd "$B/work" && exec env GITHUB_WORKSPACE="$B/work" CALLS="$B/calls" FOLDER="$B/folder$one" CLAWBAN_BLOODS="$shared" scripts/ci-bundle.sh --slow >>"$B/log" 2>&1) & two+=($!); done; wait "${two[@]}"
(cd "$B/work" && exec env GITHUB_WORKSPACE="$B/work" CALLS="$B/calls" FOLDER="$B/folder1" CLAWBAN_BLOODS="$shared" scripts/ci-bundle.sh --slow >>"$B/log" 2>&1)
is "three runs, two at once, each with its own FOLDER: one Blood, fetched once, and each check with it" "$(grep -c '^toolchain' "$B/calls") $(grep -c '^check --slow' "$B/calls") $(ls "$shared" | grep -c '^blood-[0-9a-f]*$')" "1 3 1"
is "  a check holds the Blood it runs with, and nobody can take it away meanwhile" "$(sort -u "$B/calls.using" | tr '\n' ' ')" "held "
sleep 1.5
is "  and after the run it is free again" "$(for one in "$shared"/blood-*.using; do lockf -k -t 0 "$one" echo free; done)" "free"
# One that no run took for 7 days goes; the one taken stays.
mkdir "$shared/blood-0000000000000000" && : >"$shared/blood-0000000000000000.done" && touch -t 202001010000 "$shared/blood-0000000000000000.done" || exit 1
(cd "$B/work" && exec env GITHUB_WORKSPACE="$B/work" CALLS="$B/calls" FOLDER="$B/folder1" CLAWBAN_BLOODS="$shared" scripts/ci-bundle.sh --slow >>"$B/log" 2>&1)
is "  one that no run took for 7 days goes" "$(ls "$shared" | grep -cE '^blood-0+(\.done)?$')" "0"
is "  and the one taken stays" "$(ls "$shared" | grep -c '^blood-[0-9a-f]*\.done$')" "1"
# Old, but one that a run holds at this moment stays.
mkdir "$shared/blood-1111111111111111" && : >"$shared/blood-1111111111111111.done" && : >"$shared/blood-1111111111111111.using" && touch -t 202001010000 "$shared/blood-1111111111111111.done" || exit 1
lockf -k "$shared/blood-1111111111111111.using" /bin/bash -c 'echo held; sleep 8' >"$T/holds" & holder=$!
for ((i = 0; i < 50; i++)); do grep -qs held "$T/holds" && break; sleep 0.1; done
(cd "$B/work" && exec env GITHUB_WORKSPACE="$B/work" CALLS="$B/calls" FOLDER="$B/folder1" CLAWBAN_BLOODS="$shared" scripts/ci-bundle.sh --slow >>"$B/log" 2>&1)
is "  an old one that a run holds stays" "$(ls "$shared" | grep -cE '^blood-1+(\.done)?$')" "2"
kill $holder 2>/dev/null; wait $holder 2>/dev/null
wait "$gives_at"; cat "$T/gives.said"
! grep -q '^FAIL' "$T/gives.said" || failed=1
exit $failed
