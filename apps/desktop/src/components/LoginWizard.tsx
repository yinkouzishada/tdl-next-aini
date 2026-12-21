import { useCallback, useEffect, useState } from "react";
import { QRCodeSVG } from "qrcode.react";
import Modal from "./Modal";
import { api, errorText, type AuthStep, type BootstrapInfo, type SessionDto } from "../lib/api";

type Method = "qr" | "code" | "desktop";

interface LoginWizardProps {
  boot: BootstrapInfo;
  onClose: () => void;
  onSuccess: (session: SessionDto) => void;
}

interface PasswordStage {
  hint: string | null;
}

interface TdataState {
  dir: string;
  accounts: { index: number; user_id: number; main_dc: number }[];
  selected: number;
}

const methods: { id: Method; label: string; hint: string }[] = [
  { id: "qr", label: "扫码登录", hint: "用手机 Telegram 扫描二维码，最省事" },
  { id: "code", label: "手机号验证码", hint: "输入手机号与登录验证码（可能需要两步验证密码）" },
  { id: "desktop", label: "从 Telegram Desktop 导入", hint: "直接复用已登录桌面客户端的 tdata 会话" },
];

export default function LoginWizard({ boot, onClose, onSuccess }: LoginWizardProps) {
  const [method, setMethod] = useState<Method>("qr");
  const [nsInput, setNsInput] = useState(boot.signed_in ? "" : boot.namespace);
  const [prepared, setPrepared] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [passwordStage, setPasswordStage] = useState<PasswordStage | null>(null);

  // QR
  const [qrUrl, setQrUrl] = useState<string | null>(null);
  const [qrExpires, setQrExpires] = useState<number | null>(null);
  const [qrRunning, setQrRunning] = useState(false);
  const [nowSec, setNowSec] = useState(() => Math.floor(Date.now() / 1000));

  // phone code
  const [phone, setPhone] = useState("");
  const [codeSent, setCodeSent] = useState(false);
  const [code, setCode] = useState("");

  // desktop tdata
  const [desktopPath, setDesktopPath] = useState("");
  const [passcode, setPasscode] = useState("");
  const [tdata, setTdata] = useState<TdataState | null>(null);
  const [logoutDesktop, setLogoutDesktop] = useState(false);

  // 2FA password
  const [password, setPassword] = useState("");

  const finish = useCallback(
    (session: SessionDto) => {
      setQrRunning(false);
      onSuccess(session);
    },
    [onSuccess],
  );

  const resetFlows = useCallback(() => {
    setQrRunning(false);
    setQrUrl(null);
    setQrExpires(null);
    setCodeSent(false);
    setCode("");
    setTdata(null);
    setPasswordStage(null);
    setPassword("");
  }, []);

  const prepare = useCallback(async (): Promise<string | null> => {
    if (prepared) return prepared;
    const target = nsInput.trim() || (!boot.signed_in ? boot.namespace : "");
    if (!target) {
      setError("请输入命名空间（例如 work）；当前命名空间已登录，也可以填入一个新名字。");
      return null;
    }
    setBusy("prepare");
    setError(null);
    try {
      const result = await api.loginPrepare(target);
      setPrepared(result.namespace);
      setNsInput(result.namespace);
      return result.namespace;
    } catch (err) {
      setError(errorText(err));
      return null;
    } finally {
      setBusy(null);
    }
  }, [boot.namespace, boot.signed_in, nsInput, prepared]);

  // QR polling loop
  useEffect(() => {
    if (!qrRunning || !prepared || passwordStage) return;
    let cancelled = false;
    let timer: number | undefined;

    const tick = async () => {
      if (cancelled) return;
      try {
        const step = await api.loginQrStep();
        if (cancelled) return;
        if (step.status === "token") {
          setQrUrl(step.login_url);
          setQrExpires(step.expires_unix);
          setError(null);
        } else if (step.status === "password_required") {
          setQrRunning(false);
          setQrExpires(null);
          setPasswordStage({ hint: step.hint });
          return;
        } else if (step.status === "success") {
          finish(step.session);
          return;
        }
      } catch (err) {
        if (!cancelled) {
          setError(errorText(err));
          setQrRunning(false);
          return;
        }
      }
      if (!cancelled) timer = window.setTimeout(tick, 2600);
    };
    timer = window.setTimeout(tick, 350);
    return () => {
      cancelled = true;
      if (timer) window.clearTimeout(timer);
    };
  }, [qrRunning, prepared, passwordStage, finish]);

  // countdown clock while a QR is shown
  useEffect(() => {
    if (!qrUrl) return;
    const id = window.setInterval(() => setNowSec(Math.floor(Date.now() / 1000)), 500);
    return () => window.clearInterval(id);
  }, [qrUrl]);

  const remaining = qrExpires ? Math.max(0, qrExpires - nowSec) : null;

  const handleNamespaceChange = (value: string) => {
    setNsInput(value);
    if (prepared && value.trim() !== prepared) {
      setPrepared(null);
      resetFlows();
      setError(null);
    }
  };

  const startQr = async () => {
    const ns = await prepare();
    if (!ns) return;
    setBusy("qr");
    setError(null);
    try {
      const step = await api.loginQrStep();
      if (step.status === "token") {
        setQrUrl(step.login_url);
        setQrExpires(step.expires_unix);
        setQrRunning(true);
      } else if (step.status === "password_required") {
        setPasswordStage({ hint: step.hint });
      } else if (step.status === "success") {
        finish(step.session);
      }
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(null);
    }
  };

  const sendCode = async () => {
    if (!phone.trim()) {
      setError("请输入手机号（含国际区号，例如 +86…）");
      return;
    }
    const ns = await prepare();
    if (!ns) return;
    setBusy("code-start");
    setError(null);
    try {
      const step = (await api.loginCodeStart(phone.trim())) as AuthStep;
      if (step.status === "code_sent") {
        setCodeSent(true);
        setCode("");
      }
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(null);
    }
  };

  const submitCode = async () => {
    if (!code.trim()) {
      setError("请输入收到的登录验证码");
      return;
    }
    setBusy("code-complete");
    setError(null);
    try {
      const step = await api.loginCodeComplete(code.trim());
      if (step.status === "success") finish(step.session);
      else if (step.status === "password_required") setPasswordStage({ hint: step.hint });
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(null);
    }
  };

  const submitPassword = async () => {
    if (!password) {
      setError("请输入两步验证密码");
      return;
    }
    setBusy("password");
    setError(null);
    try {
      const step = await api.loginPassword(password);
      if (step.status === "success") finish(step.session);
    } catch (err) {
      setError(`两步验证未通过：${errorText(err)}。请重新发起登录。`);
      setPasswordStage(null);
      setPassword("");
      setQrRunning(false);
      setQrUrl(null);
      setCodeSent(false);
      setTdata(null);
    } finally {
      setBusy(null);
    }
  };

  const inspectDesktop = async () => {
    const ns = await prepare();
    if (!ns) return;
    setBusy("inspect");
    setError(null);
    try {
      const result = await api.inspectDesktop(desktopPath.trim() || null, passcode);
      if (!result.accounts.length) {
        setError("这个 tdata 目录里没有可导入的账号。");
        setTdata(null);
      } else {
        setTdata({ dir: result.tdata_dir, accounts: result.accounts, selected: 0 });
      }
    } catch (err) {
      setError(errorText(err));
      setTdata(null);
    } finally {
      setBusy(null);
    }
  };

  const importDesktop = async () => {
    if (!tdata) return;
    const selected = tdata.accounts[tdata.selected];
    if (!selected) return;
    setBusy("import");
    setError(null);
    try {
      const step = await api.importDesktop({
        path: desktopPath.trim() || null,
        passcode,
        accountIndex: selected.index,
        userId: selected.user_id,
        logoutDesktop,
      });
      if (step.status === "success") finish(step.session);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(null);
    }
  };

  const disabled = busy !== null;

  return (
    <Modal
      title="登录 Telegram"
      subtitle="登录成功后会话保存在本机，可随时切换多个命名空间账号。"
      onClose={onClose}
      width={600}
    >
      <div className="wizard">
        <label className="field">
          <span className="field-label">登录到命名空间</span>
          <input
            className="input"
            value={nsInput}
            onChange={(e) => handleNamespaceChange(e.target.value)}
            placeholder={boot.signed_in ? `例如 work（当前 ${boot.namespace} 已登录）` : boot.namespace}
            spellCheck={false}
            autoComplete="off"
          />
          <span className="field-help">
            命名空间用来隔离不同账号的数据；首次使用这个名字会自动新建。
            {prepared ? (
              <>
                {" "}
                当前将登录到 <b>{prepared}</b>。
              </>
            ) : null}
          </span>
        </label>

        {passwordStage ? (
          <section className="pwd-stage">
            <h3>需要两步验证密码</h3>
            {passwordStage.hint ? (
              <p className="field-help">密码提示：{passwordStage.hint}</p>
            ) : (
              <p className="field-help">该账号开启了两步验证，请输入云密码。</p>
            )}
            <div className="row">
              <input
                className="input"
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder="两步验证密码"
                autoFocus
                disabled={disabled}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void submitPassword();
                }}
              />
              <button
                type="button"
                className="btn primary"
                onClick={() => void submitPassword()}
                disabled={disabled}
              >
                {busy === "password" ? "验证中…" : "验证"}
              </button>
            </div>
            <button
              type="button"
              className="link-btn"
              onClick={() => {
                setPasswordStage(null);
                setPassword("");
                resetFlows();
                setError(null);
                void api.loginCancel();
              }}
              disabled={disabled}
            >
              返回重新选择登录方式
            </button>
          </section>
        ) : (
          <>
            <div className="seg" role="tablist" aria-label="登录方式">
              {methods.map((m) => (
                <button
                  key={m.id}
                  type="button"
                  role="tab"
                  aria-selected={method === m.id}
                  className={`seg-item${method === m.id ? " active" : ""}`}
                  onClick={() => {
                    setMethod(m.id);
                    setError(null);
                    resetFlows();
                  }}
                  disabled={disabled}
                >
                  {m.label}
                </button>
              ))}
            </div>
            <p className="field-help tab-hint">{methods.find((m) => m.id === method)?.hint}</p>

            {method === "qr" ? (
              <section className="qr-panel">
                {qrUrl ? (
                  <div className="qr-box">
                    <div className={`qr-card${remaining === 0 ? " expired" : ""}`}>
                      <QRCodeSVG value={qrUrl} size={208} marginSize={1} level="M" fgColor="#0b1620" bgColor="#ffffff" />
                      {remaining === 0 ? <span className="qr-expired-mask">二维码已过期，正在刷新…</span> : null}
                    </div>
                    <div className="qr-meta">
                      <strong>用手机 Telegram 扫一扫</strong>
                      <span className="field-help">
                        设置 → 设备 → 连接设备，扫描后在手机上确认登录。
                        {remaining !== null ? ` 本二维码约 ${remaining} 秒后刷新。` : ""}
                      </span>
                    </div>
                  </div>
                ) : (
                  <div className="empty-inline">
                    <p>点击下方按钮生成登录二维码。</p>
                  </div>
                )}
                <div className="row end">
                  <button type="button" className="btn primary" onClick={() => void startQr()} disabled={disabled || qrRunning}>
                    {busy === "qr" ? "生成中…" : qrUrl ? "重新生成二维码" : "生成登录二维码"}
                  </button>
                </div>
              </section>
            ) : null}

            {method === "code" ? (
              <section className="code-panel">
                <label className="field">
                  <span className="field-label">手机号</span>
                  <input
                    className="input"
                    value={phone}
                    onChange={(e) => setPhone(e.target.value)}
                    placeholder="+86 13800000000"
                    spellCheck={false}
                    autoComplete="off"
                    disabled={disabled}
                  />
                </label>
                <div className="row">
                  <button type="button" className="btn" onClick={() => void sendCode()} disabled={disabled}>
                    {busy === "code-start" ? "发送中…" : codeSent ? "重新发送验证码" : "发送验证码"}
                  </button>
                </div>
                {codeSent ? (
                  <div className="row code-row">
                    <input
                      className="input"
                      value={code}
                      onChange={(e) => setCode(e.target.value)}
                      placeholder="输入登录验证码"
                      inputMode="numeric"
                      autoComplete="one-time-code"
                      disabled={disabled}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") void submitCode();
                      }}
                    />
                    <button type="button" className="btn primary" onClick={() => void submitCode()} disabled={disabled}>
                      {busy === "code-complete" ? "校验中…" : "提交并登录"}
                    </button>
                  </div>
                ) : null}
              </section>
            ) : null}

            {method === "desktop" ? (
              <section className="desktop-panel">
                <label className="field">
                  <span className="field-label">Telegram Desktop 目录（可留空自动探测）</span>
                  <input
                    className="input"
                    value={desktopPath}
                    onChange={(e) => {
                      setDesktopPath(e.target.value);
                      setTdata(null);
                    }}
                    placeholder="例如 C:\\Users\\你\\AppData\\Roaming\\Telegram Desktop\\tdata"
                    spellCheck={false}
                    autoComplete="off"
                    disabled={disabled}
                  />
                </label>
                <label className="field">
                  <span className="field-label">本地密码（没有设过就留空）</span>
                  <input
                    className="input"
                    type="password"
                    value={passcode}
                    onChange={(e) => setPasscode(e.target.value)}
                    placeholder="Telegram Desktop 本地密码"
                    disabled={disabled}
                  />
                </label>
                <div className="row">
                  <button type="button" className="btn" onClick={() => void inspectDesktop()} disabled={disabled}>
                    {busy === "inspect" ? "读取中…" : "读取 tdata 账号"}
                  </button>
                </div>
                {tdata ? (
                  <div className="tdata-result">
                    <p className="field-help">来源目录：{tdata.dir}</p>
                    <ul className="tdata-list">
                      {tdata.accounts.map((acc, idx) => (
                        <li key={`${acc.index}-${acc.user_id}`}>
                          <label className="tdata-item">
                            <input
                              type="radio"
                              name="tdata-account"
                              checked={tdata.selected === idx}
                              onChange={() => setTdata({ ...tdata, selected: idx })}
                              disabled={disabled}
                            />
                            <span>
                              账号槽位 #{acc.index}
                              <small>
                                user_id {acc.user_id} · 主数据中心 DC {acc.main_dc}
                              </small>
                            </span>
                          </label>
                        </li>
                      ))}
                    </ul>
                    <label className="checkbox">
                      <input
                        type="checkbox"
                        checked={logoutDesktop}
                        onChange={(e) => setLogoutDesktop(e.target.checked)}
                        disabled={disabled}
                      />
                      <span>导入后退出 Telegram Desktop 客户端上的该会话（防冲突）</span>
                    </label>
                    <div className="row end">
                      <button type="button" className="btn primary" onClick={() => void importDesktop()} disabled={disabled}>
                        {busy === "import" ? "导入中…" : "导入所选账号"}
                      </button>
                    </div>
                  </div>
                ) : null}
              </section>
            ) : null}
          </>
        )}

        {error ? (
          <div className="alert error" role="alert">
            {error}
          </div>
        ) : null}

        <footer className="wizard-foot">
          <span className="field-help">
            {prepared ? `当前命名空间：${prepared}` : "登录前会先确认命名空间可用"}
          </span>
          <button type="button" className="btn ghost" onClick={onClose} disabled={busy !== null}>
            取消
          </button>
        </footer>
      </div>
    </Modal>
  );
}
