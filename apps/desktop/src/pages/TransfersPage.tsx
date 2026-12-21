import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { IconRefresh } from "../components/Icons";
import {
  api,
  errorText,
  type BootstrapInfo,
  type HistoryDto,
  type TaskDto,
  type TransferNotice,
  type TransfersPayload,
} from "../lib/api";
import {
  baseName,
  formatBytes,
  formatDuration,
  formatEta,
  formatSpeed,
  formatTimestamp,
  progressPercent,
  transferKindLabel,
  transferStateLabel,
} from "../lib/format";

interface TransfersPageProps {
  boot: BootstrapInfo | null;
  onGoAccounts: () => void;
  onToast: (text: string, kind?: "ok" | "error") => void;
}

interface LiveTask {
  taskId: string;
  namespace: string;
  kind: string;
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
}

interface Row {
  id: string;
  kind: string;
  state: string;
  destination: string;
  totalBytes: number;
  bytesDone: number;
  fileName: string | null;
  attempt: number;
  lastError: string | null;
  updatedAtMs: number;
  bytesPerSec: number;
  etaSeconds: number | null;
  activeWorkers: number;
  targetWorkers: number;
  rateLimitUntilMs: number | null;
}

const ACTIVE_STATES = new Set(["Queued", "Resolving", "Running", "WaitingRateLimit"]);
const LIVE_PURGE_STATES = new Set(["Completed", "Failed", "Canceled", "Paused"]);
const SAMPLE_INTERVAL_MS = 250;
const WINDOW_POINTS = 240; // 60 s of samples

