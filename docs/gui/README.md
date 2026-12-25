# TDL Next 桌面端（GUI）

基于方案 A：**Tauri 2 + 进程内嵌 `tdl-engine`**。上游 `tdl-next` v0.2.4 作为代码基底，桌面端作为第四个前端接入无头引擎。

当前版本 **v1.3.0**（里程碑 M0–M4 全部完成；v1.0.1 修复 64 位 peer 精度；v1.0.2 新增媒体缩略图、传输调优与裸频道链接提示；v1.1.0 新增单会话全量备份导出 HTML/JSON；v1.2.0 备份扫描/媒体并行提速、会话页独立滚动与可拖拽侧边栏、官方外观预设；v1.2.1 备份目录命名清理、大文件超时自动重试、传输记录分组分页与失败重试；v1.3.0 下载并发可调、用户设置优先、备份并发可调、自动连接池与三档预设，失败任务一键全部重试并排队）。

## 目录

```text
apps/desktop/
├─ src-tauri/               Rust 后端（独立 Cargo 包，根 workspace 中 exclude）
│  ├─ src/
│  │  ├─ lib.rs             Tauri Builder、命令注册、插件初始化
│  │  ├─ state.rs           内嵌引擎、事件桥、登录/传输/代理等业务状态
│  │  └─ commands.rs        #[tauri::command] 门面
│  ├─ tests/                mock 集群离线 E2E（m1_flow / m2_download_flow / m2_queue_proxy / m3_flow）
│  ├─ icons/                32–512 PNG + 多尺寸 ICO
│  └─ tauri.conf.json       窗口、构建与 NSIS 打包配置
├─ src/                     Vite + React 19 + TypeScript 前端
│  ├─ App.tsx               侧栏壳与页面切换（页面常驻挂载）
│  ├─ components/           Onboarding / LoginWizard / ServePanel / Modal / Icons
│  ├─ pages/                Accounts / Chats / Download / Transfers / Send / Backups / Settings
│  ├─ lib/                  api.ts（invoke 封装与 DTO）/ format.ts
│  └─ styles.css            设计令牌（亮/暗两套 CSS 变量）与组件样式
└─ scripts/gen_icons.py     图标生成脚本（纯标准库）
```

## 开发

```bash
cd apps/desktop
npm install
npm run tauri dev     # 启动 Vite + Tauri 窗口（热更新）
npm run tauri build   # 发布构建并生成 NSIS 安装包
```

## 打包与安装（M4）

`tauri.conf.json` 的 `bundle` 配置：

| 项 | 值 | 说明 |
|---|---|---|
| 版本 | `1.3.0` | 与 `src-tauri/Cargo.toml`、`package.json` 保持一致 |
| 安装包 | NSIS（`.exe`） | 输出到 `apps/desktop/src-tauri/target/release/bundle/nsis/TDL Next_1.3.0_x64-setup.exe` |
| 安装模式 | `currentUser` | 默认安装到 `%LOCALAPPDATA%\TDL Next`，**无需管理员权限**，注册表写在 HKCU |
| 语言 | `SimpChinese`、`English` | 按系统语言自动选择，不弹语言选择框 |
| 压缩 | `lzma` | 安装包体积最小 |
| WebView2 | `embedBootstrapper` | 安装包内嵌引导程序，系统已有 WebView2 时跳过；未装时联网自动安装 |
| 许可 | `LICENSE`（AGPL-3.0-only） | 安装向导显示许可页 |
| 图标 | `icons/icon.ico`（安装器）/ 多尺寸 PNG | 窗口、任务栏、开始菜单与安装器统一 |

**构建注意事项**

