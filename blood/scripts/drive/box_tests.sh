#!/bin/bash
# Builds and runs box_tests.m and picture_tests.m. They open no window and take no focus.
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p build/drive
native=shell/native frameworks="-framework Accelerate -framework AppKit -framework ImageIO -framework QuartzCore"
# shellcheck disable=SC2086 # the frameworks are a list
build() { clang -std=c23 -fobjc-arc -Wall -Wextra -Werror $frameworks "$@"; }
build -lz scripts/drive/picture_tests.m $native/picture.m -o build/drive/picture_tests &
build scripts/drive/box_tests.m $native/app.m $native/composer.m $native/picture.m -o build/drive/box_tests
wait $!
build/drive/picture_tests
build/drive/box_tests
