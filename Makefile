.DEFAULT_GOAL := help

.PHONY: help ensure-deps install skills-install skill-add sync check sync-dto check-dto \
	spec-list spec-specs spec-status spec-doctor spec-context spec-validate spec-view spec-new spec-archive \
	api-validate rust-fmt rust-clippy rust-test rust-test-serial rust-arch-verify workflow-verify anti-false-green scripts-test \
	web-dev web-check web-test web-build site-dev site-test site-check site-build site-verify site-preview site-e2e-verify \
	ui-arch-verify ui-geometry-verify ui-mobile-geometry-verify ui-e2e-verify ui-e2e-fast ui-native-verify ui-ai-audit studio-dist-purity \
	studio-debug-scenarios studio-debug-inspect studio-debug-matrix studio-tauri-dev-debug \
	lint format tauri-dev tauri-build tauri-build-dev-dmg ios-check ios-sim-check ios-sim-build ios-sim-install install-udev bump-version check-version \
	firmware-check firmware-test firmware-unicorn firmware-baseline-check firmware-upstream-check fot-interop \
	re-status re-index re-index-force \
	test-fast verify verify-unicorn verify-rust verify-web verify-firmware pre-release-check clean clean-artifacts clean-mobile-gen

PYTHON := $(if $(wildcard .venv/bin/python3),.venv/bin/python3,python3)

CHANGE ?=
NAME   ?=
SOURCE ?=
SKILL  ?=
VERSION ?=
ARGS   ?=

help: ## 显示分组常用命令列表
	@awk 'BEGIN {FS = ":.*?## "} \
		/^##@/ {printf "\n\033[1;33m%s\033[0m\n", substr($$0, 5)} \
		/^[a-zA-Z0-9_-]+:.*?## / {printf "  \033[36m%-26s\033[0m %s\n", $$1, $$2}' $(MAKEFILE_LIST)

##@ 治理与规范（Agent / OpenSpec / DTO）

ensure-deps:
	@if [ ! -d node_modules/.bin ]; then pnpm install --frozen-lockfile; fi

install: ## 安装 rulesync、openspec 与 biome 依赖
	pnpm install

skills-install: ensure-deps ## 按 rulesync.jsonc 与 rulesync.lock 拉取在线 GitHub 技能
	pnpm run install:skills

skill-add: ensure-deps ## 添加在线 GitHub 技能（用法: make skill-add SOURCE=owner/repo SKILL=name）
	@test -n "$(SOURCE)" && test -n "$(SKILL)" || (echo "请指定 SOURCE 和 SKILL，例如: make skill-add SOURCE=dyoshikawa/rulesync SKILL=rulesync" && exit 1)
	pnpm exec rulesync add "$(SOURCE)" --skills "$(SKILL)"

sync: ensure-deps ## 同步多 Agent 配置并刷新 OpenSpec 技能
	pnpm run sync:agents

check: ensure-deps ## 检查 Agent 配置健康度与同步漂移
	pnpm run check:agents

sync-dto: ## 从 Rust DTO 自动生成前端 apps/studio/src/lib/types.generated.ts
	node scripts/generate_studio_types.mjs

check-dto: ## 校验 Rust DTO 与前端 types.generated.ts 零漂移
	node scripts/generate_studio_types.mjs --check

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

##@ Rust 与静态门禁

api-validate: ensure-deps ## 校验 api/**/*.json（OpenAPI 3.1 与 JSON Schema 基本不变量）
	node scripts/verify.mjs --only api

rust-fmt: ## 格式化 Rust Workspace（存在 Cargo.toml 时）
	@if [ -f Cargo.toml ]; then cargo fmt --all; else echo "skip rust-fmt (no Cargo.toml yet)"; fi

rust-clippy: ## 运行 Rust Clippy 严格静态检查（含 --all-features）
	@if [ -f Cargo.toml ]; then cargo clippy --workspace --all-targets --all-features -- -D warnings; else echo "skip rust-clippy (no Cargo.toml yet)"; fi

rust-test: ## 运行 Rust Workspace 单元测试（预算受控并行；传 ARGS="..." 时直通 cargo test 过滤）
	@if [ -f Cargo.toml ]; then \
		if [ -n "$(ARGS)" ]; then \
			case " $(ARGS) " in \
				*" -p "*|*" --package "*) cargo test --all-features $(ARGS) ;; \
				*) cargo test --workspace --all-features $(ARGS) ;; \
			esac; \
		else \
			node scripts/run_rust_tests.mjs; \
		fi; \
	else \
		echo "skip rust-test (no Cargo.toml yet)"; \
	fi

