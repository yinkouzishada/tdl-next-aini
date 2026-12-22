import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { IconBackup, IconRefresh } from "../components/Icons";
import {
  api,
  errorText,
  type BackupDefaults,
  type BackupJob,
  type BootstrapInfo,
  type DialogDto,
} from "../lib/api";

interface BackupsPageProps {
  boot: BootstrapInfo | null;
  onGoAccounts: () => void;
  onToast: (text: string, kind?: "ok" | "error") => void;
}

const STATE_LABEL: Record<string, string> = {
  running: "进行中",
  paused: "已暂停",
  completed: "已完成",
  failed: "失败",
};

function dialogKey(dialog: DialogDto): string {
  return `${dialog.peer.kind}:${dialog.peer.id}`;
}

function dialogChatType(dialog: DialogDto): string {
  if (dialog.peer.kind === "Channel") return dialog.isBroadcast ? "channel" : "supergroup";
  if (dialog.peer.kind === "Chat") return "group";
  return "user";
}

function dialogKindLabel(dialog: DialogDto): string {
  switch (dialogChatType(dialog)) {
    case "channel":
      return "频道";
    case "supergroup":
      return "超级群组";
    case "group":
      return "群组";
    default:
      return "私聊";
  }
}

function formatUnix(unix: number | null): string {
  if (unix === null) return "不限";
  return new Date(unix * 1000).toLocaleString("zh-CN", { hour12: false });
}

function formatRange(start: number | null, end: number | null): string {
  if (start === null && end === null) return "全部时间";
  if (start !== null && end === null) return `${formatUnix(start)} 起`;
  if (start === null && end !== null) return `截至 ${formatUnix(end)}`;
  return `${formatUnix(start)} → ${formatUnix(end)}`;
}

function phaseLabel(job: BackupJob): string {
  if (job.state === "paused") return "已暂停，可继续导出（已扫描的消息与已下载的媒体会保留）";
  if (job.state === "failed") return "导出失败";
  if (job.state === "completed") {
    return job.mediaFailed > 0
      ? `已完成，但有 ${job.mediaFailed} 个媒体下载失败`
      : "已完成";
  }
  switch (job.phase) {
    case "scanning":
      return `正在扫描消息 · 已导出 ${job.messages} 条`;
    case "media":
      return `正在下载媒体 ${job.mediaDone + job.mediaFailed + job.mediaSkipped} / ${job.mediaTotal}`;
    case "rendering":
      return "正在生成 HTML / JSON 页面…";
    default:
      return "运行中…";
  }
}

function jobPercent(job: BackupJob): number {
  if (job.state === "completed") return 100;
  if (job.phase === "media" && job.mediaTotal > 0) {
    const processed = job.mediaDone + job.mediaFailed + job.mediaSkipped;
    return Math.min(100, Math.round((processed / job.mediaTotal) * 100));
  }
  if (job.phase === "rendering") return 96;
  if (job.state === "running") return 12;
  return job.mediaTotal > 0
    ? Math.min(100, Math.round(((job.mediaDone + job.mediaFailed + job.mediaSkipped) / job.mediaTotal) * 100))
    : 5;
}

function isIndeterminate(job: BackupJob): boolean {
  return (
    job.state === "running" &&
    (job.phase === "scanning" || job.phase === "rendering" || job.mediaTotal === 0)
  );
}

