#!/bin/bash
# Fails if a Blood library waits in a way PublicWaits.c doesn't handle: waits.sh <libblood.a>
#
# Follows the constants in each function, in the order the code is written, to the operation (w0) of every __ulock call. An operation it can't
# work out fails too.
set -euo pipefail
library="$1" where="?" op="" calls=0 seen="" wrong=""
register='^[wx]([0-9]+)$' number='^#(-?(0x[0-9a-f]+|[0-9]+))$'
r=() # What each register holds, where that is known.
code="$(mktemp "${TMPDIR:-/tmp}/waits.XXXXXX")"
trap 'rm -f "$code"' EXIT
# Only the functions with such a call: the whole library is too much for bash.
xcrun objdump -dr --no-show-raw-insn "$library" | awk '/^[0-9a-f]+ <.*>:$/ { if (ours) printf "%s", all; all = ""; ours = 0 } { all = all $0 "\n" } /___ulock_/ { ours = 1 } END { if (ours) printf "%s", all }' >"$code"
while IFS= read -r line; do
    if [[ "$line" =~ ^[0-9a-f]+\ \<(.*)\>:$ ]]; then where="${BASH_REMATCH[1]}" r=()
    elif [[ "$line" =~ BRANCH26[[:space:]]+___ulock_([A-Za-z0-9_]+) ]]; then
        calls=$((calls + 1)) call="${BASH_REMATCH[1]} ${op:-unknown}"
        [ -z "$op" ] || seen+="$call"$'\n'
        case "$call" in "wait 0x1000001" | "wake 0x1000001" | "wake 0x1000101") ;; *) wrong+="  $where: $call"$'\n' ;; esac
    elif [[ "$line" =~ ^[[:space:]]+[0-9a-f]+:[[:space:]]+([^[:space:]]+)[[:space:]]*([^\;\<]*) ]]; then
        name="${BASH_REMATCH[1]}" more="${BASH_REMATCH[2]}"
        case "$name" in
            bl | blr | b)
                # The name of what is called is on the next line. A call leaves only the registers from 19 on as they were.
                op="${r[0]:+$(printf '0x%x' "${r[0]}")}"
                [ "$name" = b ] || for i in {0..18}; do unset "r[$i]"; done
                continue ;;
            st* | cmp* | cb* | tb*) continue ;;
        esac
        IFS=, read -r to from by rest <<<"${more//[[:space:]]/}"
        [[ "$to" =~ $register ]] || continue
        to="${BASH_REMATCH[1]}" known="" value="" given="" shift=0
        if [[ "$from" =~ $register ]]; then known="${r[${BASH_REMATCH[1]}]:-}"; elif [[ "$from" =~ $number ]]; then given="${BASH_REMATCH[1]}"; fi
        case "$name" in
            mov) case "$from" in *zr*) value=0 ;; *) value="$known$given" ;; esac ;;
            movk)
                [ -z "$by" ] || shift="${by#lsl#}"
                [ -z "${r[$to]:-}" ] || value=$((r[to] & ~(0xFFFF << shift) | given << shift)) ;;
            add | sub | orr)
                if [ -n "$known" ] && [ -z "$rest" ] && [[ "$by" =~ $number ]]; then
                    given="${BASH_REMATCH[1]}"
                    case "$name" in add) value=$((known + given)) ;; sub) value=$((known - given)) ;; orr) value=$((known | given)) ;; esac
                fi ;;
        esac
        if [ -n "$value" ]; then r[$to]="$value"; else unset "r[$to]"; fi
    fi
done <"$code"
[ $calls != 0 ] || wrong+="  no wait calls found: Blood may wait in another way now"$'\n'
strings -a "$library" >"$code"
! grep -q ulock "$code" || wrong+="  a wait function is looked up by name while running"$'\n'
echo "waits: $calls calls, operations $(printf %s "$seen" | sort -u | paste -sd , - | sed 's/,/, /g')"
[ -z "$wrong" ] || { printf "error: PublicWaits.c doesn't cover this Blood:\n%s" "$wrong" >&2; exit 1; }
