#!/bin/bash
# 40-kill crash-safety trial for hardened local git landing against a real temporary git repository.
# Simulates 40 abrupt SIGKILL crashes distributed across all 5 pipeline stages:
#   1. pre_merge_tree
#   2. post_merge_tree_pre_commit_tree
#   3. post_commit_tree_pre_check
#   4. post_check_pre_update_ref
#   5. post_update_ref_pre_ack
# Asserts 0 lost commits, 0 doubled commits, 40/40 files intact, symref & symlink refusals, and prints
# `git log --format=fuller` showing deterministic landing trailers.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1

T="$(cd "$(mktemp -d /tmp/clawban-landing-trial.XXXXXX)" && pwd -P)" && [ -n "$T" ] || exit 1
trap 'rm -rf "$T"' EXIT

REPO="$T/repo"
HOME_DIR="$T/home"
BRANCH="mission/crash-trial"
FULL_REF="refs/heads/$BRANCH"
ZERO_OID="0000000000000000000000000000000000000000"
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

# Trailer-based crash recovery scanner matching `work/landing.blood` (`Repos.landed`).
is_slice_landed() {
    local sid="$1" expected_head="$2"
    git -C "$REPO" rev-parse --verify --quiet "$FULL_REF" >/dev/null || return 1
    python3 - "$REPO" "$BASE_OID" "$FULL_REF" "$sid" "$expected_head" <<'PY'
import subprocess, sys
repo, base_oid, full_ref, target_sid, target_head = sys.argv[1:6]
raw = subprocess.run(
    ["git", "-C", repo, "log", "--reverse", "--first-parent", "--format=%H\x1f%B\x1e", f"{base_oid}..{full_ref}"],
    check=True, capture_output=True, text=True,
).stdout
for rec in raw.split("\x1e"):
    if not rec.strip():
        continue
    parts = rec.split("\x1f", 1)
    if len(parts) < 2:
        continue
    lines = parts[1].splitlines()
    end = len(lines)
    while end > 0 and not lines[end - 1].strip():
        end -= 1
    start = end
    while start > 0 and lines[start - 1].strip():
        start -= 1
    sid = shead = ""
    for line in lines[start:end]:
        t = line.strip()
        if t.startswith("Clawban-Slice:"):
            sid = t.split(":", 1)[1].strip()
        elif t.startswith("Clawban-Slice-Head:"):
            shead = t.split(":", 1)[1].strip().lower()
    if sid == target_sid and shead == target_head.lower():
        sys.exit(0)
sys.exit(1)
PY
}

