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

/**
 * Telegram 的 peer ID 与 access_hash 是 64 位整数，可能超过 JS Number 的安全范围（2^53）。
 * 后端把它们序列化成十进制字符串跨 IPC 传输；前端只原样透传，不要 Number() 转换。
 */
export interface PeerRef {
  id: string;
  kind: "User" | "Chat" | "Channel";
  access_hash: string | null;
}

export interface DialogDto {
  peer: PeerRef;
  title: string;
  username: string | null;
  isForum: boolean;
  isBroadcast: boolean;
  isMegagroup: boolean;
  noforwards: boolean;
}

export interface BackupDefaults {
  namespace: string;
  defaultDir: string;
  version: string;
  signedIn: boolean;
}

export type BackupJobState = "running" | "paused" | "completed" | "failed";

export interface BackupJob {
  id: string;
  namespace: string;
  peer: PeerRef;
  chatTitle: string;
  chatUsername: string | null;
  chatType: string;
  start: number | null;
  end: number | null;
  exportHtml: boolean;
  exportJson: boolean;
  downloadMedia: boolean;
  outputDir: string;
  state: BackupJobState;
  phase: "scanning" | "media" | "rendering" | "completed" | string;
  messages: number;
  mediaTotal: number;
  mediaDone: number;
  mediaFailed: number;
  mediaSkipped: number;
  current: string | null;
  error: string | null;
  htmlEntry: string | null;
  jsonPath: string | null;
  failedMedia: string[];
  createdAtMs: number;
  updatedAtMs: number;
}

export interface BackupRequest {
  peer: PeerRef;
  chatTitle?: string;
  chatUsername?: string | null;
  chatType?: string;
  start?: number | null;
  end?: number | null;
  exportHtml: boolean;
  exportJson: boolean;
  downloadMedia: boolean;
  outputDir?: string | null;
}

export interface MediaItem {
  messageId: number;
  date: number;
  groupedId: number | null;
  kind: "photo" | "image" | "video" | "audio" | "file" | string;
  fileName: string;
  mimeType: string | null;
  size: number | null;
  caption: string;
  hasThumbnail: boolean;
}

export interface MediaPage {
  media: MediaItem[];
  scanned: number;
  nextBefore: number | null;
  hasMore: boolean;
}

export interface MediaStarted {
  name: string;
}

export interface UploadRequest {
  paths: string[];
  chat?: string | null;
  topicId?: number | null;
  caption?: string | null;
  photo: boolean;
  group: boolean;
  remove: boolean;
  restart: boolean;
  includeExts: string[];
  excludeExts: string[];
}

export interface ActionStarted {
  jobId: string;
}

export interface UploadedItem {
  sourcePath: string;
  targetPeerId: number;
  sentMessageIds: number[];
}

export interface UploadFinished {
  jobId: string;
  ok: boolean;
  error: string | null;
  uploaded: UploadedItem[];
  skippedIdempotent: number;
  removedFiles: string[];
}

export interface ForwardRequest {
  from: string[];
  to?: string | null;
  topicId?: number | null;
  edit?: string | null;
  mode?: "direct" | "clone";
  silent: boolean;
  single: boolean;
  desc: boolean;
  dropAuthor: boolean;
  dropCaptions: boolean;
  dryRun: boolean;
}

export interface ForwardDryRunItem {
  fromPeerId: number;
  toPeerId: number;
  toPeerLabel: string;
  messageIds: number[];
  mode: string;
}

export interface ForwardFinished {
  jobId: string;
  ok: boolean;
  error: string | null;
  forwardedCount: number;
  clonedCount: number;
  dryRunCount: number;
  skippedDeleted: number;
  sentMessageIds: number[];
  dryRunItems: ForwardDryRunItem[];
}

export interface ServeRequest {
  sources: string[];
  port?: number | null;
  takeout: boolean;
}

export interface ServeItem {
  url: string;
  dialogId: number;
  messageId: number;
  fileName: string;
  totalSize: number;
}

export interface ServeInfo {
  url: string;
  token: string;
  port: number;
  allowlistCount: number;
  namespace: string;
  items: ServeItem[];
}

export interface DownloadDefaults {
  namespace: string;
  signedIn: boolean;
  defaultDir: string;
  template: string;
  dataDir: string;
}

export interface DownloadRequest {
  sources: string[];
  dir?: string | null;
  template?: string | null;
  includeExts: string[];
  excludeExts: string[];
  mimeFilters: string[];
  minSize?: number | null;
  maxSize?: number | null;
  rewriteExt: boolean;
  skipSame: boolean;
  desc: boolean;
  takeout: boolean;
  group: boolean;
  restart: boolean;
  overwrite: boolean;
}

export interface PreviewItem {
  peerId: number;
  messageId: number;
  destination: string;
  totalBytes: number | null;
}

export interface FailedDownload {
  source: string;
  error: string;
}

export interface DownloadPreview {
  items: PreviewItem[];
  skippedExisting: number;
  skippedFiltered: number;
  skippedDeleted: number;
  failed: FailedDownload[];
  takeoutWarning: string | null;
}

export interface CompletedDownload {
  taskId: string;
  destination: string;
  totalBytes: number;
  resumedBytes: number;
}

export interface DownloadFinished {
  jobId: string;
  ok: boolean;
  error: string | null;
  completed: CompletedDownload[];
  skippedExisting: number;
  skippedFiltered: number;
  skippedDeleted: number;
  failed: FailedDownload[];
  takeoutWarning: string | null;
}

export interface StartDownload {
  jobId: string;
}

