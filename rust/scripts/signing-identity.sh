#!/bin/bash
# Which Apple certificate signs the app, and does the signed app pass what installed copies check?
#   signing-identity.sh find <name> <team>
#   signing-identity.sh check <app> <bundle id> <name> <team>
set -euo pipefail
exec "$(dirname "$0")/xtask.sh" signing-identity "$@"