- 首次 `tauri build` 会检查 NSIS 工具缓存 `%LOCALAPPDATA%\tauri\NSIS-3.13`。Tauri CLI 2.13.1 需要 NSIS 3.13（含 `makensis.exe`、`NSIS.exe`）与 `nsis_tauri_utils` 0.6.1 插件；网络受限时 Tauri 会自动尝试从 GitHub 下载，失败时可手动准备：
  - 解压 `nsis-3.13.zip` 的 `nsis-3.13/` 内容到 `%LOCALAPPDATA%\tauri\NSIS-3.13\`（保证 `NSIS.exe` SHA-1 为 `6D45D4E8CCF18FE1FDAC9164058F356102A2ECF2`）
  - 解压 `nsis_tauri_utils.zip` 的 `Plugins/` 到同一目录（`Plugins\x86-unicode\nsis_tauri_utils.dll` 等）
- 需要 Rust ≥ 1.96（MSVC 工具链）、Visual Studio Build Tools 2022（C++ 工作负载）、Node 22+、WebView2 Runtime（Win11 自带）。
- 未配置代码签名证书，安装包未签名；Windows SmartScreen 可能提示「未知发布者」，选择「更多信息 → 仍要运行」即可。

**安装与卸载**

- 双击安装包按向导完成安装；安装器会结束正在运行的旧实例、创建开始菜单与桌面快捷方式，可选安装完成后立即启动。
- 覆盖安装新版本会沿用同一 `identifier`（`local.tdlnext.desktop`）进行升级。
- 卸载在「设置 → 应用 → 已安装的应用」或安装目录的 `uninstall.exe` 中进行；卸载器默认保留用户数据。

**静默安装 / 卸载（脚本化）**

```powershell
# 静默安装到默认目录（当前用户）
& "TDL Next_1.3.0_x64-setup.exe" /S
# 静默卸载
& "$env:LOCALAPPDATA\TDL Next\uninstall.exe" /S
```

**数据位置**

| 路径 | 内容 |
|---|---|
| `%USERPROFILE%\.tdl-next\`（可用 `TDLN_DATA_DIR` 覆盖） | `tdln.sqlite`（队列/历史/分页进度）、密钥库、代理与调优配置 `desktop.json`、备份任务记录 `backups.json` |
| `%USERPROFILE%\Downloads\TDL Next Export\`（可用 `TDLN_EXPORT_DIR` 或界面覆盖） | 备份导出默认根目录，每次导出生成 `<会话名>_<时间戳>/` |
| `%LOCALAPPDATA%\local.tdlnext.desktop\EBWebView\` | WebView2 配置、缓存与界面 localStorage（含新手引导已读标记） |
| 默认下载目录 | `%USERPROFILE%\Downloads\TDL Next`（可用 `TDLN_DOWNLOAD_DIR` 覆盖） |

## 首次启动引导（M4）

首次打开应用时显示 3 步引导浮层（标记存于 `localStorage["tdl.next.onboarding.v1"]`）：

1. **欢迎** — 四项核心能力总览：断点续传下载、实时传输队列、会话与媒体浏览、上传·转发·推流。
2. **登录与网络** — 三种登录方式（扫码 / 手机验证码 / 导入 Desktop `tdata`）、多账号命名空间说明，以及网络代理指引（`设置 → 网络代理` 或 `TDLN_PROXY`）。
3. **开始使用** — 三步上手清单；未登录时提供「去登录 Telegram」直接打开登录向导，已登录时显示「开始使用」，另有「设置代理」入口。

引导可随时用右上角关闭、`Esc` 或「跳过引导」结束；「设置」页底部提供「重新打开引导」。

## v1.0.1 修复：64 位 peer 精度

- **现象**：会话页选择频道 / 超级群 / 私聊时提示「读取会话媒体失败: not found: rpc error 400: CHANNEL_INVALID caused by messages.getHistory」（私聊为同类 `USER_INVALID`），基础群（`Chat`）不受影响。
- **原因**：`PeerRefData.access_hash` 是 64 位整数（真实 Telegram 值几乎都大于 `2^53`）；经 Tauri IPC 的 JSON 以 JavaScript `Number` 过前端时低位被舍入，回传后 `InputPeerChannel/User` 的哈希不匹配，Telegram 返回 400。
- **修复**：GUI 层新增 `PeerRefDto`，`id` 与 `access_hash` 一律序列化为十进制字符串（反序列化兼容字符串与数字）；`DialogDto.peer`、`list_media`、`download_chat_media` 改用该 DTO；前端 `PeerRef` 类型同步为 `string` / `string | null` 并原样透传，不做 `Number()` 转换。
- **回归**：`m3_flow` 新增 `access_hash = 7_456_812_345_678_901_234` 的频道种子，断言 IPC JSON 中 `id`/`access_hash` 为字符串、JSON 往返值不变、该频道媒体页可正常读取。

## v1.0.2 新增：缩略图、传输调优与链接提示

- **媒体缩略图**：`MediaSummary` 新增 `thumbnail: Option<FileLocation>`（照片取 320px `m`，实际按 `m > x > s > y > w` 选文档/视频缩略图），`list_media` 的 `MediaItemDto` 增加 `hasThumbnail`；新增引擎函数 `fetch_thumbnail_bytes`（走共享媒体通道、单块 256 KiB、上限 2 MiB），Tauri 命令 `get_media_thumbnail(peer, messageId)` 校验图片魔数后返回 `data:image/{jpeg,png,webp};base64,...` 并做内存缓存（含失败负缓存）。前端媒体卡片用 `MediaThumb` 懒加载（IntersectionObserver + 并发 3 队列），视频显示播放角标，失败回退到渐变图标。
- **传输调优**：设置页新增「传输调优」卡，可编辑 `threads`（每任务分块并发）、`limit`（同时任务数）、`pool`（每 DC 连接池）与「自适应限速（AIMD）」开关（默认开，关闭后固定并发）；保存到 `<data_dir>/desktop.json` 的 `tuning` 字段并重建引擎（失败自动回滚），下次启动自动应用。新增命令 `get_transfer_settings` / `set_transfer_settings`。传输页显示 `worker 活跃/目标` 与限速冷却倒计时。
- **裸频道链接提示**：在「新建下载」/预览中输入 `https://t.me/<用户名>`、`https://t.me/c/<id>`、`t.me/s/<用户名>` 或邀请链接时，后端直接给出中文提示（附正确格式示例），不再透出原始 `unrecognized Telegram message path` 报错。
- **缓存隔离**：切换命名空间时清空媒体与缩略图缓存，避免跨账号串数据；同命名空间重建引擎（代理/调优）保留缓存。

