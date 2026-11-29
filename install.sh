#!/usr/bin/env bash
set -e

# ==============================================================================
# ELEGANS: 6-AGENT MASTER FRONTEND SWARM INSTALLER (MACOS / LINUX)
# 100% Rust Engine · Zero Python · Universal Agent Harness Compatibility
# ==============================================================================

TARGET_DIR="${1:-.}"
mkdir -p "$TARGET_DIR"
TARGET_DIR="$(cd "$TARGET_DIR" && pwd)"

echo "✨ Đang cài đặt Elegans vào: $TARGET_DIR"

# 1. Tạo cây thư mục chuẩn
mkdir -p "$TARGET_DIR/ai/bin" \
         "$TARGET_DIR/ai/skills" \
         "$TARGET_DIR/.claude/agents" \
         "$TARGET_DIR/.claude/skills" \
         "$TARGET_DIR/.agents/plugins/fe-master-team/agents" \
         "$TARGET_DIR/.opencode" \
         "$TARGET_DIR/.antigravity-plugin" \
         "$TARGET_DIR/rules"

# 2. Cài đặt binary Rust fe-core đúng kiến trúc máy
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" 2>/dev/null && pwd || echo "")"
SRC_BIN="$SCRIPT_DIR/ai/bin/fe-core"
DEST_BIN="$TARGET_DIR/ai/bin/fe-core"
HOST_OS="$(uname -s)"
HOST_ARCH="$(uname -m)"

if command -v cargo >/dev/null 2>&1 && [ -f "$SCRIPT_DIR/Cargo.toml" ]; then
    echo "🦀 Đang biên dịch fe-core native cho $HOST_OS ($HOST_ARCH)..."
    LOCK_FLAG=""
    [ -f "$SCRIPT_DIR/Cargo.lock" ] && LOCK_FLAG="--locked"
    cargo build --release $LOCK_FLAG --manifest-path "$SCRIPT_DIR/Cargo.toml"
    cp "$SCRIPT_DIR/target/release/fe-core" "$DEST_BIN"
elif [ -f "$SRC_BIN" ] && [ "$HOST_OS" = "Darwin" ] && [ "$HOST_ARCH" = "arm64" ]; then
    SRC_REAL="$(cd "$(dirname "$SRC_BIN")" && pwd)/$(basename "$SRC_BIN")"
    DEST_REAL="$(cd "$(dirname "$DEST_BIN")" && pwd)/$(basename "$DEST_BIN")"
    if [ "$SRC_REAL" != "$DEST_REAL" ]; then
        cp "$SRC_BIN" "$DEST_BIN"
    fi
else
    echo "❌ Không tìm thấy Cargo để biên dịch fe-core cho $HOST_OS ($HOST_ARCH)." >&2
    exit 1
fi

chmod +x "$DEST_BIN"

# 3. Sao chép Agents & Skills (bỏ qua .DS_Store)
if [ -d "$SCRIPT_DIR/agents" ]; then
    mkdir -p "$TARGET_DIR/.agents/agents"
    cp "$SCRIPT_DIR/agents/"*.md "$TARGET_DIR/.agents/agents/"
    cp "$SCRIPT_DIR/agents/"*.md "$TARGET_DIR/.claude/agents/"
    cp "$SCRIPT_DIR/agents/"*.md "$TARGET_DIR/.agents/plugins/fe-master-team/agents/"
fi

if [ -d "$SCRIPT_DIR/skills" ]; then
    for sk in "$SCRIPT_DIR/skills"/*; do
        [ -d "$sk" ] || continue
        name="$(basename "$sk")"
        mkdir -p "$TARGET_DIR/ai/skills/$name" "$TARGET_DIR/.claude/skills/$name"
        cp -R "$sk/." "$TARGET_DIR/ai/skills/$name/"
        cp -R "$sk/." "$TARGET_DIR/.claude/skills/$name/"
    done
    find "$TARGET_DIR/ai/skills" "$TARGET_DIR/.claude/skills" -name ".DS_Store" -delete 2>/dev/null || true
fi

# 4. Sao chép Templates & Hooks
if [ -d "$SCRIPT_DIR/templates" ]; then
    cp "$SCRIPT_DIR/templates/.claude/settings.json" "$TARGET_DIR/.claude/settings.json" 2>/dev/null || true
    cp "$SCRIPT_DIR/templates/.agents/hooks.json" "$TARGET_DIR/.agents/hooks.json" 2>/dev/null || true
    cp "$SCRIPT_DIR/templates/.opencode/opencode.json" "$TARGET_DIR/opencode.json" 2>/dev/null || true
    cp "$SCRIPT_DIR/templates/.cursorrules" "$TARGET_DIR/.cursorrules" 2>/dev/null || true
    cp "$SCRIPT_DIR/templates/.cursorrules" "$TARGET_DIR/.windsurfrules" 2>/dev/null || true
    cp "$SCRIPT_DIR/templates/AGENTS.md" "$TARGET_DIR/AGENTS.md" 2>/dev/null || true
    if [ -d "$SCRIPT_DIR/templates/.antigravity-plugin" ]; then
        cp -R "$SCRIPT_DIR/templates/.antigravity-plugin/." "$TARGET_DIR/.antigravity-plugin/" 2>/dev/null || true
    fi
    if [ -d "$SCRIPT_DIR/templates/rules" ]; then
        cp -R "$SCRIPT_DIR/templates/rules/." "$TARGET_DIR/rules/" 2>/dev/null || true
    fi
fi

# 5. Kiểm tra đồng bộ
if [ -x "$DEST_BIN" ]; then
    (cd "$TARGET_DIR" && "$DEST_BIN" sync >/dev/null 2>&1 || true)
fi

echo ""
echo "=========================================================================="
echo "🎉 CHÚC MỪNG NGÀI VMAX! HỆ THỐNG ELEGANS ĐÃ ĐƯỢC CÀI ĐẶT THÀNH CÔNG!"
echo "=========================================================================="
echo "🏷️  6 Subagents sẵn sàng: fe_design_scout, fe_ui_ux_critic, fe_senior_dev,"
echo "                         fe_code_auditor, fe_qa_tester, fe_devops_deployer"
echo "🌐 Trình duyệt Ego Lite: Tự động phát hiện & bảo vệ không gian 'Dad'"
echo "🤖 Tương thích 100%: Claude Code · Antigravity · OpenCode · Codex · Cursor · Windsurf"
echo "⚡ Lõi Rust fe-core: Sẵn sàng tại ./ai/bin/fe-core (< 3ms, 0-token LLM)"
echo "=========================================================================="
