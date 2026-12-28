#!/bin/bash
# scripts/ci-bundle.sh — the check of .github/workflows/ci.yml (job "check"): one run of blood/scripts/check.sh for all the PRs that wait.
# The PRs to one branch are merged by their number onto its newest commit, in this checkout, and the result counts for each of them. The PRs to
# another branch are another bundle, checked after: one check at a time, as two at once on the build Mac run out of time.
#
#   - A PR that conflicts with BASE_REF itself fails: it can't be merged anyway.
#   - One that conflicts only with a PR before it is left out, without a result in this run, so that the others get theirs as soon as they are
#     checked. Its NUMBER:SHA goes to $FOLDER/later, and ci.yml's job "report" starts the next check, which takes it.
#   - When a bundle of more than one fails, each of its PRs is told what failed, and only its first half is checked once more, by the same rule: the
#     second half goes to $FOLDER/later, for the next check. So a run takes no more rounds than halving the bundle takes, three for ci.yml's four, and the
#     oldest PR has a result at the end of it. A PR fails only when it fails alone.
#   - A head is taken by its sha: what is pushed after the bundle began isn't in it, and that push has a check of its own.
#
# It writes one line of JSON a PR to $FOLDER/results: {number, sha, conclusion, title, text}, with conclusion success or failure, or later for one
# that the next check takes. A PR without a line has no result: the run ended first, or its head couldn't be fetched. It exits 0 when every PR but
# those has a line, whatever it says.
# It has no token that can write, and needs none: ci.yml's job "report" writes the results, and nothing else does.
#
# Usage: LIST="NUMBER:SHA:ANY:BASE .." FOLDER=DIR scripts/ci-bundle.sh   (FOLDER: an empty folder, for Blood and the results; BASE: main if empty)
#        FOLDER=DIR scripts/ci-bundle.sh --all | --slow | --sanitizers | --keep | --adopt | --cones   (all of check.sh, its slow steps, its sanitizers
#        alone, main's run that keeps its database, which first takes a green PR check of exactly this tree, only that taking, or the cones of what
#        is kept alone, on what is checked out)
# The whole of it is a function, read before it runs: it checks out other trees, this file among them.
set -uo pipefail

