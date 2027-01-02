# API 契约目录（API-First）

本目录是 `mm3a-studio` **外部与跨进程 API** 的唯一契约真相源（Single Source of Truth）。任何涉及以下三类边界的新增或修改，**必须**先在本目录下定义并评审契约（JSON Schema / OpenAPI），再编写 Rust 实现与调用方代码。

## 适用边界与分治原则

| 交互边界                                                        | 契约方式                                                                                                                                                                                                                                            | 权威位置                                                                 |
| --------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| **水月雨官方社区 API 客户端**（`mm3a-community`）               | OpenAPI 3.1 / JSON Schema                                                                                                                                                                                                                           | `api/moondrop-community/`（语义基线见 `docs/MOONDROP_COMMUNITY_API.md`） |
| **本地守护进程 RPC**（Unix Domain Socket / Windows Named Pipe） | JSON Schema / RPC 信封定义                                                                                                                                                                                                                          | `api/daemon-rpc/`                                                        |
| **`mm3a-cli --json` 命令行输出契约**                            | JSON Schema（供脚本、Raycast、Alfred、Stream Deck、Wayland 快捷键消费）                                                                                                                                                                             | `api/cli-json/`                                                          |
| **Tauri 2 内部 Command / Event IPC**                            | **不放本目录** — 直接以 Rust 强类型 DTO 为唯一真相源，通过 feature-gated `schemars` + `make sync-dto` / `make check-dto` 自动生成 `163` 个 TypeScript DTO 至 `apps/studio/src/lib/types.generated.ts`（运行期零新增依赖，不引入 `tauri-specta` RC） | `apps/studio/src-tauri/` 与 `apps/studio/src/lib/types.generated.ts`     |

## 当前目录布局

```text
api/
├── README.md                  # 本说明文档
├── moondrop-community/        # 水月雨官方社区 REST API OpenAPI 与 DTO Schema
├── daemon-rpc/                # 本地单拥有者守护进程 RPC 协议契约
└── cli-json/                  # mm3a-cli --json 稳定输出与错误码 Schema
```

## 变更规范

1. **先契约后实现**：在 OpenSpec 变更的 `design.md` 中引用本目录对应的 Schema 文件。
2. **向后兼容演进**：`cli-json` 与 `daemon-rpc` 必须携带显式 `schemaVersion` 字段与稳定错误码枚举，破坏性变更须递增主版本号并在 OpenSpec 提案中说明迁移影响。
3. **无静默吞错**：错误响应使用统一结构（`code`、`message`、`details`），禁止省略硬件错误原因或回退为假默认值。
4. **敏感信息脱敏**：Schema 示例与测试夹具中严禁出现真实 JWT Token、手机号、邮箱密码或用户私钥。
