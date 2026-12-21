import { useEffect } from "react";

const milestones = [
  { id: "M0", title: "桌面骨架", detail: "Tauri 2 窗口 + 前端脚手架", state: "done" },
  { id: "M1", title: "登录与账号", detail: "内嵌引擎、扫码/验证码登录、会话列表", state: "next" },
  { id: "M2", title: "下载闭环", detail: "新建下载 → 队列 → 续传 → 吞吐曲线", state: "todo" },
  { id: "M3", title: "聊天与上传", detail: "媒体浏览、上传转发、本地推流", state: "todo" },
  { id: "M4", title: "安装包", detail: "NSIS 打包、图标与首次启动引导", state: "todo" },
];

const stateLabel: Record<string, string> = {
  done: "已完成",
  next: "下一步",
  todo: "待开始",
};

export default function App() {
  useEffect(() => {
    document.title = "TDL Next · 就绪";
  }, []);

  return (
    <div className="shell">
      <header className="topbar">
        <div className="brand">
          <span className="brand-mark" aria-hidden="true" />
          <span className="brand-name">TDL Next</span>
          <span className="brand-sub">桌面端</span>
        </div>
        <span className="version">v0.1.0 · M0</span>
      </header>

      <main className="content">
        <section className="hero">
          <h1>骨架已就绪</h1>
          <p>窗口、构建链路与前端脚手架已打通。下一步在 M1 接入 tdl-engine，完成登录与账号管理。</p>
        </section>

        <ol className="milestones">
          {milestones.map((m) => (
            <li key={m.id} className={`milestone state-${m.state}`}>
              <span className="milestone-id">{m.id}</span>
              <span className="milestone-body">
                <strong>{m.title}</strong>
                <small>{m.detail}</small>
              </span>
              <span className="milestone-state">{stateLabel[m.state]}</span>
            </li>
          ))}
        </ol>
      </main>
    </div>
  );
}
