import { useCallback, useEffect, useState } from "react";
import { IconRefresh } from "../components/Icons";
import { api, errorText, type BootstrapInfo, type NetworkSettings } from "../lib/api";

interface SettingsPageProps {
  boot: BootstrapInfo | null;
  onToast: (text: string, kind?: "ok" | "error") => void;
  onShowOnboarding: () => void;
}

type ProxyMode = "auto" | "direct" | "manual";

const MODES: { id: ProxyMode; label: string; desc: string }[] = [
  { id: "auto", label: "跟随环境", desc: "读取启动时的 TDLN_PROXY；未设置则直连" },
  { id: "direct", label: "直连", desc: "强制不使用任何代理" },
  { id: "manual", label: "手动代理", desc: "填写 socks5:// 或 http:// 地址" },
];

export default function SettingsPage({ boot, onToast, onShowOnboarding }: SettingsPageProps) {
  const [settings, setSettings] = useState<NetworkSettings | null>(null);
  const [mode, setMode] = useState<ProxyMode>("auto");
  const [url, setUrl] = useState("");
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const info = await api.getNetworkSettings();
      setSettings(info);
      setMode(info.mode);
      setUrl(info.url);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load, boot?.namespace]);

  const dirty = settings !== null && (mode !== settings.mode || (mode === "manual" && url.trim() !== settings.url));

  const apply = async () => {
    if (mode === "manual" && !url.trim()) {
      setError("请填写代理地址，例如 socks5://127.0.0.1:7890");
      return;
    }
    const input = mode === "auto" ? "" : mode === "direct" ? "direct" : url.trim();
    setSaving(true);
    setError(null);
    try {
      const info = await api.setNetworkProxy(input);
      setSettings(info);
      setMode(info.mode);
      setUrl(info.url);
      onToast("网络代理已保存，引擎已用新配置重建连接");
    } catch (err) {
      setError(errorText(err));
    } finally {
      setSaving(false);
    }
  };

  const partSizeMb = settings ? (settings.partSize / 1024 / 1024).toFixed(2).replace(/0+$/, "").replace(/\.$/, "") : "—";

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>设置</h1>
          <p>网络代理与运行信息。代理修改保存后立即生效：引擎会用新配置重建连接，当前账号、队列与历史不受影响。</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn ghost" onClick={() => void load()} disabled={loading || saving}>
            <IconRefresh size={16} />
            {loading ? "读取中…" : "刷新"}
          </button>
        </div>
      </div>

      <section className="card panel">
        <header className="panel-head">
          <div>
            <h3>网络代理</h3>
            <p className="field-help">桌面端所有 MTProto 连接都走这里的配置；修改后会立刻重建引擎连接。</p>
          </div>
          {settings ? (
            <div className="proxy-current">
              <span className="proxy-label">当前生效</span>
              <strong>{settings.effective}</strong>
            </div>
          ) : null}
        </header>

        {error ? (
          <div className="alert error" role="alert">
            {error}
          </div>
        ) : null}

        <div className="seg proxy-seg" role="radiogroup" aria-label="代理模式">
          {MODES.map((m) => (
            <button
              key={m.id}
              type="button"
              role="radio"
              aria-checked={mode === m.id}
              className={`seg-item${mode === m.id ? " active" : ""}`}
              onClick={() => setMode(m.id)}
              disabled={saving}
              title={m.desc}
            >
              {m.label}
            </button>
          ))}
        </div>
        <p className="field-help">{MODES.find((m) => m.id === mode)?.desc}。</p>

        {mode === "manual" ? (
          <label className="field">
            <span className="field-label">代理地址</span>
            <input
              className="input mono"
              value={url}
              onChange={(e) => {
                setUrl(e.target.value);
                if (error) setError(null);
              }}
              placeholder="socks5://127.0.0.1:7890 或 http://127.0.0.1:7890"
              spellCheck={false}
              autoComplete="off"
              disabled={saving}
            />
            <span className="field-help">
              支持 socks5://、socks5h://（远程 DNS）、http:// 与 https://；认证信息可写成 socks5://user:pass@host:port。
            </span>
          </label>
        ) : null}

        {mode === "auto" && settings ? (
          <div className="info-line">
            <span>启动环境变量 TDLN_PROXY 解析结果：</span>
            <code>{settings.envProxy}</code>
          </div>
        ) : null}

        <div className="row between">
          <span className="field-help">
            保存位置：数据目录下的 <code>desktop.json</code>，下次启动自动沿用。
          </span>
          <button
            type="button"
            className="btn primary"
            onClick={() => void apply()}
            disabled={saving || loading || !settings || !dirty}
          >
            {saving ? "正在重建连接…" : "保存并重连"}
          </button>
        </div>
      </section>

      <section className="card panel">
        <header className="panel-head">
          <div>
            <h3>运行信息</h3>
            <p className="field-help">来自引擎配置的只读信息；并发参数当前由默认值或 TDLN_* 环境变量决定。</p>
          </div>
        </header>
        {settings ? (
          <dl className="info-grid">
            <div>
              <dt>数据目录</dt>
              <dd className="mono-cell">{settings.dataDir}</dd>
            </div>
            <div>
              <dt>当前命名空间</dt>
              <dd>
                <code>{settings.namespace}</code>
              </dd>
            </div>
            <div>
              <dt>桌面端版本</dt>
              <dd>v{settings.version}</dd>
            </div>
            <div>
              <dt>分块大小</dt>
              <dd>{partSizeMb} MiB</dd>
            </div>
            <div>
              <dt>每任务分块并发（threads）</dt>
              <dd>{settings.threads}</dd>
            </div>
            <div>
              <dt>同时传输任务（limit）</dt>
              <dd>{settings.limit}</dd>
            </div>
            <div>
              <dt>每数据中心连接池（pool）</dt>
              <dd>{settings.poolSize}</dd>
            </div>
            <div>
              <dt>登录状态</dt>
              <dd>{boot ? (boot.signed_in ? "已登录" : "未登录") : "读取中…"}</dd>
            </div>
          </dl>
        ) : (
          <div className="empty-inline">
            <p>{loading ? "正在读取运行信息…" : "暂无运行信息。"}</p>
          </div>
        )}
      </section>

      <section className="card panel">
        <header className="panel-head">
          <div>
            <h3>新手引导</h3>
            <p className="field-help">重新查看登录方式、下载与队列、上传/转发/推流的功能介绍。</p>
          </div>
          <button type="button" className="btn" onClick={onShowOnboarding}>
            重新打开引导
          </button>
        </header>
      </section>
    </div>
  );
}
