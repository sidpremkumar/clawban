#!/bin/bash
# beside.sh BUNDLE MINUTES [--locked]: what an app that somebody uses takes, by looking alone: with `ps`, once a minute, the resident memory and
# CPU time of each program that runs from BUNDLE. Those there at the start are followed to the end. It opens, starts, ends and asks nothing of
# them, and reads neither arguments nor files. Resident memory isn't the footprint, so compare only figures that this script took.
# --locked waits until the screen is locked, and asks macOS that alone, once a minute. A stretch that the user ends sooner is shown, and it waits
# for the next, until one is whole or midnight comes. It neither locks the Mac nor keeps it awake.
# A line for each look at each program, then the table. Same boards before and after a change make a fair pair.
set -uo pipefail
cd "$(dirname "$0")" || exit 1
bundle="${1:-}" minutes="${2:-}" when="${3:-}" ps="${BESIDE_PS:-/bin/ps}" pause="${BESIDE_PAUSE:-60}" date="${BESIDE_DATE:-/bin/date}" usage="${BESIDE_USAGE:-$PWD/../../build/usage}"
[[ $# -ge 2 && $# -le 3 && "$bundle" == /*.app && "$minutes" =~ ^[1-9][0-9]*$ && "$when" =~ ^(--locked)?$ ]] || { echo "usage: beside.sh /path/of/An.app MINUTES [--locked]" >&2; exit 2; }
locked() { "$usage" locked; }
# look MINUTE [PIDS]: "minute load builds pid resident-KB CPU-seconds program" of each. `comm` is a program's path without its arguments.
look() {
    "$ps" -axo pid=,rss=,time=,comm= | BUNDLE="$bundle/Contents/" awk -v minute="$1" -v only=" ${2:-} " -v busy="$("$ps" -axo %cpu= | awk '{ all += $1 } END { printf "%.0f", all }')" '
        { path = $0; sub(/^ *[0-9]+ +[0-9]+ +[0-9:.-]+ +/, "", path); name = path; sub(/.*\//, "", name) }
        path ~ /\/\.blood\// || name ~ /^(blood|rustc|cargo|swiftc|swift-frontend|xcodebuild)$/ { builds++ }
        index(path, ENVIRON["BUNDLE"]) == 1 && (only == "  " || index(only, " " $1 " ")) {
            days = 0; clock = $3; if (split(clock, day, "-") == 2) { days = day[1]; clock = day[2] }
            n = split(clock, part, ":"); cpu = 0; for (i = 1; i <= n; i++) cpu = cpu * 60 + part[i]
            row[++rows] = sprintf("%d\t%d\t%.2f\t%s", $1, $2, cpu + days * 86400, name)
        }
        END { for (i = 1; i <= rows; i++) printf "%d\t%d\t%d\t%s\n", minute, busy, builds, row[i] }'
}
# stretch: the looks and their table. Fails when the screen was unlocked before the end.
stretch() {
    local rows pids now m at last told="" whole=0
    rows="$(look 0)"
    [ -n "$rows" ] || { echo "nothing runs from that bundle" >&2; exit 1; }
    pids="$(cut -f4 <<<"$rows" | tr '\n' ' ')" last="$("$date" +%s)"
    printf 'minute\tmac_cpu\tbuilds\tpid\tresident_kb\tcpu_s\tprogram\n%s\n' "$rows"
    for ((m = 1; m <= minutes; m++)); do
        sleep "$pause"
        at="$("$date" +%s)"; [ $((at - last)) -le 90 ] || told+=", the Mac slept or stood still for $((at - last)) s"; last="$at"
        [ -z "$when" ] || locked || { told+=", unlocked after $m min"; whole=1; break; }
        now="$(look "$m" "$pids")"
        [ -n "$now" ] || { told+=", all of them ended after $m min"; break; }
        echo "$now"; rows+=$'\n'"$now"
    done
    awk -F'\t' -v told="$told" '
        { kb[$7, $1] += $5; all[$1] += $5; if ($1 > last) last = $1; if (!($1 in seen)) { seen[$1] = 1; busy += $2; looks++; if ($3) built++ }
          if (!($4 in first)) { first[$4] = $6; name[$4] = $7; count[$7]++ } cpu[$4] = $6; at[$4] = $1 }
        function middle(what, i, j, n, v, t) { n = 0; for (i = 0; i <= last; i++) { v[n++] = what == "all" ? all[i] : kb[what, i] }
            for (i = 1; i < n; i++) for (j = i; j > 0 && v[j - 1] > v[j]; j--) { t = v[j]; v[j] = v[j - 1]; v[j - 1] = t }
            return sprintf("%.1f | %.1f to %.1f", v[int((n - 1) / 2)] / 1024, v[0] / 1024, v[n - 1] / 1024) }
        END {
            for (p in name) { used[name[p]] += cpu[p] - first[p]; if (at[p] < last) gone[name[p]]++ }
            print "\n| Program | How many | Resident MB, middle | least to most | CPU s | ended |"; print "|---|---|---|---|---|---|"
            for (n in count) { printf "| %s | %d | %s | %.1f | %d |\n", n, count[n], middle(n), used[n], gone[n]; total += used[n]; many += count[n] }
            printf "| all | %d | %s | %.1f | |\n", many, middle("all"), total
            printf "%d min, all the Mac at %.0f%% of a core on average, builds at %d of %d looks%s\n", last, busy / looks, built, looks, told
        }' <<<"$rows"
    return $whole
}
[ -n "$when" ] || { stretch; exit; }
today="$("$date" +%F)"
while [ "$("$date" +%F)" = "$today" ]; do
    if locked; then stretch && exit; else sleep "$pause"; fi
done
echo "no whole locked stretch before midnight"
