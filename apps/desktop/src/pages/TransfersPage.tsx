import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { IconRefresh } from "../components/Icons";
import {
  api,
  errorText,
  type BootstrapInfo,
  type HistoryDto,
  type TaskDto,
  type TransferCategory,
  type TransferNotice,
  type TransferRecordCounts,
  type TransferRecords,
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

interface PageQuery {
  category: TransferCategory;
  page: number;
  pageSize: number;
}

const ACTIVE_STATES = new Set(["Queued", "Resolving", "Running", "WaitingRateLimit"]);
const LIVE_PURGE_STATES = new Set(["Completed", "Failed", "Canceled", "Paused"]);
const SAMPLE_INTERVAL_MS = 250;
const WINDOW_POINTS = 240; // 60 s of samples
const PAGE_SIZES = [30, 50, 100] as const;
const DEFAULT_PAGE_SIZE = 30;
const EMPTY_COUNTS: TransferRecordCounts = {
  active: 0,
  paused: 0,
  failed: 0,
  completed: 0,
  canceled: 0,
};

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

function taskToRow(task: TaskDto): Row {
  return {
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
  };
}

function taskName(row: { destination: string; fileName?: string | null; id: string }): string {
  if (row.destination) return baseName(row.destination);
  if (row.fileName) return row.fileName;
  return `任务 ${row.id.slice(0, 8)}`;
}

function pageItems(current: number, totalPages: number): Array<number | "ellipsis"> {
  if (totalPages <= 7) return Array.from({ length: totalPages }, (_, index) => index + 1);
  const wanted = new Set<number>([1, totalPages, current - 1, current, current + 1]);
  if (current <= 4) [2, 3, 4, 5].forEach((page) => wanted.add(page));
  if (current >= totalPages - 3) {
    [totalPages - 4, totalPages - 3, totalPages - 2, totalPages - 1].forEach((page) => wanted.add(page));
  }
  const sorted = [...wanted].filter((page) => page >= 1 && page <= totalPages).sort((a, b) => a - b);
  const items: Array<number | "ellipsis"> = [];
  let previous = 0;
  for (const page of sorted) {
    if (page - previous > 1) items.push("ellipsis");
    items.push(page);
    previous = page;
  }
  return items;
}

function Pager({
  page,
  pageSize,
  total,
  loading,
  onPage,
  onPageSize,
}: {
  page: number;
  pageSize: number;
  total: number;
  loading: boolean;
  onPage: (page: number) => void;
  onPageSize: (size: number) => void;
}) {
  const totalPages = Math.max(1, Math.ceil(total / pageSize));
  const current = Math.min(Math.max(1, page), totalPages);
  const items = pageItems(current, totalPages);
  return (
    <div className="transfer-pager">
      <label className="pager-side">
        每页
        <select value={pageSize} onChange={(event) => onPageSize(Number(event.target.value))} disabled={loading} aria-label="每页条数">
          {PAGE_SIZES.map((size) => (
            <option key={size} value={size}>
              {size} 条
            </option>
          ))}
        </select>
      </label>
      <nav className="pager-pages" aria-label="分页">
        <button type="button" className="pager-btn" disabled={loading || current <= 1} onClick={() => onPage(1)}>
          首页
        </button>
        <button type="button" className="pager-btn" disabled={loading || current <= 1} onClick={() => onPage(current - 1)}>
          上一页
        </button>
        {items.map((item, index) =>
          item === "ellipsis" ? (
            <span key={`ellipsis-${index}`} className="pager-ellipsis">
              …
            </span>
          ) : (
            <button
              key={item}
              type="button"
              className={`pager-btn${item === current ? " active" : ""}`}
              aria-current={item === current ? "page" : undefined}
              disabled={loading}
              onClick={() => onPage(item)}
            >
              {item}
            </button>
          ),
        )}
        <button
          type="button"
          className="pager-btn"
          disabled={loading || current >= totalPages}
          onClick={() => onPage(current + 1)}
        >
          下一页
        </button>
        <button
          type="button"
          className="pager-btn"
          disabled={loading || current >= totalPages}
          onClick={() => onPage(totalPages)}
        >
          末页
        </button>
      </nav>
      <span className="pager-side pager-info">
        第 {current} / {totalPages} 页 · 共 {total} 条
      </span>
    </div>
  );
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

  const [records, setRecords] = useState<TransferRecords | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [retryAllBusy, setRetryAllBusy] = useState(false);
  const [live, setLive] = useState<Record<string, LiveTask>>({});
  const [samples, setSamples] = useState<{ t: number; speed: number }[]>([]);

  const [category, setCategory] = useState<TransferCategory>("active");
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState<number>(DEFAULT_PAGE_SIZE);

  const liveRef = useRef(live);
  useEffect(() => {
    liveRef.current = live;
  }, [live]);

  const queryRef = useRef<PageQuery>({ category, page, pageSize });
  queryRef.current = { category, page, pageSize };

  const requestSeq = useRef(0);
  const refreshTimer = useRef<number | undefined>(undefined);

  const fetchPage = useCallback(async (query: PageQuery, quiet: boolean) => {
    const seq = ++requestSeq.current;
    if (!quiet) setLoading(true);
    try {
      const result = await api.listTransferRecords({
        category: query.category,
        page: query.page,
        pageSize: query.pageSize,
      });
      if (seq !== requestSeq.current) return;
      setRecords(result);
      setLoadError(null);
    } catch (err) {
      if (seq === requestSeq.current) setLoadError(errorText(err));
    } finally {
      if (seq === requestSeq.current) setLoading(false);
    }
  }, []);

  const scheduleRefresh = useCallback(() => {
    if (refreshTimer.current) window.clearTimeout(refreshTimer.current);
    refreshTimer.current = window.setTimeout(() => {
      refreshTimer.current = undefined;
      void fetchPage(queryRef.current, true);
    }, 380);
  }, [fetchPage]);

  const manualRefresh = useCallback(async () => {
    setRefreshing(true);
    try {
      await fetchPage(queryRef.current, true);
    } finally {
      setRefreshing(false);
    }
  }, [fetchPage]);

  // Reset view and live overlays when switching namespace.
  useEffect(() => {
    setLive({});
    setSamples([]);
    setRecords(null);
    setLoadError(null);
    setCategory("active");
    setPage(1);
  }, [namespace]);

  // Load the selected status group/page.
  useEffect(() => {
    void fetchPage({ category, page, pageSize }, false);
  }, [namespace, category, page, pageSize, fetchPage]);

  // Keep the current page inside range when counts shrink (e.g. after retrying a failure).
  useEffect(() => {
    if (!records || records.category !== category || records.pageSize !== pageSize) return;
    const pages = Math.max(1, Math.ceil(records.total / records.pageSize));
    if (page > pages) setPage(pages);
  }, [records, category, pageSize, page]);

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
          return {
            ...prev,
            [s.task_id]: {
              ...cur,
              state: s.to,
              bytesPerSec: s.to === "Running" ? cur.bytesPerSec : 0,
              etaSeconds: s.to === "Running" ? cur.etaSeconds : null,
            },
          };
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

  const counts = records?.counts ?? EMPTY_COUNTS;
  const pageData =
    records && records.category === category && records.page === page && records.pageSize === pageSize
      ? records
      : null;

  const queueRows = useMemo<Row[]>(() => {
    if (!pageData || (category !== "active" && category !== "failed")) return [];
    const map = new Map<string, Row>();
    for (const task of pageData.tasks) map.set(task.id, taskToRow(task));
    if (category === "active") {
      for (const task of Object.values(live)) {
        if (namespace !== null && task.namespace !== namespace) continue;
        const existing = map.get(task.taskId);
        if (!existing) continue;
        map.set(task.taskId, {
          ...existing,
          kind: task.kind || existing.kind,
          state: task.state || existing.state,
          destination: task.destination || existing.destination,
          totalBytes: task.totalBytes || existing.totalBytes,
          bytesDone: Math.max(task.bytesDone, existing.bytesDone),
          bytesPerSec: task.bytesPerSec,
          etaSeconds: task.etaSeconds,
          activeWorkers: task.activeWorkers,
          targetWorkers: task.targetWorkers,
          updatedAtMs: task.updatedAtMs || existing.updatedAtMs,
        });
      }
    }
    return Array.from(map.values());
  }, [pageData, category, live, namespace]);

  const historyRows = pageData?.history ?? [];

  const currentSpeed = useMemo(() => {
    let speed = 0;
    for (const t of Object.values(live)) {
      if (namespace !== null && t.namespace !== namespace) continue;
      if (t.state === "Running") speed += t.bytesPerSec;
    }
    return speed;
  }, [live, namespace]);
  const peak = useMemo(() => samples.reduce((max, s) => Math.max(max, s.speed), 0), [samples]);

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
      onToast(row.state === "Failed" ? `已重新开始 ${taskName(row)}` : `已开始恢复 ${taskName(row)}`);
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

  const retryAllFailed = async () => {
    setRetryAllBusy(true);
    try {
      const result = await api.retryFailedTransfers();
      if (result.queued > 0) {
        const skippedNote =
          result.skipped > 0 ? `；另有 ${result.skipped} 个上传/转发或信息不完整的任务已跳过` : "";
        onToast(`已把 ${result.queued} 个失败下载加入队列排队${skippedNote}`);
        setCategory("active");
        setPage(1);
        await fetchPage({ category: "active", page: 1, pageSize }, false);
      } else {
        onToast(
          result.skipped > 0
            ? "没有可重试的下载任务；上传与转发任务需重新运行原命令"
            : "当前没有失败任务",
          "error",
        );
      }
    } catch (err) {
      onToast(errorText(err), "error");
    } finally {
      setRetryAllBusy(false);
    }
  };

  const renderQueueRow = (row: Row) => {
    const active = ACTIVE_STATES.has(row.state);
    const failed = row.state === "Failed";
    const resumable = (row.state === "Paused" || row.state === "Failed") && row.kind === "Download";
    const canCancel = active || row.state === "Paused" || failed;
    const percent = progressPercent(row.bytesDone, row.totalBytes);
    const busy = busyId === row.id;
    return (
      <li key={row.id} className={`transfer-row${failed ? " failed-row" : ""}`}>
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
            {row.destination ? (
              <span className="path-hint" title={row.destination}>
                {row.destination}
              </span>
            ) : null}
          </div>
          {row.lastError ? (
            <div className="row-error">
              <strong>{failed ? "失败原因：" : "上次错误："}</strong>
              {row.lastError}
            </div>
          ) : null}
        </div>
        <div className="transfer-actions">
          {active ? (
            <button type="button" className="btn small" onClick={() => void pauseTask(row)} disabled={busy}>
              暂停
            </button>
          ) : null}
          {resumable ? (
            <button type="button" className="btn small primary" onClick={() => void resumeTask(row)} disabled={busy}>
              {failed ? "重试下载" : "恢复"}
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
  };

  const tabs: Array<{ id: TransferCategory; label: string; count: number }> = [
    { id: "active", label: "进行中", count: counts.active + counts.paused },
    { id: "failed", label: "失败", count: counts.failed },
    { id: "completed", label: "已完成", count: counts.completed },
    { id: "canceled", label: "已取消", count: counts.canceled },
  ];

  const totalForPager = pageData?.total ?? 0;
  const isQueueTab = category === "active" || category === "failed";
  const emptyText =
    category === "active"
      ? "当前没有进行中的传输任务。可以到「下载」页新建下载，或到「备份」页继续导出。"
      : category === "failed"
        ? "当前没有失败任务。失败任务会保留已下载的分块并集中列在这里，方便重试或取消。"
        : category === "completed"
          ? "还没有已完成的传输记录。"
          : "没有已取消的传输记录。";

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>传输队列</h1>
          <p>实时查看运行中的下载任务与吞吐；所有传输记录按进行中、失败、已完成、已取消分组，可分页查看并单独重试失败的下载。</p>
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
          读取传输记录失败：{loadError}
        </div>
      ) : null}

      <div className="stat-cards">
        <div className="stat-card">
          <span>活动任务</span>
          <b>{counts.active}</b>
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
          <b>{counts.completed + counts.canceled}</b>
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
              传输记录 <span className="count">{counts.active + counts.paused + counts.failed + counts.completed + counts.canceled}</span>
            </h3>
            <p className="field-help">
              「进行中」包含排队、运行、限速等待与已暂停的任务；「失败」集中列出可重试的失败任务；已完成与已取消为历史记录，支持翻页与每页条数切换。
            </p>
          </div>
        </header>

        <div className="transfer-tabs" role="tablist" aria-label="传输状态分组">
          {tabs.map((tab) => (
            <button
              key={tab.id}
              type="button"
              role="tab"
              aria-selected={category === tab.id}
              className={`transfer-tab${category === tab.id ? " active" : ""}${tab.id === "failed" && tab.count > 0 ? " has-failed" : ""}`}
              onClick={() => {
                setCategory(tab.id);
                setPage(1);
              }}
            >
              {tab.label}
              <span className="tab-count">{tab.count}</span>
            </button>
          ))}
        </div>

        {!pageData ? (
          <div className="empty-inline">
            <p>{loadError ? "读取失败，请点击右上角刷新重试。" : "正在读取传输记录…"}</p>
          </div>
        ) : isQueueTab ? (
          <>
            {category === "failed" ? (
              <div className="alert warn failed-hint failed-hint-row" role="status">
                <span>
                  失败任务保留了断点：下载任务可单独「重试下载」，也可一键全部加入进行中队列排队；上传与转发任务需重新发起。
                </span>
                <button
                  type="button"
                  className="btn small primary"
                  onClick={() => void retryAllFailed()}
                  disabled={retryAllBusy || counts.failed === 0}
                >
                  {retryAllBusy ? "正在加入队列…" : "全部重试并排队"}
                </button>
              </div>
            ) : null}
            {queueRows.length === 0 ? (
              <div className="empty-inline">
                <p>{emptyText}</p>
              </div>
            ) : (
              <ul className="transfer-list">{queueRows.map(renderQueueRow)}</ul>
            )}
          </>
        ) : historyRows.length === 0 ? (
          <div className="empty-inline">
            <p>{emptyText}</p>
          </div>
        ) : (
          <div className="table-wrap history-table transfer-history-table">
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
                {historyRows.map((entry: HistoryDto) => (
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

        {pageData && totalForPager > 0 ? (
          <Pager
            page={page}
            pageSize={pageSize}
            total={totalForPager}
            loading={loading}
            onPage={setPage}
            onPageSize={(size) => {
              setPageSize(size);
              setPage(1);
            }}
          />
        ) : null}
      </section>
    </div>
  );
}
