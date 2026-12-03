#!/usr/bin/env bash
set -euo pipefail

# Download tla2tools.jar into .tla-cache/ (gitignored) and run TLC
# on the OTP Agent spec, reporting 0 errors when all invariants hold.

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
CACHE_DIR="$REPO_ROOT/.tla-cache"
JAR="$CACHE_DIR/tla2tools.jar"
SPEC_DIR="$REPO_ROOT/docs/tla"

TLA2TOOLS_VERSION="1.8.0"
TLA2TOOLS_URL="https://github.com/tlaplus/tlaplus/releases/download/v${TLA2TOOLS_VERSION}/tla2tools.jar"

mkdir -p "$CACHE_DIR"

if [ ! -f "$JAR" ]; then
  echo "==> Downloading tla2tools.jar v${TLA2TOOLS_VERSION} ..."
  curl -fSL --retry 3 -o "$JAR" "$TLA2TOOLS_URL"
fi

echo "==> Running TLC on OTPAgent.tla ..."
java -cp "$JAR" tlc2.TLC \
  -config "$SPEC_DIR/OTPAgent.cfg" \
  -workers 1 \
  "$SPEC_DIR/OTPAgent.tla"