function newLive(taskId: string, namespace: string, kind: string): LiveTask {
  return {
    taskId,
    namespace,
    kind,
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

function taskName(row: { destination: string; fileName?: string | null; id: string }): string {
  if (row.destination) return baseName(row.destination);
  if (row.fileName) return row.fileName;
  return `任务 ${row.id.slice(0, 8)}`;
}

function ThroughputChart({
  samples,
  current,
  peak,
}: {
  samples: { t: number; speed: number }[];
  current: number;
  peak: number;
}) {
  const W = 1000;
  const H = 150;
  const top = 12;
  const bottom = 138;
  const now = Date.now();
  const windowMs = WINDOW_POINTS * SAMPLE_INTERVAL_MS;
  const maxSpeed = Math.max(1, peak, current);
  const xOf = (t: number) => W - ((now - t) / windowMs) * W;
  const yOf = (speed: number) => bottom - (speed / maxSpeed) * (bottom - top);

  const visible = samples.filter((s) => now - s.t <= windowMs + SAMPLE_INTERVAL_MS);
  const points = visible.map((s) => `${xOf(s.t).toFixed(1)},${yOf(s.speed).toFixed(1)}`);
  const linePath = points.length > 1 ? `M ${points.join(" L ")}` : "";
  const areaPath =
    points.length > 1
      ? `${linePath} L ${xOf(visible[visible.length - 1].t).toFixed(1)},${bottom} L ${xOf(visible[0].t).toFixed(1)},${bottom} Z`
      : "";

  return (
    <div className="chart-box">
      <svg className="chart-svg" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" role="img" aria-label="吞吐曲线">
        <defs>
          <linearGradient id="tput-stroke" x1="0" y1="0" x2="1" y2="0">
            <stop offset="0%" stopColor="var(--brand-blue)" />
            <stop offset="100%" stopColor="var(--brand-orange)" />
          </linearGradient>
          <linearGradient id="tput-fill" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="var(--brand-blue)" stopOpacity="0.32" />
            <stop offset="100%" stopColor="var(--brand-blue)" stopOpacity="0" />
          </linearGradient>
        </defs>
        {[top, (top + bottom) / 2, bottom].map((y) => (
          <line key={y} x1="0" y1={y} x2={W} y2={y} className="chart-grid" />
        ))}
        {areaPath ? <path d={areaPath} fill="url(#tput-fill)" /> : null}
        {linePath ? <path d={linePath} fill="none" stroke="url(#tput-stroke)" strokeWidth="2" vectorEffect="non-scaling-stroke" strokeLinejoin="round" strokeLinecap="round" /> : null}
        {points.length > 0 ? (
          <circle cx={xOf(visible[visible.length - 1].t)} cy={yOf(visible[visible.length - 1].speed)} r="3.5" fill="var(--brand-orange)" />
        ) : null}
      </svg>
      <div className="chart-axis">
        <span>60 秒前</span>
        <span>
          峰值 {peak > 0 ? formatSpeed(peak) : "—"}
          {peak > 0 ? ` · 纵轴上限 ${formatBytes(Math.round(maxSpeed))}/s` : ""}
        </span>
        <span>现在</span>
      </div>
    </div>
  );
}

export default function TransfersPage({ boot, onGoAccounts, onToast }: TransfersPageProps) {
  const namespace = boot?.namespace ?? null;
  const signedIn = boot?.signed_in ?? false;

  const [payload, setPayload] = useState<TransfersPayload | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [live, setLive] = useState<Record<string, LiveTask>>({});
  const [samples, setSamples] = useState<{ t: number; speed: number }[]>([]);

  const liveRef = useRef(live);
  useEffect(() => {
    liveRef.current = live;
  }, [live]);

  const refreshTimer = useRef<number | undefined>(undefined);

  const loadTransfers = useCallback(async () => {
    try {
      const result = await api.listTransfers();
      setPayload(result);
      setLoadError(null);
    } catch (err) {
      setLoadError(errorText(err));
    }
  }, []);

  const scheduleRefresh = useCallback(() => {
    if (refreshTimer.current) window.clearTimeout(refreshTimer.current);
    refreshTimer.current = window.setTimeout(() => {
      refreshTimer.current = undefined;
      void loadTransfers();
    }, 380);
  }, [loadTransfers]);

  const manualRefresh = useCallback(async () => {
    setRefreshing(true);
    try {
      await loadTransfers();
    } finally {
      setRefreshing(false);
    }
  }, [loadTransfers]);

  // Reload when switching namespace.
  useEffect(() => {
    setLive({});
    setSamples([]);
    setPayload(null);
    setLoadError(null);
    void loadTransfers();
  }, [namespace, loadTransfers]);

  useEffect(() => {
    const dispose: Array<() => void> = [];
    void listen<EngineEventPayload>("engine://event", (event) => {
      const p = event.payload;
      if (p.TaskAdded) {
        const a = p.TaskAdded;
        setLive((prev) => ({
          ...prev,
          [a.task_id]: {
            ...(prev[a.task_id] ?? newLive(a.task_id, a.namespace, a.kind)),
            namespace: a.namespace,
            totalBytes: a.total_bytes || prev[a.task_id]?.totalBytes || 0,
            destination: a.destination ?? prev[a.task_id]?.destination ?? "",
          },
        }));
        scheduleRefresh();
      }
      if (p.TaskDestinationChanged) {
        const d = p.TaskDestinationChanged;
        setLive((prev) => {
          const cur = prev[d.task_id];
          if (!cur) return prev;
          return { ...prev, [d.task_id]: { ...cur, destination: d.destination ?? cur.destination } };
        });
        scheduleRefresh();
      }
      if (p.TransferProgress) {
        const t = p.TransferProgress;
        setLive((prev) => {
          const cur = prev[t.task_id] ?? newLive(t.task_id, t.namespace, t.kind);
          return {
            ...prev,
            [t.task_id]: {
              ...cur,
              namespace: t.namespace,
              kind: t.kind || cur.kind,
              state: t.state,
              bytesDone: t.bytes_done,
              totalBytes: t.total_bytes || cur.totalBytes,
              bytesPerSec: t.bytes_per_sec,
              etaSeconds: t.eta_seconds ?? null,
              activeWorkers: t.active_workers,
              targetWorkers: t.target_workers,
              updatedAtMs: t.updated_at_ms,
            },
          };
        });
      }
      if (p.TaskStateChanged) {
        const s = p.TaskStateChanged;
        setLive((prev) => {
          const cur = prev[s.task_id];
          if (!cur) return prev;
          if (LIVE_PURGE_STATES.has(s.to)) {
            const copy = { ...prev };
            delete copy[s.task_id];
            return copy;
          }
          return { ...prev, [s.task_id]: { ...cur, state: s.to, bytesPerSec: s.to === "Running" ? cur.bytesPerSec : 0, etaSeconds: s.to === "Running" ? cur.etaSeconds : null } };
        });
        scheduleRefresh();
      }
    })
      .then((un) => dispose.push(un))
      .catch(() => undefined);

    void listen<TransferNotice>("transfer://notice", (event) => {
      onToast(event.payload.message, "error");
      scheduleRefresh();
    })
      .then((un) => dispose.push(un))
      .catch(() => undefined);

    return () => {
      for (const un of dispose) un();
      if (refreshTimer.current) window.clearTimeout(refreshTimer.current);
    };
  }, [scheduleRefresh, onToast]);

  // Periodic speed sampling for the throughput chart.
  useEffect(() => {
    const id = window.setInterval(() => {
      let speed = 0;
      for (const task of Object.values(liveRef.current)) {
        if (namespace !== null && task.namespace !== namespace) continue;
        if (task.state === "Running") speed += task.bytesPerSec;
      }
      const point = { t: Date.now(), speed };
      setSamples((prev) => {
        const next = [...prev, point];
        return next.length > WINDOW_POINTS ? next.slice(next.length - WINDOW_POINTS) : next;
      });
    }, SAMPLE_INTERVAL_MS);
    return () => window.clearInterval(id);
  }, [namespace]);

  const rows = useMemo<Row[]>(() => {
    const map = new Map<string, Row>();
    for (const task of (payload?.tasks ?? []) as TaskDto[]) {
      map.set(task.id, {
        id: task.id,
        kind: task.kind,
        state: task.state,
        destination: task.destination ?? "",
        totalBytes: task.totalBytes,
        bytesDone: task.bytesDone,
        fileName: task.fileName,
        attempt: task.attempt,
        lastError: task.lastError,
        updatedAtMs: task.updatedAtMs,
        bytesPerSec: 0,
        etaSeconds: null,
        activeWorkers: 0,
        targetWorkers: 0,
        rateLimitUntilMs: task.rateLimitUntilMs,
      });
    }
    for (const task of Object.values(live)) {
      if (namespace !== null && task.namespace !== namespace) continue;
      const existing = map.get(task.taskId);
      map.set(task.taskId, {
        id: task.taskId,
        kind: task.kind || existing?.kind || "Download",
        state: task.state || existing?.state || "Queued",
        destination: task.destination || existing?.destination || "",
        totalBytes: task.totalBytes || existing?.totalBytes || 0,
        bytesDone: Math.max(task.bytesDone, existing?.bytesDone ?? 0),
        fileName: existing?.fileName ?? null,
        attempt: existing?.attempt ?? 0,
        lastError: existing?.lastError ?? null,
        updatedAtMs: task.updatedAtMs || existing?.updatedAtMs || 0,
        bytesPerSec: task.bytesPerSec,
        etaSeconds: task.etaSeconds,
        activeWorkers: task.activeWorkers,
        targetWorkers: task.targetWorkers,
        rateLimitUntilMs: existing?.rateLimitUntilMs ?? null,
      });
    }
    const weight = (state: string) => {
      if (state === "Running" || state === "Resolving" || state === "WaitingRateLimit" || state === "Queued") return 0;
      if (state === "Paused") return 1;
      if (state === "Failed") return 2;
      return 3;
    };
    return Array.from(map.values()).sort((a, b) => weight(a.state) - weight(b.state) || b.updatedAtMs - a.updatedAtMs);
  }, [payload, live, namespace]);

  const activeRows = rows.filter((r) => ACTIVE_STATES.has(r.state));
  const currentSpeed = useMemo(() => {
    let speed = 0;
    for (const t of Object.values(live)) {
      if (namespace !== null && t.namespace !== namespace) continue;
      if (t.state === "Running") speed += t.bytesPerSec;
    }
    return speed;
  }, [live, namespace]);
  const peak = useMemo(() => samples.reduce((max, s) => Math.max(max, s.speed), 0), [samples]);
  const history = payload?.history ?? [];

  const pauseTask = async (row: Row) => {
    setBusyId(row.id);
    try {
      await api.pauseTransfer(row.id);
      onToast(`已暂停 ${taskName(row)}`);
      scheduleRefresh();
    } catch (err) {
      onToast(errorText(err), "error");
    } finally {
      setBusyId(null);
    }
  };

  const resumeTask = async (row: Row) => {
    setBusyId(row.id);
    try {
      await api.resumeTransfer(row.id);
      onToast(`已开始恢复 ${taskName(row)}`);
      scheduleRefresh();
    } catch (err) {
      onToast(errorText(err), "error");
    } finally {
      setBusyId(null);
    }
  };

  const cancelTask = async (row: Row) => {
    setBusyId(row.id);
    try {
      await api.cancelTransfer(row.id);
      onToast(`已取消 ${taskName(row)}`);
      scheduleRefresh();
    } catch (err) {
      onToast(errorText(err), "error");
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>传输队列</h1>
          <p>实时查看运行中的下载任务与吞吐，支持暂停、恢复与取消；下方保留最近完成的历史记录。</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn ghost" onClick={() => void manualRefresh()} disabled={refreshing}>
            <IconRefresh size={16} />
            {refreshing ? "刷新中…" : "刷新"}
          </button>
        </div>
      </div>

      {!signedIn ? (
        <div className="alert warn" role="status">
          <span>当前命名空间 {namespace ?? "default"} 尚未登录：可查看本地队列与历史，暂停/恢复/取消需要已登录。</span>
          <button type="button" className="link-btn inline-link" onClick={onGoAccounts}>
            去账号页登录
          </button>
        </div>
      ) : null}

      {loadError ? (
        <div className="alert error" role="alert">
          读取传输数据失败：{loadError}
        </div>
      ) : null}

      <div className="stat-cards">
        <div className="stat-card">
          <span>活动任务</span>
          <b>{activeRows.length}</b>
        </div>
        <div className="stat-card">
          <span>当前速度</span>
          <b>{formatSpeed(currentSpeed)}</b>
        </div>
        <div className="stat-card">
          <span>本轮峰值</span>
          <b>{formatSpeed(peak)}</b>
        </div>
        <div className="stat-card">
          <span>历史记录</span>
          <b>{history.length}</b>
        </div>
      </div>

      <section className="card panel">
        <header className="panel-head">
          <div>
            <h3>吞吐曲线</h3>
            <p className="field-help">每 250ms 采样一次当前命名空间下运行任务的总速度，展示最近 60 秒。</p>
          </div>
        </header>
        <ThroughputChart samples={samples} current={currentSpeed} peak={peak} />
      </section>

      <section className="card panel">
        <header className="panel-head">
          <div>
            <h3>
              队列 <span className="count">{rows.length}</span>
            </h3>
            <p className="field-help">未完成、已暂停或失败的任务。暂停的任务会保留已下载进度，恢复时从断点继续。</p>
          </div>
        </header>

        {payload === null && !loadError ? (
          <div className="empty-inline">
            <p>正在读取本地任务队列…</p>
          </div>
        ) : rows.length === 0 ? (
          <div className="empty-inline">
            <p>队列里没有未完成的任务。可以到「下载」页新建下载。</p>
          </div>
        ) : (
          <ul className="transfer-list">
            {rows.map((row) => {
              const active = ACTIVE_STATES.has(row.state);
              const resumable = (row.state === "Paused" || row.state === "Failed" || row.state === "Queued") && row.kind === "Download";
              const canCancel = active || row.state === "Paused" || row.state === "Failed";
              const percent = progressPercent(row.bytesDone, row.totalBytes);
              const busy = busyId === row.id;
              return (
                <li key={row.id} className="transfer-row">
                  <div className="transfer-main">
                    <div className="transfer-top">
                      <strong className="transfer-name" title={row.destination || row.fileName || row.id}>
                        {taskName(row)}
                      </strong>
                      <span className={`kind-pill k-${row.kind}`}>{transferKindLabel(row.kind)}</span>
                      <span className={`state-pill s-${row.state}`}>{transferStateLabel(row.state)}</span>
                      {row.attempt > 1 ? <span className="tag">重试 {row.attempt - 1} 次</span> : null}
                    </div>
                    <div className="progress">
                      <span style={{ width: `${percent}%` }} />
                    </div>
                    <div className="task-meta">
                      <span>
                        {formatBytes(row.bytesDone)} / {row.totalBytes > 0 ? formatBytes(row.totalBytes) : "未知大小"}（{percent.toFixed(0)}%）
                      </span>
                      {active ? <span>{formatSpeed(row.bytesPerSec)}</span> : null}
                      {active ? <span>剩余 {formatEta(row.etaSeconds)}</span> : null}
                      {row.rateLimitUntilMs !== null && row.rateLimitUntilMs > Date.now() ? (
                        <span className="rate-limit-note">
                          限速冷却 剩余 {Math.ceil((row.rateLimitUntilMs - Date.now()) / 1000)} 秒
                        </span>
                      ) : null}
                      {active && row.targetWorkers > 0 ? (
                        <span title="活跃 worker / 目标 worker（目标值受自适应限速影响）">
                          worker {row.activeWorkers}/{row.targetWorkers}
                        </span>
                      ) : null}
                      {row.destination ? <span className="path-hint" title={row.destination}>{row.destination}</span> : null}
                    </div>
                    {row.lastError ? <div className="row-error">上次错误：{row.lastError}</div> : null}
                  </div>
                  <div className="transfer-actions">
                    {active ? (
                      <button type="button" className="btn small" onClick={() => void pauseTask(row)} disabled={busy}>
                        暂停
                      </button>
                    ) : null}
                    {resumable ? (
                      <button type="button" className="btn small primary" onClick={() => void resumeTask(row)} disabled={busy}>
                        恢复
                      </button>
                    ) : null}
                    {!active && row.state !== "Paused" && row.kind !== "Download" ? (
                      <span className="muted-note" title="上传与转发任务不保存目标会话，需重新运行原命令">
                        需重跑原命令
                      </span>
                    ) : null}
                    {canCancel ? (
                      <button type="button" className="btn small danger-outline" onClick={() => void cancelTask(row)} disabled={busy}>
                        取消
                      </button>
                    ) : null}
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </section>

      <section className="card panel">
        <header className="panel-head">
          <div>
            <h3>
              历史记录 <span className="count">{history.length}</span>
            </h3>
            <p className="field-help">最近完成、失败或取消的传输（最多显示 200 条）。</p>
          </div>
        </header>

        {history.length === 0 ? (
          <div className="empty-inline">
            <p>还没有历史记录。</p>
          </div>
        ) : (
          <div className="table-wrap history-table">
            <table className="data-table">
              <thead>
                <tr>
                  <th>文件</th>
                  <th>类型</th>
                  <th>结果</th>
                  <th className="num">大小</th>
                  <th className="num">耗时</th>
                  <th className="num">完成时间</th>
                  <th>说明</th>
                </tr>
              </thead>
              <tbody>
                {history.slice(0, 100).map((entry: HistoryDto) => (
                  <tr key={entry.id}>
                    <td className="dest-cell" title={entry.destination ?? ""}>
                      {entry.destination ? baseName(entry.destination) : `任务 ${entry.taskId.slice(0, 8)}`}
                    </td>
                    <td>{transferKindLabel(entry.kind)}</td>
                    <td>
                      <span className={`state-pill s-${entry.finalState}`}>{transferStateLabel(entry.finalState)}</span>
                    </td>
                    <td className="num">{entry.totalBytes > 0 ? formatBytes(entry.totalBytes) : "—"}</td>
                    <td className="num">{formatDuration(entry.durationMs)}</td>
                    <td className="num muted-cell">{formatTimestamp(entry.completedAtMs)}</td>
                    <td className="muted-cell error-cell">{entry.errorSummary ?? "—"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </div>
  );
}
