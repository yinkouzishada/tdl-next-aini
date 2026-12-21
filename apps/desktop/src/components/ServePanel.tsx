import { useCallback, useEffect, useState } from "react";
import { api, errorText, type ServeInfo } from "../lib/api";
import { formatBytes } from "../lib/format";
import { IconCopy, IconTransfers } from "./Icons";

interface ServePanelProps {
  signedIn: boolean;
  namespace: string | null;
  onToast: (text: string, kind?: "ok" | "error") => void;
}

export default function ServePanel({ signedIn, namespace, onToast }: ServePanelProps) {
  const [sources, setSources] = useState("");
  const [port, setPort] = useState("");
  const [takeout, setTakeout] = useState(false);
  const [info, setInfo] = useState<ServeInfo | null>(null);
  const [busy, setBusy] = useState<"start" | "stop" | "load" | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setBusy("load");
    try {
      const current = await api.getServeInfo();
      setInfo(current);
    } catch {
      setInfo(null);
    } finally {
      setBusy(null);
    }
  }, []);

  useEffect(() => {
    setError(null);
    setInfo(null);
    void refresh();
  }, [namespace, refresh]);

  const copy = async (text: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text);
      onToast(`已复制${label}`);
    } catch {
      onToast("复制失败，请手动选中文本复制", "error");
    }
  };

  const start = async () => {
    setError(null);
    const lines = sources
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    if (lines.length === 0) {
      setError("请填写要推流播放的消息链接或导出 JSON 路径（每行一个）");
      return;
    }
    let portNumber: number | null = null;
    if (port.trim()) {
      const num = Number(port.trim());
      if (!Number.isInteger(num) || num < 1 || num > 65535) {
        setError("端口必须是 1–65535 的整数（留空使用默认 8080）");
        return;
      }
      portNumber = num;
    }
    setBusy("start");
    try {
      const started = await api.startServe({ sources: lines, port: portNumber, takeout });
      setInfo(started);
      onToast(`推流服务已启动：${started.url}`);
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(null);
    }
  };

  const stop = async () => {
    setError(null);
    setBusy("stop");
    try {
      await api.stopServe();
      setInfo(null);
      onToast("推流服务已停止");
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(null);
    }
  };

  return (
    <section className="card panel serve-panel">
      <header className="panel-head">
        <div>
          <h3>本地推流播放</h3>
          <p className="field-help">
            不落盘：把指定消息里的媒体通过本地 HTTP（字节范围请求）提供给播放器。服务只监听 127.0.0.1，访问需携带 Bearer Token。
          </p>
        </div>
        {info ? (
          <span className="serve-live">
            <span className="dot on" />
            运行中 · 端口 {info.port}
          </span>
        ) : null}
      </header>

      {error ? (
        <div className="alert error" role="alert">
          {error}
        </div>
      ) : null}

      {info ? (
        <div className="serve-active">
          <div className="serve-row">
            <span className="field-label">服务地址</span>
            <div className="copy-row">
              <code>{info.url}</code>
              <button type="button" className="btn small ghost" onClick={() => void copy(info.url, "服务地址")}>
                <IconCopy size={14} />
                复制
              </button>
            </div>
          </div>
          <div className="serve-row">
            <span className="field-label">访问令牌（Authorization: Bearer）</span>
            <div className="copy-row">
              <code className="token-code">{info.token}</code>
              <button type="button" className="btn small ghost" onClick={() => void copy(info.token, "访问令牌")}>
                <IconCopy size={14} />
                复制
              </button>
            </div>
          </div>

          {info.items.length > 0 ? (
            <div className="serve-items">
              <span className="field-label">可播放媒体（{info.allowlistCount}）</span>
              <ul className="serve-list">
                {info.items.map((item) => (
                  <li key={`${item.dialogId}-${item.messageId}`}>
                    <div className="serve-item-main">
                      <strong>{item.fileName}</strong>
                      <small>
                        {formatBytes(item.totalSize)} · {item.dialogId}/{item.messageId}
                      </small>
                    </div>
                    <button
                      type="button"
                      className="btn small"
                      onClick={() => void copy(item.url, `「${item.fileName}」地址`)}
                    >
                      <IconCopy size={14} />
                      复制媒体地址
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          ) : null}

          <div className="serve-hint">
            <span className="field-label">播放器用法（mpv 示例）</span>
            <code className="mpv-cmd">
              mpv --http-header-fields="Authorization: Bearer {info.token}"
              &nbsp;&quot;{info.items[0]?.url ?? `${info.url}/<dialog_id>/<message_id>`}&quot;
            </code>
            <button
              type="button"
              className="btn small ghost"
              onClick={() =>
                void copy(
                  `mpv --http-header-fields="Authorization: Bearer ${info.token}" "${info.items[0]?.url ?? `${info.url}/<dialog_id>/<message_id>`}"`,
                  "mpv 命令",
                )
              }
            >
              <IconCopy size={14} />
              复制 mpv 命令
            </button>
          </div>

          <div className="row end">
            <button type="button" className="btn danger-outline" onClick={() => void stop()} disabled={busy !== null}>
              {busy === "stop" ? "停止中…" : "停止推流"}
            </button>
          </div>
        </div>
      ) : (
        <div className="serve-form">
          <textarea
            className="textarea"
            rows={2}
            value={sources}
            onChange={(e) => {
              setSources(e.target.value);
              if (error) setError(null);
            }}
            placeholder={"https://t.me/频道名/123\n（每行一个消息链接或导出 JSON 路径；视频/音频/文件均可）"}
            spellCheck={false}
            disabled={busy !== null}
          />
          <div className="serve-controls">
            <label className="field compact-field">
              <span className="field-label">端口（留空 8080）</span>
              <input
                className="input"
                value={port}
                onChange={(e) => setPort(e.target.value)}
                placeholder="8080"
                inputMode="numeric"
                disabled={busy !== null}
              />
            </label>
            <label className="checkbox">
              <input
                type="checkbox"
                checked={takeout}
                onChange={(e) => setTakeout(e.target.checked)}
                disabled={busy !== null}
              />
              <span>使用 Takeout 会话</span>
            </label>
            <button
              type="button"
              className="btn primary"
              onClick={() => void start()}
              disabled={busy !== null || !signedIn}
            >
              <IconTransfers size={16} />
              {busy === "start" ? "启动中…" : "开始推流"}
            </button>
          </div>
        </div>
      )}
    </section>
  );
}
