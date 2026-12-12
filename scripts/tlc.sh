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
# SHA-256 of the pinned tla2tools.jar v1.8.0 — upstream asset replaced 2026-12-11 (third change; see PR #25).
TLA2TOOLS_SHA256="f2f243b0a8207e164e7291ef14d0c1fae7be9c7ff00f3b613a72fc407ac4e22a"

mkdir -p "$CACHE_DIR"

if [ ! -f "$JAR" ]; then
  echo "==> Downloading tla2tools.jar v${TLA2TOOLS_VERSION} ..."
  curl -fSL --retry 3 --connect-timeout 30 --max-time 120 -o "${JAR}.part" "$TLA2TOOLS_URL"
  echo "==> Verifying SHA-256 ..."
  ACTUAL_SHA256=$(shasum -a 256 "${JAR}.part" | cut -d' ' -f1)
  if [ "$ACTUAL_SHA256" != "$TLA2TOOLS_SHA256" ]; then
    echo "SHA-256 mismatch!" >&2
    echo "  expected: $TLA2TOOLS_SHA256" >&2
    echo "  actual:   $ACTUAL_SHA256" >&2
    exit 1
  fi
  mv "${JAR}.part" "$JAR"
fi

echo "==> Running TLC on OTPAgent.tla ..."
java -cp "$JAR" tlc2.TLC \
  -config "$SPEC_DIR/OTPAgent.cfg" \
  -workers 1 \
  "$SPEC_DIR/OTPAgent.tla"
