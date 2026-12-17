#!/usr/bin/env bash
set -euo pipefail

# install-host.sh — install or update the OTP Agent native messaging host manifest
# for Chrome.  Idempotent and non-destructive.

# Usage:
#   ./scripts/install-host.sh --config <PATH> [--extension-id <ID>] [--binary-path <PATH>]
#
# Defaults:
#   EXTENSION_ID — reads from $OTP_AGENT_EXTENSION_ID, or prompts
#   BINARY_PATH  — defaults to ./target/release/otp-agent-host resolved to absolute
#   CONFIG_PATH  — required; embedded in the native-host wrapper

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

EXTENSION_ID="${OTP_AGENT_EXTENSION_ID:-}"
BINARY_PATH=""
CONFIG_PATH=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --extension-id)
      if [[ -z "${2:-}" ]]; then echo "error: --extension-id requires a value"; exit 1; fi
      EXTENSION_ID="$2"
      shift 2
      ;;
    --binary-path)
      if [[ -z "${2:-}" ]]; then echo "error: --binary-path requires a value"; exit 1; fi
      BINARY_PATH="$2"
      shift 2
      ;;
    --config)
      if [[ -z "${2:-}" ]]; then echo "error: --config requires a value"; exit 1; fi
      CONFIG_PATH="$2"
      shift 2
      ;;
    *)
      echo "Unknown argument: $1"
      exit 2
      ;;
  esac
done

if [[ -z "$CONFIG_PATH" ]]; then
  echo "error: --config is required."
  exit 1
fi

if [[ -n "$BINARY_PATH" ]]; then
  BINARY_PATH="$(cd "$(dirname "$BINARY_PATH")" && pwd)/$(basename "$BINARY_PATH")"
elif [[ -f "$REPO_ROOT/target/release/otp-agent-host" ]]; then
  BINARY_PATH="$(cd "$REPO_ROOT/target/release" && pwd)/otp-agent-host"
else
  echo "error: otp-agent-host binary not found. Build with: cargo build -p otp-host --release"
  exit 1
fi

if [[ -z "$EXTENSION_ID" ]]; then
  if [[ -t 0 ]]; then
    read -rp "Chrome extension ID (from chrome://extensions): " EXTENSION_ID
  fi
  if [[ -z "$EXTENSION_ID" ]]; then
    echo "error: EXTENSION_ID is required. Set \$OTP_AGENT_EXTENSION_ID or pass --extension-id."
    exit 1
  fi
fi

if ! [[ "$EXTENSION_ID" =~ ^[a-p]{32}$ ]]; then
  echo "error: EXTENSION_ID must be 32 lowercase characters a–p, got: $EXTENSION_ID"
  exit 1
fi

if [[ ! -f "$BINARY_PATH" || ! -x "$BINARY_PATH" ]]; then
  echo "error: binary not found or not executable: $BINARY_PATH"
  exit 1
fi

if [[ ! -f "$CONFIG_PATH" ]]; then
  echo "error: config file not found: $CONFIG_PATH"
  exit 1
fi
CONFIG_PATH="$(cd "$(dirname "$CONFIG_PATH")" && pwd)/$(basename "$CONFIG_PATH")"

CHROME_NATIVE_DIR="$HOME/Library/Application Support/Google/Chrome/NativeMessagingHosts"
MANIFEST_TEMPLATE="$REPO_ROOT/extension/native_host_manifest.json"
DEST="$CHROME_NATIVE_DIR/com.otpagent.host.json"

if [[ ! -f "$MANIFEST_TEMPLATE" ]]; then
  echo "error: manifest template not found: $MANIFEST_TEMPLATE"
  exit 1
fi

echo "→ Ensuring Chrome Native Messaging directory exists at $CHROME_NATIVE_DIR"
mkdir -p "$CHROME_NATIVE_DIR"

echo "→ Writing manifest to $DEST"
WRAPPER_PATH="$CHROME_NATIVE_DIR/otp-agent-host-wrapper"
cat > "$WRAPPER_PATH" <<'WRAPPER_EOF'
#!/bin/sh
exec "OTP_AGENT_HOST_PATH" --config "OTP_AGENT_CONFIG_PATH" --native "$@"
WRAPPER_EOF
sed -i '' "s|OTP_AGENT_HOST_PATH|$BINARY_PATH|g" "$WRAPPER_PATH"
sed -i '' "s|OTP_AGENT_CONFIG_PATH|$CONFIG_PATH|g" "$WRAPPER_PATH"
chmod +x "$WRAPPER_PATH"

sed -e "s|OTP_AGENT_HOST_PATH|$WRAPPER_PATH|g" \
    -e "s|OTP_AGENT_EXTENSION_ID|$EXTENSION_ID|g" \
    "$MANIFEST_TEMPLATE" > "$DEST"

echo "✓  Native host manifest installed."
echo "   Extension ID: $EXTENSION_ID"
echo "   Binary path:  $BINARY_PATH"
echo "   Config path:  $CONFIG_PATH"
echo "   Manifest:     $DEST"
echo ""
echo "   Verify at chrome://extensions -> OTP Agent -> Details ->"
echo "   Inspect views: service worker.  Then look for Native Messaging host"
echo "   'com.otpagent.host' in chrome://version under 'Native Messaging hosts'."

if command -v python3 &>/dev/null; then
  if python3 -m json.tool "$DEST" >/dev/null 2>&1; then
    echo "✓  Manifest JSON is valid."
  else
    echo "✗  Manifest JSON is invalid — check the template."
    exit 1
  fi
else
  echo "⚠  python3 not available; skipping JSON validation."
fi