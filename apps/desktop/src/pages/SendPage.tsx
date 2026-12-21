import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, errorText, type BootstrapInfo, type ForwardFinished, type UploadFinished } from "../lib/api";

interface SendPageProps {
  boot: BootstrapInfo | null;
  onGoAccounts: () => void;
  onToast: (text: string, kind?: "ok" | "error") => void;
}

type Tab = "upload" | "forward";

function parseTopicId(raw: string): number | null {
  const value = raw.trim();
  if (!value) return null;
  const num = Number(value);
  if (!Number.isInteger(num) || num < 0) {
    throw new Error("话题/线程 ID 必须是非负整数");
  }
  return num;
}

export default function SendPage({ boot, onGoAccounts, onToast }: SendPageProps) {
  const namespace = boot?.namespace ?? null;
  const signedIn = boot?.signed_in ?? false;
  const [tab, setTab] = useState<Tab>("upload");

  // ---- upload state ----
  const [pathsText, setPathsText] = useState("");
  const [chat, setChat] = useState("");
  const [upTopic, setUpTopic] = useState("");
  const [caption, setCaption] = useState("");
  const [includeExts, setIncludeExts] = useState("");
  const [excludeExts, setExcludeExts] = useState("");
  const [photo, setPhoto] = useState(false);
  const [group, setGroup] = useState(false);
  const [removeSource, setRemoveSource] = useState(false);
  const [upRestart, setUpRestart] = useState(false);
  const [uploadError, setUploadError] = useState<string | null>(null);
  const [lastUpload, setLastUpload] = useState<UploadFinished | null>(null);
  const [pendingUpload, setPendingUpload] = useState<string | null>(null);
  const pendingUploadRef = useRef<string | null>(null);
  const uploadBusy = pendingUpload !== null;

  // ---- forward state ----
  const [fromText, setFromText] = useState("");
  const [to, setTo] = useState("");
  const [fwdTopic, setFwdTopic] = useState("");
  const [edit, setEdit] = useState("");
  const [mode, setMode] = useState<"direct" | "clone">("direct");
  const [silent, setSilent] = useState(false);
  const [single, setSingle] = useState(false);
  const [fwdDesc, setFwdDesc] = useState(false);
  const [dropAuthor, setDropAuthor] = useState(false);
  const [dropCaptions, setDropCaptions] = useState(false);
  const [forwardError, setForwardError] = useState<string | null>(null);
  const [lastForward, setLastForward] = useState<ForwardFinished | null>(null);
  const [lastForwardPreview, setLastForwardPreview] = useState(false);
  const [pendingForward, setPendingForward] = useState<string | null>(null);
  const pendingForwardRef = useRef<string | null>(null);
  const forwardBusy = pendingForward !== null;

  const finishUpload = useCallback(
    (payload: UploadFinished) => {
      pendingUploadRef.current = null;
      setPendingUpload(null);
      setLastUpload(payload);
      if (payload.ok) {
        const count = payload.uploaded.length;
        onToast(count > 0 ? `上传完成：已发送 ${count} 个文件` : "上传完成：没有新文件需要发送", "ok");
      } else {
        onToast(payload.error ?? "上传失败", "error");
      }
    },
    [onToast],
  );

  const finishForward = useCallback(
    (payload: ForwardFinished, preview: boolean) => {
      pendingForwardRef.current = null;
      setPendingForward(null);
      setLastForwardPreview(preview || payload.dryRunCount > 0 || payload.dryRunItems.length > 0);
      setLastForward(payload);
      if (payload.ok) {
        onToast(preview ? `转发预览完成：${payload.dryRunCount} 项` : "转发任务完成", "ok");
      } else {
        onToast(payload.error ?? "转发失败", "error");
      }
    },
    [onToast],
  );

  useEffect(() => {
    const dispose: Array<() => void> = [];
    void listen<UploadFinished>("upload://finished", (event) => {
      if (event.payload.jobId === pendingUploadRef.current) finishUpload(event.payload);
    })
      .then((un) => dispose.push(un))
      .catch(() => undefined);
    void listen<ForwardFinished>("forward://finished", (event) => {
      if (event.payload.jobId === pendingForwardRef.current) {
        const preview =
          event.payload.dryRunCount > 0 || event.payload.dryRunItems.length > 0;
        finishForward(event.payload, preview);
      }
    })
      .then((un) => dispose.push(un))
      .catch(() => undefined);
    return () => {
      for (const un of dispose) un();
    };
  }, [finishUpload, finishForward]);

  // Fallback poll in case a finished event was missed.
  useEffect(() => {
    if (!pendingUpload) return;
    const jobId = pendingUpload;
    const timer = window.setInterval(() => {
      void api
        .getUploadJob(jobId)
        .then((payload) => {
          if (payload && pendingUploadRef.current === jobId) finishUpload(payload);
        })
        .catch(() => undefined);
    }, 1400);
    return () => window.clearInterval(timer);
  }, [pendingUpload, finishUpload]);

  useEffect(() => {
    if (!pendingForward) return;
    const jobId = pendingForward;
    const timer = window.setInterval(() => {
      void api
        .getForwardJob(jobId)
        .then((payload) => {
          if (payload && pendingForwardRef.current === jobId) {
            finishForward(payload, payload.dryRunCount > 0 || payload.dryRunItems.length > 0);
          }
        })
        .catch(() => undefined);
    }, 1400);
    return () => window.clearInterval(timer);
  }, [pendingForward, finishForward]);

  const startUpload = async () => {
    setUploadError(null);
    try {
      const paths = pathsText
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter(Boolean);
      if (paths.length === 0) {
        throw new Error("请至少填写一个本地文件或目录路径（每行一个）");
      }
      const topicId = parseTopicId(upTopic);
      const started = await api.startUpload({
        paths,
        chat: chat.trim() || null,
        topicId,
        caption: caption.trim() || null,
        photo,
        group,
        remove: removeSource,
        restart: upRestart,
        includeExts: includeExts.trim() ? [includeExts.trim()] : [],
        excludeExts: excludeExts.trim() ? [excludeExts.trim()] : [],
      });
      pendingUploadRef.current = started.jobId;
      setPendingUpload(started.jobId);
      setLastUpload(null);
      onToast(`已开始上传任务 ${started.jobId}，进度见「传输」页`);
    } catch (err) {
      setUploadError(errorText(err));
    }
  };

  const startForward = async (dryRun: boolean) => {
    setForwardError(null);
    try {
      const from = fromText
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter(Boolean);
      if (from.length === 0) {
        throw new Error("请至少填写一个消息链接或导出 JSON 路径（每行一个）");
      }
      const topicId = parseTopicId(fwdTopic);
      const started = await api.startForward({
        from,
        to: to.trim() || null,
        topicId,
        edit: edit.trim() || null,
        mode,
        silent,
        single,
        desc: fwdDesc,
        dropAuthor,
        dropCaptions,
        dryRun,
      });
      pendingForwardRef.current = started.jobId;
      setPendingForward(started.jobId);
      setLastForward(null);
      onToast(dryRun ? "正在生成转发预览…" : `已开始转发任务 ${started.jobId}`);
    } catch (err) {
      setForwardError(errorText(err));
    }
  };

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>发送</h1>
          <p>上传本地文件到 Telegram，或把已有消息转发 / 克隆到目标会话；传输过程实时显示在「传输」页。</p>
        </div>
      </div>

      {!signedIn ? (
        <div className="alert warn" role="status">
          <span>当前命名空间 {namespace ?? "default"} 尚未登录，上传与转发都需要已登录账号。</span>
          <button type="button" className="link-btn inline-link" onClick={onGoAccounts}>
            去账号页登录
          </button>
        </div>
      ) : null}

      <div className="seg send-tabs" role="tablist" aria-label="发送方式">
        <button
          type="button"
          role="tab"
          aria-selected={tab === "upload"}
          className={`seg-item${tab === "upload" ? " active" : ""}`}
          onClick={() => setTab("upload")}
        >
          上传文件
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "forward"}
          className={`seg-item${tab === "forward" ? " active" : ""}`}
          onClick={() => setTab("forward")}
        >
          转发消息
        </button>
      </div>

      {tab === "upload" ? (
        <>
          <form className="card download-form" onSubmit={(e) => e.preventDefault()}>
            <section className="form-section">
              <div className="form-section-head">
                <h3>本地文件</h3>
                <span className="field-help">每行一个文件或目录路径（目录会递归）</span>
              </div>
              <textarea
                className="textarea"
                rows={3}
                value={pathsText}
                onChange={(e) => {
                  setPathsText(e.target.value);
                  if (uploadError) setUploadError(null);
                }}
                placeholder={"C:\\Users\\你\\Downloads\\clip.mp4\nC:\\Users\\你\\Pictures\\album"}
                spellCheck={false}
                disabled={uploadBusy}
              />
            </section>

            <section className="form-section">
              <div className="form-section-head">
                <h3>目标</h3>
              </div>
              <div className="form-grid">
                <label className="field">
                  <span className="field-label">目标会话</span>
                  <input
                    className="input"
                    value={chat}
                    onChange={(e) => setChat(e.target.value)}
                    placeholder="me（默认，Saved Messages）、@username、链接或数字 ID"
                    spellCheck={false}
                    disabled={uploadBusy}
                  />
                </label>
                <label className="field">
                  <span className="field-label">论坛话题 / 线程 ID（可选）</span>
                  <input
                    className="input"
                    value={upTopic}
                    onChange={(e) => setUpTopic(e.target.value)}
                    placeholder="仅论坛群组需要，例如 12"
                    inputMode="numeric"
                    disabled={uploadBusy}
                  />
                </label>
                <label className="field span-2">
                  <span className="field-label">说明文字（可选）</span>
                  <textarea
                    className="textarea caption-area"
                    rows={2}
                    value={caption}
                    onChange={(e) => setCaption(e.target.value)}
                    placeholder="作为消息说明 / 标题发送，按 Telegram HTML 解析"
                    spellCheck={false}
                    disabled={uploadBusy}
                  />
                </label>
              </div>
            </section>

            <section className="form-section">
              <div className="form-section-head">
                <h3>过滤（可选）</h3>
              </div>
              <div className="form-grid">
                <label className="field">
                  <span className="field-label">只上传这些扩展名</span>
                  <input
                    className="input"
                    value={includeExts}
                    onChange={(e) => setIncludeExts(e.target.value)}
                    placeholder="mp4, jpg"
                    spellCheck={false}
                    disabled={uploadBusy}
                  />
                </label>
                <label className="field">
                  <span className="field-label">排除这些扩展名</span>
                  <input
                    className="input"
                    value={excludeExts}
                    onChange={(e) => setExcludeExts(e.target.value)}
                    placeholder="txt, tmp"
                    spellCheck={false}
                    disabled={uploadBusy}
                  />
                </label>
              </div>
            </section>

            <section className="form-section">
              <div className="form-section-head">
                <h3>选项</h3>
              </div>
              <div className="option-grid">
                <label className="check-chip">
                  <input type="checkbox" checked={photo} onChange={(e) => setPhoto(e.target.checked)} disabled={uploadBusy} />
                  <span>
                    以图片形式发送
                    <small>压缩成照片，而不是原图文件</small>
                  </span>
                </label>
                <label className="check-chip">
                  <input type="checkbox" checked={group} onChange={(e) => setGroup(e.target.checked)} disabled={uploadBusy} />
                  <span>
                    合并为相册
                    <small>每 10 个一组批量发送</small>
                  </span>
                </label>
                <label className="check-chip">
                  <input type="checkbox" checked={upRestart} onChange={(e) => setUpRestart(e.target.checked)} disabled={uploadBusy} />
                  <span>
                    忽略缓存重新上传
                    <small>不使用已保存的断点与去重收据</small>
                  </span>
                </label>
                <label className="check-chip danger-chip">
                  <input type="checkbox" checked={removeSource} onChange={(e) => setRemoveSource(e.target.checked)} disabled={uploadBusy} />
                  <span>
                    送达后删除本地源文件
                    <small>仅在确认发送成功后删除（SHA-256 复核）</small>
                  </span>
                </label>
              </div>
              {uploadError ? (
                <div className="alert error" role="alert">
                  {uploadError}
                </div>
              ) : null}
              <div className="row end">
                <button
                  type="button"
                  className="btn primary"
                  onClick={() => void startUpload()}
                  disabled={uploadBusy || pendingUpload !== null}
                >
                  {pendingUpload ? `上传中 ${pendingUpload}…` : "开始上传"}
                </button>
              </div>
            </section>
          </form>

          {lastUpload ? (
            <section className={`card panel${lastUpload.ok ? "" : " panel-error"}`}>
              <header className="panel-head">
                <div>
                  <h3>{lastUpload.ok ? "上传完成" : "上传失败"}</h3>
                  <p className="field-help">
                    {lastUpload.ok
                      ? `已发送 ${lastUpload.uploaded.length} 个文件 · 幂等跳过 ${lastUpload.skippedIdempotent} · 已删除源文件 ${lastUpload.removedFiles.length}`
                      : lastUpload.error ?? "未知错误"}
                  </p>
                </div>
              </header>
              {lastUpload.uploaded.length > 0 ? (
                <div className="table-wrap">
                  <table className="data-table">
                    <thead>
                      <tr>
                        <th>本地源文件</th>
                        <th>目标 peer</th>
                        <th>产生的消息</th>
                      </tr>
                    </thead>
                    <tbody>
                      {lastUpload.uploaded.map((item) => (
                        <tr key={item.sourcePath}>
                          <td className="dest-cell" title={item.sourcePath}>
                            {item.sourcePath}
                          </td>
                          <td className="num muted-cell">{item.targetPeerId}</td>
                          <td className="num">
                            {item.sentMessageIds.length > 0
                              ? item.sentMessageIds.map((id) => `#${id}`).join(" ")
                              : "—"}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : null}
              {lastUpload.removedFiles.length > 0 ? (
                <div className="alert warn">已删除本地文件：{lastUpload.removedFiles.join("、")}</div>
              ) : null}
            </section>
          ) : null}
        </>
      ) : null}

      {tab === "forward" ? (
        <>
          <form className="card download-form" onSubmit={(e) => e.preventDefault()}>
            <section className="form-section">
              <div className="form-section-head">
                <h3>来源消息</h3>
                <span className="field-help">每行一个链接或导出 JSON 路径</span>
              </div>
              <textarea
                className="textarea"
                rows={3}
                value={fromText}
                onChange={(e) => {
                  setFromText(e.target.value);
                  if (forwardError) setForwardError(null);
                }}
                placeholder={"https://t.me/频道名/123\nhttps://t.me/c/1234567890/45"}
                spellCheck={false}
                disabled={forwardBusy}
              />
            </section>

            <section className="form-section">
              <div className="form-section-head">
                <h3>目标与内容</h3>
              </div>
              <div className="form-grid">
                <label className="field">
                  <span className="field-label">目标会话</span>
                  <input
                    className="input"
                    value={to}
                    onChange={(e) => setTo(e.target.value)}
                    placeholder="me（默认，Saved Messages）、@username、链接或数字 ID"
                    spellCheck={false}
                    disabled={forwardBusy}
                  />
                </label>
                <label className="field">
                  <span className="field-label">论坛话题 / 线程 ID（可选）</span>
                  <input
                    className="input"
                    value={fwdTopic}
                    onChange={(e) => setFwdTopic(e.target.value)}
                    placeholder="例如 12"
                    inputMode="numeric"
                    disabled={forwardBusy}
                  />
                </label>
                <label className="field span-2">
                  <span className="field-label">改写文字（可选）</span>
                  <textarea
                    className="textarea caption-area"
                    rows={2}
                    value={edit}
                    onChange={(e) => setEdit(e.target.value)}
                    placeholder="替换原消息文字 / 说明，按 Telegram HTML 解析；留空保留原文"
                    spellCheck={false}
                    disabled={forwardBusy}
                  />
                </label>
              </div>
              <div className="field">
                <span className="field-label">方式</span>
                <div className="seg" role="radiogroup" aria-label="转发方式">
                  <button
                    type="button"
                    role="radio"
                    aria-checked={mode === "direct"}
                    className={`seg-item${mode === "direct" ? " active" : ""}`}
                    onClick={() => setMode("direct")}
                    disabled={forwardBusy}
                  >
                    直接转发（服务器转发）
                  </button>
                  <button
                    type="button"
                    role="radio"
                    aria-checked={mode === "clone"}
                    className={`seg-item${mode === "clone" ? " active" : ""}`}
                    onClick={() => setMode("clone")}
                    disabled={forwardBusy}
                  >
                    克隆（复制内容并去掉作者头）
                  </button>
                </div>
              </div>
            </section>

            <section className="form-section">
              <div className="form-section-head">
                <h3>选项</h3>
              </div>
              <div className="option-grid">
                <label className="check-chip">
                  <input type="checkbox" checked={silent} onChange={(e) => setSilent(e.target.checked)} disabled={forwardBusy} />
                  <span>
                    静默发送
                    <small>不通知对方</small>
                  </span>
                </label>
                <label className="check-chip">
                  <input type="checkbox" checked={single} onChange={(e) => setSingle(e.target.checked)} disabled={forwardBusy} />
                  <span>
                    仅指定消息
                    <small>相册链接只发单条，不自动带整组</small>
                  </span>
                </label>
                <label className="check-chip">
                  <input type="checkbox" checked={fwdDesc} onChange={(e) => setFwdDesc(e.target.checked)} disabled={forwardBusy} />
                  <span>
                    按消息 ID 倒序
                    <small>从新到旧处理</small>
                  </span>
                </label>
                <label className="check-chip">
                  <input type="checkbox" checked={dropAuthor} onChange={(e) => setDropAuthor(e.target.checked)} disabled={forwardBusy} />
                  <span>
                    去掉作者署名
                    <small>移除原消息署名头</small>
                  </span>
                </label>
                <label className="check-chip">
                  <input type="checkbox" checked={dropCaptions} onChange={(e) => setDropCaptions(e.target.checked)} disabled={forwardBusy} />
                  <span>
                    去掉说明文字
                    <small>直接转发时须同时去掉作者署名</small>
                  </span>
                </label>
              </div>
              {forwardError ? (
                <div className="alert error" role="alert">
                  {forwardError}
                </div>
              ) : null}
              <div className="row end">
                <button
                  type="button"
                  className="btn ghost"
                  onClick={() => void startForward(true)}
                  disabled={forwardBusy || pendingForward !== null}
                >
                  预览（不改动消息）
                </button>
                <button
                  type="button"
                  className="btn primary"
                  onClick={() => void startForward(false)}
                  disabled={forwardBusy || pendingForward !== null}
                >
                  {pendingForward ? `处理中 ${pendingForward}…` : "开始转发"}
                </button>
              </div>
            </section>
          </form>

          {lastForward ? (
            <section className={`card panel${lastForward.ok ? "" : " panel-error"}`}>
              <header className="panel-head">
                <div>
                  <h3>
                    {!lastForward.ok
                      ? "转发失败"
                      : lastForwardPreview
                        ? "转发预览"
                        : "转发完成"}
                  </h3>
                  <p className="field-help">
                    {!lastForward.ok
                      ? lastForward.error ?? "未知错误"
                      : lastForwardPreview
                        ? `预计处理 ${lastForward.dryRunCount} 项（未发送任何消息）`
                        : `直接转发 ${lastForward.forwardedCount} · 克隆 ${lastForward.clonedCount} · 跳过已删除 ${lastForward.skippedDeleted}`}
                  </p>
                </div>
              </header>

              {lastForwardPreview && lastForward.dryRunItems.length > 0 ? (
                <div className="table-wrap">
                  <table className="data-table">
                    <thead>
                      <tr>
                        <th>目标会话</th>
                        <th>来源 peer</th>
                        <th>消息 IDs</th>
                        <th>实际方式</th>
                      </tr>
                    </thead>
                    <tbody>
                      {lastForward.dryRunItems.map((item, idx) => (
                        <tr key={`${item.fromPeerId}-${idx}`}>
                          <td>
                            {item.toPeerLabel} <span className="muted-cell">({item.toPeerId})</span>
                          </td>
                          <td className="num muted-cell">{item.fromPeerId}</td>
                          <td className="num">{item.messageIds.map((id) => `#${id}`).join(" ")}</td>
                          <td>{item.mode === "clone" ? "克隆" : "直接转发"}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : null}

              {!lastForwardPreview && lastForward.ok ? (
                <div className="info-line">
                  <span>本次产生的消息：</span>
                  <code>
                    {lastForward.sentMessageIds.length > 0
                      ? lastForward.sentMessageIds.map((id) => `#${id}`).join(" ")
                      : "—"}
                  </code>
                </div>
              ) : null}
            </section>
          ) : null}
        </>
      ) : null}
    </div>
  );
}
