# 水月雨官方社区 API 契约（MOONDROP Hub）

> **来源基线**：静态提取自水月雨官方 Web 应用 **MOONDROP Hub v1.11.2**（build `26B1228`，`mm3a-research/upstream/official/hub/index-ps-34gMh.js` 与 `index-CWAwIwfA.js`）。
> **实施要求**：`mm3a-community` 客户端遵循 **API-First** 原则，落地代码前需先在 `api/moondrop-community/` 建立 OpenAPI 3.1 / JSON Schema 契约。

## 一、服务域名、URL 构造与多区域配置

- **URL 拼接规则**：`{host}api/{version}/{path}`，默认 `version = "v1"`，多数社区与账号接口通过 `meta: { apiVersion: "v2" }` 切换至 `api/v2/`。
- **核心服务域名**：
  - **社区与账号 API（Production）**：`https://mitsukiai.moondroplab.tech/`（App 侧默认 `https://mitsukiai-app.moondroplab.tech/`）
  - **产品 / OTA 资源服务**：`https://cdn-service.moondroplab.tech/`（预发环境 `https://cdn-service-dev.moondroplab.tech/`）
- **区域配置矩阵**：

| 区域                            | Hub 站点               | CDN 资源基址                           | 登录方式         | 认证 API 版本 |
| ------------------------------- | ---------------------- | -------------------------------------- | ---------------- | ------------- |
| `cn`（中国区）                  | `hub.moondroplab.tech` | `https://cdn.moondroplab.tech/`        | `email`, `phone` | `v2`          |
| `global` / `hmt`（国际/港澳台） | `hub.moondroplab.com`  | `https://kaigai.cdn.moondroplab.tech/` | `email`          | `v1`          |
| `jp`（日本区）                  | `hub.moondrop.co.jp`   | `https://kaigai.cdn.moondroplab.tech/` | `email`          | `v1`          |

---

## 二、认证与账号体系（`mitsukiai`）

| 方法     | 路径                           | API 版本                         | 用途                             |
| -------- | ------------------------------ | -------------------------------- | -------------------------------- |
| `POST`   | `/account/login`               | `v2`                             | 中国区账号登录（邮箱/手机号）    |
| `POST`   | `/account/global/login`        | `v2`                             | 国际区账号登录                   |
| `POST`   | `/account` / `/account/global` | `v2`                             | 注册账号（中国区 / 国际区）      |
| `POST`   | `/sms/sendV2`                  | `v1` (`successCode: 200`)        | 发送短信验证码                   |
| `POST`   | `/email/send`                  | `v1` (`successCode: 200`)        | 发送邮箱验证码                   |
| `GET`    | `/account/mine`                | `v2`                             | 获取当前登录用户信息             |
| `POST`   | `/account/refresh`             | `v2`（`authRole: refreshToken`） | 使用 `{ refreshToken }` 刷新令牌 |
| `POST`   | `/account/logout`              | `v2`                             | 退出登录                         |
| `PATCH`  | `/account/forgotpass`          | `v2`                             | 找回/重置密码                    |
| `POST`   | `/account/bindPhone`           | `v2`                             | 绑定手机号                       |
| `DELETE` | `/account`                     | `v2`                             | 注销账号                         |

- **认证请求头**：支持 `Authorization: Bearer <token>`（以及旧路径兼容 `token`）。
- **提前刷新窗口**：官方客户端在 `tokenExpiresAt - 5 min` 时触发刷新，且校验并发刷新期间 `refreshToken` 未变更。
- **安全约束**：桌面与移动端必须将 Token 存入系统安全凭据库（Keychain / Credential Manager / Secret Service），严禁明文落盘至日志或普通 JSON 配置。

---

## 三、社区 PEQ 调音与互动 API（`api/v2/`）

| 方法     | 路径                                | 用途                                                          |
| -------- | ----------------------------------- | ------------------------------------------------------------- |
| `GET`    | `peq-configs/all`                   | 分页浏览/搜索社区 PEQ（返回 `{ list, total }`）               |
| `GET`    | `peq-configs/{id}`                  | 获取单条 PEQ 详情                                             |
| `GET`    | `peq-configs/mine`                  | 获取我上传的 PEQ 列表                                         |
| `POST`   | `peq-configs`                       | 上传/发布新 PEQ 配置                                          |
| `DELETE` | `peq-configs/{id}`                  | 删除我的 PEQ 配置                                             |
| `PATCH`  | `peq-configs/{id}/addLike`          | 点赞                                                          |
| `PATCH`  | `peq-configs/{id}/cancelLike`       | 取消点赞                                                      |
| `PATCH`  | `peq-configs/{id}/addFavorite`      | 收藏                                                          |
| `PATCH`  | `peq-configs/{id}/cancelFavorite`   | 取消收藏                                                      |
| `PATCH`  | `peq-configs/{id}/addDownloadCount` | 记录下载/应用次数                                             |
| `GET`    | `peq-config-favorites/list`         | 获取我的收藏列表                                              |
| `GET`    | `peq-config-comments/all`           | 获取调音评论列表                                              |
| `POST`   | `peq-config-comments`               | 发表调音评论                                                  |
| `GET`    | `peq-config-tags/list`              | 获取标签列表                                                  |
| `GET`    | `peq-config-tags/typelist`          | 获取标签分类列表                                              |
| `GET`    | `headphone-models/list`             | 获取适用设备型号列表                                          |
| `POST`   | `/file/{type}`                      | 上传文件（`type`: `peq-config-file` 或 `freq-response-file`） |

