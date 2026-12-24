# Sourced by lab.sh: does the updater of the Rust app, unchanged, accept and install the Blood app?

say "8. Handover from the Rust app"
SIGNER=$("$RUST/scripts/bundle-mac.sh" --tool rune-update-sign)
FEED_KEY=$("$SIGNER" keygen --out "$LAB/rust-feed.key" | grep -Eo '[A-Za-z0-9+/]{43}=' | head -1)
RUST_TARGET=${CARGO_TARGET_DIR:-$RUST/target}

say "- building the Rust lab app"
(
  unset MACOSX_DEPLOYMENT_TARGET
  cd "$RUST"
  cargo build --locked -p clawban-mac -p clawban-mcp-bridge -p clawban-rex-hook
  # bundle-mac.sh takes the programs from rust/target, wherever cargo put them.
  if [ "$RUST_TARGET" != "$RUST/target" ]; then
    mkdir -p target/debug
    for program in clawban clawban-mcp-bridge clawban-rex-hook; do cp -c "$RUST_TARGET/debug/$program" target/debug/ || cp "$RUST_TARGET/debug/$program" target/debug/; done
  fi
  VERSION=$RUST_VERSION BUILD=202601010000 CLAWBAN_UPDATE_KEY=$FEED_KEY CLAWBAN_UPDATE_TEAM=LABTEAMAAA \
    CLAWBAN_BETA_FEED=$SITE/beta.json CLAWBAN_STABLE_FEED=$SITE/stable.json \
    CLAWBAN_UPDATE_REQUIREMENT=any \
    scripts/bundle-mac.sh --debug
) >"$LAB/rust-build.log" 2>&1 || { tail -40 "$LAB/rust-build.log" >&2; die "the Rust build failed"; }

# The Rust app wants an update that names the right team, and macOS won't start a self-signed app that names one. So, as in
# update-lab.sh, the copy `rust` takes any valid signature and installs, and the copy `rust-strict` has the team and
# certificate checked and stops at "Update ready".
make_rust() { # <name> <requirement>
  local rust=$LAB/stage/$1/Clawban.app
  mkdir -p "${rust%/*}"
  cp -cR "$RUST/target/bundle/Clawban.app" "$rust"
  plutil -replace ClawbanUpdateRequirement -string "$2" "$rust/Contents/Info.plist"
  plutil -replace CFBundleIdentifier -string "$LAB_ID" "$rust/Contents/Info.plist"
  plutil -replace CFBundleURLTypes -json "[{\"CFBundleURLName\": \"$LAB_ID\", \"CFBundleURLSchemes\": [\"$LAB_SCHEME\"]}]" "$rust/Contents/Info.plist"
  lab_data_use "$DATA" "$rust"
  sign "$rust" OURS
}
make_rust rust any
make_rust rust-strict "identifier \"$LAB_ID\" and certificate leaf = H\"$(lab_sha1 OURS)\""
OPTIONS="--team-identifier LABTEAMAAA" build team $OLD 202601010001 OURS
OPTIONS="--team-identifier LABTEAMAAA" build team-other $OLD 202601010001 OTHER

publish() { # <sequence> <archive>: the Rust app's feed offers this Blood build
  "$SIGNER" manifest --app clawban --artifact mac --channel beta --version $OLD --sequence "$1" \
    --target "darwin-aarch64=$WWW/$2.zip@$SITE/$2.zip" --key-file "$LAB/rust-feed.key" -o "$WWW/beta.json.new" >/dev/null
  mv "$WWW/beta.json.new" "$WWW/beta.json"
}
open_rust() { # <which copy> [arguments]
  install "$1"
  shift
  lab_data_seed "$DATA"
  defaults write "$LAB_ID" ClawbanBetaUpdates -bool YES
  launch --lab-log "$LOG" "$@"
}

say "- the Rust app's own check of team and certificate"
publish 1 team-other
open_rust rust-strict
expect "^$RUST_VERSION beta Update refused"
publish 2 team
open_rust rust-strict
expect "^$RUST_VERSION beta Update ready: $OLD"
check_app $RUST_VERSION rust-strict

say "- a Blood app that knows nothing of the Rust updater"
publish 3 plain
open_rust rust --lab-install
expect "^$RUST_VERSION beta Restarting into $OLD"
sleep 10
[ -z "$(pgrep -f "^$APP/" || true)" ] || die "the Rust app is still running"
pgrep -f "^$CACHES/.*/Contents/MacOS/clawban .*--apply-update" >/dev/null || die "the Blood app isn't running from the updater's cache"
sed 's/^/            /' "$LOG"
check_app $RUST_VERSION rust
say "  accepted and started from the updater's cache, but never installed: $RUST_VERSION is still in Applications"

say "- a Blood app that takes over when it is started with --apply-update"
publish 4 old
open_rust rust --lab-install
expect "^$OLD blood Ready" 90
sleep 2
sed 's/^/            /' "$LOG"
check_app $OLD old
lab_data_check "$DATA"
say "  installed: $OLD, the same files as the build, validly signed; the boards are unchanged"

say "- which then updates itself with Sparkle"
stop_app
offer $NEW 202601010002 new
launch --lab-update
expect "^$NEW blood Ready"
check_app $NEW new
lab_data_check "$DATA"