rust-test-serial: ## 串行运行 Rust Workspace 全量单元测试（排障回退）
	@if [ -f Cargo.toml ]; then cargo test --workspace --all-features $(ARGS); else echo "skip rust-test-serial (no Cargo.toml yet)"; fi

rust-arch-verify: ## 运行 Rust 架构与特征隔离守门员（支持 ARGS="--json"）
	node scripts/verify_rust_architecture.mjs $(ARGS)

workflow-verify: ## 运行 GitHub Actions 工作流卫生与棘轮校验
	node scripts/verify_workflow_hygiene.mjs

anti-false-green: ## 运行防假绿灯与防吞错四条红线校验
	node scripts/verify_anti_false_green.mjs

scripts-test: ## 运行全量 scripts/__tests__/*.test.mjs 自动化脚本单测
	node --test scripts/__tests__/*.test.mjs

##@ 前端 Studio 与官网

lint: ensure-deps ## 运行 Biome 静态检查与格式校验
	pnpm run lint

format: ensure-deps ## 使用 Biome 自动格式化前端与配置文件
	pnpm run format

web-dev: ensure-deps ## 启动 @mm3a/studio 前端开发服务器
	pnpm run web:dev

web-check: ensure-deps ## 运行 @mm3a/studio 类型与 Svelte 5 检查
	pnpm run web:check

web-test: ensure-deps ## 运行 @mm3a/studio 全量 Vitest 单元测试
	pnpm --filter @mm3a/studio test

web-build: ensure-deps ## 构建 @mm3a/studio 前端生产包
	pnpm run web:build

site-dev: ensure-deps ## 启动 @mm3a/site 产品官网开发服务器（http://localhost:4173，支持 ARGS="--host"）
	pnpm --filter @mm3a/site exec vite --port 4173 $(ARGS)

site-test: ensure-deps ## 运行 @mm3a/site 官网单元测试
	pnpm --filter @mm3a/site test

site-check: ensure-deps ## 运行 @mm3a/site 类型与 Svelte 5 检查
	pnpm run site:check

site-build: ensure-deps ## 构建 @mm3a/site 产品官网生产包
	pnpm run site:build

site-verify: ensure-deps ## 并发校验产品官网（site-test + site-check + site-build + Biome）
	node scripts/verify.mjs --only site

site-preview: site-build ## 构建并启动 @mm3a/site 产品官网生产预览（http://localhost:4174，支持 ARGS="--host"）
	pnpm --filter @mm3a/site exec vite preview --port 4174 $(ARGS)

site-e2e-verify: ensure-deps ## 运行 @mm3a/site 真实浏览器 CDP E2E（OS 工作台、对比页跳转、403/断网兜底）
	node scripts/e2e/verify_site_e2e.mjs $(ARGS)

##@ UI 质检与桌面联调

ui-arch-verify: ensure-deps ## 运行 Tailwind v4 / WKWebView / 原生玻璃静态 UI 架构守门员（支持 ARGS="--json"）
	node scripts/verify_ui_architecture.mjs $(ARGS)

ui-geometry-verify: ensure-deps ## 运行全 7 页 + 托盘浮窗真实浏览器 0 px 跳变与防溢出几何门禁
	node scripts/verify_studio_ui_geometry.mjs

ui-mobile-geometry-verify: ensure-deps ## 运行现代旗舰手机优先 5 视口移动几何与单入口零桌宠裁剪门禁
	node scripts/verify_studio_mobile_geometry.mjs

ui-e2e-verify: ensure-deps ## 运行端到端实操点击 + 多分辨率视觉/动效/对比度自动化测试套件（含截图）
	node scripts/verify_studio_e2e_ux.mjs $(ARGS)

ui-e2e-fast: ensure-deps ## 快速运行端到端实操断言（跳过构建与 PNG 导出）
	node scripts/verify_studio_e2e_ux.mjs --no-screenshots --skip-build $(ARGS)

ui-native-verify: ensure-deps ## 运行原生 macOS Tauri 三窗系统实拍验证并自动串联确定性像素门禁（隔离真机 v2full）
	node scripts/verify_studio_native_macos.mjs --run-ai-judge $(ARGS)

ui-ai-audit: ensure-deps ## 运行确定性像素门禁并生成 Agent read_file 审查包 JSON
	node scripts/ai_visual_qa_judge.mjs $(ARGS)

studio-dist-purity: ## 校验 apps/studio/dist 生产包不含 Mock/调试代码与非调试 sourcemap
	node scripts/verify_dist_purity.mjs

studio-debug-scenarios: ## 列出 Studio 标准调试预设场景
	node scripts/studio-debug.mjs scenarios

studio-debug-inspect: ensure-deps ## 检查 Studio 页面状态与 DOM（可传 ARGS="..."）
	node scripts/studio-debug.mjs inspect $(ARGS)

studio-debug-matrix: ensure-deps ## 运行 Studio 多场景/主题/语言调试矩阵（可传 ARGS="..."）
	node scripts/studio-debug.mjs matrix $(ARGS)

studio-tauri-dev-debug: ensure-deps ## 启动带 dev-debug 特性的 Tauri 2 桌面联调模式
	pnpm run studio:tauri:dev:debug

##@ 桌面 / 移动端构建与发版

tauri-dev: ensure-deps ## 启动 Tauri 2 桌面开发模式
	pnpm run tauri:dev

tauri-build: ensure-deps ## 构建 Tauri 2 桌面安装包
	pnpm run tauri:build

tauri-build-dev-dmg: ensure-deps ## 构建 macOS arm64 开发版 DMG（含 dev-debug 后端与 DevLab 前端调试台）
	pnpm run tauri:build:dev:dmg

ios-check: ## 校验 Rust iOS 真机与模拟器双目标交叉编译（零警告）
	cargo check --manifest-path apps/studio/src-tauri/Cargo.toml --target aarch64-apple-ios-sim
	cargo check --manifest-path apps/studio/src-tauri/Cargo.toml --target aarch64-apple-ios

ios-sim-check: ## 校验 Rust aarch64-apple-ios-sim 交叉编译
	cargo check --manifest-path apps/studio/src-tauri/Cargo.toml --target aarch64-apple-ios-sim

ios-sim-build: ensure-deps ## 构建免签名独立 iOS Simulator .app（mobile 单入口零桌宠裁剪）
	pnpm --filter @mm3a/studio exec tauri ios build --target aarch64-sim --no-sign --ci
	node scripts/verify_dist_purity.mjs --target mobile

ios-sim-install: ## 安装并启动 iOS Simulator .app 至已开机模拟器（兼容 Xcode 27.3 DeviceHub.app）
	@APP_PATH="apps/studio/src-tauri/gen/apple/build/arm64-sim/MM3A Studio.app"; \
	test -d "$$APP_PATH" || (echo "未找到 $$APP_PATH，请先运行 make ios-sim-build" && exit 1); \
	if [ -d "/Applications/Xcode.app/Contents/Applications/DeviceHub.app" ]; then \
		open "/Applications/Xcode.app/Contents/Applications/DeviceHub.app"; \
	elif [ -d "/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app" ]; then \
		open "/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app"; \
	fi; \
	xcrun simctl terminate booted com.mm3a.studio 2>/dev/null || true; \
	xcrun simctl install booted "$$APP_PATH"; \
	xcrun simctl launch booted com.mm3a.studio

install-udev: ## 安装 Linux USB udev 规则（35d8:012e，0660 + uaccess）并即时重载
	./packaging/linux/install-udev.sh

bump-version: ## 同步全部 6 处版本号真相源（用法: make bump-version VERSION=1.0.0-rc.4 [ARGS="--dry-run"]）
	@test -n "$(VERSION)" || (echo "请指定 VERSION，例如: make bump-version VERSION=1.0.0-rc.4 或 1.0.0" && exit 1)
	node scripts/bump_version.mjs $(VERSION) $(ARGS)

check-version: ## 校验全部 6 处版本号真相源一致性
	node scripts/bump_version.mjs --check

##@ 固件工具与 Unicorn 离线仿真

firmware-check: ## 语法校验 firmware/tools/*.py 工具脚本与本地固件基线台账
	@if ls firmware/tools/*.py >/dev/null 2>&1; then $(PYTHON) -m py_compile firmware/tools/*.py && $(PYTHON) firmware/tools/check_upstream_firmware.py --check-local && $(PYTHON) firmware/tools/build_patch.py --validate-profiles; else echo "skip firmware-check (no firmware/tools/*.py yet)"; fi

firmware-test: ## 运行 firmware/tools 离线单元测试套件
	$(PYTHON) -m unittest discover -s firmware/tools -p 'test_*.py'

firmware-unicorn: ## 强制运行全三档 Unicorn 离线仿真门禁（Check 1..8 + U-09/U-10/U-11/U-RT）
	MM3A_REQUIRE_UNICORN=1 $(PYTHON) firmware/tools/mm3a_unicorn_verify.py $(ARGS)

firmware-baseline-check: ## 校验 firmware/baselines/manifest.json 及本地缓存官方 .fot 完整性
	$(PYTHON) firmware/tools/check_upstream_firmware.py --check-local

firmware-upstream-check: ## 联网查询水月雨官方目录，探测未收录的新版 MM3A 固件
	$(PYTHON) firmware/tools/check_upstream_firmware.py --fetch-catalog

fot-interop: ## 运行 Python ↔ Rust 跨语言 .fot 与 v2_cfg_t 互验
	$(PYTHON) scripts/verify_fot_interop.py

re-status: ## 检查 Ghidra 12.2 / RV32IMC 反汇编后端 / 基线 .fot 与预索引新鲜度
	$(PYTHON) firmware/tools/mm3a_re.py status $(ARGS)

re-index: ## 运行 Ghidra 12.2 Headless 全量分析并生成本地 SQLite 逆向索引（已最新则跳过）
	$(PYTHON) firmware/tools/mm3a_re.py index $(ARGS)

re-index-force: ## 强制重建 Ghidra 12.2 工程与 SQLite 逆向预索引
	$(PYTHON) firmware/tools/mm3a_re.py index --force $(ARGS)

##@ 一站式验证与清理

test-fast: ensure-deps ## 日常高频全栈快速单测（受控并发 Rust + Vitest + Scripts + Firmware，约 12-18s）
	node scripts/verify.mjs --profile test-fast

verify: ensure-deps ## 一站式预算受控三波次 DAG 校验（Agent + OpenSpec + API + Rust + Web + Firmware + 跨语言互验）
	pnpm run verify

verify-unicorn: ensure-deps ## 全量验证金字塔并强制开启 Unicorn 三档仿真（发版前推荐）
	node scripts/verify.mjs --require-unicorn

verify-rust: ensure-deps ## 仅运行 Rust 组校验（fmt + clippy + no-default + test）
	node scripts/verify.mjs --only rust

verify-web: ensure-deps ## 仅运行 Web 组校验（Biome + UI 架构 + scripts 单测 + check + Vitest + build + purity）
	node scripts/verify.mjs --only web

verify-firmware: ensure-deps ## 仅运行固件组校验并强制开启 Unicorn 仿真
	node scripts/verify.mjs --only firmware --require-unicorn

pre-release-check: ensure-deps ## 发版前全量门禁一站式去重 DAG 总检（全量验证 + Unicorn + 官网 + Studio/Site E2E + 版本校验 + iOS 双目标）
	node scripts/verify.mjs --profile pre-release --require-unicorn

clean: ## 清理本地构建产物
	rm -rf bin apps/studio/dist apps/site/dist firmware/out

clean-artifacts: ## 使用 kache 清理过期 Rust 编译单元与孤立 worktree target
	@if command -v kache >/dev/null 2>&1; then \
		kache clean --units -y; \
		kache clean --orphans -y; \
	else \
		echo "skip clean-artifacts (kache not installed; run 'cargo clean' if needed)"; \
	fi

clean-mobile-gen: ## 安全清理未跟踪的移动端 gen/ 与 iOS 插件本地构建缓存（保留工程骨架）
	rm -rf \
		apps/studio/src-tauri/gen/android/app/build \
		apps/studio/src-tauri/gen/android/.gradle \
		apps/studio/src-tauri/gen/android/local.properties \
		apps/studio/src-tauri/gen/android/app/src/main/jniLibs \
		apps/studio/src-tauri/gen/android/app/src/main/assets \
		apps/studio/src-tauri/gen/apple/build \
		apps/studio/src-tauri/vendor/mm3a-ios-tabbar/.tauri \
		apps/studio/src-tauri/vendor/mm3a-ios-tabbar/ios/.build \
		apps/studio/src-tauri/vendor/mm3a-ios-tabbar/ios/.swiftpm
