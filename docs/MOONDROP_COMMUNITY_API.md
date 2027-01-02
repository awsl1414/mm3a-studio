# 水月雨官方社区 API 契约（MOONDROP Hub）

> **来源基线**：静态提取自水月雨官方 Web 应用 **MOONDROP Hub v1.11.2**（build `26B1228`，`mm3a-research/upstream/official/hub/index-ps-34gMh.js` 与 `index-CWAwIwfA.js`）。
> **实施要求**：`mm3a-community` 客户端遵循 **API-First** 原则，落地代码前需先在 `api/moondrop-community/` 建立 OpenAPI 3.1 / JSON Schema 契约。

## 一、服务域名、URL 构造与多区域配置

- **URL 拼接规则**：`{host}api/{version}/{path}`，默认 `version = "v1"`，多数社区与账号接口通过 `meta: { apiVersion: "v2" }` 切换至 `api/v2/`。
- **核心服务域名（线上实测核对）**：
  - **社区、账号、参考曲线与产品 / OTA 资源主站（Production）**：`https://cdn-service.moondroplab.tech/`（预发环境 `https://cdn-service-dev.moondroplab.tech/`）。官方 Web Hub 生产代码将 `/api/v2/account/*`、`/api/v2/peq-configs/*`、`/api/v2/peq-config-tags/*`、`/api/v2/refresponse/*` 与 `/api/v1/products/*`、`/api/v1/ota-configs/all` 统一路由至该域名；`https://mitsukiai.moondroplab.tech/` 对 `/api/v2/peq-configs/all` 返回 HTTP 404（仅保留作历史/AI 域名参考）。
  - **静态资源 CDN（PEQ 配置文件 / 固件 / 频响文本）**：中国区 `https://cdn.moondroplab.tech/`，海外/港澳台/日本区 `https://kaigai.cdn.moondroplab.tech/`。
- **区域配置矩阵**：

| 区域                            | Hub 站点               | CDN 资源基址                           | 登录方式         | 认证 API 版本 |
| ------------------------------- | ---------------------- | -------------------------------------- | ---------------- | ------------- |
| `cn`（中国区）                  | `hub.moondroplab.tech` | `https://cdn.moondroplab.tech/`        | `email`, `phone` | `v2`          |
| `global` / `hmt`（国际/港澳台） | `hub.moondroplab.com`  | `https://kaigai.cdn.moondroplab.tech/` | `email`          | `v1`          |
| `jp`（日本区）                  | `hub.moondrop.co.jp`   | `https://kaigai.cdn.moondroplab.tech/` | `email`          | `v1`          |

---

## 二、认证与账号体系（`cdn-service`）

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

- **登录请求体与响应契约（线上实测 + 官方 Hub `LoginDialog` 核对）**：
  - 服务端对请求体开启严格字段白名单校验，**禁止**发送通用 `account` 字段（否则返回 `HTTP 400 Bad Request`）。
  - **密码登录仅支持 `{ email, password }`（邮箱）或 `{ username, password }`（用户名）**；线上实测只要请求体携带 `phone` 字段，服务端就会强制走短信验证码校验路径，发送 `{ phone, password }` 永远返回 `{"code":1008,"desc":"账号验证码错误"}`。若用户输入中国大陆 11 位手机号，客户端先按 `{ username, password }` 尝试（兼容纯数字用户名），收到 `code: 6001` 时返回专用提示引导改用绑定邮箱/用户名或前往官方网页使用短信验证码登录（短信发送 `/api/v1/sms/sendV2` 受 Geetest v4 人机验证门控，桌面端严禁绕过）。
  - **应用内邮箱注册（对齐官方 Hub `RegisterDialog`，无人机验证）**：
    1. 发送邮箱验证码：`POST /api/v1/email/send`，JSON `{ "email": "user@example.invalid" }`（HTTP 200 信封 `code: 0` 或 `code: 200`）；
    2. 提交注册：`POST /api/v2/account`（中国区）或 `POST /api/v2/account/global`（国际/港澳台/日本区），JSON `{ "username": "demo_listener", "email": "user@example.invalid", "password": "...", "code": "..." }`；
    3. 字段校验边界：`username` 3–32 字符、`email` 合法邮箱（≤180 字符）、`password` 6–12 字符、`code` 非空。
  - 成功响应 `data` 返回 `token`、`refreshToken`、`accessTokenExpiresIn`（相对过期秒数，客户端转换为绝对 Unix 时间戳；兼容旧夹具 `accessToken` + `expiresAtUnixSec`），并可能附带 `username` / `nickname`。
  - **官方全量认证业务错误码（HTTP 200 信封）**：
    - `1001`：账号或密码不正确
    - `1002`：用户名已被占用
    - `1003`：该邮箱已注册
    - `1005`：当前账号已被停用
    - `1007`：验证码已过期，请重新获取
    - `1008`：验证码不正确
    - `6001`：未找到该账号
    - `6002`：当前账号尚未绑定手机号
    - `6004` / `6005`：登录状态已过期，请重新登录
