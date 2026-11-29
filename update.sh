#!/usr/bin/env bash
set -euo pipefail

# ==============================================================================
# ELEGANS UPDATE SCRIPT (CLONE TO TEMP CHECKOUT & INSTALL)
# ==============================================================================
TARGET_DIR="${1:-.}"
TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/elegans-upd.XXXXXX")"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "🔄 Đang cập nhật Elegans tại thư mục: $TARGET_DIR..."
git clone --depth=1 https://github.com/vmaxmartis09/elegans.git "$TMP_DIR"
bash "$TMP_DIR/install.sh" "$TARGET_DIR"
