import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { IconRefresh } from "../components/Icons";
import ServePanel from "../components/ServePanel";
import {
  api,
  errorText,
  type BootstrapInfo,
  type DownloadDefaults,
  type DownloadFinished,
  type DownloadPreview,
  type DownloadRequest,
} from "../lib/api";
import {
  baseName,
  formatBytes,
  formatEta,
  formatSpeed,
  progressPercent,
  transferStateLabel,
} from "../lib/format";

interface DownloadPageProps {
  boot: BootstrapInfo | null;
  onGoAccounts: () => void;
  onToast: (text: string, kind?: "ok" | "error") => void;
}

interface TaskView {
  taskId: string;
  namespace: string;
  destination: string;
  state: string;
  bytesDone: number;
  totalBytes: number;
  bytesPerSec: number;
  etaSeconds: number | null;
  activeWorkers: number;
  targetWorkers: number;
  updatedAtMs: number;
}

interface EngineEventPayload {
  TaskAdded?: {
    task_id: string;
    namespace: string;
    kind: string;
    total_bytes: number;
    destination?: string | null;
  };
  TaskStateChanged?: {
    task_id: string;
    from?: string | null;
    to: string;
    reason?: string | null;
  };
  TaskDestinationChanged?: {
    task_id: string;
    namespace: string;
    destination?: string | null;
  };
  TransferProgress?: {
    task_id: string;
    namespace: string;
    kind: string;
    state: string;
    bytes_done: number;
    total_bytes: number;
    bytes_per_sec: number;
    eta_seconds?: number | null;
    active_workers: number;
    target_workers: number;
    updated_at_ms: number;
  };
  RateLimitWait?: {
    task_id?: string | null;
    wait_seconds: number;
    premium: boolean;
  };
}

const ACTIVE_STATES = new Set(["Queued", "Resolving", "Running", "WaitingRateLimit"]);

function newTask(taskId: string, namespace: string): TaskView {
  return {
    taskId,
    namespace,
    destination: "",
    state: "Queued",
    bytesDone: 0,
    totalBytes: 0,
    bytesPerSec: 0,
    etaSeconds: null,
    activeWorkers: 0,
    targetWorkers: 0,
    updatedAtMs: 0,
  };
}

