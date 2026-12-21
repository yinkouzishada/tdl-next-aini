# TDL Next 桌面端（GUI）

基于方案 A：**Tauri 2 + 进程内嵌 `tdl-engine`**。上游 `tdl-next` v0.2.4 作为代码基底，桌面端作为第四个前端接入无头引擎。

## 目录

```text
apps/desktop/
├─ src-tauri/          Rust 后端（独立 Cargo 包，根 workspace 中 exclude）
│  ├─ src/lib.rs       Tauri Builder 与命令注册（M1 起接入引擎）
│  └─ tauri.conf.json  窗口、构建与打包配置
└─ src/                Vite + React 19 + TypeScript 前端
   ├─ App.tsx
   └─ styles.css       设计令牌（亮/暗两套 CSS 变量）
```

## 开发

```bash
cd apps/desktop
npm install
npm run tauri dev     # 启动 Vite + Tauri 窗口
npm run tauri build   # 打包 NSIS 安装包（M4）
```

## 里程碑

| 阶段 | 内容 | 状态 |
|---|---|---|
| M0 | 工具链、仓库骨架、空窗口可启动 | 已完成（tag `gui-m0`） |
| M1 | 引擎内嵌、登录向导、账号与会话列表 | 已完成（tag `gui-m1`） |
| M2 | 下载闭环：新建下载 → 队列 → 实时进度 → 暂停/取消/续传 → 吞吐曲线 | 进行中：新建下载（预览 + 启动 + 实时进度 + 取消 + 完成汇总）已完成，队列页/历史页/吞吐曲线待做 |
| M3 | 聊天浏览、媒体网格、上传/转发、本地推流 | 待开始 |
| M4 | NSIS 安装包、图标、首次启动引导 | 待开始 |

## M1 接口（src-tauri）

`src-tauri/src/state.rs` 内嵌 `tdl-engine`：`AppConfig::default()` → `apply_env_with`（支持 `TDLN_DATA_DIR` / `TDLN_MTPROTO_ENDPOINT` 等）→ `StorageHandle` → `open_secret_store(Login)` → `EngineHandle::open_for_namespace`。切换命名空间用 `reopen_for_namespace` 后释放旧引擎。

| 命令 | 说明 |
|---|---|
| `get_bootstrap` | 当前命名空间、是否已登录、账号列表与警告、数据目录 |
| `switch_account(namespace)` | 重新绑定引擎到另一命名空间 |
| `logout_current` | 退出当前命名空间并清理本地凭据 |
| `login_prepare(namespace)` | 校验并切换到目标命名空间，确认可登录 |
| `login_code_start(phone)` / `login_code_complete(code)` | 手机号验证码登录（返回 `code_sent` / `password_required` / `success`） |
| `login_qr_step()` | 二维码登录单步：`token{login_url,expires_unix}` / `password_required` / `success`，前端每 2.6 秒轮询 |
| `login_password(password)` | 两步验证密码（同时适用于扫码与验证码流程） |
| `login_cancel()` | 清除当前挂起的登录上下文 |
| `inspect_desktop(path?, passcode)` / `import_desktop(...)` | 读取 `tdata` 账号列表并导入所选账号 |
| `list_chats()` | 会话列表（`ChatDialogRecord`） |

成功登录 / 切换 / 登出时向前端广播 `session://changed` 事件。

## M2 第一段：新建下载（src-tauri）

- 引擎事件桥：`DesktopState::attach_app` 立即订阅当前引擎的 `EngineEvent` 广播，逐条转发为 Tauri 事件 `engine://event`（`Lagged` 时发 `engine://resync`）；切换命名空间时在 `rebind` 中重启桥。
- 下载任务在 tokio 任务里跑 `EngineHandle::submit_download`，完成时写回作业表并广播 `download://finished`；`get_download_job` 可补查（防丢事件）。

| 命令 | 说明 |
|---|---|
| `get_download_defaults` | 命名空间、是否已登录、默认下载目录（`TDLN_DOWNLOAD_DIR` 或 `Downloads\TDL Next`）、默认模板、数据目录 |
| `preview_download(req)` | 调 `preview_download` 返回计划清单（目标路径/大小/来源）与跳过计数、冲突失败，不落盘 |
| `start_download(req)` | 后台启动 `submit_download`（默认 `continue_resume`，`restart` 时关闭），立即返回 `jobId` |
| `cancel_download(job_id)` | 取消整批下载（取消作业的 `CancelToken`） |
| `get_download_job(job_id)` | 查询已结束作业的结果（`completed` 含 `taskId/destination/totalBytes/resumedBytes`、`failed`、跳过计数） |

`DownloadRequest` 为 camelCase 字段：`sources[]`、`dir?`、`template?`、`includeExts[]`、`excludeExts[]`、`mimeFilters[]`、`minSize?`/`maxSize?`（字节）、`rewriteExt/skipSame/desc/takeout/group/restart/overwrite`。扩展名与 MIME 在服务端统一归一化（去点、小写、按逗号/空白拆分）。

前端「下载」页：来源 textarea、保存目录/模板、扩展名/MIME/大小过滤、7 个选项开关、「预览计划」与「开始下载」；实时任务卡片读取 `engine://event`（`TaskAdded/TaskProgress/TaskStateChanged/TaskDestinationChanged`），完成面板展示成功文件与续传复用字节。

## 测试

```bash
cd apps/desktop/src-tauri
cargo test --test m1_flow          # 离线 E2E：验证码登录→账号列表→会话→登出
cargo test --test m2_download_flow # 离线 E2E：预览（过滤归一化/排除/互斥）→ 启动下载落盘校验 → skip_same 二次运行
```

测试通过 `TDLN_DATA_DIR`、`TDLN_MTPROTO_ENDPOINT`、`TDLN_TEST_DC_PUBKEY` 指向仓库自带的 `MockTelegramCluster`，不访问真实网络。

## 约束

- 许可证 AGPL-3.0-only，与上游一致；对外分发衍生作品须开源。
- 上游 crate 保持最小侵入改动，桌面端逻辑放在 `apps/desktop/src-tauri` 与 `apps/desktop/src`。
