#!/bin/bash
# Builds chat_schema.db in this directory: a synthetic chat.db-like fixture
# with an attributedBody column and mixed second/nanosecond date values.
# Inputs in this directory must not change; this script only overwrites its
# own chat_schema.db output.
#
# The fixture bakes generation-time dates into rows. Rows that encode an
# age relative to "now" expire ~365 days after generation: the window-
# cut-off tests start failing when the recent rows fall outside the
# 365-day window. Regenerate before that.
set -euo pipefail

dir="$(cd "$(dirname "$0")" && pwd)"
out="$dir/chat_schema.db"

# Real typedstream blobs from fixtures/attributed/. The decoder scans past
# the header bytes, so the exact store-version byte does not matter.
body_with_code_hex=$(xxd -p "$dir/attributed/version_00_04_8bit.bin" | tr -d '\n')
body_code_two_hex=$(xxd -p "$dir/attributed/version_00_04_16bit.bin" | tr -d '\n')
body_variant_hex=$(xxd -p "$dir/attributed/malformed_no_nsstring.bin" | tr -d '\n')

make_row() {
  # $1 ROWID, $2 text-or-NULL, $3 attributedBody-hex-or-NULL,
  # $4 date-seconds-or-ns, $5 service, $6 handle_id, $7 is_from_me
  if [ "$2" = "NULL" ]; then
    t_val="NULL"
  else
    t_val="('$2')"
  fi
  if [ "$3" = "NULL" ]; then
    b_expr="NULL"
  else
    b_expr="X'$3'"
  fi
  echo "INSERT INTO message(ROWID,guid,text,attributedBody,handle_id,service,date,is_from_me) VALUES($1,'g$1',$t_val,$b_expr,$6,'$5',$4,$7);"
}

frag() {
  ns=$(( $(date +%s) - 978307200 ))               # Apple epoch seconds (old DBs)
  recent_apple=$(( ns - 600 ))                    # 10 minutes ago
  recent_ns=$(( (ns - 1200) * 1000000000 ))       # 20 minutes ago, ns scale
  old_apple=$(( ns - 400 * 86400 ))               # 400 days ago
  old_ns=$(( (ns - 500 * 86400) * 1000000000 ))   # 500 days ago, ns scale

  # 1: recent row, NULL text, decodable attributedBody -> returned.
  make_row 1 NULL "$body_with_code_hex" "$recent_ns" iMessage 1 0
  # 2: recent row, NULL text, nil-object blob -> skipped, not an error.
  make_row 2 NULL "$body_variant_hex" "$recent_apple" iMessage 4 0
  # 3: recent second-unit row with plain text -> still returned.
  make_row 3 'Recent seconds: 445566' NULL "$recent_apple" SMS 3 0
  # 4: outbound NULL-text decodable row -> excluded by is_from_me.
  make_row 4 NULL "$body_code_two_hex" "$recent_ns" iMessage 1 1
  # 5: old row in nanosecond units -> cut off by the window.
  make_row 5 NULL "$body_code_two_hex" "$old_ns" iMessage 1 0
  # 6: old second-unit row -> cut off by the window.
  make_row 6 'Old text: 667788' NULL "$old_apple" iMessage 2 0
  # 7: recent row with BOTH text and attributedBody -> text wins.
  make_row 7 'Text wins over blob: 999888' "$body_code_two_hex" "$recent_ns" iMessage 1 0
}

{
  cat <<'EOF'
PRAGMA journal_mode=off;
BEGIN;
DROP TABLE IF EXISTS message;
DROP TABLE IF EXISTS handle;
CREATE TABLE message (
    ROWID INTEGER PRIMARY KEY,
    guid TEXT UNIQUE NOT NULL,
    text TEXT,
    attributedBody BLOB,
    handle_id INTEGER,
    service TEXT,
    date INTEGER,
    is_from_me INTEGER
);
CREATE TABLE handle (
    ROWID INTEGER PRIMARY KEY,
    id TEXT NOT NULL,
    uncanonicalized_id TEXT
);
INSERT INTO handle(ROWID,id,uncanonicalized_id) VALUES(1,'+15551234567','+15551234567');
INSERT INTO handle(ROWID,id,uncanonicalized_id) VALUES(2,'bank@example.com','Bank@example.com');
INSERT INTO handle(ROWID,id,uncanonicalized_id) VALUES(3,'+449999888877','+44 9999 888877');
INSERT INTO handle(ROWID,id,uncanonicalized_id) VALUES(4,'nil@example.com','nil@example.com');
INSERT INTO handle(ROWID,id,uncanonicalized_id) VALUES(5,'orphan@example.com','orphan@example.com');
EOF
  frag
  echo "COMMIT;"
} | sqlite3 "$out"

echo "wrote $out"
