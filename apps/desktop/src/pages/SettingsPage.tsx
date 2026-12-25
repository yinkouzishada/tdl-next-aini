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
  type TransferSettingsUpdate,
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

const LIMIT_QUICK_PICKS = [2, 4, 8, 10, 15, 20];

interface DownloadPreset {
  id: "balanced" | "fast" | "extreme";
  name: string;
  desc: string;
  limit: number;
  threads: number;
  adaptive: boolean;
  obeyQueueHints: boolean;
}

const DOWNLOAD_PRESETS: DownloadPreset[] = [
  {
    id: "balanced",
    name: "均衡",
    desc: "4 个文件 · 8 线程 · AIMD 开",
    limit: 4,
    threads: 8,
    adaptive: true,
    obeyQueueHints: false,
  },
  {
    id: "fast",
    name: "高速",
    desc: "10 个文件 · 16 线程 · AIMD 关",
    limit: 10,
    threads: 16,
    adaptive: false,
    obeyQueueHints: false,
  },
  {
    id: "extreme",
    name: "极限",
    desc: "20 个文件 · 16 线程 · AIMD 关",
    limit: 20,
    threads: 16,
    adaptive: false,
    obeyQueueHints: false,
  },
];

function autoPoolFor(limitRaw: string, threadsRaw: string, backupRaw: string): number | null {
  const limit = Number(limitRaw);
  const threads = Number(threadsRaw);
  const backup = Number(backupRaw);
  if (![limit, threads, backup].every((n) => Number.isInteger(n) && n >= 1 && n <= 64)) return null;
  const streams = (limit + backup) * threads;
  return Math.min(64, Math.max(16, Math.ceil(streams / 8)));
}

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
  const [threads, setThreads] = useState("16");
  const [limit, setLimit] = useState("10");
  const [poolAuto, setPoolAuto] = useState(true);
  const [poolSize, setPoolSize] = useState("40");
  const [adaptive, setAdaptive] = useState(false);
  const [backupFollow, setBackupFollow] = useState(true);
  const [backupWorkers, setBackupWorkers] = useState("10");
  const [obeyQueueHints, setObeyQueueHints] = useState(false);
  const [tuningSaving, setTuningSaving] = useState(false);
  const [tuningError, setTuningError] = useState<string | null>(null);

  const syncTuning = useCallback((transfer: TransferSettings) => {
    setTuning(transfer);
    setThreads(String(transfer.threads));
    setLimit(String(transfer.limit));
    setPoolAuto(transfer.poolAuto);
    setPoolSize(String(transfer.poolSize));
    setAdaptive(transfer.adaptive);
    setBackupFollow(transfer.backupFollowsMain);
    setBackupWorkers(String(transfer.backupWorkers));
    setObeyQueueHints(transfer.obeyAppConfigQueue);
  }, []);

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
      syncTuning(transfer);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoading(false);
    }
  }, [syncTuning]);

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

  const backupEffectiveText = backupFollow ? limit : backupWorkers;
  const autoPool = autoPoolFor(limit, threads, backupEffectiveText);
  const poolDisplay = poolAuto ? (autoPool !== null ? String(autoPool) : "—") : poolSize;

  const tuningDirty =
    tuning !== null &&
    (Number(threads) !== tuning.threads ||
      Number(limit) !== tuning.limit ||
      poolAuto !== tuning.poolAuto ||
      (!poolAuto && Number(poolSize) !== tuning.poolSize) ||
      (poolAuto && autoPool !== null && autoPool !== tuning.poolSize) ||
      adaptive !== tuning.adaptive ||
      backupFollow !== tuning.backupFollowsMain ||
      (!backupFollow && Number(backupWorkers) !== tuning.backupWorkers) ||
      obeyQueueHints !== tuning.obeyAppConfigQueue);

  const saveTuning = async (next: TransferSettingsUpdate, toastText: string): Promise<boolean> => {
    setTuningError(null);
    setTuningSaving(true);
    try {
      const info = await api.setTransferSettings(next);
      syncTuning(info);
      const net = await api.getNetworkSettings();
      setSettings(net);
      onToast(toastText);
      return true;
    } catch (err) {
      setTuningError(errorText(err));
      return false;
    } finally {
      setTuningSaving(false);
    }
  };

  const applyTuning = async () => {
    setTuningError(null);
    let nextThreads: number;
    let nextLimit: number;
    let nextPool: number;
    let nextBackup: number;
    try {
      nextThreads = parseTuningNumber(threads, "每文件分块并发（threads）");
      nextLimit = parseTuningNumber(limit, "同时下载个数");
      if (!poolAuto) nextPool = parseTuningNumber(poolSize, "每数据中心连接池（pool）");
      else {
        const auto = autoPoolFor(limit, threads, backupFollow ? limit : backupWorkers);
        if (auto === null) throw new Error("自动连接池参数无效（同时下载个数、threads、备份并发需为 1–64）");
        nextPool = auto;
      }
      nextBackup = backupFollow ? nextLimit : parseTuningNumber(backupWorkers, "备份同时下载媒体数");
    } catch (err) {
      setTuningError(errorText(err));
      return;
    }
    await saveTuning(
      {
        threads: nextThreads,
        limit: nextLimit,
        poolSize: nextPool,
        adaptive,
        backupWorkers: nextBackup,
        backupFollowsMain: backupFollow,
        poolAuto,
        obeyAppConfigQueue: obeyQueueHints,
      },
      "下载并发已保存，引擎已按新并发配置重建连接",
    );
  };

  const applyPreset = async (preset: DownloadPreset) => {
    await saveTuning(
      {
        threads: preset.threads,
        limit: preset.limit,
        poolSize: 16,
        adaptive: preset.adaptive,
        backupWorkers: preset.limit,
        backupFollowsMain: true,
        poolAuto: true,
        obeyAppConfigQueue: preset.obeyQueueHints,
      },
      `已套用「${preset.name}」预设并重建连接`,
    );
  };

  const presetActive = (preset: DownloadPreset) =>
    tuning !== null &&
    Number(limit) === preset.limit &&
    Number(threads) === preset.threads &&
    adaptive === preset.adaptive &&
    poolAuto &&
    backupFollow &&
    obeyQueueHints === preset.obeyQueueHints;

  const partSizeMb = settings ? (settings.partSize / 1024 / 1024).toFixed(2).replace(/0+$/, "").replace(/\.$/, "") : "—";

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>设置</h1>
          <p>外观、网络代理、下载并发与运行信息。代理或并发修改保存后立即生效：引擎会用新配置重建连接，当前账号、队列与历史不受影响。</p>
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
            <h3>下载并发</h3>
            <p className="field-help">
              同时下载个数、备份并发、单文件分块并发与连接池共同决定下载速度；还可一键套用预设。保存后引擎会重建连接，正在运行的任务可能暂停，可在「传输」页恢复续传。
            </p>
          </div>
          {tuning ? (
            <span className={`appearance-current${tuning.obeyAppConfigQueue ? "" : " fast"}`}>
              {tuning.obeyAppConfigQueue ? "遵守 Telegram 队列建议" : "用户设置优先"}
            </span>
          ) : null}
        </header>

        {tuning ? (
          <div className="download-presets" role="group" aria-label="下载并发预设">
            {DOWNLOAD_PRESETS.map((preset) => (
              <button
                key={preset.id}
                type="button"
                className={`download-preset${presetActive(preset) ? " active" : ""}`}
                onClick={() => void applyPreset(preset)}
                disabled={tuningSaving}
              >
                <strong>{preset.name}</strong>
                <span>{preset.desc}</span>
              </button>
            ))}
          </div>
        ) : null}
        <p className="field-help preset-note">
          预设会立即保存并重建连接；「高速 / 极限」并发较高，可能触发 Telegram 限流等待（FloodWait），建议先试「高速」，稳定后再升「极限」。右侧也按你的环境显示 Telegram 当前队列建议：小文件 {tuning?.appConfigHintSmall ?? 5} / 大文件 {tuning?.appConfigHintLarge ?? 2}。
        </p>

        {tuningError ? (
          <div className="alert error" role="alert">
            {tuningError}
          </div>
        ) : null}

        <div className="form-grid tuning-grid">
          <label className="field">
            <span className="field-label">同时下载个数</span>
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
            <div className="quick-picks" role="group" aria-label="同时下载个数快捷值">
              {LIMIT_QUICK_PICKS.map((n) => (
                <button
                  key={n}
                  type="button"
                  className={`quick-pick${Number(limit) === n ? " active" : ""}`}
                  onClick={() => {
                    setLimit(String(n));
                    if (backupFollow) setBackupWorkers(String(n));
                    if (tuningError) setTuningError(null);
                  }}
                  disabled={tuningSaving || !tuning}
                >
                  {n}
                </button>
              ))}
            </div>
            <span className="field-help">
              同时运行的下载文件数（1–64）；不再被 Telegram 的 5 / 2 队列建议卡住（除非打开下方开关）。
            </span>
          </label>

          <label className="field">
            <span className="field-label">备份同时下载媒体数</span>
            <input
              className="input mono"
              type="number"
              min={1}
              max={64}
              step={1}
              value={backupFollow ? limit : backupWorkers}
              onChange={(e) => {
                setBackupWorkers(e.target.value);
                if (tuningError) setTuningError(null);
              }}
              disabled={tuningSaving || !tuning || backupFollow}
            />
            <span className="check-inline">
              <input
                type="checkbox"
                checked={backupFollow}
                onChange={(e) => {
                  setBackupFollow(e.target.checked);
                  if (!e.target.checked) setBackupWorkers(limit);
                  if (tuningError) setTuningError(null);
                }}
                disabled={tuningSaving || !tuning}
              />
              跟随「同时下载个数」
            </span>
            <span className="field-help">
              备份导出时同时下载的媒体文件数（1–64）；不占普通下载名额，默认跟随主设置。
            </span>
          </label>

          <label className="field">
            <span className="field-label">每文件分块并发（threads）</span>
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
              单个文件同时拉取的分块数（1–64），默认 16；单文件下载速度主要靠它。
            </span>
          </label>

          <div className="field">
            <span className="field-label">每数据中心连接池（pool）</span>
            <input
              className="input mono"
              type="number"
              min={1}
              max={64}
              step={1}
              value={poolDisplay}
              onChange={(e) => {
                setPoolSize(e.target.value);
                if (tuningError) setTuningError(null);
              }}
              disabled={tuningSaving || !tuning || poolAuto}
            />
            <span className="check-inline">
              <input
                type="checkbox"
                checked={poolAuto}
                onChange={(e) => {
                  setPoolAuto(e.target.checked);
                  if (!e.target.checked) setPoolSize(String(tuning?.poolSize ?? 16));
                  if (tuningError) setTuningError(null);
                }}
                disabled={tuningSaving || !tuning}
              />
              自动（按并发数 × threads ÷ 8，取 16–64）
            </span>
            <span className="field-help">
              每个数据中心的独立媒体连接数；自动值 = max(16, (同时下载 + 备份并发) × threads ÷ 8)，上限 64。
            </span>
          </div>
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
            高速/极限预设默认关闭；关闭后固定按上面的 threads 并发，不再因延迟抖动自动降速（仍会遵守 Telegram 的限流等待）。
          </span>
        </label>

        <label className="check-line">
          <input
            type="checkbox"
            checked={obeyQueueHints}
            onChange={(e) => {
              setObeyQueueHints(e.target.checked);
              if (tuningError) setTuningError(null);
            }}
            disabled={tuningSaving || !tuning}
          />
          <span>
            <strong>遵守 Telegram 队列建议</strong>
            ：开启时按 Telegram 返回的建议（小文件 {tuning?.appConfigHintSmall ?? 5} 个 / 大文件 {tuning?.appConfigHintLarge ?? 2} 个）额外限制同时下载数；
            关闭时以「同时下载个数」为准，只保留 FloodWait 冷却等待。
          </span>
        </label>

        <div className="row between">
          <span className="field-help">
            保存位置：数据目录下的 <code>desktop.json</code>；当前生效值见下方运行信息。分块大小固定为{' '}
            {partSizeMb} MiB（协议层受 grammers-mtproto 帧上限约束）。
          </span>
          <button
            type="button"
            className="btn primary"
            onClick={() => void applyTuning()}
            disabled={tuningSaving || loading || !tuning || !tuningDirty}
          >
            {tuningSaving ? "正在重建引擎…" : "保存并重建连接"}
          </button>
        </div>
      </section>

      <section className="card panel">
        <header className="panel-head">
          <div>
            <h3>运行信息</h3>
            <p className="field-help">
              来自引擎配置的只读信息；并发参数显示当前生效值，可在上方「下载并发」修改（启动时环境变量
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
              <dt>同时下载个数</dt>
              <dd>{settings.limit}</dd>
            </div>
            <div>
              <dt>备份同时下载媒体数</dt>
              <dd>{tuning ? (tuning.backupFollowsMain ? `${tuning.backupWorkers}（跟随主设置）` : tuning.backupWorkers) : settings.limit}</dd>
            </div>
            <div>
              <dt>每文件分块并发（threads）</dt>
              <dd>{settings.threads}</dd>
            </div>
            <div>
              <dt>每数据中心连接池（pool）</dt>
              <dd>
                {settings.poolSize}
                {tuning?.poolAuto ? "（自动）" : ""}
              </dd>
            </div>
            <div>
              <dt>Telegram 队列建议</dt>
              <dd>
                小文件 {tuning?.appConfigHintSmall ?? 5} / 大文件 {tuning?.appConfigHintLarge ?? 2}
                {tuning ? (tuning.obeyAppConfigQueue ? "（已遵守）" : "（未启用，按用户设置）") : ""}
              </dd>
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
