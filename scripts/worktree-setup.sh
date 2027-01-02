#!/usr/bin/env bash
set -euo pipefail

# 子 worktree 零拷贝初始化脚本：
# 1. 复用主仓 .venv、firmware/assets/official 与 .cache/re（符号链接，零重复占用）
# 2. 补齐缺失的 rulesync 生成目录（.agents/.claude/.codex/.cursor，且不带入冗余 CLAUDE.md）
# 3. 除非指定 --links-only，执行 pnpm install --prefer-offline

LINKS_ONLY=0
for arg in "$@"; do
  case "$arg" in
    --links-only)
      LINKS_ONLY=1
      ;;
    -h|--help)
      echo "用法: bash scripts/worktree-setup.sh [--links-only]"
      exit 0
      ;;
    *)
      echo "未知参数: $arg" >&2
      echo "用法: bash scripts/worktree-setup.sh [--links-only]" >&2
      exit 2
      ;;
  esac
done

CURRENT_ROOT="$(cd "$(git rev-parse --show-toplevel)" && pwd -P)"
cd "$CURRENT_ROOT"

COMMON_DIR="$(git rev-parse --git-common-dir)"
case "$COMMON_DIR" in
  /* | [A-Za-z]:/* | [A-Za-z]:\\*) ;;
  *) COMMON_DIR="$CURRENT_ROOT/$COMMON_DIR" ;;
esac
COMMON_DIR_ABS="$(cd "$COMMON_DIR" && pwd -P)"

# 仅在标准 .git 布局下推导主 worktree 根目录，避免 bare 仓误指向上级目录。
if [ "$(basename "$COMMON_DIR_ABS")" = ".git" ]; then
  MAIN_ROOT="$(dirname "$COMMON_DIR_ABS")"
else
  MAIN_ROOT="$CURRENT_ROOT"
fi

link_if_missing() {
  local rel_path="$1"
  local src="$MAIN_ROOT/$rel_path"
  local dst="$CURRENT_ROOT/$rel_path"

  if [ -e "$dst" ] || [ -L "$dst" ]; then
    if [ -L "$dst" ]; then
      echo "[skip] $rel_path 已存在符号链接 -> $(readlink "$dst")"
    else
      echo "[skip] $rel_path 已存在，保留现状"
    fi
    return 0
  fi

  if [ ! -e "$src" ]; then
    echo "[skip] 主仓不存在 $rel_path ($src)"
    return 0
  fi

  mkdir -p "$(dirname "$dst")"
  case "${OSTYPE:-}" in
    msys* | cygwin*)
      # Git Bash 默认 ln -s 会静默深拷贝目录；显式启用 native symlink，无权限时回退 NTFS Junction。
      if ! MSYS="${MSYS:+$MSYS }winsymlinks:nativestrict" ln -s "$src" "$dst" 2>/dev/null; then
        local src_win dst_win
        src_win="$(cygpath -w "$src")"
        dst_win="$(cygpath -w "$dst")"
        MSYS2_ARG_CONV_EXCL='*' cmd.exe /c mklink /J "$dst_win" "$src_win" >/dev/null
      fi
      ;;
    *)
      ln -s "$src" "$dst"
      ;;
  esac
  echo "[link] $rel_path -> $src"
}

sync_agent_dir_if_missing() {
  local dir_name="$1"
  local src="$MAIN_ROOT/$dir_name"
  local dst="$CURRENT_ROOT/$dir_name"

  if [ -e "$dst" ] || [ -L "$dst" ]; then
    echo "[skip] $dir_name 已存在，保留现状"
    return 0
  fi

  if [ ! -d "$src" ]; then
    echo "[skip] 主仓不存在目录 $dir_name ($src)"
    return 0
  fi

  cp -R "$src" "$dst"
  # 根 AGENTS.md 由 Claude Code 等直接共享，禁止把历史冗余 CLAUDE.md 带入子 worktree。
  find "$dst" -name 'CLAUDE.md' -type f -delete
  echo "[copy] $dir_name <- $src"
}

if [ "$MAIN_ROOT" != "$CURRENT_ROOT" ]; then
  echo "检测到子 worktree: $CURRENT_ROOT"
  echo "主 worktree:      $MAIN_ROOT"

  link_if_missing ".venv"
  link_if_missing "firmware/assets/official"
  link_if_missing ".cache/re"

  for dir in .agents .claude .codex .cursor; do
    sync_agent_dir_if_missing "$dir"
  done
else
  echo "当前位于主 worktree ($CURRENT_ROOT)，跳过符号链接与生成目录同步"
fi

if [ "$LINKS_ONLY" -eq 1 ]; then
  echo "[done] --links-only 模式完成，已跳过 pnpm install"
  exit 0
fi

echo "[deps] 运行 pnpm install --prefer-offline"
if ! pnpm install --prefer-offline; then
  echo "[deps] 离线缓存未命中或失败，回退运行 pnpm install"
  pnpm install
fi

echo "[done] worktree 初始化完成"
