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
| M0 | 工具链、仓库骨架、空窗口可启动 | 进行中 |
| M1 | 引擎内嵌、登录向导、账号与会话列表 | 待开始 |
| M2 | 下载闭环：新建 → 队列 → 实时进度 → 暂停/取消/续传 → 吞吐曲线 | 待开始 |
| M3 | 聊天浏览、媒体网格、上传/转发、本地推流 | 待开始 |
| M4 | NSIS 安装包、图标、首次启动引导 | 待开始 |

## 约束

- 许可证 AGPL-3.0-only，与上游一致；对外分发衍生作品须开源。
- 上游 crate 保持最小侵入改动，桌面端逻辑放在 `apps/desktop/src-tauri` 与 `apps/desktop/src`。