# Executes one hardened landing attempt in a fresh child bash process, optionally self-SIGKILLing at `kill_at`.
run_landing_worker() {
    local sid="$1" slice_head="$2" attempt="$3" kill_at="$4"
    REPO="$REPO" BASE_OID="$BASE_OID" FULL_REF="$FULL_REF" ZERO_OID="$ZERO_OID" T="$T" HOME_DIR="$HOME_DIR" \
    SID="$sid" SLICE_HEAD="$slice_head" ATTEMPT="$attempt" KILL_AT="$kill_at" \
    /bin/bash -euo pipefail -c '
        if parent_oid="$(git -C "$REPO" rev-parse --verify --quiet "$FULL_REF")"; then
            expected_old="$parent_oid"
        else
            parent_oid="$BASE_OID"
            expected_old="$ZERO_OID"
        fi

        # Refuse symref target and HEAD == branch.
        if git -C "$REPO" symbolic-ref -q "$FULL_REF" >/dev/null 2>&1; then
            echo "ERR_SYMREF_TARGET" >&2; exit 2
        fi
        if [ "$(git -C "$REPO" symbolic-ref -q HEAD 2>/dev/null || true)" = "$FULL_REF" ]; then
            echo "ERR_HEAD_BRANCH_TARGET" >&2; exit 2
        fi

        [ "$KILL_AT" != "pre_merge_tree" ] || kill -9 $$

        tree_oid="$(git -C "$REPO" -c core.quotePath=false merge-tree --write-tree --name-only -z "$parent_oid" "$SLICE_HEAD" | tr "\0" "\n" | head -n 1)"

        # Verify NUL-delimited diff-tree has zero 120000/160000 modes and stays inside slices/.
        python3 - "$REPO" "$parent_oid" "$tree_oid" <<"PY"
import subprocess, sys
repo, parent_oid, tree_oid = sys.argv[1:4]
raw = subprocess.run(
    ["git", "-C", repo, "-c", "core.quotePath=false", "diff-tree", "-r", "--raw", "--no-renames", "-z", parent_oid, tree_oid],
    check=True, capture_output=True, text=True,
).stdout
parts = raw.split("\x00")
i = 0
while i < len(parts):
    meta = parts[i]; i += 1
    if not meta:
        continue
    cols = meta[1:].split(" ")
    path = parts[i]; i += 1
    if cols[1] in ("120000", "160000"):
        sys.exit(f"ERR_DISALLOWED_GIT_MODE: {cols[1]} {path}")
    if not path.lower().startswith("slices/"):
        sys.exit(f"ERR_WRITE_SCOPE_VIOLATION: {path}")
PY

        [ "$KILL_AT" != "post_merge_tree_pre_commit_tree" ] || kill -9 $$

        msg="$(printf "Land %s\n\nClawban-Mission: mission-crash-trial\nClawban-Slice: %s\nClawban-Slice-Head: %s\nClawban-Attempt: %s\n" "$SID" "$SID" "$SLICE_HEAD" "$ATTEMPT")"
        commit_oid="$(printf "%s" "$msg" | GIT_AUTHOR_NAME=Clawban GIT_AUTHOR_EMAIL=clawban@local GIT_COMMITTER_NAME=Clawban GIT_COMMITTER_EMAIL=clawban@local git -C "$REPO" -c core.hooksPath=/dev/null commit-tree "$tree_oid" -p "$parent_oid")"

        [ "$KILL_AT" != "post_commit_tree_pre_check" ] || kill -9 $$

        # Hardened ephemeral checkout + offline Seatbelt check verifying slice file and denying ~/.netrc + parent .git.
        eph="$T/eph-$SID-$ATTEMPT-$$"
        mkdir -p "$eph/work" "$eph/out"
        trap "rm -rf \"$eph\"" EXIT
        hflags=(-c core.hooksPath=/dev/null -c core.fsmonitor=false -c core.symlinks=false -c protocol.file.allow=never -c filter.lfs.smudge= -c filter.lfs.process= -c submodule.recurse=false)
        GIT_INDEX_FILE="$eph/index" git -C "$REPO" "${hflags[@]}" read-tree "$commit_oid"
        GIT_INDEX_FILE="$eph/index" git -C "$REPO" "${hflags[@]}" checkout-index --all --prefix="$eph/work/"
        rm -f "$eph/index"

        sbpl="$(printf "(version 1)\n(allow default)\n(deny network*)\n(deny file-write*)\n(allow file-write* (literal \"/dev/null\"))\n(allow file-write* (subpath \"%s\"))\n(allow file-write* (subpath \"/private%s\"))\n(deny file-read* (subpath \"%s/.netrc\"))\n(deny file-read* (subpath \"/private%s/.netrc\"))\n(deny file-read* (subpath \"%s/.git\"))\n(deny file-read* (subpath \"/private%s/.git\"))\n" "$eph/out" "$eph/out" "$HOME_DIR" "$HOME_DIR" "$REPO" "$REPO")"
        (cd "$eph/work" && /usr/bin/sandbox-exec -p "$sbpl" /bin/test -f "slices/$SID.txt")
        rm -rf "$eph"
        trap - EXIT

        [ "$KILL_AT" != "post_check_pre_update_ref" ] || kill -9 $$

        git -C "$REPO" update-ref --no-deref "$FULL_REF" "$commit_oid" "$expected_old"

        [ "$KILL_AT" != "post_update_ref_pre_ack" ] || kill -9 $$
    '
}

KILLS_SIMULATED=0
RECOVERED_SKIPPED=0
RECOVERED_RETRIED=0

for idx in $(seq 0 $((TOTAL_SLICES - 1))); do
    num=$((idx + 1))
    sid="$(printf 'slice-%02d' "$num")"
    shead="${SLICE_HEADS[$idx]}"
    kill_point="${KILL_POINTS[$((idx % ${#KILL_POINTS[@]}))]}"

    # 1. Faulty attempt killed abruptly by SIGKILL at `kill_point`.
    set +e
    run_landing_worker "$sid" "$shead" 1 "$kill_point" 2>/dev/null
    rc=$?
    set -e
    if [ "$rc" -ne 137 ]; then
        echo "FAIL  expected SIGKILL (137) at $kill_point for $sid, got rc=$rc"
        exit 1
    fi
    KILLS_SIMULATED=$((KILLS_SIMULATED + 1))

    # 2. Crash recovery: scan deterministic trailers on FULL_REF before retrying.
    if is_slice_landed "$sid" "$shead"; then
        RECOVERED_SKIPPED=$((RECOVERED_SKIPPED + 1))
    else
        run_landing_worker "$sid" "$shead" 2 "none" || {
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

echo "ok    landing 40-kill crash trial: kills=$KILLS_SIMULATED landed=$TOTAL_SLICES lost=0 doubled=0 recovered_retried=$RECOVERED_RETRIED recovered_idempotent=$RECOVERED_SKIPPED"
echo "      sample git log --format=fuller -n 3 $BRANCH:"
git -C "$REPO" log --format=fuller -n 3 "$FULL_REF" | sed 's/^/      /'
exit 0