- **认证请求头**：官方 `cdn-service` 生产请求使用 `token: <token>`，客户端同时携带 `Authorization: Bearer <token>` 与 `token: <token>`。
- **提前刷新窗口**：官方客户端在 `tokenExpiresAt - 5 min` 时触发刷新，且校验并发刷新期间 `refreshToken` 未变更。
- **安全约束**：桌面与移动端必须将 Token 存入系统安全凭据库（Keychain / Credential Manager / Secret Service），严禁明文落盘至日志或普通 JSON 配置。

---

## 三、社区 PEQ 调音与互动 API（`cdn-service` `api/v2/` + 静态 CDN `.txt`）

| 方法     | 路径                                | 用途                                                                                                                         |
| -------- | ----------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| `GET`    | `peq-configs/all`                   | 分页浏览/排序/搜索社区 PEQ（参数 `pageIndex`、`pageSize`、`productUuid`、`title`、`tagUuid`、`orderType`、`isDesc`、`type`） |
| `GET`    | `peq-configs/{id}`                  | 获取单条 PEQ 详情（返回 `{"code":0,"desc":"success","data":{...}}`，含数值 `id` 与 `uuid`）                                  |
| `GET`    | `peq-configs/mine`                  | 获取我上传的 PEQ 列表                                                                                                        |
| `POST`   | `peq-configs`                       | 上传/发布新 PEQ 配置                                                                                                         |
| `DELETE` | `peq-configs/{id}`                  | 删除我的 PEQ 配置                                                                                                            |
| `PATCH`  | `peq-configs/{id}/addLike`          | 点赞                                                                                                                         |
| `PATCH`  | `peq-configs/{id}/cancelLike`       | 取消点赞                                                                                                                     |
| `PATCH`  | `peq-configs/{id}/addFavorite`      | 收藏                                                                                                                         |
| `PATCH`  | `peq-configs/{id}/cancelFavorite`   | 取消收藏                                                                                                                     |
| `PATCH`  | `peq-configs/{id}/addDownloadCount` | 记录下载/应用次数                                                                                                            |
| `GET`    | `peq-config-favorites/list`         | 获取我的收藏列表                                                                                                             |
| `GET`    | `peq-config-comments/all`           | 获取调音评论列表（查询参数 `peqConfigUuid`，禁传 `peqConfigId` 或分页参数）                                                  |
| `POST`   | `peq-config-comments`               | 发表调音评论（载荷 `{ peqConfigUuid, peqConfigComments: [{ comment, score }] }`）                                            |
| `GET`    | `peq-config-tags/list`              | 获取标签列表                                                                                                                 |
| `GET`    | `peq-config-tags/typelist`          | 获取标签分类列表                                                                                                             |
| `GET`    | `headphone-models/list`             | 获取适用设备型号列表                                                                                                         |
| `POST`   | `/file/{type}`                      | 上传文件（`type`: `peq-config-file` 或 `freq-response-file`）                                                                |

### 线上真实查询参数与载荷契约（已实测验证）

1. **查询参数（`GET /api/v2/peq-configs/all`）**：
   - 分页参数必须使用 **`pageIndex`**（1-based）与 `pageSize`；发送 `page` 会触发 `HTTP 400 Bad Request`。
   - 产品过滤参数必须使用驼峰 **`productUuid`**（MM3A 为 `7898e618-1559-4bf4-8edc-79924a796906`）；发送全小写 `productuuid` 会触发 `HTTP 400`。
   - 关键词搜索参数为 **`title`**（服务端同时兼容 `keyword`）；标签过滤参数必须为 **`tagUuid`**（发送 `tagId` 会触发 `HTTP 400`）。
   - 服务端排序参数为 **`orderType`**（枚举 `DOWNLOAD`、`LIKE`、`FAVORITE`、`RATING`、`COMMENT`）配合 **`isDesc`**（`true` / `false`）；精选过滤参数为 **`type=STAR`**（官方预设为 `type=OFFICIAL`）。
2. **评论查询与发表契约（`peq-config-comments`）**：
   - 拉取评论：`GET /api/v2/peq-config-comments/all?peqConfigUuid=<uuid>`（必须使用 `peqConfigUuid` 且不得附带 `pageIndex`/`pageSize`，否则返回 `HTTP 400`）；评论条目包含 `uuid`、`nickname`、`profilepic`、`comment`、`score`、`createTime`。
   - 发表评论：`POST /api/v2/peq-config-comments`，JSON 请求体为 `{"peqConfigUuid": "<uuid>", "peqConfigComments": [{"comment": "<text>", "score": 5}]}`。
   - **已验证线上统计与空列表差异**：官方 Web 端 `hub.moondroplab.tech`（前端产物 `index-ps-34gMh.js`）调用完全相同的 `GET /api/v2/peq-config-comments/all?peqConfigUuid=<uuid>`；但对实测前 8 个有评论预设（`comment_count` 为 `50 / 9 / 8 / 7 / 5 / 4 / 3 / 2`，且均与 `score_count` 相等，例如 `6c0a051c-73ad-4d86-89e1-506c2b859603`），服务端当前仍返回 `{"code":0,"desc":"success","data":[]}`（疑似受审核队列 `"please-wait-for-review"` 影响及/或 `comment_count` 将仅评分条目计入总数）。客户端在 `commentsCount > 0 && comments.length === 0` 时应如实说明上游暂未返回评论并提供重新拉取按钮；`RawCommunityComment` 已完整兼容官方 `CommentItem` 载荷，上游恢复返回后即可自动展示。
