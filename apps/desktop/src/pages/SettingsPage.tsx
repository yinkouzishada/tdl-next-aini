import { useCallback, useEffect, useState, type CSSProperties } from "react";
import { IconRefresh } from "../components/Icons";
import {
  ACCENTS,
  PRESETS,
  accentById,
  findPreset,
  getAppearance,
  setAppearance,
  subscribeAppearance,
  type AppearanceState,
  type ThemeMode,
} from "../lib/appearance";
import {
  api,
  errorText,
  type BootstrapInfo,
  type NetworkSettings,
  type TransferSettings,
} from "../lib/api";

interface SettingsPageProps {
  boot: BootstrapInfo | null;
  onToast: (text: string, kind?: "ok" | "error") => void;
  onShowOnboarding: () => void;
}

type ProxyMode = "auto" | "direct" | "manual";

const THEME_MODES: { id: ThemeMode; label: string }[] = [
  { id: "dark", label: "深色" },
  { id: "light", label: "浅色" },
  { id: "system", label: "跟随系统" },
];

const MODES: { id: ProxyMode; label: string; desc: string }[] = [
  { id: "auto", label: "跟随环境", desc: "读取启动时的 TDLN_PROXY；未设置则直连" },
  { id: "direct", label: "直连", desc: "强制不使用任何代理" },
  { id: "manual", label: "手动代理", desc: "填写 socks5:// 或 http:// 地址" },
];

function parseTuningNumber(raw: string, label: string): number {
  const value = Number(raw);
  if (!Number.isInteger(value) || value < 1 || value > 64) {
    throw new Error(`${label} 必须是 1–64 的整数`);
  }
  return value;
}