say() { printf '%s\n' "$@"; }
short() { printf '%s' "${1:0:7}"; }
# "#1, #2 and #3"
names() {
    local out="" one i=0
    for one in "$@"; do
        i=$((i + 1)); out+="#${one%%:*}"
        if [ $i -lt $(($# - 1)) ]; then out+=", "; elif [ $i = $(($# - 1)) ]; then out+=" and "; fi
    done
    printf '%s' "$out"
}
# "#1 (abc1234), #2 (def5678)"
heads() {
    local out="" one
    for one in "$@"; do out+="${out:+, }#${one%%:*} ($(short "${one#*:}"))"; done
    printf '%s' "$out"
}
git_ci() { git -c user.name="Clawban CI" -c user.email="ci@clawban.invalid" -c commit.gpgsign=false "$@"; }

# What each PR went through, a line each, and its result.
note() { printf -- '- %s\n' "$2" >>"$FOLDER/story/$1"; }
result() {
    local pr="$1" conclusion="$2" title="$3"
    jq -nc --argjson number "${pr%%:*}" --arg sha "${pr#*:}" --arg conclusion "$conclusion" --arg title "$title" --rawfile text "$FOLDER/story/${pr%%:*}" \
        '{number: $number, sha: $sha, conclusion: $conclusion, title: $title, text: $text}' >>"$FOLDER/results"
    say "result #${pr%%:*} ($(short "${pr#*:}")): $conclusion, $title"
}

# What the last check said failed, a few lines of its log: the steps and what in them.
failing() {
    local i
    # tee, beside it, may still be writing: check.sh ends with its "exit" line.
    for ((i = 0; i < 20; i++)); do grep -qs '^      exit ' "$FOLDER/check.log" && break; sleep 0.1; done
    # A step that failed and then passed alone isn't why, and of the others the lines under them that say FAIL.
    awk 'NR == FNR { if (/^ok    [^ ]+, alone/) { sub(/,$/, "", $2); again[$2] = 1 } next }
        /^FAIL  / { name = $2; sub(/[:,]$/, "", name); red = !(name in again); if (red) print; next }
        /^[^ ]/ { red = 0 } red && /^ +FAIL[: ]/' "$FOLDER/check.log" "$FOLDER/check.log" 2>/dev/null |
        sed -E 's/^ +//; s/ +/ /g' | head -8 | paste -sd ';' - | sed 's/;/; /g'
}

# Blood for what is checked out now, in a folder named after what the tree wants of it, which stays for later runs, in what is kept
# (CLAWBAN_BLOODS, clawban-blood-kept/bloods): Blood keeps the verdicts of tests by where it is, so that from a new folder each time no test was
# ever reused, not even from main's kept database. While a run takes one, it holds BLOOD.using shared, to its end or until it takes another:
# space.sh and this only take one away that they get BLOOD.using of alone. One run at a time makes it (BLOOD.making), and one that was begun and
# not finished is made again. One that no run took for 7 days goes.
blood_for_this() {
    local want at bloods old
    # Not workspace.blood: a PR that adds a package wants the same Blood, and its version is in toolchain.sh too.
    want="$(git ls-tree HEAD blood/pack/toolchain.sh blood/package.lock | git hash-object --stdin)"
    [ "$want" != "${have_blood:-}" ] || return 0
    bloods="${CLAWBAN_BLOODS:-$HOME/Library/Caches/clawban-blood-kept/bloods}" && mkdir -p "$bloods" || return 1
    at="$bloods/blood-${want:0:16}"
    uses "$at.using" || return 1
    lockf -k "$at.making" /bin/bash -c '[ -e "$1.done" ] || { [ ! -e "$1" ] || { chmod -R u+w "$1" 2>/dev/null; rm -rf "$1"; }; blood/pack/toolchain.sh "$1" && : >"$1.done"; }' _ "$at" || return 1
    touch "$at.done"
    for old in $(find "$bloods" -mindepth 1 -maxdepth 1 -name 'blood-*.done' -mtime +7); do
        old="${old%.done}"
        lockf -k -t 0 "$old.using" /bin/bash -c 'rm -f "$1.done"; chmod -R u+w "$1" 2>/dev/null; rm -rf "$1"' _ "$old" 2>/dev/null || true
    done
    PATH="$at/bin:$base_path" have_blood="$want"
}

# uses FILE: holds FILE shared for as long as this script runs, in place of the one it held before. It has it when it returns.
uses() {
    [ -z "${using:-}" ] || kill "$using" 2>/dev/null
    : >>"$1" || return 1
    python3 -c '
import fcntl, os, sys, time
held = os.open(sys.argv[1], os.O_RDWR)
fcntl.flock(held, fcntl.LOCK_SH)
print("held", flush=True)
while True:
    try:
        os.kill(int(sys.argv[2]), 0)
    except OSError:
        break
    time.sleep(1)' "$1" $$ </dev/null 2>/dev/null >"$FOLDER/using.$$" &
    using=$!
    local i
    for ((i = 0; i < 600; i++)); do grep -qs held "$FOLDER/using.$$" && return 0; kill -0 $using 2>/dev/null || return 1; sleep 0.1; done
    return 1
}

# Runs one command to its end. Told to stop, it tells the command, waits for it, and stops: only the first program of a step hears it.
patient() {
    "$@" & child=$!
    wait "$child"; local code=$?
    child=""
    return $code
}
stop() { [ -z "${child:-}" ] || { kill -TERM "$child" 2>/dev/null; wait "$child"; }; exit 143; }

# check NAMES..: merges these onto the base, checks the whole, and gives each a result. It says whether it could; when it couldn't, the run ends.
check() {
    local tip="$base" merged=() later=() pr tree what
    say "" "== $(names "$@") on $BASE_REF at $(short "$base")"
    for pr in "$@"; do
        if tree="$(git merge-tree --write-tree "$tip" "${pr#*:}" 2>/dev/null)"; then
            tip="$(git_ci commit-tree "$tree" -p "$tip" -p "${pr#*:}" -m "Bundle: #${pr%%:*}")" || return 1
            merged+=("$pr")
        elif git merge-tree --write-tree "$base" "${pr#*:}" >/dev/null 2>&1; then
            later+=("$pr")
        else
            note "${pr%%:*}" "It conflicts with $BASE_REF at $(short "$base"): merge $BASE_REF into it."
            result "$pr" failure "Conflicts with $BASE_REF"
        fi
    done
    for pr in ${later[@]+"${later[@]}"}; do
        note "${pr%%:*}" "Left out of the bundle of $(heads "${merged[@]}"): it conflicts with what they bring. The next check takes it."
        result "$pr" later "Checked next"; echo "$pr" >>"$FOLDER/later"
    done
    if [ ${#merged[@]} -gt 0 ]; then
        what="$(heads "${merged[@]}")"
        [ ${#merged[@]} = 1 ] && what="alone, as $what" || what="together: $what"
        git checkout -q --detach -f "$tip" || return 1
        # What the tree before left behind, so the next one begins from nothing.
        blood/scripts/pack/clear.sh blood >/dev/null || return 1
        blood/scripts/pack/clear.sh blood/build >/dev/null || true
        if [ "$(blood/scripts/facts.py concerns --base "$base" 2>/dev/null)" = no ]; then
            for pr in "${merged[@]}"; do note "${pr%%:*}" "Checked $what, on $BASE_REF at $(short "$base"): nothing changed that Blood's check is about."; result "$pr" success "Nothing to check"; done
        else
            blood/scripts/pack/space.sh 12 "this check" || return 1
            blood_for_this || return 1
            say "-- blood/scripts/check.sh --base $(short "$base"), $what"
            if patient blood/scripts/check.sh --base "$base" > >(tee "$FOLDER/check.log"); then
                # What passed only at its second run, or wasn't seen: that stands in the result too, so that it is seen.
                local once unseen
                once="$(grep -c '^failed once, right alone: ' "$FOLDER/check.log" || true)"
                for pr in "${merged[@]}"; do
                    note "${pr%%:*}" "Checked $what, on $BASE_REF at $(short "$base"): passed."
                    while IFS= read -r unseen; do note "${pr%%:*}" "$unseen"; done < <(grep -E '^(failed once, right alone|late  box, not seen): ' "$FOLDER/check.log" | sed 's/^late  /late /')
                    result "$pr" success "$([ ${#merged[@]} = 1 ] && echo "Passed" || echo "Passed in a bundle of ${#merged[@]}")$([ "${once:-0}" = 0 ] || echo ", but $once failed once and $([ "$once" = 1 ] && echo was || echo were) right alone")"
                done
            else
                local why half=$(((${#merged[@]} + 1) / 2))
                why="$(failing)"; why="${why:+ with: $why.}"
                if [ ${#merged[@]} = 1 ]; then
                    note "${merged[0]%%:*}" "Checked $what, on $BASE_REF at $(short "$base"): failed${why:-. The log of the run says why.}"
                    result "${merged[0]}" failure "Failed"
                    return 0
                fi
                for pr in "${merged[@]}"; do note "${pr%%:*}" "Checked $what, on $BASE_REF at $(short "$base"): failed${why:-.}"; done
                for pr in "${merged[@]:half}"; do
                    note "${pr%%:*}" "So its first half, $(heads "${merged[@]:0:half}"), is checked next, and the next check takes this one."
                    result "$pr" later "Checked next"; echo "$pr" >>"$FOLDER/later"
                done
                check "${merged[@]:0:half}" || return 1
            fi
        fi
    fi
}

main() {
    [ -d "${FOLDER:-}" ] || { echo "::error::FOLDER isn't a folder"; return 1; }
    trap stop INT TERM
    base_path="$PATH"
    cd "$(git rev-parse --show-toplevel)" || return 1
    if [ "${1:-}" = --all ] || [ "${1:-}" = --slow ] || [ "${1:-}" = --sanitizers ] || [ "${1:-}" = --keep ] || [ "${1:-}" = --adopt ] || [ "${1:-}" = --cones ]; then
        blood/scripts/pack/space.sh 12 "this check" || return 1
        blood_for_this || return 1
        # --keep and --adopt first take the green check of a PR of exactly this tree, if one offered it: then nothing is filled. --adopt only that.
        if [ "$1" = --keep ] || [ "$1" = --adopt ]; then
            local said
            said="$(blood/scripts/facts.py kept adopt "$(git rev-parse HEAD)" "$(git rev-parse 'HEAD^{tree}')" 2>&1)"; say "      $said"
            if [[ "$said" = "kept: "* ]] || [ "$1" = --adopt ]; then return 0; fi
        fi
        patient blood/scripts/check.sh "$1"
        return
    fi
    local pr prs gone=() all=() remote="${CI_BUNDLE_REMOTE:-origin}" failed=0
    mkdir -p "$FOLDER/story" && : >"$FOLDER/results" && : >"$FOLDER/later" || return 1
    # NUMBER:SHA BASE, by number, each PR once.
    local wanted
    wanted="$(printf '%s\n' ${LIST:-} | awk -F: '$1 ~ /^[0-9]+$/ && $2 ~ /^[0-9a-f]{40}$/ && !seen[$1]++ { print $1 ":" $2, ($4 == "" ? "main" : $4) }' | sort -t: -k1,1n)"
    # The branches, by the first PR to each.
    for BASE_REF in $(awk '!seen[$2]++ { print $2 }' <<<"$wanted"); do
        prs=()
        git fetch -q --no-tags "$remote" "+refs/heads/$BASE_REF:refs/remotes/$remote/$BASE_REF" && base="$(git rev-parse "refs/remotes/$remote/$BASE_REF^{commit}")" ||
            { echo "::error::$BASE_REF can't be fetched, so its PRs have no result"; failed=1; continue; }
        for pr in $(awk -v to="$BASE_REF" '$2 == to { print $1 }' <<<"$wanted"); do
            if git cat-file -e "${pr#*:}^{commit}" 2>/dev/null || git fetch -q --no-tags "$remote" "${pr#*:}" 2>/dev/null; then prs+=("$pr"); else gone+=("$pr"); fi
        done
        [ ${#prs[@]} = 0 ] || check "${prs[@]}" || { echo "::error::The check couldn't go on, so the PRs it hadn't come to have no result yet"; return 1; }
        all+=(${prs[@]+"${prs[@]}"})
    done
    for pr in ${gone[@]+"${gone[@]}"}; do say "#${pr%%:*}: its head $(short "${pr#*:}") can't be fetched, so it has no result. A newer push has a check of its own."; done
    local left
    left="$(cut -d: -f1 "$FOLDER/later" | sort -u | tr '\n' ' ')"
    say "" "$(names ${all[@]+"${all[@]}"}) were checked.${left:+ For the next check: $(sed 's/[0-9][0-9]*/#&/g; s/ $//' <<<"$left").}"
    return $failed
}
main "$@"; exit $?