3. **列表响应信封、HTTP 200 业务错误码校验与 `POST peq-configs` 驼峰序列化**：
   - 线上响应包裹在 `{"code": 0, "desc": "success", "data": {"list": [...], "total": ...}}` 中（客户端同时兼容直接 `{"list": [...], "total": ...}` 响应）；**所有 HTTP 200 响应在解包前必须校验 `code` 字段**，凡存在非成功业务码（`code ∉ {0, 200}`）必须作为显式接口错误返回，严禁静默忽略或视作成功。
   - `POST /api/v2/peq-configs` 请求体严格按 `camelCase` 序列化（对应 `CommunityPeqConfig` `#[serde(rename_all = "camelCase")]` 与 `api/moondrop-community/openapi.json`：`productUuid`、`deviceModel`、`preGainDb`、`likeCount`、`favoriteCount`、`downloadCount`、`createdAt`、`isLiked`、`isFavorited`、`isFeatured`、`newTags` 等）。
   - `like`、`dislike`、`favorite`、`downloadcount`、`comment_count` 在线上以**数字字符串**返回（如 `"0"`），反序列化器必须同时兼容整数与数字字符串。
   - 列表项同时可能出现 `productuuid` 与 `productUuid`、`tags`（`[{uuid, name}]` 或字符串数组）与 `newTags`（`[{uuid, title, type}]`），详情接口同时返回整数 `id` 与字符串 `uuid`，客户端须无冲突兼容解析。
4. **静态 CDN PEQ 文件载荷（`peq-config-file/*.txt`）**：
   - 列表项本身**不含内联 `bands` 数组**，PEQ 频段存放在静态 CDN 路径 `file`（如 `peq-config-file/e5Wl1D_eLNcmxdsFzG9WF.txt`）中，客户端按区域拼接 `https://cdn.moondroplab.tech/<file>`（海外区 `https://kaigai.cdn.moondroplab.tech/<file>`）下载（须执行防 SSRF 与防路径穿越校验）。
   - 文件内容为 JSON 数组，元素形如 `{"id":"0","frequency":"185","gain":"-4.796875","q":"0.7109375","filter":"4"}`（数值字段兼容数字与数字字符串）。
   - `filter` 数值映射与官方 Hub 前端 `ai` 表及 MM3A 固件 `XCOD+0x97AFC` 内部字节完全一致：
     - `0` = `Peaking`
     - `1` = `LowPass`
     - `2` = `HighPass`
     - `3` = `LowShelf`
     - `4` = `HighShelf`
     - `255` / `"off"` = `Off`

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

> **线上实测事实补注**：
> - **`GET /api/v1/ota-configs/all` 真实响应信封与全产品混排**：线上真实返回 `{"code":0,"desc":"success","data":[...]}` 信封，数组内包含水月雨全线产品（实测 **215** 条条目，非仅 MM3A）；客户端与巡检脚本必须先按 MM3A 名称/标记（`"mm3a"` / `"md-sp-007"` 或已知 MM3A / E-10 UUID）过滤，再叠加 E-10（扩展名 `.fot`、精确大小 `857,088 B` 与误标 `1.2.2` 拦截），否则会把 `EDGE2`、`MOCA` 等其他机型固件误纳入结果。
> - **辅助端点无参 HTTP 400**：`otaConfigEqualizers` 与 `otaConfigVoices` 在未提供有效查询参数时线上返回 **HTTP 400**；`firmware/tools/check_upstream_firmware.py` 已将其记入 `endpointErrors` 与 `auxiliarySummary` 作为非阻断辅助告警，不影响核心 MM3A 固件检测。

## 六、客户端缓存与离线降级规范

1. **只读缓存**：社区列表、标签、参考曲线与产品元数据支持本地 TTL 缓存，断网时可浏览已缓存曲线并正常离线调音。
2. **显式错误处理**：网络超时、401 刷新失败或服务端错误码必须显式透传至 UI，禁止静默吞错或返回伪造成功状态。
3. **非官方接口变动风险**：以上接口来源于官方 Hub 前端公开调用，非官方承诺稳定契约；服务端调整字段时须通过 `mm3a-community` 集成测试与 `api/moondrop-community/` Schema 快速暴露。
