#!/bin/bash
# Fails if a Blood library waits in a way PublicWaits.c doesn't handle: waits.sh <libblood.a>
#
# Follows the constants in each function, in the order the code is written, to the operation (w0) of every __ulock call. An operation it can't
# work out fails too.
#
# Which clang makes Blood's code depends on the Mac: Homebrew's if it is there, else Xcode's. Xcode's puts instructions that occur often in a function
# of their own, _OUTLINED_FUNCTION_n, which may set any register for its caller. So those are read as if they were written where they're called.
set -euo pipefail
library="$1" where="?" op="" calls=0 seen="" wrong=""
register='^[wx]([0-9]+)$' number='^#(-?(0x[0-9a-f]+|[0-9]+))$'
r=() # What each register holds, where that is known.
code="$(mktemp "${TMPDIR:-/tmp}/waits.XXXXXX")"
trap 'rm -f "$code"' EXIT
# Only the functions with such a call: the whole library is too much for bash. Each file in the library counts its _OUTLINED_FUNCTION_n from 0.
xcrun objdump -dr --no-show-raw-insn "$library" | awk '
    function written(name, called,    line, count, i, to, all) {
        count = split(code[name], line, "\n")
        used[name] = 1
        for (i = 1; i < count; i++) {
            if (line[i + 1] ~ /BRANCH26[ \t]+_OUTLINED_FUNCTION_[^ \t]+$/) {
                to = line[i + 1]
                sub(/.*[ \t]/, "", to)
                if (!(to in code)) { print "error: " to " is called and is not there" >"/dev/stderr"; failed = 1; exit 1 }
                all = all written(to, called || line[i] ~ /\tbl\t/)
                i++
            } else {
                if (called) sub(/\tbr?\t/, "\tbl\t", line[i]) # It ends with a jump to another function, which comes back to the caller.
                all = all line[i] "\n"
            }
        }
        return all
    }
    function show(name,    all) {
        all = code[name] ~ /_OUTLINED_FUNCTION_|___ulock_/ ? written(name, 0) : ""
        if (all ~ /___ulock_/) printf "0 <%s>:\n%s", name, all
    }
    function finish(    name) {
        for (name in code) if (name !~ /^_OUTLINED_FUNCTION_/) show(name)
        for (name in code) if (!(name in used) && name ~ /^_OUTLINED_FUNCTION_/) show(name)
        split("", code); split("", used); ours = ""
    }
    /file format/ { finish(); next }
    /^[0-9a-f]+ <.*>:$/ { ours = $0; sub(/^[^<]*</, "", ours); sub(/>:$/, "", ours); code[ours] = ""; next }
    ours != "" { code[ours] = code[ours] $0 "\n" }
    END { if (failed) exit 1; finish() }' >"$code"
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
