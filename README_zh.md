<div align="center">
  <img src="docs/assets/img/logo.png" width="120" alt="tdl-next logo">
  <h1>tdl-NEXT爱你</h1>
  <p><b>Telegram 媒体传输与备份工具箱：CLI、全屏 TUI 与 Tauri 桌面端共用同一个 Rust 无头引擎。</b><br>
  基于 <a href="https://github.com/iyear/tdl">iyear/tdl</a> 的思路用 Rust 重写：<code>tdln</code> 命令行、全屏终端界面，以及可安装的 Windows 桌面客户端 <b>TDL Next</b>。</p>
  <p>本项目 <b>tdl-NEXT爱你</b>（仓库名 <code>tdl-next-aini</code>）是 <a href="https://github.com/beautifulrem/tdl-next">beautifulrem/tdl-next</a> 的桌面端衍生项目，沿用上游 <b>AGPL-3.0-only</b> 许可证。</p>
  <p>
    <img src="https://img.shields.io/badge/desktop-v1.3.0-blue?style=flat-square" alt="桌面端版本：v1.3.0">
    <img src="https://img.shields.io/badge/rust-1.96%2B-orange?style=flat-square" alt="Rust 1.96+">
    <img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square" alt="Tauri 2">
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-green?style=flat-square" alt="许可证：AGPL-3.0-only"></a>
  </p>
  <p>
    <a href="README.md">English</a> · <b>简体中文</b> · <a href="docs/gui/README.md">桌面端文档</a> · <a href="docs/zh/README.md">文档</a> · <a href="CHANGELOG.md">更新日志</a> · <a href="https://linux.do">LINUX DO</a>
  </p>
  <a href="docs/assets/gui/desktop-chats-dark.png"><img src="docs/assets/gui/desktop-chats-dark.png" width="100%" alt="TDL Next 桌面端「会话与媒体」页（深色主题）"></a>
  <p><sub>TDL Next 桌面端 v1.3.0「会话与媒体」页（离线演示数据）：左侧会话列表，右侧媒体网格独立滚动。</sub></p>
</div>

