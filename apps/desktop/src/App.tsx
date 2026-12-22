import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type PointerEvent as ReactPointerEvent,
  type ReactElement,
} from "react";
import { listen } from "@tauri-apps/api/event";
import AccountsPage from "./pages/AccountsPage";
import ChatsPage from "./pages/ChatsPage";
import DownloadPage from "./pages/DownloadPage";
import TransfersPage from "./pages/TransfersPage";
import SettingsPage from "./pages/SettingsPage";
import SendPage from "./pages/SendPage";
import BackupsPage from "./pages/BackupsPage";
import Onboarding, { ONBOARDING_KEY } from "./components/Onboarding";
import {
  IconAccounts,
  IconBackup,
  IconChats,
  IconQueue,
  IconSend,
  IconSettings,
  IconTransfers,
} from "./components/Icons";
import { api, errorText, type BootstrapInfo } from "./lib/api";
import { accountName, initials } from "./lib/format";

type PageId = "accounts" | "chats" | "downloads" | "transfers" | "send" | "backup" | "settings";

const SIDEBAR_STORAGE_KEY = "tdln.sidebarWidth";
const SIDEBAR_DEFAULT = 216;
const SIDEBAR_MIN = 152;
const SIDEBAR_MAX = 340;

function readSidebarWidth(): number {
  try {
    const raw = window.localStorage.getItem(SIDEBAR_STORAGE_KEY);
    const value = raw === null ? NaN : Number(raw);
    if (Number.isFinite(value)) {
      return Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, Math.round(value)));
    }
  } catch {
    /* 本地存储不可用时使用默认宽度 */
  }
  return SIDEBAR_DEFAULT;
}

interface Toast {
  id: number;
  text: string;
  kind: "ok" | "error";
}

const NAV: {
  id: PageId;
  label: string;
  icon: (p: { size?: number }) => ReactElement;
  badge?: string;
  enabled: boolean;
  title: string;
  desc: string;
}[] = [
  { id: "accounts", label: "账号", icon: IconAccounts, enabled: true, title: "账号", desc: "登录、切换与退出 Telegram 账号" },
  { id: "chats", label: "会话", icon: IconChats, enabled: true, title: "会话", desc: "浏览可访问的私聊、群组与频道" },
  { id: "downloads", label: "下载", icon: IconTransfers, enabled: true, title: "新建下载", desc: "从链接或导出文件解析媒体并下载，支持过滤、预览与断点续传" },
  { id: "transfers", label: "传输", icon: IconQueue, enabled: true, title: "传输队列", desc: "运行中任务、暂停 / 恢复 / 取消、吞吐曲线与历史记录" },
  { id: "send", label: "发送", icon: IconSend, enabled: true, title: "发送", desc: "上传本地文件，或转发 / 克隆已有消息到目标会话" },
  { id: "backup", label: "备份", icon: IconBackup, enabled: true, title: "备份与导出", desc: "单会话全量导出 HTML / JSON，可选时间范围与媒体下载，支持断点续传" },
  { id: "settings", label: "设置", icon: IconSettings, enabled: true, title: "设置", desc: "网络代理与运行信息" },
];