## 里程碑

| 阶段 | 内容 | 状态 |
|---|---|---|
| M0 | 工具链、仓库骨架、空窗口可启动 | 已完成（tag `gui-m0`） |
| M1 | 引擎内嵌、登录向导、账号与会话列表 | 已完成（tag `gui-m1`） |
| M2 | 下载闭环：新建下载 → 队列 → 实时进度 → 暂停/取消/续传 → 吞吐曲线；网络代理设置 | 已完成（tag `gui-m2`） |
| M3 | 聊天媒体浏览与下载、上传、转发/克隆、本地推流播放 | 已完成（tag `gui-m3`） |
| M4 | 版本 1.0.0、NSIS 安装包配置、首次启动引导、文档与发布说明 | 已完成（tag `gui-m4`） |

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

## M2 第二段：传输队列、历史、吞吐曲线与网络代理

| 命令 | 说明 |
|---|---|
| `list_transfers` | 读取当前命名空间的未完成任务（`storage.list_unfinished_tasks`，含位图完成字节）与最近 200 条历史（`storage.query_history`） |
| `pause_transfer(task_id)` / `cancel_transfer(task_id)` | 调 `EngineHandle::pause_task` / `cancel_task`；暂停保留 `.part` 断点 |
| `resume_transfer(task_id)` | 仅下载任务：用 `get_task` 恢复出 `KernelDownloadRequest`，后台 `resume_download`；失败通过 `transfer://notice` 提示；上传/转发不保存目标会话，需重跑原命令 |
| `get_network_settings` | 返回代理模式（auto/direct/manual）、生效代理描述、`TDLN_PROXY` 解析值、数据目录与并发参数（只读） |
| `set_network_proxy(input)` | `""` 跟随 `TDLN_PROXY`、`direct` 直连、否则代理 URL。保存到 `<data_dir>/desktop.json` 后用 `open_for_namespace` 以新代理重建引擎并重启事件桥；失败自动回滚设置与连接 |

- 状态/类型字段（`state/kind/finalState`）与引擎事件保持同一套首字母大写命名（如 `Running` / `Download` / `Completed`）。
- 前端「传输」页：四格统计（活动/当前速度/本轮峰值/历史数）、吞吐曲线（250ms 采样、60 秒窗口、`svg` 渐变面积图）、队列行（进度条、状态/类型药丸、worker、错误、暂停/恢复/取消）、历史表。页面常驻挂载，切页不丢采样与监听。
- 前端「设置」页：代理模式三选一 + 地址输入 + 保存并重连（展示当前生效代理与校验错误）；运行信息只读网格；新手引导入口。

## M3：聊天媒体、上传、转发与本地推流

| 命令 | 说明 |
|---|---|
| `list_dialogs` | `EngineHandle::list_dialogs` → 带 `peer`（id/kind/access_hash）与频道/群/论坛标记的会话列表 |
| `list_media(peer, before)` | `get_history` 读 50 条一页，仅返回媒体消息并缓存 `MessageSummary`（供下载重建 `MediaDescriptor`）；返回 `scanned/nextBefore/hasMore` |
| `download_chat_media(peer, message_id, dir?)` | 从缓存取消息 → `MediaDescriptor::try_from` → 后台 `KernelDownloadRequest` + `run_download`；文件名清洗；失败走 `transfer://notice` |
| `start_upload(req)` / `get_upload_job` | 后台 `submit_upload`（路径/目录、chat/topic/caption、photo/group/remove/restart、扩展名过滤）；完成写作业表并广播 `upload://finished` |
| `start_forward(req)` / `get_forward_job` | 后台 `submit_forward`（direct/clone、edit、silent/single/desc/drop_author/drop_captions、dry_run 预览）；完成广播 `forward://finished` |
| `start_serve(req)` / `stop_serve` / `get_serve_info` | `prepare_serve_session` + `tdl-serve::start_serve_session`（仅 127.0.0.1，Bearer Token，动态端口）；返回地址/令牌/白名单媒体 URL；切换账号、退出登录、改代理时自动停止 |

