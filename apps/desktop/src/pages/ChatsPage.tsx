import { useCallback, useEffect, useMemo, useState } from "react";
import { IconRefresh, IconSearch } from "../components/Icons";
import { api, errorText, type BootstrapInfo, type ChatDialogRecord } from "../lib/api";
import { chatTypeLabel, initials } from "../lib/format";

interface ChatsPageProps {
  boot: BootstrapInfo | null;
  onGoAccounts: () => void;
}

const filterOrder = ["private", "group", "supergroup", "channel", "bot"];

export default function ChatsPage({ boot, onGoAccounts }: ChatsPageProps) {
  const [chats, setChats] = useState<ChatDialogRecord[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState("all");
  const [loadedAt, setLoadedAt] = useState<number | null>(null);

  const namespace = boot?.namespace ?? null;
  const signedIn = boot?.signed_in ?? false;

  const load = useCallback(async () => {
    if (!signedIn) {
      setChats(null);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const payload = await api.listChats();
      setChats(payload.chats);
      setLoadedAt(Date.now());
    } catch (err) {
      setError(errorText(err));
    } finally {
      setLoading(false);
    }
  }, [signedIn]);

  useEffect(() => {
    setChats(null);
    setError(null);
    setQuery("");
    setFilter("all");
    if (signedIn) void load();
  }, [namespace, signedIn, load]);

  const filters = useMemo(() => {
    const counts = new Map<string, number>();
    for (const chat of chats ?? []) counts.set(chat.type, (counts.get(chat.type) ?? 0) + 1);
    const keys = Array.from(counts.keys()).sort((a, b) => {
      const ia = filterOrder.indexOf(a);
      const ib = filterOrder.indexOf(b);
      return (ia === -1 ? 99 : ia) - (ib === -1 ? 99 : ib);
    });
    return [
      { id: "all", label: "全部", count: chats?.length ?? 0 },
      ...keys.map((key) => ({ id: key, label: chatTypeLabel(key), count: counts.get(key) ?? 0 })),
    ];
  }, [chats]);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (chats ?? []).filter((chat) => {
      if (filter !== "all" && chat.type !== filter) return false;
      if (!q) return true;
      const haystack = [chat.visible_name, chat.username ?? "", String(chat.id), chat.target]
        .join(" ")
        .toLowerCase();
      return haystack.includes(q);
    });
  }, [chats, filter, query]);

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>会话</h1>
          <p>当前账号可访问的私聊、群组与频道；浏览媒体与下载将在下一阶段接入。</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn ghost" onClick={() => void load()} disabled={!signedIn || loading}>
            <IconRefresh size={16} />
            {loading ? "获取中…" : "刷新会话"}
          </button>
        </div>
      </div>

      {!signedIn ? (
        <div className="card empty-card">
          <p>当前命名空间 {namespace ?? "default"} 还没有登录，无法读取会话。</p>
          <button type="button" className="btn primary" onClick={onGoAccounts}>
            去账号页登录
          </button>
        </div>
      ) : (
        <>
          <div className="toolbar">
            <div className="search-box">
              <IconSearch size={16} />
              <input
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="搜索名称、@username、ID 或 target"
                spellCheck={false}
              />
              {query ? (
                <button type="button" className="clear-btn" onClick={() => setQuery("")} aria-label="清空搜索">
                  ×
                </button>
              ) : null}
            </div>
            <div className="chip-row" role="tablist" aria-label="按类型筛选">
              {filters.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  role="tab"
                  aria-selected={filter === item.id}
                  className={`filter-chip${filter === item.id ? " active" : ""}`}
                  onClick={() => setFilter(item.id)}
                >
                  {item.label}
                  <span>{item.count}</span>
                </button>
              ))}
            </div>
          </div>

          {error ? (
            <div className="alert error" role="alert">
              {error}
            </div>
          ) : null}

          {chats === null && loading ? (
            <div className="card skeleton-card">正在从 Telegram 读取会话列表…（首次可能需要几秒）</div>
          ) : null}

          {chats !== null ? (
            <>
              <div className="list-summary">
                共 {chats.length} 个会话
                {query || filter !== "all" ? ` · 当前筛选出 ${visible.length} 个` : ""}
                {loadedAt ? ` · 更新于 ${new Date(loadedAt).toLocaleTimeString()}` : ""}
              </div>
              {visible.length === 0 ? (
                <div className="card empty-card">
                  <p>{chats.length === 0 ? "账号下没有可访问的会话。" : "没有符合条件的会话。"}</p>
                </div>
              ) : (
                <ul className="chat-list">
                  {visible.map((chat) => {
                    const name = chat.visible_name || chat.username || `会话 ${chat.id}`;
                    const topics = chat.topics?.length ?? 0;
                    return (
                      <li key={`${chat.id}-${chat.target}`} className="chat-row">
                        <div className={`avatar type-${chat.type}`}>{initials(name)}</div>
                        <div className="chat-main">
                          <div className="chat-title">
                            <strong>{name}</strong>
                            <span className={`type-badge t-${chat.type}`}>{chatTypeLabel(chat.type)}</span>
                            {topics > 0 ? <span className="tag">话题 {topics}</span> : null}
                          </div>
                          <div className="chat-sub">
                            {chat.username ? <span>@{chat.username.replace(/^@/, "")}</span> : null}
                            <span>ID {chat.id}</span>
                            <span>target {chat.target}</span>
                            {chat.topics_error ? <span className="warn-text">话题不可读</span> : null}
                          </div>
                        </div>
                      </li>
                    );
                  })}
                </ul>
              )}
            </>
          ) : null}
        </>
      )}
    </div>
  );
}