> **安全应用约束**：从社区拉取的 PEQ 写入 MM3A 前，**必须**在客户端执行本地安全钳位（`PRE_GAIN ∈ [-128.0, 0.0]` dB、频段参数范围校验、原厂模式下避免高频自动写盘），并遵循 `duckPreGainOnEqWrite` 防爆音流程。

---

## 四、频响曲线与参考目标曲线 API

| 方法                        | 路径                               | API 版本 | 用途                                                                                                |
| --------------------------- | ---------------------------------- | -------- | --------------------------------------------------------------------------------------------------- |
| `GET`                       | `/refresponse/list`                | `v2`     | 获取官方/社区参考与目标曲线列表（来源枚举：`OFFICIAL`、`USER`、`STAR`；类型：`ORIGINAL`、`TARGET`） |
| `GET`                       | `/refresponse/mine`                | `v2`     | 我的参考曲线                                                                                        |
| `POST` / `PATCH` / `DELETE` | `/refresponse`、`/{id}`            | `v2`     | 创建、更新、删除参考曲线                                                                            |
| `GET`                       | `/responselib/all`                 | `v1`     | 获取全部频响库索引                                                                                  |
| `GET`                       | `/freq-response/mine`              | `v2`     | 获取我的测量频响列表                                                                                |
| `POST` / `PATCH` / `DELETE` | `/freq-response`、`/{id}`          | `v2`     | 上传、更新、删除测量频响                                                                            |
| `GET`                       | `/huihifi/brands/all`              | `v1`     | 第三方评测品牌列表                                                                                  |
| `POST`                      | `/huihifi/evaluations`             | `v1`     | 查询评测条目                                                                                        |
| `GET`                       | `/huihifi/evaluations/{id}/raw-fr` | `v1`     | 获取原始频响数据                                                                                    |
| `GET`                       | `microphoneadjust/info`            | `v1`     | 校准麦克风修正信息                                                                                  |

- **音箱校准预设曲线**：官方 Hub 内置 `hifi.txt`、`monitor.txt`、`movie.txt`、`vocal.txt` 4 组目标曲线。

---

## 五、产品元数据与 OTA 资源发现（`cdn-service`）

| 方法  | 路径                             | 用途                                                         | 关键安全门禁                                                                                         |
| ----- | -------------------------------- | ------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------- |
| `GET` | `products/all` / `products/{id}` | 获取产品列表与详情                                           | 仅匹配真实 MM3A 产品标识                                                                             |
| `GET` | `/ota-configs/all`               | 获取官方固件升级包清单                                       | **必须强制拦截误标 `1.2.2`（`1,701,412 B` 高通固件）！** 只接受 `857,088 B` + `FOT\0` + `0xC6A3A868` |
| `GET` | `/dongle-ota-configs/all`        | Dongle OTA 配置                                              | 本项目不消费                                                                                         |
| `GET` | `/prompt-tone-otas/all`          | 提示音包清单（参数 `productUuid`, `sku`, Header `language`） | 仅作元数据发现，刷写仍走安全校验                                                                     |
| `GET` | `/ota-config-voices/all`         | 语音包清单                                                   | —                                                                                                    |
| `GET` | `/ota-config-app-resources/all`  | App 资源清单                                                 | —                                                                                                    |

## 六、客户端缓存与离线降级规范

1. **只读缓存**：社区列表、标签、参考曲线与产品元数据支持本地 TTL 缓存，断网时可浏览已缓存曲线并正常离线调音。
2. **显式错误处理**：网络超时、401 刷新失败或服务端错误码必须显式透传至 UI，禁止静默吞错或返回伪造成功状态。
3. **非官方接口变动风险**：以上接口来源于官方 Hub 前端公开调用，非官方承诺稳定契约；服务端调整字段时须通过 `mm3a-community` 集成测试与 `api/moondrop-community/` Schema 快速暴露。