前端：「会话与媒体」页改为左右分栏（会话搜索/类型筛选 + 媒体卡片网格，含图片/视频/音频/文件图标、大小、消息 ID、时间、MIME、说明，一键下载到默认目录、加载更早消息）；新增「发送」页（上传文件 / 转发消息两 Tab，含结果与预览表格）；「下载」页顶部新增「本地推流播放」面板（地址/令牌/媒体 URL/`mpv --http-header-fields` 命令一键复制，运行状态与停止）。

## v1.1.0：单会话全量备份导出（HTML + JSON，可断点续传）

设计目标：导出内容尽量接近 Telegram Desktop 的「导出聊天记录」——不只是媒体文件清单，而是包含文本、格式实体、回复、转发来源、发送者目录、服务消息、扩展媒体元数据与可选原文件下载。**一期只支持单会话**；后端选项与任务结构已按可扩展方式设计，后续批量/全账号自动化可在其上叠加（不改变 JSON/HTML 产物格式）。

**协议与引擎**

| 层 | 内容 |
|---|---|
| `tdl-protocol` | `ChatBackend::get_backup_page(peer, query)`（默认后端不支持，`GrammersBackend` 实现）；`backup.rs` 新增 `BackupPage / BackupMessage / BackupSender / BackupMedia / BackupForward / BackupPoll*`。提取发送者目录（用户/机器人/群组/超级群/频道）、服务消息（`MessageAction` 常见类型映射为中文描述）、转发头、格式实体、回复/相册字段、网页预览/位置/联系人/地点/投票/骰子等扩展媒体，以及 Photo/Document 的原始 `MediaSummary`（用于后续下载）。文档媒体按 `DocumentAttribute` 或 MIME 归类为 photo/video/round_video/gif/sticker/voice/audio/file。 |
| `tdl-engine` | `services/chat_backup.rs` + `chat_backup/render.rs`：`run_chat_backup(engine, ChatBackupOptions, cancel, progress)`。三阶段管线：**扫描**（每页 100 条，按起止 Unix 秒闭区间过滤；每页落盘后保存游标）→ **媒体下载**（按媒体索引逐文件调用 `run_download`，复用分块 `.part` 与位图续传）→ **渲染**（从日志重建去重排序后的消息，生成 `data/export.json`、`data/manifest.json`、`index.html`、`page_XXXX.html`、`assets/style.css`）。 |
| 断点续传 | 工作目录 `<输出目录>/.tdln-export/`：`state.json` 记录游标、范围、选项、发送者目录与计数；`messages.jsonl`、`media_index.jsonl`、`media_status.jsonl` 追加写入并在每页 `fsync`。重启/继续时：按消息 ID 去重续扫，按媒体状态跳过已完成文件，缺失或大小不符重新下载；已完成渲染后清理内部目录。证据性校验：同目录重跑时必须账号/会话/起止时间/格式/媒体开关一致，否则拒绝并提示更换目录。暂停/取消返回 `EngineError::Canceled` 并保留检查点。 |
| 产物结构 | `index.html`（封面、统计、分页入口、JSON 下载）、`page_XXXX.html`（每页 300 条，日期分隔、消息卡片、发送者/时间、转发、回复跳转、服务消息、安全转义的富文本实体、图片/视频/音频/文件/网页卡片/位置/联系人/投票/骰子渲染）、`assets/style.css`（离线样式，亮/暗随系统）、`data/export.json`（`schema: tdl-next.chat-backup`，64 位 ID 使用十进制字符串，媒体记录相对路径 `media/...`）、`data/manifest.json`、`media/{photos,videos,audio,stickers,files}/`。 |

**桌面端命令与界面**

