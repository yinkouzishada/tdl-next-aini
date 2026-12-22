import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  IconAudio,
  IconFile,
  IconImage,
  IconRefresh,
  IconSearch,
  IconTransfers,
  IconVideo,
} from "../components/Icons";
import {
  api,
  errorText,
  type BootstrapInfo,
  type DialogDto,
  type MediaItem,
  type PeerRef,
} from "../lib/api";
import {
  dialogKindLabel,
  formatBytes,
  formatUnixDate,
  initials,
  mediaKindLabel,
} from "../lib/format";

interface ChatsPageProps {
  boot: BootstrapInfo | null;
  onGoAccounts: () => void;
  onToast: (text: string, kind?: "ok" | "error") => void;
}

type TypeFilter = "all" | "user" | "group" | "channel" | "forum";

function dialogTypeId(d: DialogDto): Exclude<TypeFilter, "all"> {
  if (d.peer.kind === "User") return "user";
  if (d.isForum) return "forum";
  if (d.peer.kind === "Channel" && !d.isBroadcast) return "group";
  if (d.peer.kind === "Chat") return "group";
  return "channel";
}

function MediaKindIcon({ kind, size = 20 }: { kind: string; size?: number }) {
  if (kind === "photo" || kind === "image") return <IconImage size={size} />;
  if (kind === "video") return <IconVideo size={size} />;
  if (kind === "audio") return <IconAudio size={size} />;
  return <IconFile size={size} />;
}

const THUMB_CONCURRENCY = 3;
let thumbActive = 0;
const thumbWaiters: Array<() => void> = [];

async function acquireThumbSlot() {
  if (thumbActive < THUMB_CONCURRENCY) {
    thumbActive += 1;
    return;
  }
  await new Promise<void>((resolve) => {
    thumbWaiters.push(() => {
      thumbActive += 1;
      resolve();
    });
  });
}

function releaseThumbSlot() {
  thumbActive = Math.max(0, thumbActive - 1);
  const next = thumbWaiters.shift();
  if (next) next();
}