export interface TaskDto {
  id: string;
  namespace: string;
  kind: string;
  state: string;
  destination: string | null;
  totalBytes: number;
  bytesDone: number;
  fileName: string | null;
  createdAtMs: number;
  updatedAtMs: number;
  attempt: number;
  lastError: string | null;
  rateLimitUntilMs: number | null;
}

export interface HistoryDto {
  id: number;
  taskId: string;
  kind: string;
  finalState: string;
  destination: string | null;
  totalBytes: number;
  durationMs: number;
  completedAtMs: number;
  errorSummary: string | null;
}

export interface TransfersPayload {
  namespace: string;
  tasks: TaskDto[];
  history: HistoryDto[];
}

export type TransferCategory = "active" | "failed" | "completed" | "canceled";

export interface TransferRecordCounts {
  active: number;
  paused: number;
  failed: number;
  completed: number;
  canceled: number;
}

export interface TransferRecords {
  namespace: string;
  category: TransferCategory;
  page: number;
  pageSize: number;
  total: number;
  counts: TransferRecordCounts;
  tasks: TaskDto[];
  history: HistoryDto[];
}

export interface ResumeTransfer {
  taskId: string;
}

export interface TransferNotice {
  taskId: string;
  message: string;
}

export interface TransferSettings {
  threads: number;
  limit: number;
  poolSize: number;
  adaptive: boolean;
  backupWorkers: number;
  backupFollowsMain: boolean;
  poolAuto: boolean;
  obeyAppConfigQueue: boolean;
  appConfigHintSmall: number;
  appConfigHintLarge: number;
  defaultThreads: number;
  defaultLimit: number;
  defaultPoolSize: number;
  chunkSize: number;
  namespace: string;
  version: string;
}

export interface TransferSettingsUpdate {
  threads: number;
  limit: number;
  poolSize: number;
  adaptive: boolean;
  backupWorkers: number;
  backupFollowsMain: boolean;
  poolAuto: boolean;
  obeyAppConfigQueue: boolean;
}

export interface RetryFailedTransfers {
  queued: number;
  skipped: number;
}

export interface NetworkSettings {
  mode: "auto" | "direct" | "manual";
  url: string;
  effective: string;
  envProxy: string;
  dataDir: string;
  namespace: string;
  version: string;
  threads: number;
  limit: number;
  poolSize: number;
  partSize: number;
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
  listDialogs: () => invoke<DialogDto[]>("list_dialogs"),
  listMedia: (peer: PeerRef, before: number) => invoke<MediaPage>("list_media", { peer, before }),
  downloadChatMedia: (peer: PeerRef, messageId: number, dir: string | null) =>
    invoke<MediaStarted>("download_chat_media", { peer, messageId, dir }),
  startUpload: (req: UploadRequest) => invoke<ActionStarted>("start_upload", { req }),
  getUploadJob: (jobId: string) => invoke<UploadFinished | null>("get_upload_job", { jobId }),
  startForward: (req: ForwardRequest) => invoke<ActionStarted>("start_forward", { req }),
  getForwardJob: (jobId: string) => invoke<ForwardFinished | null>("get_forward_job", { jobId }),
  startServe: (req: ServeRequest) => invoke<ServeInfo>("start_serve", { req }),
  stopServe: () => invoke<void>("stop_serve"),
  getServeInfo: () => invoke<ServeInfo | null>("get_serve_info"),
  downloadDefaults: () => invoke<DownloadDefaults>("get_download_defaults"),
  previewDownload: (req: DownloadRequest) => invoke<DownloadPreview>("preview_download", { req }),
  startDownload: (req: DownloadRequest) => invoke<StartDownload>("start_download", { req }),
  cancelDownload: (jobId: string) => invoke<void>("cancel_download", { jobId }),
  getDownloadJob: (jobId: string) => invoke<DownloadFinished | null>("get_download_job", { jobId }),
  listTransfers: () => invoke<TransfersPayload>("list_transfers"),
  listTransferRecords: (req: { category: TransferCategory; page: number; pageSize: number }) =>
    invoke<TransferRecords>("list_transfer_records", { req }),
  pauseTransfer: (taskId: string) => invoke<void>("pause_transfer", { taskId }),
  cancelTransfer: (taskId: string) => invoke<void>("cancel_transfer", { taskId }),
  resumeTransfer: (taskId: string) => invoke<ResumeTransfer>("resume_transfer", { taskId }),
  retryFailedTransfers: () => invoke<RetryFailedTransfers>("retry_failed_transfers"),
  getNetworkSettings: () => invoke<NetworkSettings>("get_network_settings"),
  setNetworkProxy: (input: string) => invoke<NetworkSettings>("set_network_proxy", { input }),
  getTransferSettings: () => invoke<TransferSettings>("get_transfer_settings"),
  setTransferSettings: (req: TransferSettingsUpdate) =>
    invoke<TransferSettings>("set_transfer_settings", { req }),
  getMediaThumbnail: (peer: PeerRef, messageId: number) =>
    invoke<string | null>("get_media_thumbnail", { peer, messageId }),
  backupDefaults: () => invoke<BackupDefaults>("get_backup_defaults"),
  listBackupJobs: () => invoke<BackupJob[]>("list_backup_jobs"),
  startBackupExport: (req: BackupRequest) => invoke<BackupJob>("start_backup_export", { req }),
  pauseBackupJob: (jobId: string) => invoke<BackupJob>("pause_backup_job", { jobId }),
  resumeBackupJob: (jobId: string) => invoke<BackupJob>("resume_backup_job", { jobId }),
  removeBackupJob: (jobId: string) => invoke<void>("remove_backup_job", { jobId }),
  openBackupDir: (jobId: string) => invoke<void>("open_backup_dir", { jobId }),
};

export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return JSON.stringify(error);
}