| 命令 / 事件 | 说明 |
|---|---|
| `get_backup_defaults` | 默认根目录（`TDLN_EXPORT_DIR` 或 `Downloads\TDL Next Export`）、当前命名空间、是否已登录 |
| `start_backup_export(req)` | 参数：`peer`、`chatTitle/chatUsername/chatType`、`start/end`（Unix 秒，可空）、`exportHtml/exportJson`、`downloadMedia`、可选 `outputDir`。校验格式/时间范围，生成 `<根目录>/<会话名>_<UTC 时间戳>/` 唯一目录并写任务记录，后台运行 |
| `list_backup_jobs` / `pause_backup_job` / `resume_backup_job` / `remove_backup_job` / `open_backup_dir` | 任务记录持久化在 `<data_dir>/backups.json`；应用重启时把遗留 `running` 降级为 `paused` 以便续传；移除记录不删除导出文件；`open_backup_dir` 调用系统文件管理器 |
| `backup://progress` / `backup://finished` | 进度（阶段、消息数、媒体 done/total/failed/skipped、当前文件）与终态（completed/paused/failed，含 HTML/JSON 路径与失败媒体列表）事件 |
| 前端「备份」页 | 会话筛选下拉、起止时间（`datetime-local`，留空不限）、HTML/JSON 多选、媒体原文件开关（含体积/时间提示）、可选输出目录；任务卡片展示状态徽标、阶段进度条（扫描/渲染为流动条，媒体为完成比例）、消息与媒体统计、当前文件、失败媒体明细、打开目录/暂停/继续/移除。 |

**验证**

- 引擎离线测试：`cargo test -p tdl-engine --test integration chat_backup`（3 条：时间范围 + 媒体下载 + HTML 转义与链接 + 服务消息 + 发送者解析；扫描完成后取消→续传无重复且清理工作目录；JSON-only 且仅元数据模式）。
- 真实窗口（CDP）：见 v1.1.0 交付记录（备份页布局、任务运行/完成、导出目录与 HTML 页面渲染）。

## v1.2.0：备份导出提速 · 会话页独立滚动 · 可拖拽侧边栏 · 官方外观预设

**备份导出提速（`crates/tdl-engine/src/services/chat_backup.rs`）**

| 优化 | 做法 |
|---|---|
| 扫描并行 | 首页探测最新消息 ID 上限后，把剩余 ID 空间切成最多 6 个互不重叠区间（`[lo, hi)`，分页严格 `< offset_id`），6 个 worker 并发 `get_backup_page`（每页 100 条），协调器统一去重/计数/落盘；区间进度写入 `state.json.scan_ranges` 逐区间断点续传；旧 v1.1.0 单游标检查点在继续时自动升级为区间扫描；消息数 < 500 时保持单区间避免额外 RPC |
| 扫描写入 | 64KB `BufWriter` 追加 `messages.jsonl` / `media_index.jsonl`；每 8 页或约 0.8s 才 `flush + sync_data + 保存 state.json`（原来每页 3 次 fsync）；崩溃时游标落后于日志，恢复依靠消息/媒体 ID 去重补齐 |
| 媒体并发 | 4 个 worker 并发下载媒体文件；下载请求新增 `exempt_task_limit`，只占用 Telegram `appConfig` 的小/大文件队列名额（默认小文件 5、大文件 2），不占用设置页的「同时传输任务（limit）」全局名额，也不挤占用户的普通下载；每个文件用 `namespace + 输出目录 + 消息 ID` 派生的确定性 `TransferId`，暂停/继续可复用 `.part` 续传；`media_status.jsonl` 每 16 条批量 flush |
| 进度节流 | 扫描/媒体阶段进度事件约 120ms 最多推送一次，减少大批量小文件时的 IPC 压力 |

**前端体验**

- 会话页右栏独立滚动：`.page.chats-page` 撑满内容区，`.chats-layout` 弹性填充；媒体网格与「加载更早」放进 `.media-scroll` 独立纵向滚动容器（标题/刷新固定），外层 `.content` 不再整页滚动；≤980px 恢复上下堆叠。会话页最大宽度放宽到 1480px，媒体卡片最小宽度 230→200px，缩小侧边栏后右栏可由 2 列变 3 列。
- 可拖拽侧边栏：侧栏与主区之间新增 `.sidebar-resizer` 把手，pointer 拖动调整 152–340px，双击复位 216px，聚焦后可用方向键微调；宽度保存到 `localStorage["tdln.sidebarWidth"]`；≤900px 自动折叠为 64px 图标栏。
- 官方外观预设：设置页新增「外观」面板，提供 8 套预设（4 深 4 浅 × 主题色）：极光夜航、晨雾白昼、深海夜潜、海盐晴空、暮光紫霞、樱花奶霜、熔岩暗夜、林间晨露；可单独切换深色/浅色/跟随系统与 8 种强调色。`src/lib/appearance.ts` 管理状态（`localStorage["tdln.appearance.v1"]`）并写入 `<html data-theme data-accent>`，CSS 变量 `--brand-blue / --brand-orange / --brand-gradient / --info-surface` 驱动全局渐变高亮，硬编码品牌色已改为变量/`color-mix`。

**验证**