function MediaThumb({ peer, item }: { peer: PeerRef; item: MediaItem }) {
  const holderRef = useRef<HTMLDivElement>(null);
  const [visible, setVisible] = useState(false);
  const [url, setUrl] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (!item.hasThumbnail || url || failed) return;
    const el = holderRef.current;
    if (!el) return;
    if (typeof IntersectionObserver === "undefined") {
      setVisible(true);
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setVisible(true);
          observer.disconnect();
        }
      },
      { rootMargin: "240px" },
    );
    observer.observe(el);
    return () => observer.disconnect();
  }, [item.hasThumbnail, url, failed]);

  useEffect(() => {
    if (!visible || !item.hasThumbnail || url || failed) return;
    let cancelled = false;
    void (async () => {
      await acquireThumbSlot();
      try {
        const data = await api.getMediaThumbnail(peer, item.messageId);
        if (cancelled) return;
        if (data) setUrl(data);
        else setFailed(true);
      } catch {
        if (!cancelled) setFailed(true);
      } finally {
        releaseThumbSlot();
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [visible, item.hasThumbnail, item.messageId, peer, url, failed]);

  return (
    <div ref={holderRef} className={`media-tile${url ? " has-thumb" : ""}`}>
      {url ? <img className="media-thumb" src={url} alt="" loading="lazy" draggable={false} /> : <MediaKindIcon kind={item.kind} size={32} />}
      <span className="media-kind">{mediaKindLabel(item.kind)}</span>
      {item.kind === "video" && url ? (
        <span className="media-play" aria-hidden="true">
          ▶
        </span>
      ) : null}
    </div>
  );
}

export default function ChatsPage({ boot, onGoAccounts, onToast }: ChatsPageProps) {
  const namespace = boot?.namespace ?? null;
  const signedIn = boot?.signed_in ?? false;

  const [dialogs, setDialogs] = useState<DialogDto[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<TypeFilter>("all");

  const [selected, setSelected] = useState<DialogDto | null>(null);
  const selectedRef = useRef<DialogDto | null>(null);
  const [media, setMedia] = useState<MediaItem[]>([]);
  const [mediaLoading, setMediaLoading] = useState(false);
  const [mediaMore, setMediaMore] = useState(false);
  const [mediaError, setMediaError] = useState<string | null>(null);
  const [scanned, setScanned] = useState(0);
  const [nextBefore, setNextBefore] = useState<number | null>(null);
  const [hasMore, setHasMore] = useState(false);
  const [downloadBusy, setDownloadBusy] = useState<number | null>(null);

  const loadDialogs = useCallback(async () => {
    if (!signedIn) {
      setDialogs(null);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const list = await api.listDialogs();
      setDialogs(list);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoading(false);
    }
  }, [signedIn]);

  useEffect(() => {
    setDialogs(null);
    setError(null);
    setSelected(null);
    selectedRef.current = null;
    setMedia([]);
    setMediaError(null);
    setQuery("");
    setFilter("all");
    if (signedIn) void loadDialogs();
  }, [namespace, signedIn, loadDialogs]);

  const loadMedia = useCallback(
    async (dialog: DialogDto, before: number, append: boolean) => {
      if (append) {
        setMediaMore(true);
      } else {
        setMediaLoading(true);
        setMedia([]);
        setNextBefore(null);
        setHasMore(false);
        setScanned(0);
      }
      setMediaError(null);
      try {
        const page = await api.listMedia(dialog.peer, before);
        if (selectedRef.current !== dialog) return;
        setMedia((prev) => (append ? [...prev, ...page.media] : page.media));
        setScanned((prev) => (append ? prev + page.scanned : page.scanned));
        setNextBefore(page.nextBefore);
        setHasMore(page.hasMore && page.nextBefore !== null);
      } catch (err) {
        if (selectedRef.current === dialog) setMediaError(errorText(err));
      } finally {
        if (selectedRef.current === dialog) {
          setMediaLoading(false);
          setMediaMore(false);
        }
      }
    },
    [],
  );

  const selectDialog = (dialog: DialogDto) => {
    selectedRef.current = dialog;
    setSelected(dialog);
    void loadMedia(dialog, 0, false);
  };

  const filters = useMemo(() => {
    const counts: Record<string, number> = { all: dialogs?.length ?? 0, user: 0, group: 0, channel: 0, forum: 0 };
    for (const d of dialogs ?? []) counts[dialogTypeId(d)] += 1;
    const items: { id: TypeFilter; label: string }[] = [
      { id: "all", label: "全部" },
      { id: "user", label: "私聊" },
      { id: "group", label: "群组" },
      { id: "channel", label: "频道" },
      { id: "forum", label: "论坛" },
    ];
    return items.map((item) => ({ ...item, count: counts[item.id] ?? 0 }));
  }, [dialogs]);

  const visibleDialogs = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (dialogs ?? []).filter((d) => {
      if (filter !== "all" && dialogTypeId(d) !== filter) return false;
      if (!q) return true;
      const haystack = [d.title, d.username ?? "", String(d.peer.id), d.peer.kind].join(" ").toLowerCase();
      return haystack.includes(q);
    });
  }, [dialogs, filter, query]);

  const downloadMedia = async (item: MediaItem) => {
    if (!selected) return;
    setDownloadBusy(item.messageId);
    try {
      const started = await api.downloadChatMedia(selected.peer as PeerRef, item.messageId, null);
      onToast(`已开始下载「${started.name}」到默认下载目录，进度见「传输」页`);
    } catch (err) {
      onToast(errorText(err), "error");
    } finally {
      setDownloadBusy(null);
    }
  };

  return (
    <div className="page chats-page">
      <div className="page-head">
        <div>
          <h1>会话与媒体</h1>
          <p>选择一个会话，浏览最近消息里的图片、视频、音频与文件，点「下载」即可保存到默认下载目录。</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn ghost" onClick={() => void loadDialogs()} disabled={!signedIn || loading}>
            <IconRefresh size={16} />
            {loading ? "获取中…" : "刷新会话"}
          </button>
        </div>
      </div>

      {!signedIn ? (
        <div className="card empty-card">
          <p>当前命名空间 {namespace ?? "default"} 还没有登录，无法读取会话与媒体。</p>
          <button type="button" className="btn primary" onClick={onGoAccounts}>
            去账号页登录
          </button>
        </div>
      ) : (
        <>
          {error ? (
            <div className="alert error" role="alert">
              {error}
            </div>
          ) : null}

          <div className="chats-layout">
            <aside className="card dialog-pane">
              <div className="pane-head">
                <div className="search-box compact">
                  <IconSearch size={16} />
                  <input
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    placeholder="搜索会话、@username 或 ID"
                    spellCheck={false}
                  />
                  {query ? (
                    <button type="button" className="clear-btn" onClick={() => setQuery("")} aria-label="清空搜索">
                      ×
                    </button>
                  ) : null}
                </div>
                <div className="chip-row">
                  {filters.map((item) => (
                    <button
                      key={item.id}
                      type="button"
                      className={`filter-chip${filter === item.id ? " active" : ""}`}
                      onClick={() => setFilter(item.id)}
                    >
                      {item.label}
                      <span>{item.count}</span>
                    </button>
                  ))}
                </div>
              </div>

              {dialogs === null && loading ? (
                <div className="pane-empty">正在读取会话列表…</div>
              ) : visibleDialogs.length === 0 ? (
                <div className="pane-empty">{dialogs && dialogs.length > 0 ? "没有符合条件的会话。" : "没有可访问的会话。"}</div>
              ) : (
                <ul className="dialog-list">
                  {visibleDialogs.map((d) => {
                    const active = selected?.peer.id === d.peer.id && selected?.peer.kind === d.peer.kind;
                    const type = dialogTypeId(d);
                    return (
                      <li key={`${d.peer.kind}-${d.peer.id}`}>
                        <button
                          type="button"
                          className={`dialog-item${active ? " active" : ""}`}
                          onClick={() => selectDialog(d)}
                        >
                          <span className={`avatar sm type-${type}`}>{initials(d.title || d.username || "?")}</span>
                          <span className="dialog-main">
                            <span className="dialog-title">
                              <strong>{d.title || d.username || `会话 ${d.peer.id}`}</strong>
                              <span className={`type-badge t-${type === "channel" ? "channel" : type === "user" ? "private" : type === "forum" ? "group" : "group"}`}>
                                {dialogKindLabel(d)}
                              </span>
                            </span>
                            <span className="dialog-sub">
                              {d.username ? `@${d.username.replace(/^@/, "")}` : `ID ${d.peer.id}`}
                              {d.noforwards ? " · 禁止转发" : ""}
                            </span>
                          </span>
                        </button>
                      </li>
                    );
                  })}
                </ul>
              )}
            </aside>

            <section className="card media-pane">
              {!selected ? (
                <div className="pane-empty tall">
                  <p>从左侧选择一个会话，查看其中的媒体。</p>
                  <p className="field-help">每次读取最近 50 条消息，可按需继续加载更早的消息。</p>
                </div>
              ) : (
                <>
                  <header className="media-head">
                    <div>
                      <h3>
                        {selected.title || selected.username || `会话 ${selected.peer.id}`}
                        <span className="tag">{dialogKindLabel(selected)}</span>
                      </h3>
                      <p className="field-help">
                        已检查 {scanned} 条消息，找到 {media.length} 个媒体
                        {hasMore ? "" : " · 已到最早"}
                      </p>
                    </div>
                    <button
                      type="button"
                      className="btn ghost small"
                      onClick={() => void loadMedia(selected, 0, false)}
                      disabled={mediaLoading || mediaMore}
                    >
                      <IconRefresh size={15} />
                      刷新媒体
                    </button>
                  </header>

                  {mediaError ? (
                    <div className="alert error" role="alert">
                      {mediaError}
                    </div>
                  ) : null}

                  <div className="media-scroll">
                    {mediaLoading ? (
                      <div className="pane-empty">正在读取消息记录…</div>
                    ) : media.length === 0 ? (
                      <div className="pane-empty">
                        <p>最近 {scanned} 条消息里没有媒体附件。</p>
                        {hasMore ? (
                          <button
                            type="button"
                            className="btn small"
                            onClick={() => void loadMedia(selected, nextBefore ?? 0, true)}
                          >
                            加载更早的消息
                          </button>
                        ) : null}
                      </div>
                    ) : (
                      <>
                        <div className="media-grid">
                          {media.map((item) => (
                            <article key={`${item.messageId}-${item.fileName}`} className={`media-card k-${item.kind}`}>
                              <MediaThumb peer={selected.peer} item={item} />
                              <div className="media-body">
                                <strong title={item.fileName}>{item.fileName}</strong>
                                <div className="media-meta">
                                  <span>{formatBytes(item.size)}</span>
                                  <span>#{item.messageId}</span>
                                  <span>{formatUnixDate(item.date)}</span>
                                </div>
                                {item.mimeType ? <div className="media-mime">{item.mimeType}</div> : null}
                                {item.caption ? <div className="media-caption">{item.caption}</div> : null}
                                <button
                                  type="button"
                                  className="btn primary small"
                                  onClick={() => void downloadMedia(item)}
                                  disabled={downloadBusy !== null}
                                >
                                  <IconTransfers size={14} />
                                  {downloadBusy === item.messageId ? "请求中…" : "下载到默认目录"}
                                </button>
                              </div>
                            </article>
                          ))}
                        </div>
                        {hasMore ? (
                          <div className="media-more">
                            <button
                              type="button"
                              className="btn"
                              onClick={() => void loadMedia(selected, nextBefore ?? 0, true)}
                              disabled={mediaMore}
                            >
                              {mediaMore ? "加载中…" : "加载更早的消息"}
                            </button>
                          </div>
                        ) : null}
                      </>
                    )}
                  </div>
                </>
              )}
            </section>
          </div>
        </>
      )}
    </div>
  );
}
