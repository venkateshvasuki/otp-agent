#!/usr/bin/env bash
set -euo pipefail

# Build tla2tools.jar from a pinned tlaplus commit (or verify a cached copy)
# and run TLC on the OTP Agent spec.

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
CACHE_DIR="$REPO_ROOT/.tla-cache"
JAR="$CACHE_DIR/tla2tools.jar"
SPEC_DIR="$REPO_ROOT/docs/tla"

TLAPLUS_REPO="https://github.com/tlaplus/tlaplus.git"
TLAPLUS_COMMIT="5e4bb0c6d36f18541dce9c5b22bc077b8445d5ff"

mkdir -p "$CACHE_DIR"

# Verify cached jar's SHA-256 against its stored companion; purge on mismatch
# or missing companion, so every cached jar is verified
if [ -f "$JAR" ]; then
  if [ ! -f "${JAR}.sha256" ]; then
    echo "==> Cached jar missing companion .sha256; rebuilding ..."
    rm -f "$JAR"
  else
    EXPECTED=$(cat "${JAR}.sha256")
    ACTUAL=$(shasum -a 256 "$JAR" | cut -d' ' -f1)
    if [ "$ACTUAL" != "$EXPECTED" ]; then
      echo "==> Cached jar SHA-256 mismatch; rebuilding ..."
      echo "  expected: $EXPECTED"
      echo "  actual:   $ACTUAL"
      rm -f "$JAR" "${JAR}.sha256"
    fi
  fi
fi

if [ ! -f "$JAR" ]; then
  BUILD_DIR="$CACHE_DIR/tlaplus-build"
  rm -rf "$BUILD_DIR"
  echo "==> Fetching tlaplus at $TLAPLUS_COMMIT ..."
  git init "$BUILD_DIR"
  git -C "$BUILD_DIR" fetch --depth 1 "$TLAPLUS_REPO" "$TLAPLUS_COMMIT"
  git -C "$BUILD_DIR" -c advice.detachedHead=false checkout FETCH_HEAD
  echo "==> Building tla2tools.jar ..."
  TLATOOLS_DIR="$BUILD_DIR/tlatools/org.lamport.tlatools"
  # ant compile dist expects test-class directory to exist
  mkdir -p "$TLATOOLS_DIR/test-class"
  ant -f "$TLATOOLS_DIR/customBuild.xml" compile dist
  cp "$TLATOOLS_DIR/dist/tla2tools.jar" "${JAR}.part"
  echo "==> Recording SHA-256 ..."
  ACTUAL_SHA256=$(shasum -a 256 "${JAR}.part" | cut -d' ' -f1)
  if [ -z "$ACTUAL_SHA256" ]; then
    echo "Failed to compute SHA-256 of built jar" >&2
    rm -f "${JAR}.part"
    exit 1
  fi
  mv "${JAR}.part" "$JAR"
  echo "$ACTUAL_SHA256" > "${JAR}.sha256"
fi

echo "==> Running TLC on OTPAgent.tla ..."
java -cp "$JAR" tlc2.TLC \
  -config "$SPEC_DIR/OTPAgent.cfg" \
  -workers 1 \
  "$SPEC_DIR/OTPAgent.tla"
