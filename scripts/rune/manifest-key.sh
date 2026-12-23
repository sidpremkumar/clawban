#!/bin/bash
# Which key is this? Prints one line:
#
#   release key SHA256:<hex>   the key whose public half is in scripts/rune/manifest-key.pub
#   lab key                    any other: installed copies refuse what it signs
#
# A key that can't sign manifests at all is an error: Sparkle's older 96-byte form, or no key.
#
# The fingerprint is the SHA-256 of the 32-byte public key. The private key is never printed.
# Usage: scripts/rune/manifest-key.sh <key file>
set -euo pipefail
cd "$(dirname "$0")/../.."
RELEASE=$(grep -v '^#' scripts/rune/manifest-key.pub | tr -d '[:space:]' || true)
PUBLIC=$(swift rust/scripts/ed25519.swift manifest-public "${1:?usage: manifest-key.sh <key file>}")
if [ -n "$RELEASE" ] && [ "$PUBLIC" = "$RELEASE" ]; then
  echo "release key SHA256:$(printf %s "$PUBLIC" | base64 -d | shasum -a 256 | cut -d' ' -f1)"
else
  echo "lab key"
fi
