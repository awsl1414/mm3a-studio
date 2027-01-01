#!/usr/bin/env bash
set -euo pipefail

# 仅格式化当前工作区有变动的受支持源码文件，避免在 Hook 中误扫全仓或生成目录。
collect_changed_files() {
  local pattern="$1"
  if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    git status --porcelain=v1 --untracked-files=all | while IFS= read -r line; do
      local status="${line:0:2}"
      local path="${line:3}"
      # 跳过已删除文件；重命名条目取目标路径
      if [[ "$status" == *D* ]]; then
        continue
      fi
      if [[ "$path" == *" -> "* ]]; then
        path="${path##* -> }"
      fi
      path="${path#\"}"
      path="${path%\"}"
      if [[ -f "$path" && "$path" =~ $pattern ]]; then
        printf '%s\n' "$path"
      fi
    done
  fi
}

# 1. Rust 源码使用 rustfmt
if command -v rustfmt >/dev/null 2>&1; then
  rs_files=()
  while IFS= read -r f; do
    [ -n "$f" ] && rs_files+=("$f")
  done < <(collect_changed_files '\.rs$')
  if [ "${#rs_files[@]}" -gt 0 ]; then
    rustfmt --edition 2024 "${rs_files[@]}"
  fi
fi

# 2. TypeScript / Svelte / JSON / CSS 使用 Biome
if command -v pnpm >/dev/null 2>&1 && [ -d node_modules/.bin ]; then
  web_files=()
  while IFS= read -r f; do
    [ -n "$f" ] && web_files+=("$f")
  done < <(collect_changed_files '\.(ts|svelte|mjs|json|jsonc|css)$')
  if [ "${#web_files[@]}" -gt 0 ]; then
    pnpm exec biome check --write --files-ignore-unknown=true --no-errors-on-unmatched "${web_files[@]}" >/dev/null
  fi
fi