- 引擎离线测试：`cargo test -p tdl-engine --test integration chat_backup` 4 条通过（新增 620 条消息 + 起始时间截断的并行区间扫描完整性与无重复测试）；`pool::tests::queue_only_slot_ignores_global_task_limit` 通过；桌面 `cargo test --test m4_backup_flow` 通过。
- 前端预览验证（构建产物 + mock Tauri IPC + 无头 Edge CDP）：会话页外层滚动溢出 0、右栏 `.media-scroll` 独立滚动（scrollTop 0→520，外层保持 0）；侧边栏拖拽 152–302px，窄侧边栏时媒体网格 2→3 列；8 个预设与 8 个强调色切换正常（深色/浅色/紫/橙/青主题截图核对）。

## v1.2.1：备份命名清理 · 大文件超时重试 · 传输记录分组分页

**备份目录命名（`apps/desktop/src-tauri/src/state.rs`）**

- `start_backup_export` 不再用旧 `sanitize_component`（只处理 `/ \` 和控制字符）拼备份目录，新增 `sanitize_backup_title`：`<>:"/\|?*`、控制字符与空白统一替换/折叠为单个空格，去掉首尾空格与点，空名回退「未命名会话」，会话名部分截断到 80 字符；后缀 `_<YYYYMMDD-HHMMSS>` 与重名 `_2`、`_3` 规则不变。示例：`A/B:C*D?"E<F>G|H` → `A B C D E F G H_20261223-123456`。
- 只影响新任务；运行/暂停中的任务继续使用记录的 `outputDir`，不重命名进行中的目录。下载页普通文件名仍走原 `sanitize_component`。

**大文件超时重试（`tdl-protocol` / `tdl-engine`）**

- 根因（现场只读排查）：2.34 GiB 的 `代理软件合集.zip` 备份下载在约 795 秒后失败，错误为 `rpc error -503: Timeout caused by upload.getFile`；同一错误也出现在历史 epub 下载。原实现把 `-503` 归类为 `ProtocolViolation`，分块请求一次超时即失败任务。
- `ProtocolError::from_rpc_error` 现在将 code `503` / `-503` 且消息含 `Timeout caused by upload.getFile` 的错误映射为 `TransientDisconnect`，由 `fetch_chunk_resilient` 按现有 `max_chunk_retries`（默认 5）与 50ms 起指数退避重试分块；其它 `-503` 消息仍保持 `ProtocolViolation`。
- 备份媒体 worker 对 `err.is_retryable()` 的失败再做最多 2 次文件级重试（间隔 2s、4s，可被取消打断），之后才记为 `failed`；失败任务进入传输页「失败」分组，可手动重试。

**传输队列与历史（`tdl-storage` / `tdl-engine` / 桌面端）**

- 存储层：`queries.rs` 增加 `query_transfer_history_page(namespace, final_state, limit, offset)` 与 `query_transfer_history_counts(namespace)`；`StorageHandle` 增加 `query_history_page` / `query_history_counts`，历史不再只取最近 200 条。
- 桌面命令：新增 `list_transfer_records(req: { category, page, pageSize })`，返回 `namespace/category/page/pageSize/total/counts/tasks/history`；`counts = { active, paused, failed, completed, canceled }`。`active` 汇总排队/解析/运行/限速等待/已暂停未完成任务（按 Running→WaitingRateLimit→Resolving→Queued→Paused 排序），`failed` 为 `state=failed` 任务（按更新时间倒序），`completed`/`canceled` 从历史表按 `completed_at_ms DESC, id DESC` 分页；每页大小限制 10–100。旧 `list_transfers` 保留兼容。
- 前端「传输」页：吞吐曲线与统计卡保留；原「队列 + 历史」两个区块合并为「传输记录」面板，顶部 4 个状态页签（进行中 / 失败 / 已完成 / 已取消，带数量；失败非零时红色高亮），支持每页 30 / 50 / 100 条与首页 / 上一页 / 页码 / 下一页 / 末页翻页，以及跳页时自动校正越界页。失败分组对每个下载任务显示失败原因并突出「重试下载」/「取消」按钮；进行中分组支持暂停 / 恢复 / 取消；已完成与已取消按历史表格分页展示。实时 `engine://event` 继续合并进当前页运行任务并节流刷新页签计数与列表。

**验证**

