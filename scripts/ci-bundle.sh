#!/bin/bash
# scripts/ci-bundle.sh — the check of .github/workflows/ci.yml (job "check"): one run of blood/scripts/check.sh for all the PRs that wait.
# The PRs to one branch are merged by their number onto its newest commit, in this checkout, and the result counts for each of them. The PRs to
# another branch are another bundle, checked after: one check at a time, as two at once on the build Mac run out of time.
#
#   - A PR that conflicts with BASE_REF itself fails: it can't be merged anyway.
#   - One that conflicts only with a PR before it is left out, with no result in this run, so that the others get theirs as soon as they are
#     checked. Its NUMBER:SHA goes to $FOLDER/later, and ci.yml's job "report" starts the next check, which takes it.
#   - When a bundle of more than one fails, it is split in halves, and each half is checked by itself, down to a PR alone. So a PR fails only
#     when it fails alone, or in a half without the PRs that passed.
#   - A head is taken by its sha: what is pushed after the bundle began isn't in it, and that push has a check of its own.
#
# It writes one line of JSON a PR to $FOLDER/results: {number, sha, conclusion, title, text}, with conclusion success or failure. A PR without a
# line has no result: the run ended first, its head couldn't be fetched, or it is for the next check. It exits 0 when every PR but those has a result, whatever it is.
# It has no token that can write, and needs none: ci.yml's job "report" writes the results, and nothing else does.
#
# Usage: LIST="NUMBER:SHA:ANY:BASE .." FOLDER=DIR scripts/ci-bundle.sh   (FOLDER: an empty folder, for Blood and the results; BASE: main if empty)
#        FOLDER=DIR scripts/ci-bundle.sh --all | --sanitizers                      (all of check.sh, or its sanitizers alone, on what is checked out)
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

# Blood for what is checked out now, in a folder of its own in FOLDER, fetched again only when the tree wants another one.
blood_for_this() {
    local want
    want="$(git ls-tree HEAD blood/pack/toolchain.sh blood/package.lock blood/workspace.blood | git hash-object --stdin)"
    [ "$want" != "${have_blood:-}" ] || return 0
    fetched=$((${fetched:-0} + 1))
    blood/pack/toolchain.sh "$FOLDER/blood-$fetched" || return 1
    PATH="$FOLDER/blood-$fetched/bin:$base_path" have_blood="$want"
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
        echo "$pr" >>"$FOLDER/later"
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
            if patient blood/scripts/check.sh --base "$base"; then
                for pr in "${merged[@]}"; do
                    note "${pr%%:*}" "Checked $what, on $BASE_REF at $(short "$base"): passed."
                    result "$pr" success "$([ ${#merged[@]} = 1 ] && echo "Passed" || echo "Passed in a bundle of ${#merged[@]}")"
                done
            elif [ ${#merged[@]} = 1 ]; then
                note "${merged[0]%%:*}" "Checked $what, on $BASE_REF at $(short "$base"): failed. The log of the run says why."
                result "${merged[0]}" failure "Failed"
            else
                local half=$(((${#merged[@]} + 1) / 2))
                for pr in "${merged[@]}"; do note "${pr%%:*}" "Checked $what, on $BASE_REF at $(short "$base"): failed, so it is split in halves."; done
                check "${merged[@]:0:half}" || return 1
                check "${merged[@]:half}" || return 1
            fi
        fi
    fi
}

main() {
    [ -d "${FOLDER:-}" ] || { echo "::error::FOLDER isn't a folder"; return 1; }
    trap stop INT TERM
    base_path="$PATH"
    cd "$(git rev-parse --show-toplevel)" || return 1
    if [ "${1:-}" = --all ] || [ "${1:-}" = --sanitizers ]; then
        blood/scripts/pack/space.sh 12 "this check" || return 1
        blood_for_this || return 1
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
