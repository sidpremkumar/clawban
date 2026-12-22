#!/usr/bin/env bash
# Tests for .github/scripts/ci-needs-swift.sh. Run: .github/scripts/ci-needs-swift-test.sh
set -uo pipefail
cd "$(dirname "$0")"
fail=0
check() {  # check <expected> <name> <file list>
  local got; got=$(printf '%s' "$3" | ./ci-needs-swift.sh)
  if [ "$got" = "$1" ]; then printf 'ok    %-6s %s\n' "$got" "$2"; else printf 'FAIL  got %s, want %s: %s\n' "$got" "$1" "$2"; fail=1; fi
}
NL=$'\n'
check false "only rust/ files"                  "rust/Cargo.toml${NL}rust/crates/rune/src/lib.rs${NL}"
check true  "rust/ plus Sources/Clawban/Foo.swift" "rust/Cargo.toml${NL}Sources/Clawban/Foo.swift${NL}"
check false "only docs/proof/rune/x.png"        "docs/proof/rune/x.png${NL}"
check true  "project.yml"                       "project.yml${NL}"
check true  ".github/workflows/ci.yml"          ".github/workflows/ci.yml${NL}"
check true  "no files"                          ""
check true  "blank lines only"                  "${NL}${NL}"
check false "rust.yml and rust-ios.yml"         ".github/workflows/rust.yml${NL}.github/workflows/rust-ios.yml"
check true  "ios.yml"                           ".github/workflows/ios.yml${NL}"
check true  "scripts/"                          "rust/a.rs${NL}scripts/ci-release-plan.sh${NL}"
check true  "rust (no slash) at the root"       "rust${NL}"
check true  "rustfoo/ lookalike"                "rustfoo/a.rs${NL}"
check true  "docs/proof/other"                  "docs/proof/other/x.png${NL}"
check true  "a rust/ path that is not first"    "Tests/X.swift${NL}rust/a.rs${NL}"
check false "no trailing newline"               "rust/a.rs"
exit $fail