- 新增测试：`backup_title_tests`（非法字符→空格、空格折叠与首尾点/空格裁剪、空名回退、80 字符截断与截断后不留尾随空格）4 条通过；`m4_backup_flow` 使用带非法字符的标题验证目录名已清理且导出完成；`m2_queue_proxy` 验证 `list_transfer_records` 的已完成分页与进行中/失败空分组；`tdl-protocol` 新增 `upload_getfile_timeout_503_is_transient`；`tdl-engine` 新增 `chat_backup_retries_upload_getfile_timeout`（Mock 注入首次 `-503 Timeout`，验证自动重试后媒体完整落盘）。`cargo test -p tdl-engine --test integration chat_backup` 5 条通过。
- 前端构建（`npm run build`）通过；预览页（构建产物 + mock IPC + 无头 Edge CDP）核对：4 个分组页签数量 3/3/3200/12、失败分组 3 条均显示失败原因与重试按钮、已完成每页 30 → 50、第 2 页与末页（第 64/64 页）翻页正常、分页条无横向溢出。

## v1.3.0：下载并发可调 · 失败任务一键排队重试

**目标**：把此前限制下载速度的内部上限全部改为可调项，让单账号在代理/宽带允许时跑满线路（几十 MB/s 量级），并让失败任务可一键重新排队。

**引擎与协议**

- `EngineConfig` 新增 `obey_app_config_queue`（默认 `true` 保持 CLI 行为；桌面端按设置传入）。关闭时 `DcPoolCoordinator::acquire_task_slot` 跳过 `appConfig` 的 small/large 动态门限（`TaskSlotPermit._queue` 改为 `Option`），`acquire_queue_slot_only` 直接放行，`queue_limits()` 返回无界；全局 `limit` 与 `FLOOD_WAIT` / `FLOOD_PREMIUM_WAIT` 冷却、分块重试、503 超时重试保持不变。开启时恢复旧行为。新增 `app_config_hints()` / `EngineHandle::app_config_hint_limits()` 供界面显示 Telegram 当前建议值（默认 5 / 2）。
- `ChatBackupOptions` 新增 `media_workers: usize`（1–64，`media_worker_count` 夹取且不超过媒体总数），取代硬编码 `MEDIA_WORKERS = 4`；桌面端从设置计算并传入，暂停/继续沿用当前并发。备份媒体仍不占用普通下载 `limit` 名额。
- **分块大小保持 512 KiB**：调查后确认上游 `grammers-mtproto 0.12.0` 的 `Message::MAX_BODY_SIZE = 1_044_368`，1 MiB `upload.getFile` 响应（1,048,604 字节）会超出其解帧上限（仓库测试 `one_mib_file_part_overflows_the_mtproto_frame_and_512_kib_fits`）。在不 fork 协议库的前提下不启用 1 MiB 分块，速度提升完全依靠并发。

**桌面端设置（`apps/desktop/src-tauri/src/state.rs` / `SettingsPage.tsx`）**

- `GuiTuning` 增加 `backup_workers: Option<usize>`（`None` = 跟随主设置）、`pool_auto: Option<bool>`、`obey_app_config_queue: Option<bool>`、`schema_version`。首次启动 v1.3.0（含旧 `desktop.json` 缺少 `schema_version` 或 `< 2`）自动写入「高速」预设：`limit=10, threads=16, pool_auto=true(40), backup_workers=None(跟随), adaptive=false, obey=false`。
- 连接池自动值：`min(64, max(16, ceil((limit + backup_workers) × threads ÷ 8)))`；手动时 1–64。`TransferSettingsUpdate` 统一承载 `threads/limit/poolSize/adaptive/backupWorkers/backupFollowsMain/poolAuto/obeyAppConfigQueue`；`TransferSettingsDto` 增加实际 `backupWorkers/backupFollowsMain/poolAuto/obeyAppConfigQueue/appConfigHintSmall/appConfigHintLarge`，默认值字段对齐高速预设（16 / 10 / 40）。
- 设置页「传输调优」改为「下载并发」：三档预设（均衡 4/8/自动/AIMD 开；高速 10/16/自动/AIMD 关；极限 20/16/自动/AIMD 关；默认不遵守队列建议）、同时下载个数快捷值 2/4/8/10/15/20、备份并发跟随开关、threads、自动/手动连接池、AIMD 开关、遵守 Telegram 队列建议开关及当前建议值显示；点击预设立即保存并重建连接，手动修改走「保存并重建连接」。
- 备份任务启动/继续时按当前设置把有效备份并发写入 `ChatBackupOptions.media_workers`。

**失败任务一键恢复（`retry_failed_transfers`）**

