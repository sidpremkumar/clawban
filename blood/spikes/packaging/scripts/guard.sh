# Sourced by lab.sh. Nothing is signed or opened unless this says so.

LAB_ID=com.sidpremkumar.clawban.bloodlab
LAB_SCHEME=clawban-bloodlab

# guard <app>: fail unless its Info.plist has exactly the lab's id, and the lab's link scheme and no other. Whole strings
# are compared, because the lab's id starts with the id of the Clawban people use.
guard() {
  plutil -convert json -o - "$1/Contents/Info.plist" 2>/dev/null |
    /usr/bin/jq -e --arg id "$LAB_ID" --arg scheme "$LAB_SCHEME" \
      '.CFBundleIdentifier == $id and [.CFBundleURLTypes[]?.CFBundleURLSchemes[]?] == [$scheme]' >/dev/null || {
    echo "guard: refused $(basename "$1"): not the lab's bundle id and link scheme" >&2
    return 1
  }
}

# guard_test <folder>: the guard against made-up bundles. None is called .app, so macOS can't take one for an app.
guard_test() {
  local folder=$1 n=0 wanted id schemes got
  while IFS='|' read -r wanted id schemes; do
    n=$((n + 1))
    mkdir -p "$folder/bundle-$n/Contents"
    plutil -create xml1 "$folder/bundle-$n/Contents/Info.plist"
    [ -z "$id" ] || plutil -insert CFBundleIdentifier -string "$id" "$folder/bundle-$n/Contents/Info.plist"
    [ -z "$schemes" ] || plutil -insert CFBundleURLTypes -json "[{\"CFBundleURLSchemes\": $schemes}]" "$folder/bundle-$n/Contents/Info.plist"
    got=refused
    ! guard "$folder/bundle-$n" 2>/dev/null || got=accepted
    echo "  $got: id '${id:-none}', schemes ${schemes:-none}"
    [ "$got" = "$wanted" ] || { echo "guard: should have been $wanted" >&2; return 1; }
  done <<CASES
accepted|$LAB_ID|["$LAB_SCHEME"]
refused|com.sidpremkumar.clawban|["clawban"]
refused|com.sidpremkumar.clawban|["$LAB_SCHEME"]
refused|$LAB_ID|["clawban"]
refused|$LAB_ID|["$LAB_SCHEME", "clawban"]
refused|$LAB_ID|
refused|${LAB_ID}2|["$LAB_SCHEME"]
refused|com.sidpremkumar.clawban.bloodla|["$LAB_SCHEME"]
refused|COM.sidpremkumar.clawban.bloodlab|["$LAB_SCHEME"]
refused||["$LAB_SCHEME"]
CASES
}