export default function App() {
  const [page, setPage] = useState<PageId>("accounts");
  const [boot, setBoot] = useState<BootstrapInfo | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [showOnboarding, setShowOnboarding] = useState(() => {
    try {
      return window.localStorage.getItem(ONBOARDING_KEY) !== "done";
    } catch {
      return true;
    }
  });
  const [loginSignal, setLoginSignal] = useState(0);
  const [sidebarWidth, setSidebarWidth] = useState(readSidebarWidth);
  const [resizingSidebar, setResizingSidebar] = useState(false);
  const sidebarWidthRef = useRef(sidebarWidth);
  sidebarWidthRef.current = sidebarWidth;
  const toastSeq = useRef(0);

  useEffect(() => {
    document.title = "TDL Next";
  }, []);

  const commitSidebarWidth = useCallback((width: number) => {
    const next = Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, Math.round(width)));
    setSidebarWidth(next);
    try {
      window.localStorage.setItem(SIDEBAR_STORAGE_KEY, String(next));
    } catch {
      /* 忽略持久化失败，本次会话仍生效 */
    }
  }, []);

  const startSidebarResize = useCallback(
    (event: ReactPointerEvent<HTMLButtonElement>) => {
      if (event.button !== 0) return;
      event.preventDefault();
      const startX = event.clientX;
      const startWidth = sidebarWidthRef.current;
      setResizingSidebar(true);
      document.body.classList.add("resizing");
      const onMove = (ev: PointerEvent) => commitSidebarWidth(startWidth + ev.clientX - startX);
      const onEnd = () => {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onEnd);
        window.removeEventListener("pointercancel", onEnd);
        document.body.classList.remove("resizing");
        setResizingSidebar(false);
      };
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onEnd);
      window.addEventListener("pointercancel", onEnd);
    },
    [commitSidebarWidth],
  );

  const finishOnboarding = useCallback(() => {
    try {
      window.localStorage.setItem(ONBOARDING_KEY, "done");
    } catch {
      /* 本地存储不可用时仅本次会话关闭 */
    }
    setShowOnboarding(false);
  }, []);

  const onboardingGoLogin = useCallback(() => {
    finishOnboarding();
    setPage("accounts");
    setLoginSignal((n) => n + 1);
  }, [finishOnboarding]);

  const onboardingGoSettings = useCallback(() => {
    finishOnboarding();
    setPage("settings");
  }, [finishOnboarding]);

  const pushToast = useCallback((text: string, kind: "ok" | "error" = "ok") => {
    const id = ++toastSeq.current;
    setToasts((prev) => [...prev, { id, text, kind }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 3800);
  }, []);

  const refreshBoot = useCallback(async () => {
    try {
      const info = await api.bootstrap();
      setBoot(info);
      setLoadError(null);
    } catch (err) {
      setLoadError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void refreshBoot();
    let dispose: (() => void) | undefined;
    void listen("session://changed", () => {
      void refreshBoot();
    }).then((un) => {
      dispose = un;
    });
    return () => {
      dispose?.();
    };
  }, [refreshBoot]);

  const applyBoot = useCallback((info: BootstrapInfo) => {
    setBoot(info);
    setLoadError(null);
  }, []);

  const current = boot?.accounts.find((a) => a.is_current) ?? null;
  const activeNav = NAV.find((n) => n.id === page) ?? NAV[0];

  return (
    <div className="shell" style={{ "--sidebar-w": `${sidebarWidth}px` } as CSSProperties}>
      <aside className="sidebar" aria-label="侧边栏">
        <div className="brand">
          <span className="brand-mark" aria-hidden="true" />
          <div className="brand-text">
            <span className="brand-name">TDL Next</span>
            <span className="brand-sub">桌面端</span>
          </div>
        </div>

        <nav className="nav" aria-label="主导航">
          {NAV.map((item) => {
            const Icon = item.icon;
            const active = page === item.id;
            return (
              <button
                key={item.id}
                type="button"
                className={`nav-item${active ? " active" : ""}`}
                onClick={() => item.enabled && setPage(item.id)}
                disabled={!item.enabled}
                aria-current={active ? "page" : undefined}
                title={item.enabled ? item.desc : `${item.desc}（${item.badge} 阶段开放）`}
              >
                <Icon size={18} />
                <span className="nav-label">{item.label}</span>
                {item.badge ? <span className="nav-badge">{item.badge}</span> : null}
              </button>
            );
          })}
        </nav>

        <div className="sidebar-foot">
          <div className="status-card">
            <div className="status-avatar">
              {boot?.signed_in && current ? initials(accountName(current)) : "?"}
            </div>
            <div className="status-text">
              <strong>{boot?.signed_in && current ? accountName(current) : "未登录"}</strong>
              <small>{boot ? `命名空间 ${boot.namespace}` : "正在启动引擎…"}</small>
            </div>
            <span
              className={`status-dot${boot?.signed_in ? " on" : ""}`}
              title={boot?.signed_in ? "已登录" : "未登录"}
            />
          </div>
          <span className="version">v{boot?.version ?? "1.2.0"} · 桌面端</span>
        </div>
      </aside>
      <button
        type="button"
        className={`sidebar-resizer${resizingSidebar ? " dragging" : ""}`}
        role="separator"
        aria-orientation="vertical"
        aria-label="拖动调整侧边栏宽度，双击恢复默认"
        title="拖动调整侧边栏宽度，双击恢复默认"
        onPointerDown={startSidebarResize}
        onDoubleClick={() => commitSidebarWidth(SIDEBAR_DEFAULT)}
        onKeyDown={(event) => {
          if (event.key === "ArrowLeft") {
            event.preventDefault();
            commitSidebarWidth(sidebarWidthRef.current - 16);
          } else if (event.key === "ArrowRight") {
            event.preventDefault();
            commitSidebarWidth(sidebarWidthRef.current + 16);
          } else if (event.key === "Home") {
            event.preventDefault();
            commitSidebarWidth(SIDEBAR_DEFAULT);
          }
        }}
      />

      <div className="main">
        <header className="topbar">
          <div>
            <h2 className="topbar-title">{activeNav.title}</h2>
            <p className="topbar-desc">{activeNav.desc}</p>
          </div>
          <div className="topbar-right">
            {boot ? (
              <span className="ns-pill" title="当前命名空间">
                <span className={`dot${boot.signed_in ? " on" : ""}`} />
                {boot.namespace}
                <small>{boot.signed_in ? "已登录" : "未登录"}</small>
              </span>
            ) : null}
          </div>
        </header>

        <main className="content">
          <div hidden={page !== "accounts"}>
            <AccountsPage
              boot={boot}
              loadError={loadError}
              onRefresh={refreshBoot}
              onBootUpdate={applyBoot}
              onToast={pushToast}
              openLoginSignal={loginSignal}
            />
          </div>
          <div className="page-slot fill" hidden={page !== "chats"}>
            <ChatsPage boot={boot} onGoAccounts={() => setPage("accounts")} onToast={pushToast} />
          </div>
          <div hidden={page !== "downloads"}>
            <DownloadPage boot={boot} onGoAccounts={() => setPage("accounts")} onToast={pushToast} />
          </div>
          <div hidden={page !== "transfers"}>
            <TransfersPage boot={boot} onGoAccounts={() => setPage("accounts")} onToast={pushToast} />
          </div>
          <div hidden={page !== "send"}>
            <SendPage boot={boot} onGoAccounts={() => setPage("accounts")} onToast={pushToast} />
          </div>
          <div hidden={page !== "backup"}>
            <BackupsPage boot={boot} onGoAccounts={() => setPage("accounts")} onToast={pushToast} />
          </div>
          <div hidden={page !== "settings"}>
            <SettingsPage boot={boot} onToast={pushToast} onShowOnboarding={() => setShowOnboarding(true)} />
          </div>
        </main>
      </div>

      {showOnboarding && boot ? (
        <Onboarding
          signedIn={boot.signed_in}
          namespace={boot.namespace}
          onFinish={finishOnboarding}
          onGoLogin={onboardingGoLogin}
          onGoSettings={onboardingGoSettings}
        />
      ) : null}

      <div className="toasts" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className={`toast ${t.kind}`}>
            {t.text}
          </div>
        ))}
      </div>
    </div>
  );
}