> **鸣谢上游**：感谢 [beautifulrem/tdl-next](https://github.com/beautifulrem/tdl-next) 项目、作者 [beautifulrem](https://github.com/beautifulrem)、原始 [iyear/tdl](https://github.com/iyear/tdl) 作者 [iyear](https://github.com/iyear)，以及核心贡献者 [XMLHexagram](https://github.com/XMLHexagram)、[lenny-ts](https://github.com/lenny-ts)、[ernado](https://github.com/ernado)、[EzekialSA](https://github.com/EzekialSA)、[cloverzrg](https://github.com/cloverzrg) 等。详见文末「[致谢与许可](#致谢与许可)」与 [NOTICE](NOTICE)。

## 三种入口，一个引擎

| 入口 | 启动方式 | 适合 |
|---|---|---|
| **桌面端 TDL Next**（Tauri 2） | Windows 安装包，或 `cd apps/desktop && npm run tauri dev` | 不想记命令：登录账号、浏览会话媒体、下载与上传/转发、实时队列、备份导出、代理调优、外观预设 |
| **命令行 `tdln`** | 安装脚本 / npm / Cargo / Docker | 脚本自动化、定时任务、`--json` / `--jsonl` 输出与固定退出码 |
| **全屏 TUI `tdln tui`** | `tdln tui` | 不离开终端：盯传输、翻聊天媒体、切换账号、看吞吐曲线 |

三者共用同一个 Rust 无头核心 `tdl-engine`，任务、分块进度、账号命名空间、代理与调优配置完全一致。`tdln` 与 Go 版 `tdl` 并存安装，不共用 `~/.tdl`、`TDL_*` 变量或补全文件。

## 核心特性

- **多数据中心并行传输**：每个数据中心有独立媒体连接池；支持多线程分块下载、连接池大小与并发数调优，自适应限速（AIMD）在遇到限流或抖动时退让、恢复后逐步加回。
- **崩溃安全的断点续传**：分块进度保存在 SQLite WAL 与 `.part` 位图中，进程被杀或任务暂停后只补拉未完成分块。
- **一个引擎，三种前端**：桌面端 `apps/desktop/` 在进程内直接嵌入 `tdl-engine`，不额外启动服务或子进程。
- **边下边播**：`tdln dl --serve` 或桌面端「本地推流播放」在 `127.0.0.1` 上提供带令牌校验、支持 Range 拖动的媒体服务，`mpv` / VLC 可直接打开。
- **全量备份导出**：单会话导出为可离线阅读的 HTML 页面与结构化 JSON，包含文本、富文本实体、回复、转发、发送者目录、服务消息与扩展媒体；可选下载媒体原文件，支持时间范围与断点续传。
- **过滤与安全命名**：按扩展名、MIME 前缀、字节大小筛选；文件名模板不会越出目标目录。
- **密钥不进数据库**：会话密钥保存在系统钥匙串或 `Argon2id` + `ChaCha20-Poly1305` 加密保险库中，不写入 SQLite；桌面端跨 IPC 用十进制字符串传递 64 位 peer ID / access hash，避免 JavaScript 精度丢失。

## 桌面端 TDL Next（v1.3.0）

位于 `apps/desktop/`：**Tauri 2 + React 19 + TypeScript + Vite**，Rust 后端嵌入 `tdl-engine`。提供 Windows 10/11 x64 安装包（NSIS，按当前用户安装，无需管理员权限）。界面语言为简体中文。

### 功能一览

| 页面 | 能力 |
|---|---|
| **账号** | 二维码登录、手机验证码 + 两步验证密码、导入 Telegram Desktop `tdata`；多账号命名空间切换、退出当前账号、登录状态与警告 |
| **会话与媒体** | 会话搜索与类型筛选（全部 / 私聊 / 群组 / 频道 / 论坛）；分页读取最近消息中的图片、视频、音频与文件；懒加载缩略图（图片 / 视频封面，失败回退图标）；卡片显示大小、消息 ID、时间、MIME 与说明；一键下载到默认目录；右侧媒体区独立滚动 |
| **下载** | 链接或导出文件作为来源；预览计划（目标路径 / 大小 / 跳过统计）；扩展名、MIME、大小过滤；模板、断点续传、跳过同名、降序、takeout、相册分组、重写扩展名、重启、覆盖等选项；顶部「本地推流播放」面板（地址、令牌、媒体 URL、`mpv --http-header-fields` 命令一键复制） |
| **传输** | 活动任务与全部历史按「进行中 / 失败 / 已完成 / 已取消」分组；**失败任务单独成页**并显示失败原因，可「重试下载」续传或取消，也可**一键「全部重试并排队」**把所有失败下载按同时下载个数排入进行中队列；每页 30 / 50 / 100 条可选、首页 / 上一页 / 页码 / 下一页 / 末页翻页；实时进度、worker、限速冷却倒计时；暂停 / 恢复 / 取消；吞吐量曲线（250 ms 采样，60 秒窗口，渐变面积图）；四格统计 |
| **发送** | 上传本地文件（目录/文件、目标会话/话题、说明文字、相册分组、`--photo`、完成后删除等）；转发 / 克隆消息（编辑文字、静默、单条、降序、去作者、去说明、dry-run 预览） |
| **备份** | 单会话全量导出 HTML + 结构化 JSON；可选时间范围、媒体原文件开关、输出目录；任务卡片显示阶段进度、消息/媒体统计、当前文件、失败明细，支持暂停 / 继续 / 移除 / 打开目录 |
| **设置** | 官方外观预设（深浅 + 主题色）、网络代理（跟随环境 / 直连 / 手动）、**下载并发**（同时下载个数、备份并发、单文件分块并发、自动/手动连接池、AIMD、遵守 Telegram 队列建议、均衡/高速/极限预设）、运行信息、重新打开新手引导 |

**界面细节**

- 会话页右栏独立纵向滚动：标题与「刷新媒体」固定，媒体网格与「加载更早」在自己的滚动容器内；页面外层不再整页滚动（窄屏 ≤ 980px 自动上下堆叠）。
- 侧边栏可拖拽调宽（152–340px）：双击复位到 216px，聚焦后方向键微调，宽度保存在本机；窄窗口（≤ 900px）自动折叠为 64px 图标栏。
- 会话页最大宽度 1480px、媒体卡片最小宽度 200px，缩窄侧边栏后右栏可由 2 列变为 3 列。
- 首次启动显示 3 步新手引导（功能总览、登录与代理、上手清单），可跳过，并可在「设置 → 新手引导」重新打开。
- 桌面端页面常驻挂载：切换页面不会中断传输监听、吞吐采样或正在填写的表单。

### 外观与预设

设置页「外观」面板提供 **8 套官方预设**（4 深 4 浅 × 主题色）：

| 预设 | 模式 | 主题色 |
|---|---|---|
| 极光夜航 | 深色 | 极光蓝橙 |
| 晨雾白昼 | 浅色 | 极光蓝橙 |
| 深海夜潜 | 深色 | 深海青蓝 |
| 海盐晴空 | 浅色 | 深海青蓝 |
| 暮光紫霞 | 深色 | 暮光紫粉 |
| 樱花奶霜 | 浅色 | 樱粉莓红 |
| 熔岩暗夜 | 深色 | 熔岩橙红 |
| 林间晨露 | 浅色 | 森野绿青 |

也可以单独选择 **深色 / 浅色 / 跟随系统** 与 **8 种强调色**（极光蓝橙、深海青蓝、暮光紫粉、熔岩橙红、森野绿青、樱粉莓红、鎏金琥珀、石墨银灰）。外观切换立即生效，保存在本机 `localStorage["tdln.appearance.v1"]`；CSS 变量 `--brand-blue` / `--brand-orange` / `--brand-gradient` / `--info-surface` 驱动全局渐变、高亮与选中态。

<table>
  <tr>
    <td width="50%" align="center"><img src="docs/assets/gui/desktop-sidebar-narrow.png" alt="拖窄侧边栏后媒体网格从 2 列变为 3 列"><br><sub><b>可拖拽侧边栏</b>：152px 时右栏自动显示 3 列</sub></td>
    <td width="50%" align="center"><img src="docs/assets/gui/desktop-appearance-light.png" alt="外观预设面板与浅色主题"><br><sub><b>官方外观预设</b>：8 套深浅预设 + 独立模式与强调色</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><img src="docs/assets/gui/desktop-chats-light.png" alt="浅色主题下的会话与媒体页"><br><sub><b>浅色主题</b>：同一套布局，亮色令牌自动适配</sub></td>
    <td width="50%" align="center"><img src="docs/assets/gui/desktop-backups.png" alt="备份与导出页面"><br><sub><b>备份与导出</b>：时间范围、格式与媒体开关、任务进度</sub></td>
  </tr>
</table>

### 下载速度与并发（v1.3.0）

Telegram 的 `upload.getFile` 按 512 KiB 分块、请求-响应式传输，单连接吞吐受往返延迟限制：

```text
吞吐 ≈ 同时在途的分块数 × 512 KiB ÷ RTT
```

v1.3.0 把此前限制并发的几处内部上限一起去掉，并做成可调项：

| 限制 | v1.2.1 行为 | v1.3.0 行为 |
|---|---|---|
| 同时下载文件数 | 默认 2 | 「同时下载个数」1–64，默认高速预设 10，可快捷选 2 / 4 / 8 / 10 / 15 / 20 |
| Telegram 队列门限 | 强制按 `appConfig` 建议：小文件 5 / 大文件（>10 MiB）2，`limit` 再大也会被卡回 2 | 默认「用户设置优先」，不再受该建议限制；可勾选「遵守 Telegram 队列建议」恢复旧行为 |
| 备份媒体并发 | 固定 4 个 worker，且同样被 5 / 2 门限卡住 | 「备份同时下载媒体数」1–64，默认跟随主设置；不占普通下载名额 |
| 单文件分块并发 | 默认 4；AIMD 默认开（从 2 路起步、每 8 次成功 +1、延迟尖峰减半） | 1–64；高速/极限预设关闭 AIMD，固定按 `threads` 并发（仍遵守 FloodWait 等待） |
| 连接池 | 默认 8 | 自动 = `min(64, max(16, (同时下载 + 备份并发) × threads ÷ 8))`，也可手动 1–64 |

| 预设 | 同时下载 | 备份并发 | threads | pool | AIMD | 遵守队列建议 |
|---|---|---|---|---|---|---|
| 均衡 | 4 | 跟随 | 8 | 自动（16） | 开 | 关 |
| **高速（默认）** | **10** | 跟随 | **16** | 自动（40） | 关 | 关 |
| 极限 | 20 | 跟随 | 16 | 自动（64） | 关 | 关 |

- 新装或从旧版升级：首次启动 v1.3.0 会自动套用「高速」预设（旧 `desktop.json` 的并发字段迁移为上述值），之后可在「设置 → 下载并发」随时切换预设或逐项微调；保存后引擎重建连接，运行中的任务可能暂停，可在「传输」页恢复续传。
- 分块大小仍固定为 512 KiB：上游 `grammers-mtproto 0.12.0` 的解帧上限为 1,044,368 字节，1 MiB 响应会超出帧上限；在不 fork 协议库的前提下不启用 1 MiB，速度提升依靠并发。
- 上限与风险：并发越高越接近代理/宽带瓶颈，但更容易触发 `FLOOD_WAIT` 或非 Premium 的 `FLOOD_PREMIUM_WAIT`；冷却与重试逻辑仍然生效。建议先「高速」稳定后再试「极限」。3 GB/s 需要 24 Gbps 带宽，普通宽带/代理不现实；现实目标是跑满线路或节点（常见为几十 MB/s）。
- 「传输 → 失败」的「全部重试并排队」会把所有失败下载一次性转入进行中队列（按同时下载个数排队执行）；上传/转发等不可续传任务会跳过并提示。

<img src="docs/assets/gui/desktop-settings-concurrency.png" alt="下载并发设置面板：三档预设、同时下载个数、备份并发、threads 与自动连接池">

### 备份与导出

桌面端「备份」页把一个会话完整导出为离线可读的 HTML 与结构化 JSON（不是只列媒体文件）：

```text
<输出目录>/
├─ index.html                 封面、统计、分页入口、JSON 下载
├─ page_0001.html …           每页 300 条消息的离线阅读页
├─ assets/style.css           离线样式（明暗随系统）
├─ data/export.json           结构化导出（schema: tdl-next.chat-backup，64 位 ID 为字符串）
├─ data/manifest.json         导出清单与统计
└─ media/
   ├─ photos/  videos/  audio/  stickers/  files/
```

每次导出生成唯一目录 `<根目录>/<会话名>_<UTC 时间戳>/`。默认根目录为 `Downloads\TDL Next Export`，可用 `TDLN_EXPORT_DIR` 或界面中的「输出目录」覆盖。

| 能力 | 说明 |
|---|---|
| 导出内容 | 文本与富文本实体（粗体/斜体/链接/代码/剧透等）、回复锚点、转发来源、发送者目录（用户/机器人/群组/超级群/频道）、服务消息（中文动作描述）、相册分组、置顶/编辑/浏览/转发计数，以及图片/视频/音频/文件/网页预览/位置/联系人/地点/投票/骰子等媒体元数据 |
| 时间范围 | 界面用 `datetime-local` 选择，按本机时区换算为 Unix 秒闭区间（起止都包含）；任一端留空表示不限。HTML 的日期分隔符按 UTC 日期分组，消息时间在浏览器中按本机时区显示 |
| 媒体原文件 | 可选开关。开启后按分块下载到 `media/` 下对应目录，复用引擎 `.part` 与位图续传；关闭时只导出元数据与 HTML/JSON，产物很小 |
| 断点续传 | 工作目录 `<输出目录>/.tdln-export/` 保存 `state.json`、`messages.jsonl`、`media_index.jsonl`、`media_status.jsonl`。暂停、退出应用、重启电脑或取消后，点「继续」从检查点恢复；同目录重跑若账号/会话/起止时间/格式/媒体开关不一致会被拒绝并提示更换目录。v1.1.0 的单游标检查点在 v1.2.0 继续时会自动升级为多区间扫描 |
| 扫描并行 | 先取最新一页确定消息 ID 上限，把剩余 ID 空间切成最多 **6 个互不重叠区间**，6 个 worker 并发拉取每页 100 条；协调器统一去重、计数并落盘。消息数 < 500 时保持单区间 |
| 媒体并行 | 并发 worker 数由设置页「备份同时下载媒体数」决定（默认跟随「同时下载个数」，1–64，不再固定为 4）；每个文件使用「命名空间 + 输出目录 + 消息 ID」派生的固定任务 ID，暂停后可继续续传。备份媒体不占用普通下载名额；默认不再受 Telegram `appConfig` 队列建议限制（可在设置中开启「遵守 Telegram 队列建议」恢复旧行为） |
| 超时重试 | 引擎把 Telegram 文件请求超时（RPC `-503: Timeout caused by upload.getFile`）识别为可恢复错误，按退避自动重试分块；备份任务失败的文件也会自动重试 2 次（间隔 2s / 4s）。仍失败的文件进入「传输 → 失败」列表，可手动「重试下载」 |
| 目录命名 | 备份目录 `<会话名>_<UTC时间戳>` 的会话名会自动清理：Windows 禁用字符与控制字符替换为空格，连续空格合并、首尾空格和点去除，空名回退「未命名会话」，最长 80 字符，再拼接原有时间后缀与重名序号 |
| 批量写入 | `messages.jsonl` / `media_index.jsonl` 使用 64KB 缓冲追加；每 8 页或约 0.8 秒才刷盘 + `sync_data` + 写一次 `state.json`；`media_status.jsonl` 每 16 条批量落盘；进度事件约 120ms 最多推送一次 |

**使用时注意**

- 一次任务只导出一个会话；批量/全账号导出尚未提供界面（后端选项与任务结构已留扩展钩子）。
- 导出完成后，下载失败的媒体不会自动重试，失败列表保留在任务卡与导出统计中；可到「传输 → 失败」单个重试或点「全部重试并排队」，也可从会话页手动下载。
- 已删除的消息、编辑历史、端到端加密私聊内容不在 Telegram API 可导出范围内。
- 导出大频道前建议确认磁盘空间（媒体总量 × 原文件开关），导出过程中可随时暂停。

## 安装与构建

### 安装桌面端（Windows）

从 [Releases](https://github.com/yinkouzishada/tdl-next-aini/releases/latest) 下载最新的 `TDL.Next_1.3.0_x64-setup.exe`（附 `SHA256SUMS.txt` 校验文件），也可以使用本仓库构建的安装包（`apps/desktop/src-tauri/target/release/bundle/nsis/`）。安装器为按当前用户的 NSIS 安装包：

- 需要 Windows 10/11 x64 与 WebView2 Runtime（Windows 11 自带；安装包内嵌引导程序，缺失时自动联网安装）。
- 无需管理员权限，默认安装到 `%LOCALAPPDATA%\TDL Next`；如安装时改到其他目录，卸载时使用该目录下的 `uninstall.exe`。
- 安装器会结束正在运行的旧实例、创建快捷方式，可选安装完成后立即启动；覆盖安装自动升级，卸载默认保留用户数据。
- **未签名提示**：安装包暂未配置代码签名证书，Windows SmartScreen 可能显示「未知发布者」，选择「更多信息 → 仍要运行」即可。
- 静默安装 / 卸载：

```powershell
& ".\TDL.Next_1.3.0_x64-setup.exe" /S
& "$env:LOCALAPPDATA\TDL Next\uninstall.exe" /S
```

### 从源码构建桌面端

| 依赖 | 要求 |
|---|---|
| Rust | 1.96+（MSVC 工具链，`stable-x86_64-pc-windows-msvc`） |
| C++ 构建工具 | Visual Studio Build Tools 2022（C++ 工作负载） |
| Node.js | 22+ 与 npm |
| 系统 | Windows 10/11 x64，WebView2 Runtime |
| NSIS（仅打包） | 首次 `tauri build` 会自动准备 `%LOCALAPPDATA%\tauri\NSIS-3.13`；离线环境可手动放置 NSIS 3.13 与 `nsis_tauri_utils` 插件（细节见 [桌面端文档](docs/gui/README.md)） |

```bash
cd apps/desktop
npm install
npm run tauri dev      # 开发模式：Vite + Tauri 窗口热更新
npm run tauri build    # 发布构建并生成安装包
# 产物：apps/desktop/src-tauri/target/release/bundle/nsis/TDL Next_1.3.0_x64-setup.exe
```

前端类型检查与构建：`npm run build`（`tsc --noEmit && vite build`）。

### 安装 CLI / TUI

> 说明：本仓库的 [Releases](https://github.com/yinkouzishada/tdl-next-aini/releases) 目前只发布桌面端安装包（由本仓库源码 `npm run tauri build` 构建）；CLI/TUI 的发布脚本、npm 包与 GHCR 镜像仍由上游 `beautifulrem/tdl-next` 发布。

```sh
# macOS 与 Linux（按发布校验和核对 SHA-256，无需 root）
curl -fsSL https://raw.githubusercontent.com/beautifulrem/tdl-next/main/scripts/install.sh | sh

# Windows（PowerShell）
irm https://raw.githubusercontent.com/beautifulrem/tdl-next/main/scripts/install.ps1 | iex

# npm / pnpm / bun（也可直接 npx tdl-next）
npm install -g tdl-next
```

<details>
<summary><b>Cargo</b></summary>

需要 Rust 1.96 或更新版本。加上 `--no-default-features` 可构建不含 TUI 与 `--serve` 的精简无界面版本。

```sh
cargo install --git https://github.com/beautifulrem/tdl-next.git tdl-cli --locked
```

</details>

<details>
<summary><b>Docker</b></summary>

在使用标准 Docker 绑定挂载的 Linux 主机上，以当前用户运行容器，并使用独立的数据目录。可通过宿主环境设置 `TDLN_VAULT_PASSPHRASE`。

```sh
mkdir -p "$HOME/.tdl-next-docker" "$PWD/downloads"
docker run --rm -it --user "$(id -u):$(id -g)" \
  -e HOME=/data -e TDLN_VAULT_PASSPHRASE \
  -v "$HOME/.tdl-next-docker:/data" \
  -v "$PWD/downloads:/downloads" \
  ghcr.io/beautifulrem/tdl-next:latest doctor
```

</details>

预编译压缩包、来源证明校验、代理和 Shell 补全见[安装指南](docs/zh/installation.md)。

### 数据与配置位置（桌面端）

| 路径 | 内容 |
|---|---|
| `%USERPROFILE%\.tdl-next\`（可用 `TDLN_DATA_DIR` 覆盖） | 引擎数据：`tdln.sqlite`（任务、分块位图、历史）、密钥库/凭据、`desktop.json`（代理与调优）、`backups.json`（备份任务记录） |
| `%USERPROFILE%\Downloads\TDL Next\`（可用 `TDLN_DOWNLOAD_DIR` 覆盖） | 默认下载目录 |
| `%USERPROFILE%\Downloads\TDL Next Export\`（可用 `TDLN_EXPORT_DIR` 覆盖） | 备份导出默认根目录，每次导出生成 `<会话名>_<UTC 时间戳>/` 子目录 |
| `%LOCALAPPDATA%\local.tdlnext.desktop\EBWebView\` | WebView2 数据与界面 `localStorage`（新手引导、外观预设、侧边栏宽度） |

`desktop.json` 保存桌面端「设置」页的修改，保存后会按新配置重建引擎连接：

```json
{
  "proxy": "socks5://127.0.0.1:7890",
  "tuning": {
    "threads": 16,
    "limit": 10,
    "pool_size": 40,
    "adaptive": false,
    "backup_workers": null,
    "pool_auto": true,
    "obey_app_config_queue": false,
    "schema_version": 2
  }
}
```

| 配置/环境变量 | 说明 |
|---|---|
| `proxy`（设置页「网络代理」） | 支持 `socks5://`、`socks5h://`（远程 DNS）、`http://`、`https://`，可带 `user:pass@`；手动代理或直连的保存值优先于环境变量 `TDLN_PROXY`，「跟随环境」则读取 `TDLN_PROXY` |
| `tuning.limit`（初始值可用 `TDLN_LIMIT`） | 同时下载个数，1–64（桌面默认 10，旧配置首次启动会迁移为「高速」预设） |
| `tuning.threads`（初始值可用 `TDLN_THREADS`） | 每文件分块并发，1–64（桌面默认 16）；单个文件同时拉取的分块数 |
| `tuning.backup_workers` | 备份同时下载媒体数，1–64；`null` 表示跟随 `limit`（默认） |
| `tuning.pool_auto` / `tuning.pool_size`（初始值可用 `TDLN_POOL`） | `pool_auto=true` 时按 `min(64, max(16, (limit + backup_workers) × threads ÷ 8))` 自动计算；手动时使用 `pool_size`（1–64） |
| `tuning.adaptive` | 自适应限速（AIMD）开关；高速/极限预设默认关闭，均衡预设默认开启。关闭后固定按 `threads` 并发，仍遵守 FloodWait 等待 |
| `tuning.obey_app_config_queue` | 默认 `false`（用户设置优先）；设为 `true` 时额外遵守 Telegram `appConfig` 的小/大文件队列建议（默认 5 / 2） |
| `tuning.schema_version` | 配置迁移标记（当前为 2；缺失或小于 2 时启动自动套用「高速」预设） |
| `TDLN_DATA_DIR` / `TDLN_DOWNLOAD_DIR` / `TDLN_EXPORT_DIR` | 数据目录、默认下载目录、备份导出默认根目录（每次导出仍可在界面另填输出目录） |

> 修改代理或传输调优会重建引擎连接：运行中的备份任务会自动暂停（可继续），活动中的普通传输可能被中断并在「传输」页显示为可恢复状态，重新恢复即可续传。

## CLI 与 TUI 快速上手

```sh
# 1. 登录：导入 Telegram Desktop、扫码或验证码
tdln login -T desktop
tdln login -T qr

# 2. 下载一条消息或整个相册
tdln dl -u https://t.me/telegram/458 -d ./downloads --group

# 3. 导出会话索引，再只下载其中不超过 500 MiB 的视频，未完成的自动续传
tdln chat export -c @telegram -T last -i 200 -o tdln-export.json
tdln dl -f tdln-export.json -d ./downloads --mime video/ --max-size 524288000 --continue --skip-same

# 4. 不必先下载，直接串流到本地播放器
tdln dl -u https://t.me/telegram/459 --serve --port 8080

# 5. 把照片按相册上传、转发一条消息，或打开全屏 TUI
tdln up -p ./photos -c me --photo --group
tdln fwd --from https://t.me/telegram/458 --to me
tdln tui
```

用 `-n <namespace>` 隔离多个账号，用 `tdln doctor` 检查网络与存储。每个命令的参数与示例见 [CLI 参考](docs/zh/cli.md)，完整流程见[快速上手](docs/zh/quickstart.md)。

`tdln tui` 不离开终端就能盯传输、翻聊天里的媒体、切换账号：按 `1`–`6` 切换视图，按 `?` 查看全部快捷键。界面跟随终端深浅主题，真彩色终端使用品牌渐变，`NO_COLOR` 下退回纯文本样式。

<table>
  <tr>
    <td width="50%" align="center"><img src="docs/assets/demo/chats.png" alt="TUI Chats 视图：左侧会话，右侧所选会话媒体"><br><sub><b>Chats</b>：选中文件按 <code>d</code> 下载</sub></td>
    <td width="50%" align="center"><img src="docs/assets/demo/network.png" alt="TUI Network 视图：吞吐量图与连接池"><br><sub><b>Network</b>：吞吐量、连接通道、代理与存储状态</sub></td>
  </tr>
</table>

更多内容见 [TUI 文档](docs/zh/tui.md)。

## 项目结构

```text
tdl-next/
├─ apps/desktop/                 TDL Next 桌面端
│  ├─ src/                       React 19 + TypeScript 前端（页面、组件、API 封装、外观状态）
│  └─ src-tauri/                 Tauri 2 Rust 后端（内嵌 tdl-engine、命令、事件桥、NSIS 配置）
├─ crates/
│  ├─ tdl-core/                  领域模型、配置、任务状态机、文件名模板、路径安全、tdata 读取
│  ├─ tdl-protocol/              MTProto 协议抽象：GrammersBackend、代理、媒体通道、CDN 校验、备份提取
│  ├─ tdl-storage/               SQLite WAL 持久化、崩溃恢复、系统钥匙串/保险库、备份迁移
│  ├─ tdl-engine/                无头传输内核：调度器、自适应限速、磁盘写入、下载/上传/转发/导出/推流/缩略图/备份服务
│  ├─ tdl-serve/                 仅监听 127.0.0.1 的带令牌媒体 HTTP Range 服务
│  ├─ tdl-tui/                   全屏终端界面（Ratatui + Crossterm）
│  ├─ tdl-cli/                   `tdln` 命令行、进度 UI、JSON 输出与 TUI 启动器
│  └─ tdl-testkit/               离线模拟 Telegram 集群、故障注入、代理 Mock 与协议测试套件
├─ docs/                         文档（`docs/zh/` 中文，`docs/gui/` 桌面端详细设计）
├─ benches/  scripts/  tests/    基准、安装/发布脚本与跨语言集成测试
└─ apps/desktop/src-tauri        （独立 Cargo 包，根 workspace 通过 exclude 排除）
```

| 层 | 职责 |
|---|---|
| 前端 | React 页面常驻挂载；`lib/api.ts` 封装全部 `invoke` 命令与 DTO；64 位 peer ID / `access_hash` 全程以十进制字符串透传 |
| 桌面后端 | `DesktopState` 管理内嵌 `EngineHandle`、命名空间、登录上下文、任务表、代理/调优、备份注册表；引擎事件转发为 `engine://event`，另有 `session://changed`、`backup://progress`、`backup://finished` 等事件 |
| 引擎 | `EngineHandle` 门面 + 传输内核；`tdl-engine/src/services/` 提供 `dl`、`up`、`forward`、`chat` 导出/备份、缩略图、推流等应用服务 |
| 协议与存储 | `GrammersBackend` 管理主连接与每 DC 媒体通道；`StorageHandle` 以 SQLite WAL 持久化任务、位图、历史与命名空间 |

架构决策与安全设计见[架构文档](docs/zh/architecture.md)、[安全设计](docs/zh/security.md)与 [ADR 0001](docs/zh/adr/0001-protocol-backend.md)；桌面端里程碑与各版本接口记录见 [docs/gui/README.md](docs/gui/README.md)。

## 测试

所有测试默认离线运行：`TDLN_DATA_DIR`、`TDLN_MTPROTO_ENDPOINT`、`TDLN_TEST_DC_PUBKEY` 指向仓库自带的 `MockTelegramCluster`，不访问真实 Telegram 网络。

```bash
# 引擎备份导出集成测试（范围过滤、并行扫描完整性、媒体下载、取消→续传、JSON-only）
cargo test -p tdl-engine --test integration chat_backup

# 工作区测试
cargo test --workspace

# 桌面端离线 E2E（Rust 侧）
cd apps/desktop/src-tauri
cargo test --test m1_flow            # 验证码登录→账号列表→会话→登出
cargo test --test m2_download_flow   # 预览→下载落盘→skip_same 二次运行
cargo test --test m2_queue_proxy     # 队列/历史、任务 ID、代理校验/重建/恢复解析
cargo test --test m3_flow            # 会话/媒体分页→下载→上传→转发→推流
cargo test --test m4_backup_flow     # 备份任务创建/完成/落盘/注册表/移除

# 前端类型检查与构建
cd ../.. && npm run build
```

界面视觉与交互曾用构建产物 + 模拟 Tauri IPC + 无头 Edge CDP 离线核对（独立滚动、侧边栏拖拽、外观预设切换）。更多测试说明见[测试文档](docs/zh/testing.md)。

## 性能

以下是上游在 Apple M4 上的本地回环基准（引擎 0.2.4；对 1 GiB 下载校验完整 SHA-256，对 4 GiB 文件抽查首尾各 4 KiB）。详见[测试方法与结果](docs/zh/benchmarks.md)。

| 场景 | `tdln`（Rust） | Go `tdl` | 峰值内存（`tdln`） |
|---|---:|---:|---:|
| 50 × 64 KiB 小文件批量下载 | 309.5 ms | 5,057.7 ms | 13.9 MiB |
| 100 MiB + 512 KiB 多连接下载 | 89.0 ms | 247.1 ms | 120.0 MiB |
| 200 次状态与进度写入 | 26.2 ms | 1,636.1 ms | 10.4 MiB |
| 4 GiB 流式下载（8,192 个分块） | 3,056.2 ms（1.31 GiB/s） | — | 23.5 MiB |
| 热启动 `--help` / `version`（`hyperfine`） | 4.6–12.0 ms | 19.7–34.6 ms | 8.9 MiB |

## 已知限制（桌面端 v1.3.0）

- **界面语言**：桌面端界面当前仅提供简体中文；CLI/TUI 文档与报错为英文。
- **备份导出范围**：每次仅导出单个会话；批量/全账号导出尚未提供界面（后端结构与选项已预留）。瞬时超时已自动重试；仍失败的媒体会进入「传输 → 失败」列表，可单个重试、取消或「全部重试并排队」，不会在导出完成后自动重复重试。
- **下载并发**：同时下载个数、备份并发与 threads 可调；并发过高可能触发 Telegram `FLOOD_WAIT` 或非 Premium 账号的 `FLOOD_PREMIUM_WAIT` 限速等待。分块大小固定为 512 KiB（上游 `grammers-mtproto 0.12.0` 帧上限所限），提速依靠并发而不是更大的分块。
- **时间分组**：HTML 日期分隔按 UTC 日期分组，时间戳在浏览器中转换为本机时区显示。
- **续传范围**：桌面端「传输」页的暂停/恢复/重试/取消针对下载任务；上传与转发/克隆在中断或失败后需要重新发起（引擎侧支持按原命令续跑，与上游 TUI 行为一致）。
- **重建连接**：修改代理或传输调优会重建引擎连接，可能打断活动传输；运行中的备份任务会暂停并可继续。
- **安装包签名**：未配置代码签名，SmartScreen 可能提示未知发布者。
- **凭据与数据**：远程导出（备份/恢复账号）与保险库口令由用户自行保管；`TDLN_VAULT_PASSPHRASE` 仅在以环境变量提供时生效。
- **平台**：桌面端安装包面向 Windows 10/11 x64；Tauri 工程理论上可交叉构建其他平台，但当前打包配置与验收以 Windows NSIS 为准。

## 文档

| | |
|---|---|
| **桌面端** | [桌面端详细文档](docs/gui/README.md)（页面、命令、里程碑、打包与安装细节） · [界面预览图](docs/assets/gui/) |
| **入门** | [安装](docs/zh/installation.md) · [快速上手](docs/zh/quickstart.md) · [从 Go 版 `tdl` 迁移](docs/zh/migration.md) |
| **参考** | [CLI](docs/zh/cli.md) · [全屏 TUI](docs/zh/tui.md) · [过滤与模板](docs/zh/filtering-and-templates.md) · [安全设计](docs/zh/security.md) · [Agent 技能](skills/tdl-next/SKILL.md) |
| **工程** | [架构](docs/zh/architecture.md) · [ADR 0001](docs/zh/adr/0001-protocol-backend.md) · [基准测试](docs/zh/benchmarks.md) · [测试](docs/zh/testing.md) · [发布流程](docs/zh/releasing.md) |

English documentation: [docs/README.md](docs/README.md)。

## 参与贡献

提交 Pull Request 前请先阅读[参与贡献指南](docs/zh/contributing.md)。安全漏洞请按[安全策略](docs/zh/security-policy.md)私下报告。

## 致谢与许可

**tdl-NEXT爱你**（`tdl-next-aini`）是基于 [beautifulrem/tdl-next](https://github.com/beautifulrem/tdl-next) 的桌面端衍生项目。上游项目以 **GNU Affero General Public License v3.0（AGPL-3.0-only）** 发布；本项目沿用同一许可证（见 [LICENSE](LICENSE)），不更改上游版权归属，也不将上游代码改授为其他许可证。

| 对象 | 署名 / 链接 |
|---|---|
| 上游项目 | [beautifulrem/tdl-next](https://github.com/beautifulrem/tdl-next)（[上游 LICENSE](https://github.com/beautifulrem/tdl-next/blob/main/LICENSE) · [上游 NOTICE](https://github.com/beautifulrem/tdl-next/blob/main/NOTICE)） |
| 上游作者 | [beautifulrem](https://github.com/beautifulrem) |
| 原始思路与 Go 版 `tdl` 作者 | [iyear](https://github.com/iyear) · [iyear/tdl](https://github.com/iyear/tdl) |
| 核心贡献者（据上游贡献记录） | [XMLHexagram](https://github.com/XMLHexagram) · [lenny-ts](https://github.com/lenny-ts) · [ernado](https://github.com/ernado) · [EzekialSA](https://github.com/EzekialSA) · [cloverzrg](https://github.com/cloverzrg) 及上游仓库其他贡献者 |

同时感谢上游依赖与生态：[grammers](https://codeberg.org/Lonami/grammers)（Lonami Exo 与贡献者）、[ratatui](https://github.com/ratatui/ratatui)、[Tauri](https://tauri.app/)、[React](https://react.dev/) 等，完整第三方归属见 [NOTICE](NOTICE)。

本项目新增的桌面端（`apps/desktop/`）、文档、测试与其它改动同样以 [AGPL-3.0-only](LICENSE) 发布；对外分发衍生作品须同样开源并保留版权与许可声明。

感谢 [LINUX DO](https://linux.do) 社区的支持。

最后，我的网络环境以及账号让我没法很好地测试上传下载速度是否很 OK，大家使用的时候有问题记得提交 issues,我有能力就改，没能力拜托大家加油