export default function SettingsPage({ boot, onToast, onShowOnboarding }: SettingsPageProps) {
  const [settings, setSettings] = useState<NetworkSettings | null>(null);
  const [mode, setMode] = useState<ProxyMode>("auto");
  const [url, setUrl] = useState("");
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [tuning, setTuning] = useState<TransferSettings | null>(null);
  const [threads, setThreads] = useState("4");
  const [limit, setLimit] = useState("2");
  const [poolSize, setPoolSize] = useState("8");
  const [adaptive, setAdaptive] = useState(true);
  const [tuningSaving, setTuningSaving] = useState(false);
  const [tuningError, setTuningError] = useState<string | null>(null);

  const [appearance, setAppearanceState] = useState<AppearanceState>(() => getAppearance());
  useEffect(() => subscribeAppearance(setAppearanceState), []);
  const activePreset = findPreset(appearance);
  const activeAccent = accentById(appearance.accent);
  const changeAppearance = (next: AppearanceState) => {
    setAppearance(next);
  };

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    setTuningError(null);
    try {
      const [info, transfer] = await Promise.all([
        api.getNetworkSettings(),
        api.getTransferSettings(),
      ]);
      setSettings(info);
      setMode(info.mode);
      setUrl(info.url);
      setTuning(transfer);
      setThreads(String(transfer.threads));
      setLimit(String(transfer.limit));
      setPoolSize(String(transfer.poolSize));
      setAdaptive(transfer.adaptive);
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

  const tuningDirty =
    tuning !== null &&
    (Number(threads) !== tuning.threads ||
      Number(limit) !== tuning.limit ||
      Number(poolSize) !== tuning.poolSize ||
      adaptive !== tuning.adaptive);

  const applyTuning = async () => {
    setTuningError(null);
    let nextThreads: number;
    let nextLimit: number;
    let nextPool: number;
    try {
      nextThreads = parseTuningNumber(threads, "每任务分块并发（threads）");
      nextLimit = parseTuningNumber(limit, "同时传输任务（limit）");
      nextPool = parseTuningNumber(poolSize, "每数据中心连接池（pool）");
    } catch (err) {
      setTuningError(errorText(err));
      return;
    }
    setTuningSaving(true);
    try {
      const info = await api.setTransferSettings({
        threads: nextThreads,
        limit: nextLimit,
        poolSize: nextPool,
        adaptive,
      });
      setTuning(info);
      setThreads(String(info.threads));
      setLimit(String(info.limit));
      setPoolSize(String(info.poolSize));
      setAdaptive(info.adaptive);
      const net = await api.getNetworkSettings();
      setSettings(net);
      onToast("传输调优已保存，引擎已按新并发配置重建连接");
    } catch (err) {
      setTuningError(errorText(err));
    } finally {
      setTuningSaving(false);
    }
  };

  const partSizeMb = settings ? (settings.partSize / 1024 / 1024).toFixed(2).replace(/0+$/, "").replace(/\.$/, "") : "—";

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>设置</h1>
          <p>网络代理、传输调优与运行信息。代理或并发修改保存后立即生效：引擎会用新配置重建连接，当前账号、队列与历史不受影响。</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn ghost" onClick={() => void load()} disabled={loading || saving || tuningSaving}>
            <IconRefresh size={16} />
            {loading ? "读取中…" : "刷新"}
          </button>
        </div>
      </div>

      <section className="card panel">
        <header className="panel-head">
          <div>
            <h3>外观</h3>
            <p className="field-help">
              官方预设一键切换深色 / 浅色与主题色；也可以单独挑选明暗模式和强调色，设置立即生效并保存在本机。
            </p>
          </div>
          <span className="appearance-current">
            {activePreset ? `预设 · ${activePreset.name}` : `自定义 · ${activeAccent.name}`}
          </span>
        </header>

        <div className="preset-grid" role="radiogroup" aria-label="官方外观预设">
          {PRESETS.map((preset) => {
            const accent = accentById(preset.accent);
            const active = appearance.mode === preset.mode && appearance.accent === preset.accent;
            return (
              <button
                key={preset.id}
                type="button"
                role="radio"
                aria-checked={active}
                className={`preset-card${active ? " active" : ""}`}
                style={{ "--pa": accent.a, "--pb": accent.b } as CSSProperties}
                onClick={() => changeAppearance({ mode: preset.mode, accent: preset.accent })}
                title={`${preset.name}（${preset.desc}）`}
              >
                <span className={`preset-preview ${preset.mode}`} aria-hidden="true">
                  <span className="pp-side">
                    <i />
                    <i />
                    <i />
                  </span>
                  <span className="pp-main">
                    <b className="pp-title" />
                    <span className="pp-card" />
                    <span className="pp-card" />
                    <em className="pp-btn" />
                  </span>
                </span>
                <span className="preset-meta">
                  <strong>{preset.name}</strong>
                  <small>{preset.desc}</small>
                </span>
              </button>
            );
          })}
        </div>

        <div className="appearance-row">
          <div className="appearance-control">
            <span className="field-label">明暗模式</span>
            <div className="seg" role="radiogroup" aria-label="明暗模式">
              {THEME_MODES.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  role="radio"
                  aria-checked={appearance.mode === item.id}
                  className={`seg-item${appearance.mode === item.id ? " active" : ""}`}
                  onClick={() => changeAppearance({ ...appearance, mode: item.id })}
                >
                  {item.label}
                </button>
              ))}
            </div>
          </div>
          <div className="appearance-control">
            <span className="field-label">主题色（{activeAccent.name}）</span>
            <div className="accent-row" role="radiogroup" aria-label="主题色">
              {ACCENTS.map((accent) => (
                <button
                  key={accent.id}
                  type="button"
                  role="radio"
                  aria-checked={appearance.accent === accent.id}
                  aria-label={accent.name}
                  title={accent.name}
                  className={`accent-dot${appearance.accent === accent.id ? " active" : ""}`}
                  style={{ background: `linear-gradient(135deg, ${accent.a}, ${accent.b})` }}
                  onClick={() => changeAppearance({ ...appearance, accent: accent.id })}
                />
              ))}
            </div>
          </div>
        </div>
      </section>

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
            <h3>传输调优</h3>
            <p className="field-help">
              分块并发下载、连接池与自适应限速。保存后引擎会重建连接，正在运行的任务可能暂停，可在「传输」页恢复续传。
            </p>
          </div>
          {tuning ? (
            <div className="proxy-current">
              <span className="proxy-label">分块大小</span>
              <strong>
                {(tuning.chunkSize / 1024 / 1024).toFixed(2).replace(/0+$/, "").replace(/\.$/, "")} MiB
              </strong>
            </div>
          ) : null}
        </header>

        {tuningError ? (
          <div className="alert error" role="alert">
            {tuningError}
          </div>
        ) : null}

        <div className="form-grid tuning-grid">
          <label className="field">
            <span className="field-label">每任务分块并发（threads）</span>
            <input
              className="input mono"
              type="number"
              min={1}
              max={64}
              step={1}
              value={threads}
              onChange={(e) => {
                setThreads(e.target.value);
                if (tuningError) setTuningError(null);
              }}
              disabled={tuningSaving || !tuning}
            />
            <span className="field-help">
              单个文件同时拉取的分块数，默认 {tuning?.defaultThreads ?? 4}，范围 1–64；慢慢加到 8–16 观察效果。
            </span>
          </label>
          <label className="field">
            <span className="field-label">同时传输任务（limit）</span>
            <input
              className="input mono"
              type="number"
              min={1}
              max={64}
              step={1}
              value={limit}
              onChange={(e) => {
                setLimit(e.target.value);
                if (tuningError) setTuningError(null);
              }}
              disabled={tuningSaving || !tuning}
            />
            <span className="field-help">
              同时运行的下载任务数，默认 {tuning?.defaultLimit ?? 2}，范围 1–64。
            </span>
          </label>
          <label className="field">
            <span className="field-label">每数据中心连接池（pool）</span>
            <input
              className="input mono"
              type="number"
              min={1}
              max={64}
              step={1}
              value={poolSize}
              onChange={(e) => {
                setPoolSize(e.target.value);
                if (tuningError) setTuningError(null);
              }}
              disabled={tuningSaving || !tuning}
            />
            <span className="field-help">
              每个数据中心的独立媒体连接数，默认 {tuning?.defaultPoolSize ?? 8}，范围 1–64。
            </span>
          </label>
        </div>

        <label className="check-line">
          <input
            type="checkbox"
            checked={adaptive}
            onChange={(e) => {
              setAdaptive(e.target.checked);
              if (tuningError) setTuningError(null);
            }}
            disabled={tuningSaving || !tuning}
          />
          <span>
            <strong>自适应限速（AIMD）</strong>
            ：遇到限流（FloodWait）、瞬断错误或延迟尖峰时自动减半并发，连续成功后逐步加回。
            当前网络抖动大或代理较慢时它可能把并发压到 1；关闭后固定按上面的 threads 并发，不再自动降速（仍会遵守 Telegram 的限流等待）。
          </span>
        </label>

        <div className="row between">
          <span className="field-help">
            保存位置：数据目录下的 <code>desktop.json</code>；当前生效值见下方运行信息。
          </span>
          <button
            type="button"
            className="btn primary"
            onClick={() => void applyTuning()}
            disabled={tuningSaving || loading || !tuning || !tuningDirty}
          >
            {tuningSaving ? "正在重建引擎…" : "保存调优并重连"}
          </button>
        </div>
      </section>

      <section className="card panel">
        <header className="panel-head">
          <div>
            <h3>运行信息</h3>
            <p className="field-help">
              来自引擎配置的只读信息；并发参数显示当前生效值，可在上方「传输调优」修改（启动时环境变量
              TDLN_* 作为初始值）。
            </p>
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
