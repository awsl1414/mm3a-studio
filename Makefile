.DEFAULT_GOAL := help

.PHONY: help ensure-deps install skills-install skill-add sync check \
	spec-list spec-specs spec-status spec-doctor spec-context spec-validate spec-view spec-new spec-archive \
	rust-fmt rust-clippy rust-test \
	web-dev web-check web-build lint format tauri-dev tauri-build \
	firmware-check verify clean

CHANGE ?=
NAME   ?=
SOURCE ?=
SKILL  ?=

help: ## 显示常用操作列表
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | \
		awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}'

ensure-deps:
	@if [ ! -d node_modules/.bin ]; then pnpm install --frozen-lockfile; fi

install: ## 安装 rulesync、openspec 与 biome 依赖
	pnpm install

skills-install: ensure-deps ## 按 rulesync.jsonc 与 rulesync.lock 拉取在线 GitHub 技能
	pnpm run install:skills

skill-add: ensure-deps ## 添加在线 GitHub 技能（用法: make skill-add SOURCE=owner/repo SKILL=name）
	@test -n "$(SOURCE)" && test -n "$(SKILL)" || (echo "请指定 SOURCE 和 SKILL，例如: make skill-add SOURCE=dyoshikawa/rulesync SKILL=rulesync" && exit 1)
	pnpm exec rulesync add $(SOURCE) --skills $(SKILL)

sync: ensure-deps ## 同步多 Agent 配置并刷新 OpenSpec 技能
	pnpm run sync:agents

check: ensure-deps ## 检查 Agent 配置健康度与同步漂移
	pnpm run check:agents

spec-list: ensure-deps ## 查看进行中的 OpenSpec 变更
	pnpm exec openspec list

spec-specs: ensure-deps ## 查看已归档的主规格
	pnpm exec openspec list --specs

spec-status: ensure-deps ## 查看指定变更的产物状态（用法: make spec-status CHANGE=<name>）
	@test -n "$(CHANGE)" || (echo "请指定 CHANGE，例如: make spec-status CHANGE=my-change" && exit 1)
	pnpm exec openspec status --change $(CHANGE)

spec-doctor: ensure-deps ## 检查 OpenSpec 根目录与关联健康度
	pnpm exec openspec doctor

spec-context: ensure-deps ## 打印供 Agent 使用的 OpenSpec 工作上下文
	pnpm exec openspec context

spec-validate: ensure-deps ## 全面校验 OpenSpec（doctor + --all --strict + --archived）
	pnpm run spec:validate

spec-view: ensure-deps ## 启动 OpenSpec 交互式看板
	pnpm exec openspec view

spec-new: ensure-deps ## 创建新变更（用法: make spec-new NAME=my-change）
	@test -n "$(NAME)" || (echo "请指定 NAME，例如: make spec-new NAME=my-change" && exit 1)
	pnpm exec openspec new change $(NAME)

spec-archive: ensure-deps ## 归档已完成变更（用法: make spec-archive CHANGE=my-change）
	@test -n "$(CHANGE)" || (echo "请指定 CHANGE，例如: make spec-archive CHANGE=my-change" && exit 1)
	pnpm exec openspec archive $(CHANGE)

rust-fmt: ## 格式化 Rust Workspace（存在 Cargo.toml 时）
	@if [ -f Cargo.toml ]; then cargo fmt --all; else echo "skip rust-fmt (no Cargo.toml yet)"; fi

rust-clippy: ## 运行 Rust Clippy 严格静态检查（存在 Cargo.toml 时）
	@if [ -f Cargo.toml ]; then cargo clippy --workspace --all-targets -- -D warnings; else echo "skip rust-clippy (no Cargo.toml yet)"; fi

rust-test: ## 运行 Rust Workspace 单元测试（存在 Cargo.toml 时）
	@if [ -f Cargo.toml ]; then cargo test --workspace; else echo "skip rust-test (no Cargo.toml yet)"; fi

lint: ensure-deps ## 运行 Biome 静态检查与格式校验
	pnpm run lint

format: ensure-deps ## 使用 Biome 自动格式化前端与配置文件
	pnpm run format

web-dev: ensure-deps ## 启动 @mm3a/studio 前端开发服务器
	pnpm run web:dev

web-check: ensure-deps ## 运行 @mm3a/studio 类型与 Svelte 5 检查
	pnpm run web:check

web-build: ensure-deps ## 构建 @mm3a/studio 前端生产包
	pnpm run web:build

tauri-dev: ensure-deps ## 启动 Tauri 2 桌面开发模式
	pnpm run tauri:dev

tauri-build: ensure-deps ## 构建 Tauri 2 桌面安装包
	pnpm run tauri:build

firmware-check: ## 语法校验 firmware/tools/*.py 工具脚本
	@if ls firmware/tools/*.py >/dev/null 2>&1; then python3 -m py_compile firmware/tools/*.py; else echo "skip firmware-check (no firmware/tools/*.py yet)"; fi

verify: ensure-deps ## 一站式并行校验（Agent + OpenSpec + Rust + Web + Firmware）
	pnpm run verify

clean: ## 清理本地构建产物
	rm -rf bin apps/studio/dist firmware/out
