import { invoke } from "@tauri-apps/api/core";

export interface AccountDto {
  namespace: string;
  is_current: boolean;
  app_kind: string;
  api_id: number | null;
  home_dc: number;
  user_id: number | null;
  username: string | null;
  first_name: string | null;
  last_name: string | null;
  is_bot: boolean;
  updated_at_ms: number;
}

export interface BootstrapInfo {
  namespace: string;
  data_dir: string;
  signed_in: boolean;
  accounts: AccountDto[];
  warnings: string[];
  version: string;
}

export interface SessionDto {
  namespace: string;
  user_id: number;
  username: string | null;
  first_name: string | null;
  last_name: string | null;
  is_bot: boolean;
  home_dc: number;
}

export type AuthStep =
  | { status: "success"; session: SessionDto }
  | { status: "password_required"; hint: string | null }
  | { status: "token"; login_url: string; expires_unix: number }
  | { status: "code_sent" };

export interface PreparedDto {
  namespace: string;
  signed_in: boolean;
}

export interface TdataInspectDto {
  tdata_dir: string;
  accounts: { index: number; user_id: number; main_dc: number }[];
}

export interface ChatTopic {
  id: number;
  title: string;
}

export interface ChatDialogRecord {
  id: number;
  target: string;
  type: string;
  visible_name: string;
  username?: string;
  topics?: ChatTopic[];
  topics_error?: string;
}

export interface ChatsPayload {
  namespace: string;
  chats: ChatDialogRecord[];
}

export const api = {
  bootstrap: () => invoke<BootstrapInfo>("get_bootstrap"),
  switchAccount: (namespace: string) => invoke<BootstrapInfo>("switch_account", { namespace }),
  logoutCurrent: () => invoke<BootstrapInfo>("logout_current"),
  loginPrepare: (namespace: string) => invoke<PreparedDto>("login_prepare", { namespace }),
  loginCodeStart: (phone: string) => invoke<AuthStep>("login_code_start", { phone }),
  loginCodeComplete: (code: string) => invoke<AuthStep>("login_code_complete", { code }),
  loginQrStep: () => invoke<AuthStep>("login_qr_step"),
  loginPassword: (password: string) => invoke<AuthStep>("login_password", { password }),
  loginCancel: () => invoke<void>("login_cancel"),
  inspectDesktop: (path: string | null, passcode: string) =>
    invoke<TdataInspectDto>("inspect_desktop", { path, passcode }),
  importDesktop: (args: {
    path: string | null;
    passcode: string;
    accountIndex: number | null;
    userId: number | null;
    logoutDesktop: boolean;
  }) => invoke<AuthStep>("import_desktop", args),
  listChats: () => invoke<ChatsPayload>("list_chats"),
};

export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return JSON.stringify(error);
}
