#!/bin/bash
# Builds and runs files_tests.c with the iPhone app's PublicFiles.c, in a throwaway folder.
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p build/ios
clang -std=c23 -Wall -Wextra -Wcomma -Werror -fsanitize=address,undefined -framework Security -D__getdirentries64=our_entries -Dgetentropy=our_random \
    -DSecRandomCopyBytes=played_random scripts/ios/files_tests.c ios/app/PublicFiles.c -o build/ios/files_tests
folder="$(mktemp -d "${TMPDIR:-/tmp}/files.XXXXXX")"
trap 'rm -rf "$folder"' EXIT
build/ios/files_tests "$folder"
