#!/bin/bash
# Builds and runs box_tests.m. It opens no window and takes no focus.
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p build/drive
clang -std=c23 -fobjc-arc -Wall -Wextra -Werror -framework AppKit -framework QuartzCore scripts/drive/box_tests.m shell/native/app.m shell/native/composer.m -o build/drive/box_tests
build/drive/box_tests
