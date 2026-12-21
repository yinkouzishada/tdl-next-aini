import type { AccountDto } from "./api";

export function accountName(account: {
  first_name?: string | null;
  last_name?: string | null;
  username?: string | null;
  namespace?: string;
}): string {
  const full = [account.first_name, account.last_name].filter(Boolean).join(" ").trim();
  if (full) return full;
  if (account.username) return `@${account.username}`;
  return account.namespace ?? "未知账号";
}

export function initials(name: string): string {
  const clean = name.replace(/^@/, "").trim();
  if (!clean) return "?";
  const first = Array.from(clean)[0] ?? "?";
  return first.toUpperCase();
}

export function formatTimestamp(ms: number | null | undefined): string {
  if (!ms) return "—";
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return "—";
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(
    date.getHours(),
  )}:${pad(date.getMinutes())}`;
}

export function chatTypeLabel(type: string): string {
  switch (type) {
    case "private":
      return "私聊";
    case "group":
      return "群组";
    case "supergroup":
      return "超级群组";
    case "channel":
      return "频道";
    case "bot":
      return "机器人";
    default:
      return type || "会话";
  }
}

export function accountSubtitle(account: AccountDto): string {
  return account.username ? `@${account.username}` : `user ${account.user_id ?? "未知"}`;
}

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes) || bytes < 0) return "未知";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(digits)} ${units[unit]}`;
}

export function formatSpeed(bytesPerSec: number | null | undefined): string {
  if (!bytesPerSec || bytesPerSec <= 0) return "—";
  return `${formatBytes(bytesPerSec)}/s`;
}

export function formatEta(seconds: number | null | undefined): string {
  if (seconds == null || !Number.isFinite(seconds) || seconds < 0) return "—";
  const total = Math.round(seconds);
  if (total < 60) return `${total} 秒`;
  const minutes = Math.floor(total / 60);
  const secs = total % 60;
  if (minutes < 60) return `${minutes} 分 ${secs} 秒`;
  const hours = Math.floor(minutes / 60);
  return `${hours} 小时 ${minutes % 60} 分`;
}

export function progressPercent(done: number, total: number): number {
  if (!total || total <= 0) return 0;
  return Math.max(0, Math.min(100, (done / total) * 100));
}

export function baseName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function transferKindLabel(kind: string): string {
  switch (kind) {
    case "Download":
      return "下载";
    case "Upload":
      return "上传";
    case "Forward":
      return "转发";
    default:
      return kind || "任务";
  }
}

export function formatDuration(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms) || ms < 0) return "—";
  if (ms < 1000) return `${Math.round(ms)} ms`;
  const seconds = ms / 1000;
  if (seconds < 60) return `${seconds.toFixed(seconds < 10 ? 1 : 0)} 秒`;
  const minutes = Math.floor(seconds / 60);
  const rest = Math.round(seconds % 60);
  return `${minutes} 分 ${rest} 秒`;
}

export function formatUnixDate(sec: number | null | undefined): string {
  if (!sec) return "—";
  const date = new Date(sec * 1000);
  if (Number.isNaN(date.getTime())) return "—";
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

export function mediaKindLabel(kind: string): string {
  switch (kind) {
    case "photo":
    case "image":
      return "图片";
    case "video":
      return "视频";
    case "audio":
      return "音频";
    case "file":
      return "文件";
    default:
      return kind || "媒体";
  }
}

export function dialogKindLabel(dialog: {
  peer: { kind: string };
  isBroadcast: boolean;
  isMegagroup: boolean;
}): string {
  if (dialog.peer.kind === "User") return "私聊";
  if (dialog.peer.kind === "Chat") return "群组";
  if (dialog.isBroadcast) return "频道";
  if (dialog.isMegagroup) return "超级群组";
  return "频道";
}

export function transferStateLabel(state: string): string {
  switch (state) {
    case "Queued":
      return "排队中";
    case "Resolving":
      return "解析中";
    case "Running":
      return "下载中";
    case "Paused":
      return "已暂停";
    case "WaitingRateLimit":
      return "限流等待";
    case "Completed":
      return "已完成";
    case "Failed":
      return "失败";
    case "Canceled":
      return "已取消";
    default:
      return state || "未知";
  }
}
