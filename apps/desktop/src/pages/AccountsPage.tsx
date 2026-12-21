import { useCallback, useEffect, useState } from "react";
import Modal from "../components/Modal";
import LoginWizard from "../components/LoginWizard";
import { IconLogout, IconPlus, IconRefresh } from "../components/Icons";
import { api, errorText, type BootstrapInfo, type SessionDto } from "../lib/api";
import { accountName, accountSubtitle, formatTimestamp, initials } from "../lib/format";

interface AccountsPageProps {
  boot: BootstrapInfo | null;
  loadError: string | null;
  onRefresh: () => Promise<void>;
  onBootUpdate: (info: BootstrapInfo) => void;
  onToast: (text: string, kind?: "ok" | "error") => void;
  /** 递增时自动打开登录向导（用于新手引导的「去登录」）。 */
  openLoginSignal?: number;
}

export default function AccountsPage({
  boot,
  loadError,
  onRefresh,
  onBootUpdate,
  onToast,
  openLoginSignal = 0,
}: AccountsPageProps) {
  const [wizardOpen, setWizardOpen] = useState(false);

  useEffect(() => {
    if (openLoginSignal > 0 && boot) setWizardOpen(true);
  }, [openLoginSignal, boot]);
  const [busyNs, setBusyNs] = useState<string | null>(null);
  const [confirmLogout, setConfirmLogout] = useState(false);
  const [refreshing, setRefreshing] = useState(false);

  const refresh = useCallback(async () => {
    setRefreshing(true);
    try {
      await onRefresh();
    } finally {
      setRefreshing(false);
    }
  }, [onRefresh]);

  const switchTo = async (namespace: string) => {
    setBusyNs(namespace);
    try {
      const info = await api.switchAccount(namespace);
      onBootUpdate(info);
      onToast(`已切换到命名空间 ${namespace}`);
    } catch (err) {
      onToast(errorText(err), "error");
    } finally {
      setBusyNs(null);
    }
  };

  const doLogout = async () => {
    setBusyNs("__logout__");
    try {
      const info = await api.logoutCurrent();
      onBootUpdate(info);
      setConfirmLogout(false);
      onToast(`已退出命名空间 ${info.namespace}`);
    } catch (err) {
      onToast(errorText(err), "error");
    } finally {
      setBusyNs(null);
    }
  };

  const handleLoginSuccess = async (session: SessionDto) => {
    setWizardOpen(false);
    onToast(`已登录 ${accountName(session)}（${session.namespace}）`);
    await onRefresh();
  };

  const current = boot?.accounts.find((a) => a.is_current) ?? null;

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>账号</h1>
          <p>管理本机已登录的 Telegram 账号；每个命名空间是一份独立的会话与数据。</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn ghost" onClick={() => void refresh()} disabled={refreshing}>
            <IconRefresh size={16} />
            {refreshing ? "刷新中…" : "刷新"}
          </button>
          <button type="button" className="btn primary" onClick={() => setWizardOpen(true)} disabled={!boot}>
            <IconPlus size={16} />
            登录 Telegram
          </button>
        </div>
      </div>

      {loadError ? (
        <div className="alert error" role="alert">
          无法连接桌面后端：{loadError}
        </div>
      ) : null}

      {!boot && !loadError ? <div className="card skeleton-card">正在启动传输引擎并读取账号…</div> : null}

      {boot ? (
        <>
          {boot.warnings.length > 0 ? (
            <div className="alert warn" role="status">
              {boot.warnings.map((w) => (
                <div key={w}>{w}</div>
              ))}
            </div>
          ) : null}

          <section className={`card current-card${boot.signed_in ? "" : " unauthenticated"}`}>
            {boot.signed_in && current ? (
              <>
                <div className="avatar lg">{initials(accountName(current))}</div>
                <div className="current-meta">
                  <div className="current-title">
                    <strong>{accountName(current)}</strong>
                    {current.is_bot ? <span className="tag">机器人</span> : null}
                    <span className="tag brand">当前账号</span>
                  </div>
                  <div className="current-sub">
                    {accountSubtitle(current)} · 命名空间 <code>{current.namespace}</code> · user_id{" "}
                    {current.user_id ?? "—"}
                  </div>
                  <div className="current-chips">
                    <span className="chip">主数据中心 DC {current.home_dc}</span>
                    <span className="chip">接入方式 {current.app_kind}</span>
                    <span className="chip">更新于 {formatTimestamp(current.updated_at_ms)}</span>
                  </div>
                </div>
                <button
                  type="button"
                  className="btn danger-outline"
                  onClick={() => setConfirmLogout(true)}
                  disabled={busyNs !== null}
                >
                  <IconLogout size={16} />
                  退出登录
                </button>
              </>
            ) : (
              <>
                <div className="avatar lg muted">?</div>
                <div className="current-meta">
                  <div className="current-title">
                    <strong>命名空间 {boot.namespace} 尚未登录</strong>
                  </div>
                  <div className="current-sub">登录后即可同步会话、浏览聊天并开始下载。</div>
                </div>
                <button type="button" className="btn primary" onClick={() => setWizardOpen(true)}>
                  <IconPlus size={16} />
                  立即登录
                </button>
              </>
            )}
          </section>

          <section className="section">
            <div className="section-head">
              <h2>已登录账号</h2>
              <span className="count">{boot.accounts.length}</span>
            </div>
            {boot.accounts.length === 0 ? (
              <div className="card empty-card">
                <p>还没有已登录的账号。</p>
                <button type="button" className="btn primary" onClick={() => setWizardOpen(true)}>
                  登录第一个 Telegram 账号
                </button>
              </div>
            ) : (
              <div className="account-grid">
                {boot.accounts.map((acc) => (
                  <article key={acc.namespace} className={`card account-card${acc.is_current ? " active" : ""}`}>
                    <header className="account-head">
                      <div className="avatar">{initials(accountName(acc))}</div>
                      <div className="account-title">
                        <strong>{accountName(acc)}</strong>
                        <small>{accountSubtitle(acc)}</small>
                      </div>
                      {acc.is_current ? <span className="tag brand">当前</span> : null}
                    </header>
                    <dl className="meta-list">
                      <div>
                        <dt>命名空间</dt>
                        <dd>
                          <code>{acc.namespace}</code>
                        </dd>
                      </div>
                      <div>
                        <dt>user_id</dt>
                        <dd>{acc.user_id ?? "—"}</dd>
                      </div>
                      <div>
                        <dt>主数据中心</dt>
                        <dd>DC {acc.home_dc}</dd>
                      </div>
                      <div>
                        <dt>接入方式</dt>
                        <dd>{acc.app_kind}</dd>
                      </div>
                      <div>
                        <dt>最近更新</dt>
                        <dd>{formatTimestamp(acc.updated_at_ms)}</dd>
                      </div>
                    </dl>
                    <footer className="account-foot">
                      {acc.is_current ? (
                        <span className="muted-note">正在使用</span>
                      ) : (
                        <button
                          type="button"
                          className="btn small"
                          onClick={() => void switchTo(acc.namespace)}
                          disabled={busyNs !== null}
                        >
                          {busyNs === acc.namespace ? "切换中…" : "切换到该账号"}
                        </button>
                      )}
                    </footer>
                  </article>
                ))}
              </div>
            )}
          </section>

          <p className="footnote">数据目录：{boot.data_dir} · 桌面端 v{boot.version} · 引擎与 CLI 共用本机会话存储</p>
        </>
      ) : null}

      {wizardOpen && boot ? (
        <LoginWizard
          boot={boot}
          onClose={() => {
            setWizardOpen(false);
            void api.loginCancel();
            void refresh();
          }}
          onSuccess={(session) => void handleLoginSuccess(session)}
        />
      ) : null}

      {confirmLogout ? (
        <Modal title="退出登录" subtitle={`将退出命名空间 ${boot?.namespace} 并清除本机会话凭据。`} onClose={() => setConfirmLogout(false)} width={440}>
          <p className="confirm-text">退出后需要重新扫码或验证码登录才能继续使用该账号。若只是切换账号，可以直接切换，无需退出。</p>
          <div className="row end">
            <button type="button" className="btn ghost" onClick={() => setConfirmLogout(false)} disabled={busyNs !== null}>
              取消
            </button>
            <button type="button" className="btn danger" onClick={() => void doLogout()} disabled={busyNs !== null}>
              {busyNs === "__logout__" ? "退出中…" : "确认退出"}
            </button>
          </div>
        </Modal>
      ) : null}
    </div>
  );
}