- 桌面命令 `retry_failed_transfers`：列出当前命名空间所有 `Failed` 任务；下载任务通过 `update_task_state_if(Failed → Queued)` 原子转入队列并返回计数，上传/转发或缺少媒体/目标路径的任务跳过并计入 `skipped`。随后后台 dispatcher 以「同时下载个数」为窗口从队列逐个启动 `EngineHandle::resume_download`，其余任务在「进行中」以排队状态显示；启动前检查任务仍为 `Queued`，用户暂停/取消的任务会被跳过；任务调用失败时若仍为 `Queued` 则回落为 `Paused`，引擎被重建时剩余排队任务也回落 `Paused`。
- 应用启动时 `try_open` 会把命名空间内残留的 `Queued` 任务（如批量重试期间退出应用）重置为 `Paused`，可在传输页手动继续，避免卡在排队状态。
- 前端「传输 → 失败」提示条新增「全部重试并排队」按钮；成功后提示加入数量与被跳过的非下载任务数量，并自动切到「进行中」页。

**文档与验证**

- 新增 `docs/assets/gui/desktop-settings-concurrency.png`、`desktop-transfers-failed.png`；中英文 README 新增「下载速度与并发（v1.3.0）」章节与预设表，并更新备份媒体并行、传输页与已知限制说明。
- 测试：`pool::tests::user_limit_overrides_app_config_queue_caps_when_obey_disabled`（15 个大文件并发名额、第 16 个等待、备份 queue-only 不占全局名额）、`state::tuning_tests`（自动池公式、默认高速预设、范围校验）、`chat_backup::tests::backup_media_worker_count_is_bounded`；扩展 `m2_queue_proxy`：注入一次 `upload.getFile` RPC 错误使下载失败，调用 `retry_failed_transfers` 后任务排队并自动重试完成、文件内容一致、无失败时返回 0。既有 `m1_flow` / `m2_download_flow` / `m3_flow` / `m4_backup_flow` 与引擎备份集成测试全部通过。
- 前端预览验证（构建产物 + mock Tauri IPC + 无头 Edge CDP）：默认「高速」选中且 10/16/40；快捷 15 → 自动池 60，保存提示；点击「均衡」→ 4/8/16、AIMD 开；失败页 3 条（2 下载 + 1 上传）点击「全部重试并排队」→ 进行中页出现 2 条排队任务并提示跳过 1 条。

## 测试

```bash
cd apps/desktop/src-tauri
cargo test --test m1_flow           # 离线 E2E：验证码登录→账号列表→会话→登出
cargo test --test m2_download_flow  # 离线 E2E：预览（过滤归一化/排除/互斥）→ 启动下载落盘校验 → skip_same 二次运行
cargo test --test m2_queue_proxy    # 离线 E2E：完成后历史入库/队列清空、任务 ID 校验、代理校验/持久化/重建引擎/恢复解析
cargo test --test m3_flow           # 离线 E2E：会话/媒体分页→聊天下载字节校验→上传→转发 dry-run+实发→推流起停
```

```bash
cd ..\.. && cargo test -p tdl-engine --test integration chat_backup   # 备份导出：范围过滤、媒体下载、HTML 转义、取消→续传、JSON-only/仅元数据
```

测试通过 `TDLN_DATA_DIR`、`TDLN_MTPROTO_ENDPOINT`、`TDLN_TEST_DC_PUBKEY` 指向仓库自带的 `MockTelegramCluster`，不访问真实网络。

## 已知限制与说明

- **恢复续传范围**：界面的暂停/恢复/取消只支持下载任务；上传、转发/克隆的断点续传依赖引擎按原命令重跑（与上游 TUI 一致）。
- **并发参数**：设置页的「传输调优」可修改 `threads/limit/pool` 与自适应开关并持久化；初始值仍可由 `TDLN_*` 环境变量提供。
- **代理优先级**：`desktop.json` 中保存的「手动代理 / 直连」优先于启动环境变量；切回「跟随环境」后读取 `TDLN_PROXY`。
- **真实账号验证**：离线 E2E 覆盖了登录、会话、下载、队列、上传、转发、推流的数据链路；真实 Telegram 账号的扫码登录与限速（FloodWait / FloodPremiumWait）仍取决于本机网络与账号状态。
- **备份导出**：一期仅支持单会话（批量/全账号导出留作后续自动化钩子）；导出完成后媒体失败项不会自动重试（失败列表保留在任务记录中）；HTML 的日期分隔按 UTC 分组，消息时间会按本机时区显示；被删除的消息、编辑历史、端到端加密私聊内容官方 API 不提供，任何第三方工具都无法导出。
- **许可**：AGPL-3.0-only，与上游一致；对外分发衍生作品须开源。

## 约束

- 许可证 AGPL-3.0-only，与上游一致；对外分发衍生作品须开源。
- 上游 crate 保持最小侵入改动，桌面端逻辑放在 `apps/desktop/src-tauri` 与 `apps/desktop/src`。