export default function DownloadPage({ boot, onGoAccounts, onToast }: DownloadPageProps) {
  const namespace = boot?.namespace ?? null;
  const signedIn = boot?.signed_in ?? false;

  const [defaults, setDefaults] = useState<DownloadDefaults | null>(null);
  const [defaultsError, setDefaultsError] = useState<string | null>(null);

  // form
  const [sourcesText, setSourcesText] = useState("");
  const [dir, setDir] = useState("");
  const [template, setTemplate] = useState("");
  const [includeExts, setIncludeExts] = useState("");
  const [excludeExts, setExcludeExts] = useState("");
  const [mimeFilters, setMimeFilters] = useState("");
  const [minMb, setMinMb] = useState("");
  const [maxMb, setMaxMb] = useState("");
  const [group, setGroup] = useState(false);
  const [skipSame, setSkipSame] = useState(false);
  const [overwrite, setOverwrite] = useState(false);
  const [rewriteExt, setRewriteExt] = useState(false);
  const [desc, setDesc] = useState(false);
  const [restart, setRestart] = useState(false);
  const [takeout, setTakeout] = useState(false);

  const [formError, setFormError] = useState<string | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [preview, setPreview] = useState<DownloadPreview | null>(null);
  const [starting, setStarting] = useState(false);

  const [activeJob, setActiveJob] = useState<{ jobId: string; startedAt: number } | null>(null);
  const [tasks, setTasks] = useState<Record<string, TaskView>>({});
  const [finished, setFinished] = useState<DownloadFinished | null>(null);

  const activeJobIdRef = useRef<string | null>(null);

  const loadDefaults = useCallback(async () => {
    setDefaultsError(null);
    try {
      const info = await api.downloadDefaults();
      setDefaults(info);
    } catch (err) {
      setDefaultsError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void loadDefaults();
    setPreview(null);
    setFormError(null);
  }, [namespace, loadDefaults]);

  const finishJob = useCallback(
    (payload: DownloadFinished) => {
      if (activeJobIdRef.current !== payload.jobId) return;
      activeJobIdRef.current = null;
      setActiveJob(null);
      setTasks({});
      setFinished(payload);
      if (payload.ok) {
        const count = payload.completed.length;
        onToast(
          count > 0 ? `下载完成：成功 ${count} 个文件` : "下载完成：没有新文件需要下载",
          "ok",
        );
      } else {
        onToast(payload.error ?? "下载失败", "error");
      }
    },
    [onToast],
  );

  useEffect(() => {
    const dispose: Array<() => void> = [];
    void listen<EngineEventPayload>("engine://event", (event) => {
      const payload = event.payload;
      if (payload.TaskAdded) {
        const added = payload.TaskAdded;
        setTasks((prev) => ({
          ...prev,
          [added.task_id]: {
            ...(prev[added.task_id] ?? newTask(added.task_id, added.namespace)),
            namespace: added.namespace,
            totalBytes: added.total_bytes,
            destination: added.destination ?? prev[added.task_id]?.destination ?? "",
          },
        }));
      }
      if (payload.TaskDestinationChanged) {
        const changed = payload.TaskDestinationChanged;
        setTasks((prev) => {
          const existing = prev[changed.task_id];
          if (!existing) return prev;
          return {
            ...prev,
            [changed.task_id]: { ...existing, destination: changed.destination ?? existing.destination },
          };
        });
      }
      if (payload.TransferProgress) {
        const p = payload.TransferProgress;
        setTasks((prev) => {
          const existing = prev[p.task_id] ?? newTask(p.task_id, p.namespace);
          return {
            ...prev,
            [p.task_id]: {
              ...existing,
              namespace: p.namespace,
              state: p.state,
              bytesDone: p.bytes_done,
              totalBytes: p.total_bytes || existing.totalBytes,
              bytesPerSec: p.bytes_per_sec,
              etaSeconds: p.eta_seconds ?? null,
              activeWorkers: p.active_workers,
              targetWorkers: p.target_workers,
              updatedAtMs: p.updated_at_ms,
            },
          };
        });
      }
      if (payload.TaskStateChanged) {
        const s = payload.TaskStateChanged;
        setTasks((prev) => {
          const existing = prev[s.task_id];
          if (!existing) return prev;
          return {
            ...prev,
            [s.task_id]: {
              ...existing,
              state: s.to,
              bytesPerSec: s.to === "Running" ? existing.bytesPerSec : 0,
            },
          };
        });
      }
    })
      .then((un) => dispose.push(un))
      .catch(() => undefined);

    void listen<DownloadFinished>("download://finished", (event) => {
      finishJob(event.payload);
    })
      .then((un) => dispose.push(un))
      .catch(() => undefined);

    return () => {
      for (const un of dispose) un();
    };
  }, [finishJob]);

  // Fallback poll: catches a finish event that arrived before the listener was attached.
  useEffect(() => {
    if (!activeJob) return;
    const jobId = activeJob.jobId;
    const timer = window.setInterval(() => {
      void api
        .getDownloadJob(jobId)
        .then((payload) => {
          if (payload) finishJob(payload);
        })
        .catch(() => undefined);
    }, 1500);
    return () => window.clearInterval(timer);
  }, [activeJob, finishJob]);

  const visibleTasks = useMemo(() => {
    return Object.values(tasks)
      .filter((t) => (namespace === null ? true : t.namespace === namespace))
      .filter((t) => ACTIVE_STATES.has(t.state))
      .sort((a, b) => a.updatedAtMs - b.updatedAtMs);
  }, [tasks, namespace]);

  const aggregate = useMemo(() => {
    let done = 0;
    let total = 0;
    let speed = 0;
    for (const t of visibleTasks) {
      done += t.bytesDone;
      total += t.totalBytes;
      speed += t.bytesPerSec;
    }
    return { done, total, speed, percent: progressPercent(done, total) };
  }, [visibleTasks]);

  const buildRequest = (): DownloadRequest => {
    const sources = sourcesText
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    if (sources.length === 0) {
      throw new Error("请至少填写一个 Telegram 消息链接或导出 JSON 文件路径");
    }
    const parseMb = (raw: string, label: string): number | null => {
      const value = raw.trim();
      if (!value) return null;
      const num = Number(value);
      if (!Number.isFinite(num) || num < 0) {
        throw new Error(`${label}必须是大于等于 0 的数字（单位 MB）`);
      }
      return Math.round(num * 1024 * 1024);
    };
    const minSize = parseMb(minMb, "最小大小");
    const maxSize = parseMb(maxMb, "最大大小");
    if (minSize !== null && maxSize !== null && minSize > maxSize) {
      throw new Error("最小大小不能大于最大大小");
    }
    return {
      sources,
      dir: dir.trim() || null,
      template: template.trim() || null,
      includeExts: includeExts.trim() ? [includeExts.trim()] : [],
      excludeExts: excludeExts.trim() ? [excludeExts.trim()] : [],
      mimeFilters: mimeFilters.trim() ? [mimeFilters.trim()] : [],
      minSize,
      maxSize,
      rewriteExt,
      skipSame,
      desc,
      takeout,
      group,
      restart,
      overwrite,
    };
  };

  const runPreview = async () => {
    setFormError(null);
    let req: DownloadRequest;
    try {
      req = buildRequest();
    } catch (err) {
      setFormError(errorText(err));
      return;
    }
    setPreviewing(true);
    try {
      const result = await api.previewDownload(req);
      setPreview(result);
    } catch (err) {
      setFormError(errorText(err));
      setPreview(null);
    } finally {
      setPreviewing(false);
    }
  };

  const startDownload = async () => {
    setFormError(null);
    let req: DownloadRequest;
    try {
      req = buildRequest();
    } catch (err) {
      setFormError(errorText(err));
      return;
    }
    setStarting(true);
    try {
      const started = await api.startDownload(req);
      activeJobIdRef.current = started.jobId;
      setFinished(null);
      setTasks({});
      setActiveJob({ jobId: started.jobId, startedAt: Date.now() });
      onToast("已开始下载");
    } catch (err) {
      setFormError(errorText(err));
    } finally {
      setStarting(false);
    }
  };

  const cancelJob = async () => {
    if (!activeJob) return;
    try {
      await api.cancelDownload(activeJob.jobId);
      onToast("正在取消下载…");
    } catch (err) {
      onToast(errorText(err), "error");
    }
  };

  const formDisabled = starting || previewing;

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>新建下载</h1>
          <p>粘贴消息链接或导出文件，可先预览计划（不落盘），再开始下载；支持过滤、相册与断点续传。</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn ghost" onClick={() => void loadDefaults()}>
            <IconRefresh size={16} />
            刷新默认值
          </button>
          <button type="button" className="btn ghost" onClick={() => void runPreview()} disabled={formDisabled}>
            {previewing ? "解析中…" : "预览计划"}
          </button>
          <button type="button" className="btn primary" onClick={() => void startDownload()} disabled={formDisabled || activeJob !== null}>
            {starting ? "启动中…" : activeJob ? "下载进行中…" : "开始下载"}
          </button>
        </div>
      </div>

      {!signedIn ? (
        <div className="alert warn" role="status">
          <span>
            当前命名空间 {namespace ?? "default"} 尚未登录，预览和下载都需要已登录账号。
          </span>
          <button type="button" className="link-btn inline-link" onClick={onGoAccounts}>
            去账号页登录
          </button>
        </div>
      ) : null}

      {defaultsError ? (
        <div className="alert error" role="alert">
          读取默认配置失败：{defaultsError}
        </div>
      ) : null}

      <ServePanel signedIn={signedIn} namespace={namespace} onToast={onToast} />

      <form className="card download-form" onSubmit={(e) => e.preventDefault()}>
        <section className="form-section">
          <div className="form-section-head">
            <h3>下载来源</h3>
            <span className="field-help">每行一个来源</span>
          </div>
          <textarea
            className="textarea"
            rows={4}
            value={sourcesText}
            onChange={(e) => {
              setSourcesText(e.target.value);
              if (formError) setFormError(null);
            }}
            placeholder={"https://t.me/频道名/123\nhttps://t.me/c/1234567890/45\nC:\\Users\\你\\tdl-export.json"}
            spellCheck={false}
            disabled={formDisabled}
          />
          <span className="field-help">
            Telegram 消息链接（公开频道/群、私有链接）或 <code>tdln chat export</code> 导出的 JSON 路径；一个链接若是相册，勾选「展开相册」可一次取多文件。
          </span>
        </section>

        <section className="form-section">
          <div className="form-section-head">
            <h3>保存位置</h3>
          </div>
          <div className="form-grid">
            <label className="field span-2">
              <span className="field-label">保存目录</span>
              <input
                className="input"
                value={dir}
                onChange={(e) => setDir(e.target.value)}
                placeholder={defaults?.defaultDir ?? "留空使用默认下载目录"}
                spellCheck={false}
                disabled={formDisabled}
              />
            </label>
            <label className="field span-2">
              <span className="field-label">文件名模板（留空使用默认模板）</span>
              <input
                className="input mono"
                value={template}
                onChange={(e) => setTemplate(e.target.value)}
                placeholder={defaults?.template ?? "默认模板"}
                spellCheck={false}
                disabled={formDisabled}
              />
              <span className="field-help">模板会对路径做安全校验，不会逃出保存目录。</span>
            </label>
          </div>
        </section>

        <section className="form-section">
          <div className="form-section-head">
            <h3>过滤</h3>
            <span className="field-help">全部可选，留空即不过滤</span>
          </div>
          <div className="form-grid">
            <label className="field">
              <span className="field-label">只下载这些扩展名</span>
              <input
                className="input"
                value={includeExts}
                onChange={(e) => setIncludeExts(e.target.value)}
                placeholder="mp4, mkv, pdf"
                spellCheck={false}
                disabled={formDisabled}
              />
            </label>
            <label className="field">
              <span className="field-label">排除这些扩展名</span>
              <input
                className="input"
                value={excludeExts}
                onChange={(e) => setExcludeExts(e.target.value)}
                placeholder="jpg, txt"
                spellCheck={false}
                disabled={formDisabled}
              />
            </label>
            <label className="field">
              <span className="field-label">MIME 前缀</span>
              <input
                className="input"
                value={mimeFilters}
                onChange={(e) => setMimeFilters(e.target.value)}
                placeholder="video/, image/png"
                spellCheck={false}
                disabled={formDisabled}
              />
            </label>
            <div className="field">
              <span className="field-label">文件大小范围（MB）</span>
              <div className="row">
                <input
                  className="input"
                  value={minMb}
                  onChange={(e) => setMinMb(e.target.value)}
                  placeholder="最小"
                  inputMode="decimal"
                  disabled={formDisabled}
                />
                <span className="range-sep">至</span>
                <input
                  className="input"
                  value={maxMb}
                  onChange={(e) => setMaxMb(e.target.value)}
                  placeholder="最大"
                  inputMode="decimal"
                  disabled={formDisabled}
                />
              </div>
            </div>
          </div>
          <span className="field-help">「只下载」与「排除」互斥；大小范围对未知大小的文件直接排除。</span>
        </section>

        <section className="form-section">
          <div className="form-section-head">
            <h3>选项</h3>
          </div>
          <div className="option-grid">
            <label className="check-chip">
              <input type="checkbox" checked={group} onChange={(e) => setGroup(e.target.checked)} disabled={formDisabled} />
              <span>
                展开相册
                <small>一个链接是相册时下载全部条目</small>
              </span>
            </label>
            <label className="check-chip">
              <input type="checkbox" checked={skipSame} onChange={(e) => setSkipSame(e.target.checked)} disabled={formDisabled} />
              <span>
                跳过同名同大小文件
                <small>已存在的同名等大文件不再下载</small>
              </span>
            </label>
            <label className="check-chip">
              <input type="checkbox" checked={overwrite} onChange={(e) => setOverwrite(e.target.checked)} disabled={formDisabled} />
              <span>
                覆盖已存在文件
                <small>允许替换目标位置的旧文件</small>
              </span>
            </label>
            <label className="check-chip">
              <input type="checkbox" checked={rewriteExt} onChange={(e) => setRewriteExt(e.target.checked)} disabled={formDisabled} />
              <span>
                按类型修正扩展名
                <small>依 MIME 推导扩展名，不覆盖已有文件</small>
              </span>
            </label>
            <label className="check-chip">
              <input type="checkbox" checked={desc} onChange={(e) => setDesc(e.target.checked)} disabled={formDisabled} />
              <span>
                按消息 ID 倒序
                <small>从新到旧排队下载</small>
              </span>
            </label>
            <label className="check-chip">
              <input type="checkbox" checked={restart} onChange={(e) => setRestart(e.target.checked)} disabled={formDisabled} />
              <span>
                忽略续传进度重新下载
                <small>关闭时默认自动断点续传</small>
              </span>
            </label>
            <label className="check-chip">
              <input type="checkbox" checked={takeout} onChange={(e) => setTakeout(e.target.checked)} disabled={formDisabled} />
              <span>
                使用 Takeout 会话
                <small>批量拉取历史时降低限流风险（不支持预览）</small>
              </span>
            </label>
          </div>
        </section>

        {formError ? (
          <div className="alert error" role="alert">
            {formError}
          </div>
        ) : null}
      </form>

      {preview ? (
        <section className="card panel">
          <header className="panel-head">
            <div>
              <h3>预览结果</h3>
              <p className="field-help">仅解析元数据与目标路径，未创建文件、未写入任务队列。</p>
            </div>
            <div className="stat-row">
              <span className="stat">
                <b>{preview.items.length}</b> 计划下载
              </span>
              <span className="stat">
                <b>{preview.skippedExisting}</b> 跳过已存在
              </span>
              <span className="stat">
                <b>{preview.skippedFiltered}</b> 被过滤
              </span>
              {preview.skippedDeleted > 0 ? (
                <span className="stat">
                  <b>{preview.skippedDeleted}</b> 已删除
                </span>
              ) : null}
            </div>
          </header>

          {preview.takeoutWarning ? <div className="alert warn">{preview.takeoutWarning}</div> : null}
          {preview.failed.length > 0 ? (
            <div className="alert error" role="alert">
              {preview.failed.map((f) => (
                <div key={`${f.source}-${f.error}`}>
                  {f.source}：{f.error}
                </div>
              ))}
            </div>
          ) : null}

          {preview.items.length > 0 ? (
            <div className="table-wrap">
              <table className="data-table">
                <thead>
                  <tr>
                    <th>目标文件</th>
                    <th className="num">大小</th>
                    <th className="num">来源</th>
                  </tr>
                </thead>
                <tbody>
                  {preview.items.slice(0, 100).map((item, index) => (
                    <tr key={`${item.peerId}-${item.messageId}-${index}`}>
                      <td className="dest-cell" title={item.destination}>
                        {item.destination}
                      </td>
                      <td className="num">{formatBytes(item.totalBytes)}</td>
                      <td className="num muted-cell">
                        {item.peerId} / #{item.messageId}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {preview.items.length > 100 ? (
                <p className="field-help table-more">仅显示前 100 项，共 {preview.items.length} 项。</p>
              ) : null}
            </div>
          ) : (
            <div className="empty-inline">
              <p>没有需要下载的文件（可能都被过滤或已存在）。</p>
            </div>
          )}
        </section>
      ) : null}

      {activeJob ? (
        <section className="card panel">
          <header className="panel-head">
            <div>
              <h3>正在下载 · {activeJob.jobId}</h3>
              <p className="field-help">
                {visibleTasks.length > 0
                  ? `${visibleTasks.length} 个活动任务 · 合计 ${formatBytes(aggregate.done)} / ${formatBytes(aggregate.total)} · ${formatSpeed(aggregate.speed)}`
                  : "正在解析来源、排队任务…"}
              </p>
            </div>
            <button type="button" className="btn danger-outline small" onClick={() => void cancelJob()}>
              取消本次下载
            </button>
          </header>

          <div className="progress big" aria-label="总进度">
            <span style={{ width: `${aggregate.percent}%` }} />
          </div>

          {visibleTasks.length > 0 ? (
            <ul className="task-list">
              {visibleTasks.map((task) => {
                const percent = progressPercent(task.bytesDone, task.totalBytes);
                return (
                  <li key={task.taskId} className="task-row">
                    <div className="task-top">
                      <strong title={task.destination}>{baseName(task.destination) || `任务 ${task.taskId.slice(0, 8)}`}</strong>
                      <span className={`state-pill s-${task.state}`}>{transferStateLabel(task.state)}</span>
                    </div>
                    <div className="progress">
                      <span style={{ width: `${percent}%` }} />
                    </div>
                    <div className="task-meta">
                      <span>
                        {formatBytes(task.bytesDone)} / {formatBytes(task.totalBytes || null)}（{percent.toFixed(0)}%）
                      </span>
                      <span>{formatSpeed(task.bytesPerSec)}</span>
                      <span>剩余 {formatEta(task.etaSeconds)}</span>
                      <span>
                        分块 worker {task.activeWorkers}
                        {task.targetWorkers ? `/${task.targetWorkers}` : ""}
                      </span>
                    </div>
                  </li>
                );
              })}
            </ul>
          ) : null}
        </section>
      ) : null}

      {finished ? (
        <section className={`card panel${finished.ok ? "" : " panel-error"}`}>
          <header className="panel-head">
            <div>
              <h3>{finished.ok ? "下载完成" : "下载失败"}</h3>
              <p className="field-help">
                {finished.ok
                  ? `成功 ${finished.completed.length} 个 · 跳过已存在 ${finished.skippedExisting} · 被过滤 ${finished.skippedFiltered}${finished.skippedDeleted ? ` · 已删除 ${finished.skippedDeleted}` : ""}`
                  : finished.error ?? "未知错误"}
              </p>
            </div>
          </header>

          {finished.takeoutWarning ? <div className="alert warn">{finished.takeoutWarning}</div> : null}
          {finished.failed.length > 0 ? (
            <div className="alert error" role="alert">
              {finished.failed.map((f, i) => (
                <div key={`${f.source}-${i}`}>
                  {f.source}：{f.error}
                </div>
              ))}
            </div>
          ) : null}

          {finished.completed.length > 0 ? (
            <div className="table-wrap">
              <table className="data-table">
                <thead>
                  <tr>
                    <th>已保存文件</th>
                    <th className="num">大小</th>
                    <th className="num">续传复用</th>
                  </tr>
                </thead>
                <tbody>
                  {finished.completed.slice(0, 100).map((item) => (
                    <tr key={item.taskId}>
                      <td className="dest-cell" title={item.destination}>
                        {item.destination}
                      </td>
                      <td className="num">{formatBytes(item.totalBytes)}</td>
                      <td className="num muted-cell">
                        {item.resumedBytes > 0 ? formatBytes(item.resumedBytes) : "—"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : null}
        </section>
      ) : null}
    </div>
  );
}
