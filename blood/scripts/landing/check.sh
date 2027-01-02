#!/bin/bash
# 40-kill crash-safety trial for hardened local git landing against a real temporary git repository.
# Drives real `outside.Repos` (`work/landing.blood`) via the thin Blood trial binary `build/landing-trial`
# (`scripts/landing/trial/main.blood`), injecting 40 abrupt SIGKILL crashes across all 5 pipeline stages:
#   1. pre_merge_tree
#   2. post_merge_tree_pre_commit_tree
#   3. post_commit_tree_pre_check
#   4. post_check_pre_update_ref
#   5. post_update_ref_pre_ack
# Asserts 0 lost commits, 0 doubled commits, 40/40 files intact, and prints `git log --format=fuller`
# showing deterministic landing trailers. Usage: check.sh [--built]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
scripts/facts.py build ${1:+"$1"} landing || exit 1
TRIAL="$PWD/build/landing-trial"

T="$(cd "$(mktemp -d /tmp/clawban-landing-trial.XXXXXX)" && pwd -P)" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT

REPO="$T/repo"
HOME_DIR="$T/home"
BRANCH="mission/crash-trial"
FULL_REF="refs/heads/$BRANCH"
TOTAL_SLICES=40
KILL_POINTS=(
    "pre_merge_tree"
    "post_merge_tree_pre_commit_tree"
    "post_commit_tree_pre_check"
    "post_check_pre_update_ref"
    "post_update_ref_pre_ack"
)

mkdir -p "$REPO/slices" "$HOME_DIR"
printf 'secret-canary\n' >"$HOME_DIR/.netrc"

git -C "$REPO" init -q -b main
git -C "$REPO" config user.name "Crash Trial"
git -C "$REPO" config user.email "trial@example.invalid"
git -C "$REPO" config commit.gpgsign false
printf 'base\n' >"$REPO/README.md"
git -C "$REPO" add README.md
git -C "$REPO" commit -q -m "initial base"
BASE_OID="$(git -C "$REPO" rev-parse HEAD)"

# Pre-create 40 disjoint slice commits branched off BASE_OID.
SLICE_HEADS=()
for i in $(seq 1 "$TOTAL_SLICES"); do
    sid="$(printf 'slice-%02d' "$i")"
    git -C "$REPO" checkout -q -B "work/$sid" "$BASE_OID"
    mkdir -p "$REPO/slices"
    printf 'payload-%02d\n' "$i" >"$REPO/slices/$sid.txt"
    git -C "$REPO" add "slices/$sid.txt"
    git -C "$REPO" commit -q -m "Implement $sid"
    SLICE_HEADS+=("$(git -C "$REPO" rev-parse HEAD)")
done
git -C "$REPO" checkout -q main

KILLS_SIMULATED=0
RECOVERED_SKIPPED=0
RECOVERED_RETRIED=0

for idx in $(seq 0 $((TOTAL_SLICES - 1))); do
    num=$((idx + 1))
    sid="$(printf 'slice-%02d' "$num")"
    shead="${SLICE_HEADS[$idx]}"
    kill_point="${KILL_POINTS[$((idx % ${#KILL_POINTS[@]}))]}"

    # 1. Faulty attempt through real `outside.Repos` (`work/landing.blood`), self-SIGKILLed at `kill_point`.
    set +e
    HOME="$HOME_DIR" "$TRIAL" land-step "$REPO" "$BRANCH" "$BASE_OID" "$sid" "$shead" 1 "$kill_point" 2>/dev/null
    rc=$?
    set -e
    if [ "$rc" -ne 137 ]; then
        echo "FAIL  expected SIGKILL (137) at $kill_point for $sid, got rc=$rc"
        exit 1
    fi
    KILLS_SIMULATED=$((KILLS_SIMULATED + 1))

    # 2. Crash recovery through real `outside.Repos.landed` trailer scan before retrying.
    if HOME="$HOME_DIR" "$TRIAL" is-landed "$REPO" "$BRANCH" "$BASE_OID" "$sid" "$shead"; then
        RECOVERED_SKIPPED=$((RECOVERED_SKIPPED + 1))
    else
        HOME="$HOME_DIR" "$TRIAL" land-step "$REPO" "$BRANCH" "$BASE_OID" "$sid" "$shead" 2 none || {
            echo "FAIL  recovery retry failed for $sid after $kill_point"
            exit 1
        }
        RECOVERED_RETRIED=$((RECOVERED_RETRIED + 1))
    fi
done

# Verify invariants: 0 lost, 0 doubled, 40/40 files present with exact payloads, main untouched, working tree clean.
python3 - "$REPO" "$BASE_OID" "$FULL_REF" "$TOTAL_SLICES" <<'PY'
import collections, subprocess, sys
repo, base_oid, full_ref, total = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])

main_oid = subprocess.run(["git", "-C", repo, "rev-parse", "refs/heads/main"], check=True, capture_output=True, text=True).stdout.strip()
assert main_oid == base_oid, f"main moved! {main_oid} != {base_oid}"

status = subprocess.run(["git", "-C", repo, "status", "--porcelain"], check=True, capture_output=True, text=True).stdout.strip()
assert status == "", f"working tree dirty: {status!r}"

raw = subprocess.run(
    ["git", "-C", repo, "log", "--reverse", "--first-parent", "--format=%H\x1f%B\x1e", f"{base_oid}..{full_ref}"],
    check=True, capture_output=True, text=True,
).stdout
counts = collections.Counter()
commit_count = 0
for rec in raw.split("\x1e"):
    if not rec.strip():
        continue
    commit_count += 1
    body = rec.split("\x1f", 1)[1]
    for line in body.splitlines():
        if line.strip().startswith("Clawban-Slice:"):
            counts[line.strip().split(":", 1)[1].strip()] += 1

expected = [f"slice-{i:02d}" for i in range(1, total + 1)]
lost = [s for s in expected if counts[s] == 0]
doubled = [s for s in expected if counts[s] > 1]
assert not lost, f"LOST commits: {lost}"
assert not doubled, f"DOUBLED commits: {doubled}"
assert commit_count == total, f"commit count {commit_count} != {total}"

for i, s in enumerate(expected, 1):
    blob = subprocess.run(["git", "-C", repo, "show", f"{full_ref}:slices/{s}.txt"], check=True, capture_output=True, text=True).stdout.strip()
    assert blob == f"payload-{i:02d}", f"bad blob for {s}: {blob!r}"
PY

echo "ok    landing 40-kill crash trial (build/landing-trial): kills=$KILLS_SIMULATED landed=$TOTAL_SLICES lost=0 doubled=0 recovered_retried=$RECOVERED_RETRIED recovered_idempotent=$RECOVERED_SKIPPED"
echo "      sample git log --format=fuller -n 3 $BRANCH:"
git -C "$REPO" log --format=fuller -n 3 "$FULL_REF" | sed 's/^/      /'
exit 0