export default function BackupsPage({ boot, onGoAccounts, onToast }: BackupsPageProps) {
  const [defaults, setDefaults] = useState<BackupDefaults | null>(null);
  const [jobs, setJobs] = useState<BackupJob[]>([]);
  const [dialogs, setDialogs] = useState<DialogDto[]>([]);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [dialogQuery, setDialogQuery] = useState("");
  const [selectedKey, setSelectedKey] = useState("");
  const [startValue, setStartValue] = useState("");
  const [endValue, setEndValue] = useState("");
  const [exportHtml, setExportHtml] = useState(true);
  const [exportJson, setExportJson] = useState(true);
  const [downloadMedia, setDownloadMedia] = useState(true);
  const [outputDir, setOutputDir] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [actionBusy, setActionBusy] = useState<string | null>(null);

  const applyJob = useCallback((job: BackupJob) => {
    setJobs((prev) => {
      const index = prev.findIndex((item) => item.id === job.id);
      if (index < 0) return [job, ...prev];
      const next = [...prev];
      next[index] = job;
      return next;
    });
  }, []);

  const reload = useCallback(async () => {
    setLoading(true);
    setLoadError(null);
    try {
      const [defs, jobList] = await Promise.all([api.backupDefaults(), api.listBackupJobs()]);
      setDefaults(defs);
      setJobs(jobList);
      if (defs.signedIn) {
        try {
          const chats = await api.listDialogs();
          setDialogs(chats);
        } catch (err) {
          setDialogs([]);
          setLoadError(errorText(err));
        }
      } else {
        setDialogs([]);
      }
    } catch (err) {
      setLoadError(errorText(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload, boot?.namespace, boot?.signed_in]);

  useEffect(() => {
    let disposeProgress: (() => void) | undefined;
    let disposeFinished: (() => void) | undefined;
    void listen<BackupJob>("backup://progress", (event) => applyJob(event.payload)).then((un) => {
      disposeProgress = un;
    });
    void listen<BackupJob>("backup://finished", (event) => applyJob(event.payload)).then((un) => {
      disposeFinished = un;
    });
    return () => {
      disposeProgress?.();
      disposeFinished?.();
    };
  }, [applyJob]);

  const filteredDialogs = useMemo(() => {
    const query = dialogQuery.trim().toLowerCase();
    if (!query) return dialogs;
    return dialogs.filter((dialog) => {
      const haystack = `${dialog.title} ${dialog.username ?? ""}`.toLowerCase();
      return haystack.includes(query);
    });
  }, [dialogs, dialogQuery]);

  const selectedDialog = useMemo(
    () => dialogs.find((dialog) => dialogKey(dialog) === selectedKey) ?? null,
    [dialogs, selectedKey],
  );

  const selectableDialogs = useMemo(() => {
    if (!selectedDialog) return filteredDialogs;
    return filteredDialogs.some((dialog) => dialogKey(dialog) === selectedKey)
      ? filteredDialogs
      : [selectedDialog, ...filteredDialogs];
  }, [filteredDialogs, selectedDialog, selectedKey]);

  const cannotUseForm = !boot?.signed_in;

  const submit = async () => {
    setFormError(null);
    if (cannotUseForm) {
      setFormError("请先在「账号」页登录 Telegram 账号");
      return;
    }
    if (!selectedDialog) {
      setFormError("请选择一个会话");
      return;
    }
    if (!exportHtml && !exportJson) {
      setFormError("至少选择一种导出格式（HTML 或 JSON）");
      return;
    }
    let start: number | null = null;
    let end: number | null = null;
    if (startValue) {
      const ms = new Date(startValue).getTime();
      if (!Number.isFinite(ms)) {
        setFormError("开始时间格式无效");
        return;
      }
      start = Math.floor(ms / 1000);
    }
    if (endValue) {
      const ms = new Date(endValue).getTime();
      if (!Number.isFinite(ms)) {
        setFormError("结束时间格式无效");
        return;
      }
      end = Math.floor(ms / 1000);
    }
    if (start !== null && end !== null && start > end) {
      setFormError("开始时间不能晚于结束时间");
      return;
    }
    setSubmitting(true);
    try {
      const job = await api.startBackupExport({
        peer: selectedDialog.peer,
        chatTitle: selectedDialog.title,
        chatUsername: selectedDialog.username,
        chatType: dialogChatType(selectedDialog),
        start,
        end,
        exportHtml,
        exportJson,
        downloadMedia,
        outputDir: outputDir.trim() || null,
      });
      applyJob(job);
      onToast(`已开始导出「${selectedDialog.title}」`);
    } catch (err) {
      const message = errorText(err);
      setFormError(message);
      onToast(message, "error");
    } finally {
      setSubmitting(false);
    }
  };

  const pauseJob = async (jobId: string) => {
    setActionBusy(jobId);
    try {
      const job = await api.pauseBackupJob(jobId);
      applyJob(job);
      onToast("已暂停导出，进度已保留");
    } catch (err) {
      onToast(errorText(err), "error");
    } finally {
      setActionBusy(null);
    }
  };

  const resumeJob = async (jobId: string) => {
    setActionBusy(jobId);
    try {
      const job = await api.resumeBackupJob(jobId);
      applyJob(job);
      onToast("已继续导出");
    } catch (err) {
      onToast(errorText(err), "error");
    } finally {
      setActionBusy(null);
    }
  };

  const removeJob = async (jobId: string) => {
    setActionBusy(jobId);
    try {
      await api.removeBackupJob(jobId);
      setJobs((prev) => prev.filter((job) => job.id !== jobId));
      onToast("已移除备份记录（导出文件未删除）");
    } catch (err) {
      onToast(errorText(err), "error");
    } finally {
      setActionBusy(null);
    }
  };

  const openDir = async (jobId: string) => {
    setActionBusy(jobId);
    try {
      await api.openBackupDir(jobId);
    } catch (err) {
      onToast(errorText(err), "error");
    } finally {
      setActionBusy(null);
    }
  };

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>备份与导出</h1>
          <p>
            把单个会话完整导出为离线 HTML 与结构化 JSON：包含文本、格式、回复、转发、发送者信息、服务消息以及图片/视频/音频/文件等媒体元数据。可选的时间范围、可选下载媒体原文件，支持断点续传。
          </p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn ghost" onClick={() => void reload()} disabled={loading}>
            <IconRefresh size={16} />
            {loading ? "刷新中…" : "刷新"}
          </button>
        </div>
      </div>

      {cannotUseForm ? (
        <section className="card empty-card backup-login-card">
          <p>当前命名空间 {boot?.namespace ?? "default"} 尚未登录；登录并同步会话后即可选择会话导出备份。</p>
          <button type="button" className="btn primary" onClick={onGoAccounts}>
            去账号页登录
          </button>
        </section>
      ) : (
        <section className="card panel backup-form">
          <div className="section-head">
            <h2>
              <IconBackup size={17} />
              新建导出
            </h2>
            <span className="backup-hint">仅支持单个会话；批量/全账号导出留给后续自动化</span>
          </div>

          <div className="form-grid backup-grid">
            <label className="field">
              <span className="field-label">目标会话</span>
              <input
                className="input"
                type="search"
                value={dialogQuery}
                onChange={(event) => setDialogQuery(event.target.value)}
                placeholder="按名称或 @用户名 筛选会话"
              />
              <select
                className="input backup-select"
                value={selectedKey}
                onChange={(event) => setSelectedKey(event.target.value)}
              >
                <option value="">请选择要导出的会话…</option>
                {selectableDialogs.map((dialog) => (
                  <option key={dialogKey(dialog)} value={dialogKey(dialog)}>
                    {dialogKindLabel(dialog)} · {dialog.title}
                    {dialog.username ? ` (@${dialog.username.replace(/^@/, "")})` : ""}
                  </option>
                ))}
              </select>
              <span className="field-help">
                {dialogs.length > 0
                  ? `共 ${dialogs.length} 个可访问会话，可先输入关键字缩小范围`
                  : "没有可用会话列表；请确认已登录并能访问 Telegram"}
              </span>
            </label>

            <div className="field">
              <span className="field-label">输出格式</span>
              <div className="backup-format-row">
                <label className={`check-chip${exportHtml ? " checked" : ""}`}>
                  <input
                    type="checkbox"
                    checked={exportHtml}
                    onChange={(event) => setExportHtml(event.target.checked)}
                  />
                  <span>离线 HTML</span>
                </label>
                <label className={`check-chip${exportJson ? " checked" : ""}`}>
                  <input
                    type="checkbox"
                    checked={exportJson}
                    onChange={(event) => setExportJson(event.target.checked)}
                  />
                  <span>结构化 JSON</span>
                </label>
              </div>
              <span className="field-help">
                HTML 生成可直接双击打开的静态页面（index.html）；JSON 输出完整消息/发送者/媒体清单。
              </span>
            </div>

            <label className="field">
              <span className="field-label">开始时间（可选）</span>
              <input
                className="input"
                type="datetime-local"
                step={1}
                value={startValue}
                onChange={(event) => setStartValue(event.target.value)}
              />
              <span className="field-help">留空表示从最早的消息开始；按本机时区提交为 Unix 时间戳。</span>
            </label>

            <label className="field">
              <span className="field-label">结束时间（可选）</span>
              <input
                className="input"
                type="datetime-local"
                step={1}
                value={endValue}
                onChange={(event) => setEndValue(event.target.value)}
              />
              <span className="field-help">留空表示一直到最新消息。起止时间都包含在内。</span>
            </label>

            <label className="field span-2">
              <span className="field-label">输出目录（可选）</span>
              <input
                className="input"
                value={outputDir}
                onChange={(event) => setOutputDir(event.target.value)}
                placeholder={
                  defaults
                    ? `留空使用默认根目录：${defaults.defaultDir}`
                    : "留空使用默认导出目录"
                }
              />
              <span className="field-help">
                实际目录为「根目录/会话名_时间戳」；同一任务继续导出时沿用原来的目录。
              </span>
            </label>
          </div>

          <label className="check-line">
            <input
              type="checkbox"
              checked={downloadMedia}
              onChange={(event) => setDownloadMedia(event.target.checked)}
            />
            <span>
              <strong>下载媒体原文件</strong>（图片、视频、语音、音频、贴纸、文件）
              <br />
              关闭后只导出文字与媒体元数据（文件名/大小等），体积很小；开启后媒体保存在导出目录的 media/ 下，支持分块断点续传，但可能占用较多磁盘与时间。
            </span>
          </label>

          {formError ? <div className="backup-error">{formError}</div> : null}
          {loadError ? <div className="backup-error">读取会话失败：{loadError}</div> : null}

          <div className="backup-form-foot">
            <button
              type="button"
              className="btn primary"
              onClick={() => void submit()}
              disabled={submitting || loading}
            >
              {submitting ? "正在创建任务…" : "开始导出"}
            </button>
            <span className="backup-hint">
              导出过程中可随时暂停；关闭应用或切换账号会自动暂停，重新打开后点「继续」即可断点续传。
            </span>
          </div>
        </section>
      )}

      <section className="backup-jobs">
        <div className="section-head">
          <h2>导出任务（{jobs.length}）</h2>
          <span className="backup-hint">记录保存在数据目录的 backups.json；移除记录不会删除已导出的文件</span>
        </div>
        {jobs.length === 0 ? (
          <div className="card empty-inline">
            <p>还没有备份任务。选择上方会话后点「开始导出」。</p>
          </div>
        ) : (
          <div className="backup-list">
            {jobs.map((job) => {
              const busy = actionBusy === job.id;
              const percent = jobPercent(job);
              return (
                <article key={job.id} className={`card backup-card state-${job.state}`}>
                  <div className="backup-card-head">
                    <div className="backup-title-row">
                      <strong>{job.chatTitle}</strong>
                      <span className={`backup-badge ${job.state}`}>{STATE_LABEL[job.state] ?? job.state}</span>
                      <span className="backup-meta">
                        {formatRange(job.start, job.end)} · 命名空间 {job.namespace} ·{" "}
                        {[job.exportHtml ? "HTML" : null, job.exportJson ? "JSON" : null]
                          .filter(Boolean)
                          .join(" + ")}
                        {job.downloadMedia ? " · 含媒体下载" : " · 仅元数据"}
                      </span>
                    </div>
                    <div className="backup-actions">
                      {job.state === "running" ? (
                        <button
                          type="button"
                          className="btn small"
                          disabled={busy}
                          onClick={() => void pauseJob(job.id)}
                        >
                          暂停
                        </button>
                      ) : null}
                      {job.state === "paused" || job.state === "failed" ? (
                        <button
                          type="button"
                          className="btn small primary"
                          disabled={busy}
                          onClick={() => void resumeJob(job.id)}
                        >
                          继续
                        </button>
                      ) : null}
                      <button
                        type="button"
                        className="btn small ghost"
                        disabled={busy}
                        onClick={() => void openDir(job.id)}
                      >
                        打开目录
                      </button>
                      {job.state !== "running" ? (
                        <button
                          type="button"
                          className="btn small ghost"
                          disabled={busy}
                          onClick={() => void removeJob(job.id)}
                        >
                          移除记录
                        </button>
                      ) : null}
                    </div>
                  </div>

                  <div className="backup-status-line">
                    <span>{phaseLabel(job)}</span>
                    {job.current && job.state === "running" ? (
                      <span className="backup-current mono">当前：{job.current}</span>
                    ) : null}
                  </div>

                  <div className={`backup-progress${isIndeterminate(job) ? " indeterminate" : ""}`}>
                    <span style={{ width: `${percent}%` }} />
                  </div>

                  <div className="backup-stats">
                    <span>消息 {job.messages}</span>
                    <span>
                      媒体已下载 {job.mediaDone}
                      {job.mediaTotal > 0 ? ` / ${job.mediaTotal}` : ""}
                    </span>
                    {job.mediaFailed > 0 ? <span className="bad">失败 {job.mediaFailed}</span> : null}
                    {job.mediaSkipped > 0 ? <span>跳过 {job.mediaSkipped}</span> : null}
                  </div>

                  {job.error ? <div className="backup-error">{job.error}</div> : null}

                  <div className="backup-path mono" title={job.outputDir}>
                    {job.outputDir}
                  </div>

                  {job.state === "completed" ? (
                    <div className="backup-outputs">
                      {job.htmlEntry ? <span>HTML 入口：{job.htmlEntry}</span> : null}
                      {job.jsonPath ? <span>JSON：{job.jsonPath}</span> : null}
                    </div>
                  ) : null}

                  {job.failedMedia.length > 0 ? (
                    <details className="backup-failed">
                      <summary>查看失败媒体（{job.failedMedia.length}）</summary>
                      <ul>
                        {job.failedMedia.slice(0, 50).map((line, index) => (
                          <li key={`${job.id}-failed-${index}`}>{line}</li>
                        ))}
                      </ul>
                      {job.failedMedia.length > 50 ? (
                        <p>仅显示前 50 条，共有 {job.failedMedia.length} 条失败记录。</p>
                      ) : null}
                    </details>
                  ) : null}
                </article>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}
