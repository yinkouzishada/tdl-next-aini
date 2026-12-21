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
