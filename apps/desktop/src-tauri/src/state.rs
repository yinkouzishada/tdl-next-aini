//! Desktop runtime state: owns the embedded headless `tdl-engine` and exposes
//! login, account and chat operations as serializable DTOs.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tdl_core::{
    AppConfig, AppProfile, MediaDescriptor, Namespace, ProxyConfig, TransferId, TransferKind,
    TransferState,
};
use tdl_engine::{
    AccountSummary, CancelToken, ChatBackupOptions, ChatBackupProgress, ChatBackupSummary,
    ChatDialogRecord, DownloadOptions, EngineConfig, EngineError, EngineHandle, ForwardMode,
    ForwardOptions, KernelDownloadRequest, LoginStepOutcome, OpenNamespaceOptions, QrStepOutcome,
    TdataImportOptions, TdataInspection, TwoFactorChallenge, UploadOptions, backup_dir_timestamp,
    fallback_media_name, fetch_thumbnail_bytes, inspect_tdata, run_chat_backup,
};
use tdl_protocol::{
    CodeToken, DialogSummary, GrammersBackend, HistoryQuery, MessageSummary, PeerIdKind,
    PeerRefData,
};
use tdl_serve::{ServeConfig, ServeHandle, start_serve_session};
use tdl_storage::{SecretStoreUse, StorageHandle, StorageOptions};
use tokio::sync::Mutex;
use zeroize::Zeroizing;

#[derive(Debug, Clone, Serialize)]
pub struct AccountDto {
    pub namespace: String,
    pub is_current: bool,
    pub app_kind: String,
    pub api_id: Option<i32>,
    pub home_dc: i32,
    pub user_id: Option<i64>,
    pub username: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub is_bot: bool,
    pub updated_at_ms: i64,
}

impl AccountDto {
    fn from_summary(summary: AccountSummary, current: &Namespace) -> Self {
        Self {
            is_current: &summary.namespace == current,
            namespace: summary.namespace.to_string(),
            app_kind: summary.app_kind,
            api_id: summary.api_id,
            home_dc: summary.home_dc,
            user_id: summary.user_id,
            username: summary.username,
            first_name: summary.first_name,
            last_name: summary.last_name,
            is_bot: summary.is_bot,
            updated_at_ms: summary.updated_at_ms,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionDto {
    pub namespace: String,
    pub user_id: i64,
    pub username: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub is_bot: bool,
    pub home_dc: i32,
}

impl From<tdl_engine::AuthSessionInfo> for SessionDto {
    fn from(info: tdl_engine::AuthSessionInfo) -> Self {
        Self {
            namespace: info.namespace.to_string(),
            user_id: info.user_id,
            username: info.username,
            first_name: info.first_name,
            last_name: info.last_name,
            is_bot: info.is_bot,
            home_dc: info.home_dc,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AuthStep {
    Success { session: SessionDto },
    PasswordRequired { hint: Option<String> },
    Token { login_url: String, expires_unix: i32 },
    CodeSent,
}

#[derive(Debug, Clone, Serialize)]
pub struct BootstrapInfo {
    pub namespace: String,
    pub data_dir: String,
    pub signed_in: bool,
    pub accounts: Vec<AccountDto>,
    pub warnings: Vec<String>,
    pub version: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreparedDto {
    pub namespace: String,
    pub signed_in: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TdataAccountDto {
    pub index: u32,
    pub user_id: u64,
    pub main_dc: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct TdataInspectDto {
    pub tdata_dir: String,
    pub accounts: Vec<TdataAccountDto>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatsPayload {
    pub namespace: String,
    pub chats: Vec<ChatDialogRecord>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadDefaultsDto {
    pub namespace: String,
    pub signed_in: bool,
    pub default_dir: String,
    pub template: String,
    pub data_dir: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub sources: Vec<String>,
    #[serde(default)]
    pub dir: Option<String>,
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub include_exts: Vec<String>,
    #[serde(default)]
    pub exclude_exts: Vec<String>,
    #[serde(default)]
    pub mime_filters: Vec<String>,
    #[serde(default)]
    pub min_size: Option<u64>,
    #[serde(default)]
    pub max_size: Option<u64>,
    #[serde(default)]
    pub rewrite_ext: bool,
    #[serde(default)]
    pub skip_same: bool,
    #[serde(default)]
    pub desc: bool,
    #[serde(default)]
    pub takeout: bool,
    #[serde(default)]
    pub group: bool,
    #[serde(default)]
    pub restart: bool,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewItemDto {
    pub peer_id: i64,
    pub message_id: i32,
    pub destination: String,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedDownloadDto {
    pub source: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadPreviewDto {
    pub items: Vec<PreviewItemDto>,
    pub skipped_existing: usize,
    pub skipped_filtered: usize,
    pub skipped_deleted: usize,
    pub failed: Vec<FailedDownloadDto>,
    pub takeout_warning: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletedDownloadDto {
    pub task_id: String,
    pub destination: String,
    pub total_bytes: u64,
    pub resumed_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadFinishedPayload {
    pub job_id: String,
    pub ok: bool,
    pub error: Option<String>,
    pub completed: Vec<CompletedDownloadDto>,
    pub skipped_existing: usize,
    pub skipped_filtered: usize,
    pub skipped_deleted: usize,
    pub failed: Vec<FailedDownloadDto>,
    pub takeout_warning: Option<String>,
}

impl DownloadFinishedPayload {
    fn error(job_id: &str, message: String) -> Self {
        Self {
            job_id: job_id.to_string(),
            ok: false,
            error: Some(message),
            completed: Vec::new(),
            skipped_existing: 0,
            skipped_filtered: 0,
            skipped_deleted: 0,
            failed: Vec::new(),
            takeout_warning: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartDownloadDto {
    pub job_id: String,
}

struct JobRecord {
    cancel: CancelToken,
    outcome: Option<DownloadFinishedPayload>,
}

/// One persisted unfinished transfer task for the queue view.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDto {
    pub id: String,
    pub namespace: String,
    pub kind: String,
    pub state: String,
    pub destination: Option<String>,
    pub total_bytes: u64,
    pub bytes_done: u64,
    pub file_name: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub attempt: u32,
    pub last_error: Option<String>,
    pub rate_limit_until_ms: Option<i64>,
}

/// One finished transfer row for the history view.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryDto {
    pub id: i64,
    pub task_id: String,
    pub kind: String,
    pub final_state: String,
    pub destination: Option<String>,
    pub total_bytes: u64,
    pub duration_ms: i64,
    pub completed_at_ms: i64,
    pub error_summary: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransfersPayload {
    pub namespace: String,
    pub tasks: Vec<TaskDto>,
    pub history: Vec<HistoryDto>,
}

/// Query for the paginated, status-grouped transfer records view.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferRecordsQuery {
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub page: Option<usize>,
    #[serde(default)]
    pub page_size: Option<usize>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferRecordCountsDto {
    pub active: usize,
    pub paused: usize,
    pub failed: usize,
    pub completed: usize,
    pub canceled: usize,
}

/// One page of either queue tasks (`active` / `failed`) or history (`completed` / `canceled`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferRecordsDto {
    pub namespace: String,
    pub category: String,
    pub page: usize,
    pub page_size: usize,
    pub total: usize,
    pub counts: TransferRecordCountsDto,
    pub tasks: Vec<TaskDto>,
    pub history: Vec<HistoryDto>,
}

fn task_to_dto(task: tdl_core::TransferTask) -> TaskDto {
    TaskDto {
        id: task.id.to_string(),
        namespace: task.namespace.to_string(),
        kind: enum_wire(&task.kind),
        state: enum_wire(&task.state),
        destination: task.destination.map(|p| p.display().to_string()),
        total_bytes: task.media.as_ref().and_then(|m| m.size).unwrap_or(0),
        bytes_done: task.bitmap.completed_bytes(),
        file_name: task.media.as_ref().and_then(|m| m.file_name.clone()),
        created_at_ms: task.created_at_ms,
        updated_at_ms: task.updated_at_ms,
        attempt: task.attempt,
        last_error: task.last_error,
        rate_limit_until_ms: task.rate_limit_until_ms,
    }
}

fn history_to_dto(entry: tdl_storage::TransferHistoryEntry) -> HistoryDto {
    HistoryDto {
        id: entry.id,
        task_id: entry.task_id.to_string(),
        kind: enum_wire(&entry.kind),
        final_state: enum_wire(&entry.final_state),
        destination: entry.destination.map(|p| p.display().to_string()),
        total_bytes: entry.total_bytes,
        duration_ms: entry.duration_ms,
        completed_at_ms: entry.completed_at_ms,
        error_summary: entry.error_summary,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeTransferDto {
    pub task_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkSettingsDto {
    /// "auto" (follow TDLN_PROXY), "direct", or "manual".
    pub mode: String,
    pub url: String,
    pub effective: String,
    pub env_proxy: String,
    pub data_dir: String,
    pub namespace: String,
    pub version: String,
    pub threads: usize,
    pub limit: usize,
    pub pool_size: usize,
    pub part_size: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferSettingsDto {
    pub threads: usize,
    pub limit: usize,
    pub pool_size: usize,
    pub adaptive: bool,
    pub backup_workers: usize,
    pub backup_follows_main: bool,
    pub pool_auto: bool,
    pub obey_app_config_queue: bool,
    pub app_config_hint_small: usize,
    pub app_config_hint_large: usize,
    pub default_threads: usize,
    pub default_limit: usize,
    pub default_pool_size: usize,
    pub chunk_size: i32,
    pub namespace: String,
    pub version: String,
}

/// Settings update payload for the desktop 「下载并发」 panel.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferSettingsUpdate {
    pub threads: usize,
    pub limit: usize,
    #[serde(default)]
    pub pool_size: usize,
    pub adaptive: bool,
    #[serde(default)]
    pub backup_workers: Option<usize>,
    #[serde(default = "default_true")]
    pub backup_follows_main: bool,
    #[serde(default = "default_true")]
    pub pool_auto: bool,
    #[serde(default)]
    pub obey_app_config_queue: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RetryFailedTransfersDto {
    pub queued: usize,
    pub skipped: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferNotice {
    pub task_id: String,
    pub message: String,
}

// ---------- v1.1.0: chat backup export ----------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRequest {
    pub peer: PeerRefDto,
    #[serde(default)]
    pub chat_title: Option<String>,
    #[serde(default)]
    pub chat_username: Option<String>,
    #[serde(default)]
    pub chat_type: Option<String>,
    /// Inclusive Unix-second bounds. The UI converts `datetime-local` values.
    #[serde(default)]
    pub start: Option<i64>,
    #[serde(default)]
    pub end: Option<i64>,
    pub export_html: bool,
    pub export_json: bool,
    pub download_media: bool,
    #[serde(default)]
    pub output_dir: Option<String>,
}

/// One backup/export job (also persisted in `<data_dir>/backups.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupJobRecord {
    pub id: String,
    pub namespace: String,
    pub peer: PeerRefDto,
    pub chat_title: String,
    pub chat_username: Option<String>,
    pub chat_type: String,
    pub start: Option<i32>,
    pub end: Option<i32>,
    pub export_html: bool,
    pub export_json: bool,
    pub download_media: bool,
    pub output_dir: String,
    /// running | paused | completed | failed
    pub state: String,
    /// scanning | media | rendering | completed
    pub phase: String,
    pub messages: usize,
    pub media_total: usize,
    pub media_done: usize,
    pub media_failed: usize,
    pub media_skipped: usize,
    pub current: Option<String>,
    pub error: Option<String>,
    pub html_entry: Option<String>,
    pub json_path: Option<String>,
    pub failed_media: Vec<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct BackupRegistry {
    #[serde(default)]
    jobs: Vec<BackupJobRecord>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupDefaultsDto {
    pub namespace: String,
    pub default_dir: String,
    pub version: String,
    pub signed_in: bool,
}

// ---------- M3: chat dialogs & media ----------

#[derive(Deserialize)]
#[serde(untagged)]
enum I64Repr {
    Text(String),
    Signed(i64),
    Unsigned(u64),
}

impl I64Repr {
    fn into_i64<E: serde::de::Error>(self) -> Result<i64, E> {
        match self {
            Self::Text(text) => text
                .trim()
                .parse::<i64>()
                .map_err(|err| E::custom(format!("invalid 64-bit integer string {text:?}: {err}"))),
            Self::Signed(value) => Ok(value),
            Self::Unsigned(value) => i64::try_from(value)
                .map_err(|_| E::custom(format!("64-bit integer out of range: {value}"))),
        }
    }
}

/// Serializes `i64` as a decimal string so 64-bit identifiers survive the
/// JSON-based Tauri IPC boundary (JavaScript `Number` only holds 53 bits of
/// integer precision). Deserialization accepts both strings and numbers.
mod decimal_i64 {
    use super::I64Repr;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &i64, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(value)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
        I64Repr::deserialize(deserializer)?.into_i64()
    }
}

mod option_decimal_i64 {
    use super::I64Repr;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(
        value: &Option<i64>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(number) => serializer.serialize_some(&number.to_string()),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<i64>, D::Error> {
        match Option::<I64Repr>::deserialize(deserializer)? {
            Some(repr) => repr.into_i64().map(Some),
            None => Ok(None),
        }
    }
}

/// Peer reference crossing the Tauri IPC boundary.
///
/// Telegram channel/user IDs and access hashes are 64-bit integers; a real
/// `access_hash` almost always exceeds `2^53`, so sending it as a JSON number
/// would corrupt it in JavaScript and make Telegram answer `CHANNEL_INVALID` /
/// `USER_INVALID`. Both fields therefore travel as decimal strings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerRefDto {
    #[serde(with = "decimal_i64")]
    pub id: i64,
    pub kind: PeerIdKind,
    #[serde(with = "option_decimal_i64")]
    pub access_hash: Option<i64>,
}

impl From<PeerRefData> for PeerRefDto {
    fn from(peer: PeerRefData) -> Self {
        Self {
            id: peer.id,
            kind: peer.kind,
            access_hash: peer.access_hash,
        }
    }
}

impl From<PeerRefDto> for PeerRefData {
    fn from(peer: PeerRefDto) -> Self {
        Self {
            id: peer.id,
            kind: peer.kind,
            access_hash: peer.access_hash,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogDto {
    pub peer: PeerRefDto,
    pub title: String,
    pub username: Option<String>,
    pub is_forum: bool,
    pub is_broadcast: bool,
    pub is_megagroup: bool,
    pub noforwards: bool,
}

impl From<DialogSummary> for DialogDto {
    fn from(d: DialogSummary) -> Self {
        Self {
            peer: d.peer.into(),
            title: d.title,
            username: d.username,
            is_forum: d.is_forum,
            is_broadcast: d.is_broadcast,
            is_megagroup: d.is_megagroup,
            noforwards: d.noforwards,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItemDto {
    pub message_id: i32,
    pub date: i32,
    pub grouped_id: Option<i64>,
    pub kind: String,
    pub file_name: String,
    pub mime_type: Option<String>,
    pub size: Option<u64>,
    pub caption: String,
    pub has_thumbnail: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaPageDto {
    pub media: Vec<MediaItemDto>,
    pub scanned: usize,
    pub next_before: Option<i32>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaStartedDto {
    pub name: String,
}

// ---------- M3: upload & forward ----------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadRequest {
    pub paths: Vec<String>,
    #[serde(default)]
    pub chat: Option<String>,
    #[serde(default)]
    pub topic_id: Option<i32>,
    #[serde(default)]
    pub caption: Option<String>,
    #[serde(default)]
    pub photo: bool,
    #[serde(default)]
    pub group: bool,
    #[serde(default)]
    pub remove: bool,
    #[serde(default)]
    pub restart: bool,
    #[serde(default)]
    pub include_exts: Vec<String>,
    #[serde(default)]
    pub exclude_exts: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionStartedDto {
    pub job_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadedItemDto {
    pub source_path: String,
    pub target_peer_id: i64,
    pub sent_message_ids: Vec<i32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadFinishedPayload {
    pub job_id: String,
    pub ok: bool,
    pub error: Option<String>,
    pub uploaded: Vec<UploadedItemDto>,
    pub skipped_idempotent: usize,
    pub removed_files: Vec<String>,
}

impl UploadFinishedPayload {
    fn error(job_id: &str, message: String) -> Self {
        Self {
            job_id: job_id.to_string(),
            ok: false,
            error: Some(message),
            uploaded: Vec::new(),
            skipped_idempotent: 0,
            removed_files: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForwardRequest {
    pub from: Vec<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub topic_id: Option<i32>,
    #[serde(default)]
    pub edit: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub silent: bool,
    #[serde(default)]
    pub single: bool,
    #[serde(default)]
    pub desc: bool,
    #[serde(default)]
    pub drop_author: bool,
    #[serde(default)]
    pub drop_captions: bool,
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForwardDryRunItemDto {
    pub from_peer_id: i64,
    pub to_peer_id: i64,
    pub to_peer_label: String,
    pub message_ids: Vec<i32>,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForwardFinishedPayload {
    pub job_id: String,
    pub ok: bool,
    pub error: Option<String>,
    pub forwarded_count: usize,
    pub cloned_count: usize,
    pub dry_run_count: usize,
    pub skipped_deleted: usize,
    pub sent_message_ids: Vec<i32>,
    pub dry_run_items: Vec<ForwardDryRunItemDto>,
}

impl ForwardFinishedPayload {
    fn error(job_id: &str, message: String) -> Self {
        Self {
            job_id: job_id.to_string(),
            ok: false,
            error: Some(message),
            forwarded_count: 0,
            cloned_count: 0,
            dry_run_count: 0,
            skipped_deleted: 0,
            sent_message_ids: Vec::new(),
            dry_run_items: Vec::new(),
        }
    }
}

// ---------- M3: local streaming (dl --serve equivalent) ----------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServeRequest {
    pub sources: Vec<String>,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub takeout: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServeItemDto {
    pub url: String,
    pub dialog_id: i64,
    pub message_id: i32,
    pub file_name: String,
    pub total_size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServeInfoDto {
    pub url: String,
    pub token: String,
    pub port: u16,
    pub allowlist_count: usize,
    pub namespace: String,
    pub items: Vec<ServeItemDto>,
}

struct ServeRuntime {
    handle: ServeHandle,
    info: ServeInfoDto,
}

/// Resolved transfer tuning values applied to the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TuningValues {
    threads: usize,
    limit: usize,
    pool_size: usize,
    adaptive: bool,
    /// `None` means backup media workers follow `limit`.
    backup_workers: Option<usize>,
    pool_auto: bool,
    obey_app_config_queue: bool,
}

/// Current desktop default preset (「高速」): 10 files × 16 threads, auto pool,
/// AIMD off, user setting takes precedence over Telegram's queue hints.
const TUNING_SCHEMA_VERSION: u32 = 2;
const DEFAULT_TUNING_THREADS: usize = 16;
const DEFAULT_TUNING_LIMIT: usize = 10;
const DEFAULT_TUNING_ADAPTIVE: bool = false;
const DEFAULT_TUNING_POOL_AUTO: bool = true;
const DEFAULT_TUNING_OBEY_QUEUE: bool = false;

/// Persisted transfer tuning choices (`<data_dir>/desktop.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct GuiTuning {
    #[serde(default)]
    threads: Option<usize>,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    pool_size: Option<usize>,
    #[serde(default)]
    adaptive: Option<bool>,
    /// `None` means backup media workers follow `limit`.
    #[serde(default)]
    backup_workers: Option<usize>,
    #[serde(default)]
    pool_auto: Option<bool>,
    #[serde(default)]
    obey_app_config_queue: Option<bool>,
    #[serde(default)]
    schema_version: Option<u32>,
}

fn high_preset_gui_tuning() -> GuiTuning {
    GuiTuning {
        threads: Some(DEFAULT_TUNING_THREADS),
        limit: Some(DEFAULT_TUNING_LIMIT),
        pool_size: None,
        adaptive: Some(DEFAULT_TUNING_ADAPTIVE),
        backup_workers: None,
        pool_auto: Some(DEFAULT_TUNING_POOL_AUTO),
        obey_app_config_queue: Some(DEFAULT_TUNING_OBEY_QUEUE),
        schema_version: Some(TUNING_SCHEMA_VERSION),
    }
}

fn effective_backup_workers(values: &TuningValues) -> usize {
    values.backup_workers.unwrap_or(values.limit).clamp(1, 64)
}

fn auto_pool_size(limit: usize, threads: usize, backup_workers: usize) -> usize {
    let streams = limit
        .clamp(1, 64)
        .saturating_add(backup_workers.clamp(1, 64))
        .saturating_mul(threads.clamp(1, 64));
    streams.div_ceil(8).clamp(16, 64)
}

fn effective_pool_size(values: &TuningValues) -> usize {
    if values.pool_auto {
        auto_pool_size(
            values.limit,
            values.threads,
            effective_backup_workers(values),
        )
    } else {
        values.pool_size.clamp(1, 64)
    }
}

fn tuning_from_gui(tuning: Option<&GuiTuning>) -> TuningValues {
    let default = high_preset_gui_tuning();
    let src = tuning.unwrap_or(&default);
    let threads = src
        .threads
        .filter(|v| (1..=64).contains(v))
        .unwrap_or(DEFAULT_TUNING_THREADS);
    let limit = src
        .limit
        .filter(|v| (1..=64).contains(v))
        .unwrap_or(DEFAULT_TUNING_LIMIT);
    let backup_workers = src.backup_workers.filter(|v| (1..=64).contains(v));
    let pool_auto = src.pool_auto.unwrap_or(DEFAULT_TUNING_POOL_AUTO);
    let manual_pool = src
        .pool_size
        .filter(|v| (1..=64).contains(v))
        .unwrap_or(16);
    let mut values = TuningValues {
        threads,
        limit,
        pool_size: manual_pool,
        adaptive: src.adaptive.unwrap_or(DEFAULT_TUNING_ADAPTIVE),
        backup_workers,
        pool_auto,
        obey_app_config_queue: src
            .obey_app_config_queue
            .unwrap_or(DEFAULT_TUNING_OBEY_QUEUE),
    };
    values.pool_size = effective_pool_size(&values);
    values
}

fn apply_tuning_to_config(cfg: &mut EngineConfig, tuning: &TuningValues) {
    cfg.app.threads = tuning.threads;
    cfg.app.limit = tuning.limit;
    cfg.app.pool_size = effective_pool_size(tuning);
    cfg.adaptive.max_workers = tuning.threads;
    cfg.adaptive.enabled = tuning.adaptive;
    cfg.obey_app_config_queue = tuning.obey_app_config_queue;
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct GuiSettings {
    #[serde(default)]
    proxy: Option<String>,
    #[serde(default)]
    tuning: Option<GuiTuning>,
}

fn tuning_in_range(values: &TuningValues) -> Result<(), String> {
    for (label, value) in [
        ("每任务分块并发（threads）", values.threads),
        ("同时下载个数（limit）", values.limit),
    ] {
        if !(1..=64).contains(&value) {
            return Err(format!("{label} 必须在 1–64 之间"));
        }
    }
    if let Some(value) = values.backup_workers
        && !(1..=64).contains(&value)
    {
        return Err("备份同时下载媒体数 必须在 1–64 之间".to_string());
    }
    if !values.pool_auto && !(1..=64).contains(&values.pool_size) {
        return Err("每数据中心连接池（pool） 必须在 1–64 之间".to_string());
    }
    Ok(())
}

fn load_gui_settings(path: &std::path::Path) -> GuiSettings {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => GuiSettings::default(),
    }
}

fn save_gui_settings(path: &std::path::Path, settings: &GuiSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| map_err("创建设置目录失败", e))?;
    }
    let body = serde_json::to_string_pretty(settings).map_err(|e| map_err("序列化设置失败", e))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, body).map_err(|e| map_err("写入设置失败", e))?;
    std::fs::rename(&tmp, path).map_err(|e| map_err("保存设置失败", e))?;
    Ok(())
}

// ---------- v1.1.0 backup registry helpers ----------

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn now_ms_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn backup_store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("backups.json")
}

fn save_backup_jobs(path: &Path, jobs: &[BackupJobRecord]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| map_err("创建备份记录目录失败", e))?;
    }
    let body = serde_json::to_string_pretty(&BackupRegistry {
        jobs: jobs.to_vec(),
    })
    .map_err(|e| map_err("序列化备份记录失败", e))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, body).map_err(|e| map_err("写入备份记录失败", e))?;
    if let Err(err) = std::fs::rename(&tmp, path) {
        if path.exists() && std::fs::remove_file(path).is_ok() {
            std::fs::rename(&tmp, path).map_err(|e| map_err("保存备份记录失败", e))?;
        } else {
            return Err(map_err("保存备份记录失败", err));
        }
    }
    Ok(())
}

/// Loads persisted backup jobs; any job left `running` by a previous process is
/// downgraded to `paused` so the user can resume it from the exact saved checkpoint.
fn load_backup_jobs(data_dir: &Path) -> Vec<BackupJobRecord> {
    let path = backup_store_path(data_dir);
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(_) => return Vec::new(),
    };
    let mut jobs = serde_json::from_str::<BackupRegistry>(&raw)
        .map(|reg| reg.jobs)
        .unwrap_or_default();
    let mut changed = false;
    for job in &mut jobs {
        if job.state == "running" {
            job.state = "paused".to_string();
            job.current = None;
            job.updated_at_ms = now_ms_secs();
            changed = true;
        }
    }
    if changed {
        let _ = save_backup_jobs(&path, &jobs);
    }
    jobs
}

fn parse_backup_time(value: Option<i64>, label: &str) -> Result<Option<i32>, String> {
    match value {
        None => Ok(None),
        Some(v) if (0..=i32::MAX as i64).contains(&v) => Ok(Some(v as i32)),
        Some(v) => Err(format!("{label}超出可表示范围（Unix 秒：{v}）")),
    }
}

fn backup_options_from_record(
    record: &BackupJobRecord,
    media_workers: usize,
) -> Result<ChatBackupOptions, String> {
    Ok(ChatBackupOptions {
        peer: record.peer.clone().into(),
        chat_title: record.chat_title.clone(),
        chat_username: record.chat_username.clone(),
        chat_type: record.chat_type.clone(),
        start: record.start,
        end: record.end,
        output_dir: PathBuf::from(&record.output_dir),
        export_html: record.export_html,
        export_json: record.export_json,
        download_media: record.download_media,
        max_media_bytes: None,
        app_version: Some(env!("CARGO_PKG_VERSION").to_string()),
        media_workers,
    })
}

fn describe_proxy(proxy: &ProxyConfig) -> String {
    match proxy {
        ProxyConfig::Direct => "直连（不使用代理）".to_string(),
        ProxyConfig::Socks5 {
            host,
            port,
            username,
            remote_dns,
            ..
        } => format!(
            "SOCKS5 {}{}:{}{}",
            if username.is_some() { "（带认证） " } else { "" },
            host,
            port,
            if *remote_dns { " · 远程 DNS" } else { "" }
        ),
        ProxyConfig::HttpConnect {
            host,
            port,
            username,
            tls,
            tls_verify,
            ..
        } => format!(
            "{} {}{}:{}{}",
            if *tls { "HTTPS 代理" } else { "HTTP 代理" },
            if username.is_some() { "（带认证） " } else { "" },
            host,
            port,
            if *tls_verify { "" } else { " · 跳过证书校验" }
        ),
    }
}

/// Serializes an enum the same way `EngineEvent` does (variant name, e.g. `Running`).
fn enum_wire<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn parse_proxy_choice(raw: &str) -> Result<ProxyConfig, String> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("direct") {
        return Ok(ProxyConfig::Direct);
    }
    ProxyConfig::from_url(trimmed)
        .map_err(|e| map_err("代理地址无效（支持 direct、socks5://、socks5h://、http://、https://）", e))
}

#[derive(Default)]
struct PendingAuth {
    code_token: Option<CodeToken>,
    challenge: Option<TwoFactorChallenge>,
}

struct Inner {
    engine: Arc<EngineHandle>,
    backend: Arc<GrammersBackend>,
    namespace: Namespace,
    pending: PendingAuth,
    cancel: CancelToken,
}

pub struct DesktopState {
    data_dir: PathBuf,
    base_profile: AppProfile,
    ntp: Option<String>,
    inner: Mutex<Option<Inner>>,
    init_error: Option<String>,
    version: String,
    app: OnceLock<AppHandle>,
    bridge: StdMutex<Option<CancelToken>>,
    jobs: Arc<StdMutex<HashMap<String, JobRecord>>>,
    job_seq: AtomicU64,
    env_proxy: ProxyConfig,
    settings_path: PathBuf,
    saved_proxy: StdMutex<Option<String>>,
    media_cache: Arc<StdMutex<HashMap<String, MessageSummary>>>,
    thumbnail_cache: Arc<StdMutex<HashMap<String, Option<String>>>>,
    upload_jobs: Arc<StdMutex<HashMap<String, UploadFinishedPayload>>>,
    forward_jobs: Arc<StdMutex<HashMap<String, ForwardFinishedPayload>>>,
    serve: StdMutex<Option<ServeRuntime>>,
    backup_jobs: Arc<StdMutex<Vec<BackupJobRecord>>>,
    backup_active: Arc<StdMutex<HashMap<String, CancelToken>>>,
}

fn map_err(context: &str, err: impl std::fmt::Display) -> String {
    format!("{context}: {err}")
}

impl DesktopState {
    pub async fn open() -> Self {
        match Self::try_open().await {
            Ok(state) => state,
            Err(err) => Self {
                data_dir: PathBuf::new(),
                base_profile: AppProfile::builtin(),
                ntp: None,
                inner: Mutex::new(None),
                init_error: Some(err),
                version: env!("CARGO_PKG_VERSION").to_string(),
                app: OnceLock::new(),
                bridge: StdMutex::new(None),
                jobs: Arc::new(StdMutex::new(HashMap::new())),
                job_seq: AtomicU64::new(0),
                env_proxy: ProxyConfig::Direct,
                settings_path: PathBuf::new(),
                saved_proxy: StdMutex::new(None),
                media_cache: Arc::new(StdMutex::new(HashMap::new())),
                thumbnail_cache: Arc::new(StdMutex::new(HashMap::new())),
                upload_jobs: Arc::new(StdMutex::new(HashMap::new())),
                forward_jobs: Arc::new(StdMutex::new(HashMap::new())),
                serve: StdMutex::new(None),
                backup_jobs: Arc::new(StdMutex::new(Vec::new())),
                backup_active: Arc::new(StdMutex::new(HashMap::new())),
            },
        }
    }

    async fn try_open() -> Result<Self, String> {
        let cancel = CancelToken::new();
        let mut app = AppConfig::default();
        let get_env = |key: &str| std::env::var(key).ok();
        app.apply_env_with(&get_env)
            .map_err(|e| map_err("读取 TDLN_* 环境配置失败", e))?;
        app.validate()
            .map_err(|e| map_err("配置校验失败", e))?;

        let data_dir = app.data_dir.clone();
        let env_proxy = app.proxy.clone();
        let settings_path = data_dir.join("desktop.json");
        let mut gui_settings = load_gui_settings(&settings_path);
        let needs_tuning_migration = gui_settings
            .tuning
            .as_ref()
            .and_then(|tuning| tuning.schema_version)
            .unwrap_or(0)
            < TUNING_SCHEMA_VERSION;
        if needs_tuning_migration {
            gui_settings.tuning = Some(high_preset_gui_tuning());
            if let Err(err) = save_gui_settings(&settings_path, &gui_settings) {
                eprintln!("could not persist migrated download tuning: {err}");
            }
        }
        let tuning = tuning_from_gui(gui_settings.tuning.as_ref());
        let mut saved_proxy: Option<String> = None;
        if let Some(raw) = gui_settings.proxy.as_deref() {
            match parse_proxy_choice(raw) {
                Ok(parsed) => {
                    app.proxy = parsed;
                    saved_proxy = Some(if raw.trim().eq_ignore_ascii_case("direct") {
                        "direct".to_string()
                    } else {
                        raw.trim().to_string()
                    });
                }
                Err(err) => eprintln!("ignoring invalid saved proxy setting: {err}"),
            }
        }
        let base_profile = app.app_profile.clone();
        let ntp = app.ntp_server.clone();
        let mut cfg = EngineConfig::from_app_config(app)
            .map_err(|e| map_err("引擎配置无效", e))?;
        apply_tuning_to_config(&mut cfg, &tuning);
        let namespace = cfg.app.namespace.clone();

        let storage = StorageHandle::open_with_lock_cancellation(
            StorageOptions::in_data_dir(&data_dir),
            cancel.clone(),
        )
        .await
        .map_err(|e| map_err("打开本地数据库失败", e))?;
        let secrets = storage
            .open_secret_store(&namespace, SecretStoreUse::Login)
            .await
            .map_err(|e| map_err("打开凭据存储失败", e))?;
        let secrets = secrets.with_lock_cancellation(cancel.clone());

        let (engine, backend) = EngineHandle::open_for_namespace(
            cfg,
            storage,
            secrets,
            OpenNamespaceOptions {
                require_auth: false,
                fallback_without_ntp: false,
            },
            &cancel,
        )
        .await
        .map_err(|e| map_err("启动传输引擎失败", e))?;

        if let Err(err) = engine.reconcile_on_startup().await {
            eprintln!("startup reconciliation was incomplete: {err}");
        }
        // Batch "retry all" queues tasks as Queued in SQLite and drives them from an
        // in-process dispatcher. If the app closed mid-batch, return leftovers to
        // Paused so they remain visible and resumable instead of sticking in Queued.
        if let Ok(tasks) = engine.storage().list_unfinished_tasks(Some(&namespace)).await {
            let now_ms = tdl_core::now_unix_ms();
            for task in tasks {
                if task.state == TransferState::Queued {
                    let _ = engine
                        .storage()
                        .update_task_state_if(
                            task.id,
                            TransferState::Queued,
                            &[],
                            TransferState::Paused,
                            Some("paused after app restart".to_string()),
                            None,
                            now_ms,
                        )
                        .await;
                }
            }
        }
        let backup_jobs = load_backup_jobs(&data_dir);

        Ok(Self {
            data_dir,
            base_profile,
            ntp,
            inner: Mutex::new(Some(Inner {
                engine: Arc::new(engine),
                backend,
                namespace,
                pending: PendingAuth::default(),
                cancel: CancelToken::new(),
            })),
            init_error: None,
            version: env!("CARGO_PKG_VERSION").to_string(),
            app: OnceLock::new(),
            bridge: StdMutex::new(None),
            jobs: Arc::new(StdMutex::new(HashMap::new())),
            job_seq: AtomicU64::new(0),
            env_proxy,
            settings_path,
            saved_proxy: StdMutex::new(saved_proxy),
            media_cache: Arc::new(StdMutex::new(HashMap::new())),
            thumbnail_cache: Arc::new(StdMutex::new(HashMap::new())),
            upload_jobs: Arc::new(StdMutex::new(HashMap::new())),
            forward_jobs: Arc::new(StdMutex::new(HashMap::new())),
            serve: StdMutex::new(None),
            backup_jobs: Arc::new(StdMutex::new(backup_jobs)),
            backup_active: Arc::new(StdMutex::new(HashMap::new())),
        })
    }

    /// Binds the Tauri handle so engine events can be forwarded to the webview.
    pub async fn attach_app(&self, app: AppHandle) {
        let _ = self.app.set(app);
        let guard = self.inner.lock().await;
        if let Some(inner) = guard.as_ref() {
            self.restart_bridge(&inner.engine);
        }
    }

    fn restart_bridge(&self, engine: &Arc<EngineHandle>) {
        let Some(app) = self.app.get().cloned() else {
            return;
        };
        let mut slot = self.bridge.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(previous) = slot.take() {
            previous.cancel();
        }
        let token = CancelToken::new();
        *slot = Some(token.clone());
        let engine = Arc::clone(engine);
        tauri::async_runtime::spawn(async move {
            let mut rx = engine.subscribe();
            loop {
                tokio::select! {
                    _ = token.cancelled() => break,
                    event = rx.recv() => match event {
                        Ok(event) => {
                            if let Ok(payload) = serde_json::to_value(&event) {
                                let _ = app.emit("engine://event", payload);
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            let _ = app.emit("engine://resync", ());
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    },
                }
            }
        });
    }

    fn ensure_ready(&self) -> Result<(), String> {
        match &self.init_error {
            Some(err) => Err(format!("引擎初始化失败：{err}")),
            None => Ok(()),
        }
    }

    async fn build_bootstrap(&self, inner: &Inner) -> BootstrapInfo {
        let (accounts, warnings) = match inner.engine.list_accounts_with_warnings().await {
            Ok(pair) => pair,
            Err(err) => (Vec::new(), vec![format!("列出账号失败：{err}")]),
        };
        let signed_in = accounts.iter().any(|a| a.namespace == inner.namespace);
        let accounts = accounts
            .into_iter()
            .map(|summary| AccountDto::from_summary(summary, &inner.namespace))
            .collect();
        BootstrapInfo {
            namespace: inner.namespace.to_string(),
            data_dir: self.data_dir.display().to_string(),
            signed_in,
            accounts,
            warnings,
            version: self.version.clone(),
        }
    }

    pub async fn bootstrap(&self) -> Result<BootstrapInfo, String> {
        self.ensure_ready()?;
        let guard = self.inner.lock().await;
        let inner = guard.as_ref().ok_or("引擎未初始化")?;
        Ok(self.build_bootstrap(inner).await)
    }

    /// Reopens the engine for another namespace and returns the refreshed state.
    pub async fn switch_account(&self, namespace: String) -> Result<BootstrapInfo, String> {
        self.ensure_ready()?;
        let target = Namespace::new(namespace.trim()).map_err(|e| map_err("命名空间无效", e))?;
        let mut guard = self.inner.lock().await;
        let inner = guard.as_mut().ok_or("引擎未初始化")?;
        if inner.namespace != target {
            self.rebind(inner, &target).await?;
        }
        Ok(self.build_bootstrap(inner).await)
    }

    async fn rebind(&self, inner: &mut Inner, target: &Namespace) -> Result<(), String> {
        self.stop_serve_internal().await;
        self.pause_running_backups_for_reconnect();
        let (engine, backend) = inner
            .engine
            .reopen_for_namespace(target, &self.base_profile, self.ntp.clone(), &inner.cancel)
            .await
            .map_err(|e| map_err("切换账号失败", e))?;
        let old_engine = std::mem::replace(&mut inner.engine, Arc::new(engine));
        let old_backend = std::mem::replace(&mut inner.backend, backend);
        inner.namespace = target.clone();
        inner.pending = PendingAuth::default();
        self.clear_media_caches();
        self.restart_bridge(&inner.engine);
        old_backend.shutdown().await;
        if let Ok(handle) = Arc::try_unwrap(old_engine) {
            let _ = handle.shutdown().await;
        }
        Ok(())
    }

    fn clear_media_caches(&self) {
        self.media_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
        self.thumbnail_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
    }

    pub async fn logout_current(&self) -> Result<BootstrapInfo, String> {
        self.ensure_ready()?;
        self.stop_serve_internal().await;
        let mut guard = self.inner.lock().await;
        let inner = guard.as_mut().ok_or("引擎未初始化")?;
        inner
            .engine
            .logout(None)
            .await
            .map_err(|e| map_err("退出登录失败", e))?;
        inner.pending = PendingAuth::default();
        Ok(self.build_bootstrap(inner).await)
    }

    /// Points the engine at `namespace` (switching when needed) and verifies a fresh login
    /// may start there. Used by every login wizard entry point.
    pub async fn login_prepare(&self, namespace: String) -> Result<PreparedDto, String> {
        self.ensure_ready()?;
        let target = Namespace::new(namespace.trim()).map_err(|e| map_err("命名空间无效", e))?;
        let mut guard = self.inner.lock().await;
        let inner = guard.as_mut().ok_or("引擎未初始化")?;
        if inner.namespace != target {
            self.rebind(inner, &target).await?;
        }
        inner
            .engine
            .ensure_namespace_not_signed_in()
            .await
            .map_err(|e| map_err("当前命名空间已登录，请换一个命名空间或先退出登录", e))?;
        inner.pending = PendingAuth::default();
        Ok(PreparedDto {
            namespace: inner.namespace.to_string(),
            signed_in: false,
        })
    }

    pub async fn login_code_start(&self, phone: String) -> Result<AuthStep, String> {
        self.ensure_ready()?;
        let mut guard = self.inner.lock().await;
        let inner = guard.as_mut().ok_or("引擎未初始化")?;
        let token = inner
            .engine
            .login_code_start(&phone)
            .await
            .map_err(|e| map_err("发送验证码失败", e))?;
        inner.pending.code_token = Some(token);
        inner.pending.challenge = None;
        Ok(AuthStep::CodeSent)
    }

    pub async fn login_code_complete(&self, code: String) -> Result<AuthStep, String> {
        self.ensure_ready()?;
        let mut guard = self.inner.lock().await;
        let inner = guard.as_mut().ok_or("引擎未初始化")?;
        let token = inner
            .pending
            .code_token
            .take()
            .ok_or("请先发送验证码")?;
        let outcome = inner
            .engine
            .login_code_complete(&token, &code)
            .await
            .map_err(|e| map_err("验证码校验失败", e))?;
        Ok(match outcome {
            LoginStepOutcome::Success(info) => {
                inner.pending = PendingAuth::default();
                AuthStep::Success {
                    session: info.into(),
                }
            }
            LoginStepOutcome::PasswordRequired(challenge) => {
                let hint = challenge.hint.clone();
                inner.pending.challenge = Some(challenge);
                AuthStep::PasswordRequired { hint }
            }
        })
    }

    pub async fn login_qr_step(&self) -> Result<AuthStep, String> {
        self.ensure_ready()?;
        let mut guard = self.inner.lock().await;
        let inner = guard.as_mut().ok_or("引擎未初始化")?;
        let outcome = inner
            .engine
            .login_qr_step(&[])
            .await
            .map_err(|e| map_err("二维码登录失败", e))?;
        Ok(match outcome {
            QrStepOutcome::Token {
                login_url,
                expires_unix,
            } => AuthStep::Token {
                login_url: login_url.to_string(),
                expires_unix,
            },
            QrStepOutcome::PasswordRequired(challenge) => {
                let hint = challenge.hint.clone();
                inner.pending.challenge = Some(challenge);
                AuthStep::PasswordRequired { hint }
            }
            QrStepOutcome::Success(info) => {
                inner.pending = PendingAuth::default();
                AuthStep::Success {
                    session: info.into(),
                }
            }
        })
    }

    pub async fn login_password(&self, password: String) -> Result<AuthStep, String> {
        self.ensure_ready()?;
        let mut guard = self.inner.lock().await;
        let inner = guard.as_mut().ok_or("引擎未初始化")?;
        let challenge = inner
            .pending
            .challenge
            .take()
            .ok_or("没有等待输入的两步验证密码")?;
        let info = inner
            .engine
            .login_password(&challenge, password.as_bytes())
            .await
            .map_err(|e| map_err("两步验证密码校验失败", e))?;
        inner.pending = PendingAuth::default();
        Ok(AuthStep::Success {
            session: info.into(),
        })
    }

    pub async fn login_cancel(&self) -> Result<(), String> {
        self.ensure_ready()?;
        let mut guard = self.inner.lock().await;
        if let Some(inner) = guard.as_mut() {
            inner.pending = PendingAuth::default();
        }
        Ok(())
    }

    pub async fn inspect_desktop(
        &self,
        path: Option<String>,
        passcode: String,
    ) -> Result<TdataInspectDto, String> {
        self.ensure_ready()?;
        let desktop = path
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .map(PathBuf::from);
        let pass = Zeroizing::new(passcode.into_bytes());
        let inspection: TdataInspection =
            tokio::task::spawn_blocking(move || inspect_tdata(desktop.as_deref(), &pass))
                .await
                .map_err(|e| format!("检查 tdata 任务异常：{e}"))?
                .map_err(|e| map_err("读取 Telegram Desktop 数据失败", e))?;
        Ok(TdataInspectDto {
            tdata_dir: inspection.tdata_dir.display().to_string(),
            accounts: inspection
                .accounts
                .into_iter()
                .map(|a| TdataAccountDto {
                    index: a.index,
                    user_id: a.user_id,
                    main_dc: a.main_dc,
                })
                .collect(),
        })
    }

    pub async fn import_desktop(
        &self,
        path: Option<String>,
        passcode: String,
        account_index: Option<u32>,
        user_id: Option<i64>,
        logout_desktop: bool,
    ) -> Result<AuthStep, String> {
        self.ensure_ready()?;
        let mut guard = self.inner.lock().await;
        let inner = guard.as_mut().ok_or("引擎未初始化")?;
        let desktop_path = path
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .map(PathBuf::from);
        let options = TdataImportOptions {
            desktop_path,
            passcode: Zeroizing::new(passcode),
            account_index,
            user_id,
            logout_desktop,
        };
        let outcome = inner
            .engine
            .import_tdata(options)
            .await
            .map_err(|e| map_err("导入 Telegram Desktop 会话失败", e))?;
        inner.pending = PendingAuth::default();
        Ok(AuthStep::Success {
            session: outcome.session.into(),
        })
    }

    pub async fn list_chats(&self) -> Result<ChatsPayload, String> {
        self.ensure_ready()?;
        let guard = self.inner.lock().await;
        let inner = guard.as_ref().ok_or("引擎未初始化")?;
        let cancel = inner.engine.cancel_token();
        let chats = inner
            .engine
            .list_chats(&cancel)
            .await
            .map_err(|e| map_err("获取会话列表失败（若尚未登录，请先在账号页登录）", e))?;
        Ok(ChatsPayload {
            namespace: inner.namespace.to_string(),
            chats,
        })
    }

    pub async fn download_defaults(&self) -> Result<DownloadDefaultsDto, String> {
        self.ensure_ready()?;
        let guard = self.inner.lock().await;
        let inner = guard.as_ref().ok_or("引擎未初始化")?;
        let (accounts, _) = match inner.engine.list_accounts_with_warnings().await {
            Ok(pair) => pair,
            Err(_) => (Vec::new(), Vec::new()),
        };
        let signed_in = accounts.iter().any(|a| a.namespace == inner.namespace);
        Ok(DownloadDefaultsDto {
            namespace: inner.namespace.to_string(),
            signed_in,
            default_dir: default_download_dir().display().to_string(),
            template: inner.engine.config().app.dl_template.clone(),
            data_dir: self.data_dir.display().to_string(),
        })
    }

    /// Resolves sources into the planned download list without touching files or tasks.
    pub async fn preview_download(&self, req: DownloadRequest) -> Result<DownloadPreviewDto, String> {
        self.ensure_ready()?;
        reject_bare_channel_links(&req.sources)?;
        let guard = self.inner.lock().await;
        let inner = guard.as_ref().ok_or("引擎未初始化")?;
        let opts = build_download_options(&inner.namespace, req)?;
        let cancel = inner.engine.cancel_token();
        let (items, summary) = inner
            .engine
            .preview_download(opts, cancel)
            .await
            .map_err(|e| map_err("预览下载失败（需已登录且能访问 Telegram）", e))?;
        Ok(DownloadPreviewDto {
            items: items
                .into_iter()
                .map(|item| PreviewItemDto {
                    peer_id: item.peer_id,
                    message_id: item.message_id,
                    destination: item.destination.display().to_string(),
                    total_bytes: item.total_bytes,
                })
                .collect(),
            skipped_existing: summary.skipped_existing,
            skipped_filtered: summary.skipped_filtered,
            skipped_deleted: summary.skipped_deleted,
            failed: summary
                .failed
                .into_iter()
                .map(|(source, error)| FailedDownloadDto { source, error })
                .collect(),
            takeout_warning: summary.takeout_warning.map(str::to_string),
        })
    }

    /// Starts a download batch in the background and returns its job id immediately.
    /// Progress arrives through `engine://event`; completion through `download://finished`.
    pub async fn start_download(&self, req: DownloadRequest) -> Result<StartDownloadDto, String> {
        self.ensure_ready()?;
        reject_bare_channel_links(&req.sources)?;
        let (engine, opts) = {
            let guard = self.inner.lock().await;
            let inner = guard.as_ref().ok_or("引擎未初始化")?;
            let opts = build_download_options(&inner.namespace, req)?;
            (Arc::clone(&inner.engine), opts)
        };
        let job_seq = self.job_seq.fetch_add(1, Ordering::Relaxed) + 1;
        let job_id = format!("dl-{job_seq}");
        let cancel = CancelToken::new();
        {
            let mut jobs = self.jobs.lock().unwrap_or_else(|p| p.into_inner());
            jobs.retain(|_, record| record.outcome.is_none() || record.cancel.is_cancelled());
            // Keep the latest few finished records so the UI can still query them; prune older ones.
            if jobs.len() > 32 {
                let finished: Vec<String> = jobs
                    .iter()
                    .filter(|(_, r)| r.outcome.is_some())
                    .map(|(id, _)| id.clone())
                    .collect();
                for id in finished.into_iter().take(jobs.len() - 32) {
                    jobs.remove(&id);
                }
            }
            jobs.insert(
                job_id.clone(),
                JobRecord {
                    cancel: cancel.clone(),
                    outcome: None,
                },
            );
        }
        let jobs = Arc::clone(&self.jobs);
        let app = self.app.get().cloned();
        let task_job_id = job_id.clone();
        tauri::async_runtime::spawn(async move {
            let payload = match engine.submit_download(opts, cancel).await {
                Ok(summary) => {
                    let takeout_warning = summary.takeout_warning.map(str::to_string);
                    DownloadFinishedPayload {
                        job_id: task_job_id.clone(),
                        ok: true,
                        error: None,
                        completed: summary
                            .completed
                            .into_iter()
                            .map(|item| CompletedDownloadDto {
                                task_id: item.task_id.as_uuid().to_string(),
                                destination: item.destination.display().to_string(),
                                total_bytes: item.total_bytes,
                                resumed_bytes: item.resumed_bytes,
                            })
                            .collect(),
                        skipped_existing: summary.skipped_existing,
                        skipped_filtered: summary.skipped_filtered,
                        skipped_deleted: summary.skipped_deleted,
                        failed: summary
                            .failed
                            .into_iter()
                            .map(|(source, error)| FailedDownloadDto { source, error })
                            .collect(),
                        takeout_warning,
                    }
                }
                Err(EngineError::Canceled) => {
                    DownloadFinishedPayload::error(&task_job_id, "已取消下载".to_string())
                }
                Err(err) => DownloadFinishedPayload::error(
                    &task_job_id,
                    format!("下载失败：{err}"),
                ),
            };
            {
                let mut guard = jobs.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(record) = guard.get_mut(&task_job_id) {
                    record.outcome = Some(payload.clone());
                }
            }
            if let Some(app) = app {
                let _ = app.emit("download://finished", &payload);
            }
        });
        Ok(StartDownloadDto { job_id })
    }

    pub async fn get_download_job(&self, job_id: String) -> Option<DownloadFinishedPayload> {
        let jobs = self.jobs.lock().unwrap_or_else(|p| p.into_inner());
        jobs.get(&job_id).and_then(|record| record.outcome.clone())
    }

    pub fn cancel_download(&self, job_id: &str) -> Result<(), String> {
        let jobs = self.jobs.lock().unwrap_or_else(|p| p.into_inner());
        match jobs.get(job_id) {
            Some(record) => {
                record.cancel.cancel();
                Ok(())
            }
            None => Err("下载任务不存在或已结束".to_string()),
        }
    }

    /// Unfinished tasks plus recent history for the queue view.
    pub async fn list_transfers(&self) -> Result<TransfersPayload, String> {
        self.ensure_ready()?;
        let guard = self.inner.lock().await;
        let inner = guard.as_ref().ok_or("引擎未初始化")?;
        let storage = inner.engine.storage();
        let namespace = &inner.namespace;
        let tasks = storage
            .list_unfinished_tasks(Some(namespace))
            .await
            .map_err(|e| map_err("读取任务队列失败", e))?;
        let history = storage
            .query_history(namespace, 200)
            .await
            .map_err(|e| map_err("读取历史记录失败", e))?;
        Ok(TransfersPayload {
            namespace: namespace.to_string(),
            tasks: tasks
                .into_iter()
                .map(|task| TaskDto {
                    id: task.id.to_string(),
                    namespace: task.namespace.to_string(),
                    kind: enum_wire(&task.kind),
                    state: enum_wire(&task.state),
                    destination: task.destination.map(|p| p.display().to_string()),
                    total_bytes: task.media.as_ref().and_then(|m| m.size).unwrap_or(0),
                    bytes_done: task.bitmap.completed_bytes(),
                    file_name: task.media.as_ref().and_then(|m| m.file_name.clone()),
                    created_at_ms: task.created_at_ms,
                    updated_at_ms: task.updated_at_ms,
                    attempt: task.attempt,
                    last_error: task.last_error,
                    rate_limit_until_ms: task.rate_limit_until_ms,
                })
                .collect(),
            history: history
                .into_iter()
                .map(|entry| HistoryDto {
                    id: entry.id,
                    task_id: entry.task_id.to_string(),
                    kind: enum_wire(&entry.kind),
                    final_state: enum_wire(&entry.final_state),
                    destination: entry.destination.map(|p| p.display().to_string()),
                    total_bytes: entry.total_bytes,
                    duration_ms: entry.duration_ms,
                    completed_at_ms: entry.completed_at_ms,
                    error_summary: entry.error_summary,
                })
                .collect(),
        })
    }

    /// Status-grouped, paginated transfer view: unfinished tasks are split into
    /// `active` (running / queued / paused) and `failed`, while finished history is
    /// paged from `transfer_history` under `completed` / `canceled`.
    pub async fn list_transfer_records(
        &self,
        req: TransferRecordsQuery,
    ) -> Result<TransferRecordsDto, String> {
        self.ensure_ready()?;
        let category = match req.category.as_deref().unwrap_or("active") {
            "failed" => "failed",
            "completed" => "completed",
            "canceled" => "canceled",
            _ => "active",
        }
        .to_string();
        let page_size = req.page_size.unwrap_or(30).clamp(10, 100);
        let page = req.page.unwrap_or(1).max(1);
        let guard = self.inner.lock().await;
        let inner = guard.as_ref().ok_or("引擎未初始化")?;
        let storage = inner.engine.storage();
        let namespace = &inner.namespace;
        let tasks = storage
            .list_unfinished_tasks(Some(namespace))
            .await
            .map_err(|e| map_err("读取任务队列失败", e))?;
        let history_counts = storage
            .query_history_counts(namespace)
            .await
            .map_err(|e| map_err("读取历史统计失败", e))?;

        let count_of = |key: &str| -> usize {
            usize::try_from(history_counts.get(key).copied().unwrap_or(0)).unwrap_or(0)
        };
        let mut counts = TransferRecordCountsDto {
            active: 0,
            paused: 0,
            failed: 0,
            completed: count_of("completed"),
            canceled: count_of("canceled"),
        };
        let mut active_tasks = Vec::new();
        let mut failed_tasks = Vec::new();
        for task in tasks {
            match task.state {
                TransferState::Failed => {
                    counts.failed += 1;
                    failed_tasks.push(task);
                }
                TransferState::Paused => {
                    counts.paused += 1;
                    active_tasks.push(task);
                }
                TransferState::Queued
                | TransferState::Resolving
                | TransferState::Running
                | TransferState::WaitingRateLimit => {
                    counts.active += 1;
                    active_tasks.push(task);
                }
                TransferState::Completed | TransferState::Canceled => {}
            }
        }
        let offset = (page - 1).saturating_mul(page_size);

        let (tasks_out, history_out, total) = match category.as_str() {
            "failed" => {
                failed_tasks.sort_by(|a, b| {
                    b.updated_at_ms
                        .cmp(&a.updated_at_ms)
                        .then_with(|| b.created_at_ms.cmp(&a.created_at_ms))
                        .then_with(|| b.id.to_string().cmp(&a.id.to_string()))
                });
                let total = failed_tasks.len();
                let page_tasks = failed_tasks
                    .into_iter()
                    .skip(offset)
                    .take(page_size)
                    .map(task_to_dto)
                    .collect();
                (page_tasks, Vec::new(), total)
            }
            "completed" | "canceled" => {
                let state = if category == "completed" {
                    "completed"
                } else {
                    "canceled"
                };
                let total = count_of(state);
                let entries = storage
                    .query_history_page(namespace, state, page_size, offset)
                    .await
                    .map_err(|e| map_err("读取历史记录失败", e))?;
                (
                    Vec::new(),
                    entries.into_iter().map(history_to_dto).collect(),
                    total,
                )
            }
            _ => {
                let rank = |state: TransferState| match state {
                    TransferState::Running => 0u8,
                    TransferState::WaitingRateLimit => 1,
                    TransferState::Resolving => 2,
                    TransferState::Queued => 3,
                    TransferState::Paused => 4,
                    _ => 5,
                };
                active_tasks.sort_by(|a, b| {
                    rank(a.state)
                        .cmp(&rank(b.state))
                        .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
                        .then_with(|| b.created_at_ms.cmp(&a.created_at_ms))
                });
                let total = active_tasks.len();
                let page_tasks = active_tasks
                    .into_iter()
                    .skip(offset)
                    .take(page_size)
                    .map(task_to_dto)
                    .collect();
                (page_tasks, Vec::new(), total)
            }
        };
        Ok(TransferRecordsDto {
            namespace: namespace.to_string(),
            category,
            page,
            page_size,
            total,
            counts,
            tasks: tasks_out,
            history: history_out,
        })
    }

    fn parse_task_id(task_id: &str) -> Result<TransferId, String> {
        task_id
            .trim()
            .parse::<TransferId>()
            .map_err(|_| "任务 ID 无效".to_string())
    }

    pub async fn pause_transfer(&self, task_id: String) -> Result<(), String> {
        self.ensure_ready()?;
        let id = Self::parse_task_id(&task_id)?;
        let guard = self.inner.lock().await;
        let inner = guard.as_ref().ok_or("引擎未初始化")?;
        inner
            .engine
            .pause_task(id)
            .await
            .map_err(|e| map_err("暂停任务失败", e))
    }

    pub async fn cancel_transfer(&self, task_id: String) -> Result<(), String> {
        self.ensure_ready()?;
        let id = Self::parse_task_id(&task_id)?;
        let guard = self.inner.lock().await;
        let inner = guard.as_ref().ok_or("引擎未初始化")?;
        inner
            .engine
            .cancel_task(id)
            .await
            .map_err(|e| map_err("取消任务失败", e))
    }

    /// Re-dispatches a paused/failed/queued download in the background using its stored media.
    pub async fn resume_transfer(&self, task_id: String) -> Result<ResumeTransferDto, String> {
        self.ensure_ready()?;
        let id = Self::parse_task_id(&task_id)?;
        let (engine, request) = {
            let guard = self.inner.lock().await;
            let inner = guard.as_ref().ok_or("引擎未初始化")?;
            let task = inner
                .engine
                .get_task(id)
                .await
                .map_err(|e| map_err("读取任务失败", e))?
                .ok_or("任务不存在")?;
            if task.kind != TransferKind::Download {
                return Err("只有下载任务可以在桌面端恢复；上传/转发请重新运行原来的命令".to_string());
            }
            if !matches!(
                task.state,
                TransferState::Paused | TransferState::Failed | TransferState::Queued
            ) {
                return Err(format!(
                    "任务当前状态（{}）不能恢复",
                    enum_wire(&task.state)
                ));
            }
            let (Some(media), Some(dest)) = (task.media.clone(), task.destination.clone()) else {
                return Err("任务缺少媒体信息或目标路径，无法恢复".to_string());
            };
            let base_dir = dest
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| std::path::Path::new("."))
                .to_path_buf();
            let relative_path = dest
                .file_name()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("download.bin"));
            let request = KernelDownloadRequest {
                task_id: Some(task.id),
                namespace: task.namespace,
                media,
                base_dir,
                relative_path,
                create_base_dir: true,
                overwrite: false,
                restart: false,
                pause_on_cancel: true,
                takeout: None,
                exempt_task_limit: false,
            };
            (Arc::clone(&inner.engine), request)
        };
        let cancel = engine.cancel_token();
        let app = self.app.get().cloned();
        let task_id_owned = task_id.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(err) = engine.resume_download(request, cancel).await
                && !err.is_canceled()
                && !matches!(err, EngineError::InvalidState(id2, TransferState::Canceled) if id2 == id)
            {
                if let Some(app) = app {
                    let _ = app.emit(
                        "transfer://notice",
                        TransferNotice {
                            task_id: task_id_owned.clone(),
                            message: format!("恢复下载失败：{err}"),
                        },
                    );
                }
            }
        });
        Ok(ResumeTransferDto { task_id })
    }

    /// Moves every failed download task of the current namespace into the Queued state
    /// and drives them through a bounded dispatcher (window = configured download
    /// concurrency), so users do not need to click retry one by one. Upload/forward
    /// failures and rows missing media/destination are skipped.
    pub async fn retry_failed_transfers(&self) -> Result<RetryFailedTransfersDto, String> {
        self.ensure_ready()?;
        let (engine, namespace) = {
            let guard = self.inner.lock().await;
            let inner = guard.as_ref().ok_or("引擎未初始化")?;
            (Arc::clone(&inner.engine), inner.namespace.clone())
        };
        let tasks = engine
            .storage()
            .list_unfinished_tasks(Some(&namespace))
            .await
            .map_err(|e| map_err("读取失败任务失败", e))?;
        let mut skipped = 0usize;
        let mut pending: VecDeque<(TransferId, KernelDownloadRequest)> = VecDeque::new();
        let now_ms = tdl_core::now_unix_ms();
        for task in tasks {
            if task.state != TransferState::Failed {
                continue;
            }
            if task.kind != TransferKind::Download {
                skipped += 1;
                continue;
            }
            let (Some(media), Some(dest)) = (task.media.clone(), task.destination.clone()) else {
                skipped += 1;
                continue;
            };
            let base_dir = dest
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| std::path::Path::new("."))
                .to_path_buf();
            let relative_path = dest
                .file_name()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("download.bin"));
            let request = KernelDownloadRequest {
                task_id: Some(task.id),
                namespace: task.namespace,
                media,
                base_dir,
                relative_path,
                create_base_dir: true,
                overwrite: false,
                restart: false,
                pause_on_cancel: true,
                takeout: None,
                exempt_task_limit: false,
            };
            match engine
                .storage()
                .update_task_state_if(
                    task.id,
                    TransferState::Failed,
                    &[],
                    TransferState::Queued,
                    None,
                    None,
                    now_ms,
                )
                .await
            {
                Ok(tdl_storage::TaskStateUpdateOutcome::Updated(_)) => {
                    pending.push_back((task.id, request));
                }
                Ok(_) => skipped += 1,
                Err(err) => return Err(map_err("将失败任务加入队列失败", err)),
            }
        }
        let queued = pending.len();
        if queued > 0 {
            let window = engine.config().app.limit.clamp(1, 64);
            tauri::async_runtime::spawn(async move {
                use tokio::task::JoinSet;
                let cancel = engine.cancel_token();
                let mut active: JoinSet<()> = JoinSet::new();
                while !pending.is_empty() || !active.is_empty() {
                    while active.len() < window {
                        let Some((id, request)) = pending.pop_front() else {
                            break;
                        };
                        match engine.get_task(id).await {
                            Ok(Some(task)) if task.state == TransferState::Queued => {}
                            _ => continue,
                        }
                        let eng = Arc::clone(&engine);
                        let token = cancel.clone();
                        active.spawn(async move {
                            if eng.resume_download(request, token).await.is_err() {
                                if let Ok(Some(task)) = eng.get_task(id).await
                                    && task.state == TransferState::Queued
                                {
                                    let _ = eng
                                        .storage()
                                        .update_task_state_if(
                                            id,
                                            TransferState::Queued,
                                            &[],
                                            TransferState::Paused,
                                            None,
                                            None,
                                            tdl_core::now_unix_ms(),
                                        )
                                        .await;
                                }
                            }
                        });
                    }
                    if active.is_empty() {
                        break;
                    }
                    if active.join_next().await.is_none() {
                        break;
                    }
                }
                for (id, _) in pending {
                    if let Ok(Some(task)) = engine.get_task(id).await
                        && task.state == TransferState::Queued
                    {
                        let _ = engine
                            .storage()
                            .update_task_state_if(
                                id,
                                TransferState::Queued,
                                &[],
                                TransferState::Paused,
                                None,
                                None,
                                tdl_core::now_unix_ms(),
                            )
                            .await;
                    }
                }
            });
        }
        Ok(RetryFailedTransfersDto { queued, skipped })
    }

    pub async fn get_network_settings(&self) -> Result<NetworkSettingsDto, String> {
        self.ensure_ready()?;
        let guard = self.inner.lock().await;
        let inner = guard.as_ref().ok_or("引擎未初始化")?;
        Ok(self.network_settings_dto(inner))
    }

    fn network_settings_dto(&self, inner: &Inner) -> NetworkSettingsDto {
        let app = &inner.engine.config().app;
        let saved = self
            .saved_proxy
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let (mode, url) = match saved {
            None => ("auto".to_string(), String::new()),
            Some(raw) if raw.eq_ignore_ascii_case("direct") => ("direct".to_string(), String::new()),
            Some(raw) => ("manual".to_string(), raw),
        };
        NetworkSettingsDto {
            mode,
            url,
            effective: describe_proxy(&app.proxy),
            env_proxy: describe_proxy(&self.env_proxy),
            data_dir: self.data_dir.display().to_string(),
            namespace: inner.namespace.to_string(),
            version: self.version.clone(),
            threads: app.threads,
            limit: app.limit,
            pool_size: app.pool_size,
            part_size: app.part_size,
        }
    }

    /// Applies a proxy choice and rebuilds the engine connections with it.
    ///
    /// `input` empty = follow `TDLN_PROXY` from the launch environment, `direct` = no proxy,
    /// otherwise a proxy URL (`socks5://`, `socks5h://`, `http://`, `https://`). The choice
    /// is persisted in `<data_dir>/desktop.json`.
    pub async fn set_network_proxy(&self, input: String) -> Result<NetworkSettingsDto, String> {
        self.ensure_ready()?;
        self.stop_serve_internal().await;
        let trimmed = input.trim();
        let (new_saved, target_proxy) = if trimmed.is_empty() {
            (None, self.env_proxy.clone())
        } else {
            let parsed = parse_proxy_choice(trimmed)?;
            let saved = if matches!(parsed, ProxyConfig::Direct) {
                "direct".to_string()
            } else {
                trimmed.to_string()
            };
            (Some(saved), parsed)
        };
        let mut guard = self.inner.lock().await;
        let inner = guard.as_mut().ok_or("引擎未初始化")?;
        let previous_file = load_gui_settings(&self.settings_path);
        let previous_proxy = inner.engine.config().app.proxy.clone();

        let mut next_file = previous_file.clone();
        next_file.proxy = new_saved.clone();
        save_gui_settings(&self.settings_path, &next_file)?;
        if let Err(err) = self
            .rebuild_engine(
                inner,
                target_proxy,
                None,
                "应用代理并重建引擎连接失败",
            )
            .await
        {
            let _ = save_gui_settings(&self.settings_path, &previous_file);
            let _ = self
                .rebuild_engine(
                    inner,
                    previous_proxy,
                    None,
                    "回滚代理并重建引擎连接失败",
                )
                .await;
            return Err(err);
        }
        *self
            .saved_proxy
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = new_saved;
        Ok(self.network_settings_dto(inner))
    }

    pub async fn get_transfer_settings(&self) -> Result<TransferSettingsDto, String> {
        self.ensure_ready()?;
        let guard = self.inner.lock().await;
        let inner = guard.as_ref().ok_or("引擎未初始化")?;
        Ok(self.transfer_settings_dto(inner).await)
    }

    async fn transfer_settings_dto(&self, inner: &Inner) -> TransferSettingsDto {
        let cfg = inner.engine.config();
        let file = load_gui_settings(&self.settings_path);
        let tuning = tuning_from_gui(file.tuning.as_ref());
        let (hint_small, hint_large) = inner.engine.app_config_hint_limits().await;
        TransferSettingsDto {
            threads: cfg.app.threads,
            limit: cfg.app.limit,
            pool_size: cfg.app.pool_size,
            adaptive: cfg.adaptive.enabled,
            backup_workers: effective_backup_workers(&tuning),
            backup_follows_main: tuning.backup_workers.is_none(),
            pool_auto: tuning.pool_auto,
            obey_app_config_queue: tuning.obey_app_config_queue,
            app_config_hint_small: hint_small,
            app_config_hint_large: hint_large,
            default_threads: DEFAULT_TUNING_THREADS,
            default_limit: DEFAULT_TUNING_LIMIT,
            default_pool_size: auto_pool_size(
                DEFAULT_TUNING_LIMIT,
                DEFAULT_TUNING_THREADS,
                DEFAULT_TUNING_LIMIT,
            ),
            chunk_size: cfg.app.part_size,
            namespace: inner.namespace.to_string(),
            version: self.version.clone(),
        }
    }

    /// Saves download-concurrency settings (download/backup workers, per-file chunk
    /// threads, auto/manual pool, AIMD and Telegram queue-hint policy) and rebuilds
    /// the engine. Values apply to newly started/resumed transfers; active transfers
    /// may pause and can be resumed from the Transfers page.
    pub async fn set_transfer_settings(
        &self,
        req: TransferSettingsUpdate,
    ) -> Result<TransferSettingsDto, String> {
        self.ensure_ready()?;
        let backup_workers = if req.backup_follows_main {
            None
        } else {
            Some(req.backup_workers.unwrap_or(req.limit))
        };
        let mut next = TuningValues {
            threads: req.threads,
            limit: req.limit,
            pool_size: req.pool_size,
            adaptive: req.adaptive,
            backup_workers,
            pool_auto: req.pool_auto,
            obey_app_config_queue: req.obey_app_config_queue,
        };
        if req.pool_auto {
            next.pool_size = auto_pool_size(
                next.limit,
                next.threads,
                effective_backup_workers(&next),
            );
        }
        tuning_in_range(&next)?;
        self.stop_serve_internal().await;
        let mut guard = self.inner.lock().await;
        let inner = guard.as_mut().ok_or("引擎未初始化")?;
        let previous_file = load_gui_settings(&self.settings_path);
        let previous_tuning = tuning_from_gui(previous_file.tuning.as_ref());
        let previous_proxy = inner.engine.config().app.proxy.clone();

        let mut next_file = previous_file.clone();
        next_file.tuning = Some(GuiTuning {
            threads: Some(next.threads),
            limit: Some(next.limit),
            pool_size: Some(next.pool_size),
            adaptive: Some(next.adaptive),
            backup_workers: next.backup_workers,
            pool_auto: Some(next.pool_auto),
            obey_app_config_queue: Some(next.obey_app_config_queue),
            schema_version: Some(TUNING_SCHEMA_VERSION),
        });
        save_gui_settings(&self.settings_path, &next_file)?;
        if let Err(err) = self
            .rebuild_engine(
                inner,
                previous_proxy.clone(),
                Some(next),
                "应用传输调优并重建引擎失败",
            )
            .await
        {
            let _ = save_gui_settings(&self.settings_path, &previous_file);
            let _ = self
                .rebuild_engine(
                    inner,
                    previous_proxy,
                    Some(previous_tuning),
                    "回滚传输调优并重建引擎失败",
                )
                .await;
            return Err(err);
        }
        Ok(self.transfer_settings_dto(inner).await)
    }

    /// Effective backup media worker count from the saved download-concurrency settings.
    fn current_backup_workers(&self) -> usize {
        let file = load_gui_settings(&self.settings_path);
        effective_backup_workers(&tuning_from_gui(file.tuning.as_ref()))
    }

    async fn rebuild_engine(
        &self,
        inner: &mut Inner,
        proxy: ProxyConfig,
        tuning: Option<TuningValues>,
        context: &str,
    ) -> Result<(), String> {
        self.pause_running_backups_for_reconnect();
        let ns = inner.namespace.clone();
        let mut cfg = inner.engine.config().clone();
        cfg.app.proxy = proxy;
        if let Some(t) = tuning {
            apply_tuning_to_config(&mut cfg, &t);
        }
        cfg.app.namespace = ns.clone();
        let secrets = inner
            .engine
            .secrets()
            .for_namespace(inner.engine.storage(), &ns)
            .await
            .map_err(|e| map_err("打开凭据存储失败", e))?;
        let storage = inner.engine.storage().clone();
        let cancel = CancelToken::new();
        let (engine, backend) = EngineHandle::open_for_namespace(
            cfg,
            storage,
            secrets,
            OpenNamespaceOptions {
                require_auth: false,
                fallback_without_ntp: true,
            },
            &cancel,
        )
        .await
        .map_err(|e| map_err(context, e))?;
        let old_engine = std::mem::replace(&mut inner.engine, Arc::new(engine));
        let old_backend = std::mem::replace(&mut inner.backend, backend);
        inner.pending = PendingAuth::default();
        // Namespace is unchanged: keep the media/thumbnail cache so open chats and
        // pending downloads keep working across the reconnect.
        self.restart_bridge(&inner.engine);
        old_backend.shutdown().await;
        if let Ok(handle) = Arc::try_unwrap(old_engine) {
            let _ = handle.shutdown().await;
        }
        Ok(())
    }

    // ---------- M3: dialogs & media ----------

    pub async fn list_dialogs(&self) -> Result<Vec<DialogDto>, String> {
        self.ensure_ready()?;
        let engine = {
            let guard = self.inner.lock().await;
            let inner = guard.as_ref().ok_or("引擎未初始化")?;
            Arc::clone(&inner.engine)
        };
        let cancel = engine.cancel_token();
        let dialogs = engine
            .list_dialogs(&cancel)
            .await
            .map_err(|e| map_err("获取会话列表失败（若尚未登录，请先在账号页登录）", e))?;
        Ok(dialogs.into_iter().map(DialogDto::from).collect())
    }

    /// Reads one page of recent messages for `peer`, keeps media messages in a small cache
    /// so downloading does not have to refetch them, and returns only media entries.
    pub async fn list_media(
        &self,
        peer: PeerRefDto,
        before: i32,
    ) -> Result<MediaPageDto, String> {
        let peer: PeerRefData = peer.into();
        self.ensure_ready()?;
        let engine = {
            let guard = self.inner.lock().await;
            let inner = guard.as_ref().ok_or("引擎未初始化")?;
            Arc::clone(&inner.engine)
        };
        let cancel = engine.cancel_token();
        let query = HistoryQuery {
            offset_id: before,
            limit: 50,
            ..HistoryQuery::default()
        };
        let messages = engine
            .get_history(&peer, query, &cancel)
            .await
            .map_err(|e| map_err("读取会话媒体失败", e))?;
        let scanned = messages.len();
        let mut last_id = None;
        let mut media_items = Vec::new();
        let mut to_cache = Vec::new();
        for msg in &messages {
            last_id = Some(msg.id);
            if let Some(media) = &msg.media {
                media_items.push(media_item_dto(msg, media));
                to_cache.push((media_cache_key(&peer, msg.id), msg.clone()));
            }
        }
        {
            let mut cache = self.media_cache.lock().unwrap_or_else(|p| p.into_inner());
            if cache.len() > 4000 {
                cache.clear();
            }
            for (key, msg) in to_cache {
                cache.insert(key, msg);
            }
        }
        let has_more = scanned >= 50;
        Ok(MediaPageDto {
            media: media_items,
            scanned,
            next_before: if has_more { last_id } else { None },
            has_more,
        })
    }

    /// Starts a single-message media download from the cached chat message in the background.
    pub async fn download_chat_media(
        &self,
        peer: PeerRefDto,
        message_id: i32,
        dir: Option<String>,
    ) -> Result<MediaStartedDto, String> {
        let peer: PeerRefData = peer.into();
        self.ensure_ready()?;
        let (engine, namespace) = {
            let guard = self.inner.lock().await;
            let inner = guard.as_ref().ok_or("引擎未初始化")?;
            (Arc::clone(&inner.engine), inner.namespace.clone())
        };
        let msg = {
            let cache = self.media_cache.lock().unwrap_or_else(|p| p.into_inner());
            cache
                .get(&media_cache_key(&peer, message_id))
                .cloned()
                .ok_or("媒体信息已过期或尚未加载，请重新打开该会话")?
        };
        let media_summary = msg.media.as_ref().ok_or("该消息没有媒体附件")?;
        let raw_name = media_summary
            .file_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| fallback_media_name(media_summary, ".unknown"));
        let safe_name = sanitize_component(&raw_name);
        let media = MediaDescriptor::try_from(msg).map_err(|e| map_err("无法解析媒体信息", e))?;
        let base_dir = dir
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(default_download_dir);
        let request = KernelDownloadRequest {
            task_id: None,
            namespace,
            media,
            base_dir,
            relative_path: PathBuf::from(&safe_name),
            create_base_dir: true,
            overwrite: false,
            restart: false,
            pause_on_cancel: true,
            takeout: None,
            exempt_task_limit: false,
        };
        let cancel = engine.cancel_token();
        let app = self.app.get().cloned();
        let task_name = safe_name.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(err) = engine.run_download(request, cancel).await
                && !err.is_canceled()
                && let Some(app) = app
            {
                let _ = app.emit(
                    "transfer://notice",
                    TransferNotice {
                        task_id: "chat-media".to_string(),
                        message: format!("下载「{task_name}」失败：{err}"),
                    },
                );
            }
        });
        Ok(MediaStartedDto { name: safe_name })
    }

    // ---------- M3: upload & forward ----------

    /// Returns a small thumbnail for the cached media message as a data URL.
    ///
    /// `Ok(None)` means the message has no thumbnail or the fetch failed; the UI then
    /// falls back to its kind icon. Successful and failed results are cached in memory.
    pub async fn get_media_thumbnail(
        &self,
        peer: PeerRefDto,
        message_id: i32,
    ) -> Result<Option<String>, String> {
        self.ensure_ready()?;
        let peer: PeerRefData = peer.into();
        let key = media_cache_key(&peer, message_id);
        if let Some(cached) = self
            .thumbnail_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&key)
            .cloned()
        {
            return Ok(cached);
        }
        let (engine, location) = {
            let guard = self.inner.lock().await;
            let inner = guard.as_ref().ok_or("引擎未初始化")?;
            let msg = {
                let cache = self.media_cache.lock().unwrap_or_else(|p| p.into_inner());
                cache
                    .get(&key)
                    .cloned()
                    .ok_or("媒体信息已过期或尚未加载，请重新打开该会话")?
            };
            let location = msg.media.as_ref().and_then(|m| m.thumbnail.clone());
            (Arc::clone(&inner.engine), location)
        };
        let Some(location) = location else {
            self.cache_thumbnail(&key, None);
            return Ok(None);
        };
        let cancel = engine.cancel_token();
        let encoded = match fetch_thumbnail_bytes(&engine, &location, &cancel).await {
            Ok(bytes) if bytes.len() <= 2 * 1024 * 1024 => thumbnail_mime(&bytes).map(|mime| {
                use base64::Engine as _;
                format!(
                    "data:{mime};base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(&bytes)
                )
            }),
            _ => None,
        };
        self.cache_thumbnail(&key, encoded.clone());
        Ok(encoded)
    }

    fn cache_thumbnail(&self, key: &str, value: Option<String>) {
        let mut cache = self
            .thumbnail_cache
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if cache.len() > 2000 {
            cache.clear();
        }
        cache.insert(key.to_string(), value);
    }

    pub async fn start_upload(&self, req: UploadRequest) -> Result<ActionStartedDto, String> {
        self.ensure_ready()?;
        let paths: Vec<PathBuf> = req
            .paths
            .iter()
            .map(|s| s.trim().trim_matches('"').to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        if paths.is_empty() {
            return Err("请至少填写一个本地文件或目录路径".to_string());
        }
        let include_exts = normalize_exts(&req.include_exts);
        let exclude_exts = normalize_exts(&req.exclude_exts);
        if !include_exts.is_empty() && !exclude_exts.is_empty() {
            return Err("「只上传这些扩展名」和「排除这些扩展名」不能同时使用".to_string());
        }
        let (engine, namespace) = {
            let guard = self.inner.lock().await;
            let inner = guard.as_ref().ok_or("引擎未初始化")?;
            (Arc::clone(&inner.engine), inner.namespace.clone())
        };
        let options = UploadOptions {
            namespace,
            paths,
            include_exts,
            exclude_exts,
            chat: nonempty(req.chat),
            topic_id: req.topic_id.filter(|v| *v >= 0),
            caption: nonempty(req.caption),
            photo: req.photo,
            group: req.group,
            remove: req.remove,
            restart: req.restart,
        };
        let job_id = format!("up-{}", self.job_seq.fetch_add(1, Ordering::Relaxed) + 1);
        let cancel = CancelToken::new();
        let jobs = Arc::clone(&self.upload_jobs);
        let app = self.app.get().cloned();
        let task_job_id = job_id.clone();
        tauri::async_runtime::spawn(async move {
            let payload = match engine.submit_upload(options, cancel).await {
                Ok(summary) => UploadFinishedPayload {
                    job_id: task_job_id.clone(),
                    ok: true,
                    error: None,
                    uploaded: summary
                        .uploaded
                        .into_iter()
                        .map(|item| UploadedItemDto {
                            source_path: item.source_path.display().to_string(),
                            target_peer_id: item.target.id,
                            sent_message_ids: item.sent_message_ids,
                        })
                        .collect(),
                    skipped_idempotent: summary.skipped_idempotent,
                    removed_files: summary
                        .removed_files
                        .into_iter()
                        .map(|p| p.display().to_string())
                        .collect(),
                },
                Err(EngineError::Canceled) => {
                    UploadFinishedPayload::error(&task_job_id, "已取消上传".to_string())
                }
                Err(err) => {
                    UploadFinishedPayload::error(&task_job_id, format!("上传失败：{err}"))
                }
            };
            {
                let mut guard = jobs.lock().unwrap_or_else(|p| p.into_inner());
                if guard.len() > 64 {
                    guard.clear();
                }
                guard.insert(task_job_id.clone(), payload.clone());
            }
            if let Some(app) = app {
                let _ = app.emit("upload://finished", &payload);
            }
        });
        Ok(ActionStartedDto { job_id })
    }

    pub async fn get_upload_job(&self, job_id: String) -> Option<UploadFinishedPayload> {
        let jobs = self.upload_jobs.lock().unwrap_or_else(|p| p.into_inner());
        jobs.get(&job_id).cloned()
    }

    pub async fn start_forward(&self, req: ForwardRequest) -> Result<ActionStartedDto, String> {
        self.ensure_ready()?;
        let from: Vec<String> = req
            .from
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if from.is_empty() {
            return Err("请至少填写一个来源链接或导出 JSON 路径".to_string());
        }
        let mode = match req.mode.as_deref().map(str::trim).unwrap_or("direct") {
            "" | "direct" => ForwardMode::Direct,
            "clone" => ForwardMode::Clone,
            other => return Err(format!("不支持的转发模式：{other}")),
        };
        let (engine, namespace) = {
            let guard = self.inner.lock().await;
            let inner = guard.as_ref().ok_or("引擎未初始化")?;
            (Arc::clone(&inner.engine), inner.namespace.clone())
        };
        let options = ForwardOptions {
            namespace,
            from,
            to: nonempty(req.to),
            topic_id: req.topic_id.filter(|v| *v >= 0),
            edit: nonempty(req.edit),
            mode,
            silent: req.silent,
            dry_run: req.dry_run,
            single: req.single,
            desc: req.desc,
            drop_author: req.drop_author,
            drop_captions: req.drop_captions,
        };
        let job_id = format!("fwd-{}", self.job_seq.fetch_add(1, Ordering::Relaxed) + 1);
        let cancel = CancelToken::new();
        let jobs = Arc::clone(&self.forward_jobs);
        let app = self.app.get().cloned();
        let task_job_id = job_id.clone();
        tauri::async_runtime::spawn(async move {
            let payload = match engine.submit_forward(options, cancel).await {
                Ok(summary) => ForwardFinishedPayload {
                    job_id: task_job_id.clone(),
                    ok: true,
                    error: None,
                    forwarded_count: summary.forwarded_count,
                    cloned_count: summary.cloned_count,
                    dry_run_count: summary.dry_run_count,
                    skipped_deleted: summary.skipped_deleted,
                    sent_message_ids: summary.sent_message_ids,
                    dry_run_items: summary
                        .dry_run_items
                        .into_iter()
                        .map(|item| ForwardDryRunItemDto {
                            from_peer_id: item.from_peer_id,
                            to_peer_id: item.to_peer_id,
                            to_peer_label: item.to_peer_label,
                            message_ids: item.message_ids,
                            mode: item.mode.as_str().to_string(),
                        })
                        .collect(),
                },
                Err(EngineError::Canceled) => {
                    ForwardFinishedPayload::error(&task_job_id, "已取消转发".to_string())
                }
                Err(err) => {
                    ForwardFinishedPayload::error(&task_job_id, format!("转发失败：{err}"))
                }
            };
            {
                let mut guard = jobs.lock().unwrap_or_else(|p| p.into_inner());
                if guard.len() > 64 {
                    guard.clear();
                }
                guard.insert(task_job_id.clone(), payload.clone());
            }
            if let Some(app) = app {
                let _ = app.emit("forward://finished", &payload);
            }
        });
        Ok(ActionStartedDto { job_id })
    }

    pub async fn get_forward_job(&self, job_id: String) -> Option<ForwardFinishedPayload> {
        let jobs = self.forward_jobs.lock().unwrap_or_else(|p| p.into_inner());
        jobs.get(&job_id).cloned()
    }

    // ---------- M3: local serve streaming ----------

    pub async fn start_serve(&self, req: ServeRequest) -> Result<ServeInfoDto, String> {
        self.ensure_ready()?;
        if self
            .serve
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_some()
        {
            return Err("已有推流会话在运行，请先停止".to_string());
        }
        let sources: Vec<String> = req
            .sources
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if sources.is_empty() {
            return Err("请填写要推流播放的消息链接或导出 JSON 路径".to_string());
        }
        let (engine, namespace) = {
            let guard = self.inner.lock().await;
            let inner = guard.as_ref().ok_or("引擎未初始化")?;
            (Arc::clone(&inner.engine), inner.namespace.clone())
        };
        let cancel = engine.cancel_token();
        let session = engine
            .prepare_serve_session(&sources, req.takeout, &cancel)
            .await
            .map_err(|e| map_err("解析推流来源失败（需已登录）", e))?;
        let port = req.port.filter(|p| *p > 0).unwrap_or(8080);
        let cfg = ServeConfig {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], port)),
            allow_non_loopback: false,
            namespace: namespace.clone(),
            ..ServeConfig::default()
        };
        let handle = start_serve_session((*engine).clone(), session, cfg)
            .await
            .map_err(|e| map_err("启动本地推流服务失败", e))?;
        let base_url = handle.base_url();
        let items: Vec<ServeItemDto> = handle
            .allowlist()
            .list()
            .iter()
            .map(|entry| ServeItemDto {
                url: format!("{base_url}/{}/{}", entry.dialog_id, entry.message_id),
                dialog_id: entry.dialog_id,
                message_id: entry.message_id,
                file_name: entry.file_name.clone(),
                total_size: entry.total_size,
            })
            .collect();
        let info = ServeInfoDto {
            url: base_url,
            token: handle.token().as_str().to_string(),
            port: handle.local_addr().port(),
            allowlist_count: items.len(),
            namespace: namespace.to_string(),
            items,
        };
        *self.serve.lock().unwrap_or_else(|p| p.into_inner()) = Some(ServeRuntime {
            handle,
            info: info.clone(),
        });
        Ok(info)
    }

    pub async fn stop_serve(&self) -> Result<(), String> {
        let runtime = self.serve.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(runtime) = runtime {
            runtime
                .handle
                .shutdown()
                .await
                .map_err(|e| map_err("停止推流服务失败", e))?;
        }
        Ok(())
    }

    pub fn get_serve_info(&self) -> Option<ServeInfoDto> {
        self.serve
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .map(|runtime| runtime.info.clone())
    }

    async fn stop_serve_internal(&self) {
        let runtime = self.serve.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(runtime) = runtime {
            let _ = runtime.handle.shutdown().await;
        }
    }

    // ---------- v1.1.0: chat backup export ----------

    pub async fn backup_defaults(&self) -> Result<BackupDefaultsDto, String> {
        self.ensure_ready()?;
        let guard = self.inner.lock().await;
        let inner = guard.as_ref().ok_or("引擎未初始化")?;
        let boot = self.build_bootstrap(inner).await;
        Ok(BackupDefaultsDto {
            namespace: boot.namespace,
            default_dir: default_export_dir().display().to_string(),
            version: self.version.clone(),
            signed_in: boot.signed_in,
        })
    }

    pub fn list_backup_jobs(&self) -> Vec<BackupJobRecord> {
        let mut jobs = self
            .backup_jobs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        jobs.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms));
        jobs
    }

    fn persist_backup_jobs(&self) -> Result<(), String> {
        let jobs = self
            .backup_jobs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        save_backup_jobs(&backup_store_path(&self.data_dir), &jobs)
    }

    /// Pauses any running backups before the engine is rebuilt or switched to another
    /// namespace, keeping partial output resumable.
    fn pause_running_backups_for_reconnect(&self) {
        let tokens: Vec<CancelToken> = self
            .backup_active
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .values()
            .cloned()
            .collect();
        for token in &tokens {
            token.cancel();
        }
        let paused: Vec<BackupJobRecord> = {
            let mut jobs = self
                .backup_jobs
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let mut changed = Vec::new();
            for job in jobs.iter_mut() {
                if job.state == "running" {
                    job.state = "paused".to_string();
                    job.current = None;
                    job.updated_at_ms = now_ms_secs();
                    changed.push(job.clone());
                }
            }
            changed
        };
        if !paused.is_empty() {
            let _ = self.persist_backup_jobs();
            if let Some(app) = self.app.get() {
                for job in &paused {
                    let _ = app.emit("backup://finished", job);
                }
            }
        }
    }

    pub async fn start_backup_export(&self, req: BackupRequest) -> Result<BackupJobRecord, String> {
        self.ensure_ready()?;
        if !req.export_html && !req.export_json {
            return Err("至少选择一种导出格式（HTML 或 JSON）".to_string());
        }
        let start = parse_backup_time(req.start, "开始时间")?;
        let end = parse_backup_time(req.end, "结束时间")?;
        if let (Some(s), Some(e)) = (start, end)
            && s > e
        {
            return Err("开始时间不能晚于结束时间".to_string());
        }
        let peer: PeerRefData = req.peer.clone().into();
        let (engine, namespace) = {
            let guard = self.inner.lock().await;
            let inner = guard.as_ref().ok_or("引擎未初始化")?;
            (Arc::clone(&inner.engine), inner.namespace.clone())
        };
        let title = req
            .chat_title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("会话 {}", peer.id));
        let chat_type = req
            .chat_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| peer.kind.as_str().to_string());
        let chat_username = req
            .chat_username
            .map(|s| s.trim().trim_start_matches('@').to_string())
            .filter(|s| !s.is_empty());
        let base_dir = req
            .output_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(default_export_dir);
        fs_create_dir_all(&base_dir).map_err(|e| map_err("创建导出根目录失败", e))?;
        let safe_title = sanitize_backup_title(&title);
        let stamp = backup_dir_timestamp(now_unix_secs());
        let mut candidate = base_dir.join(format!("{safe_title}_{stamp}"));
        let mut suffix = 2u32;
        while candidate.exists() {
            candidate = base_dir.join(format!("{safe_title}_{stamp}_{suffix}"));
            suffix += 1;
        }
        let output_dir = candidate.display().to_string();

        let seq = self.job_seq.fetch_add(1, Ordering::Relaxed) + 1;
        let job_id = format!("bk-{}-{seq}", now_ms_secs());
        let now = now_ms_secs();
        let record = BackupJobRecord {
            id: job_id.clone(),
            namespace: namespace.to_string(),
            peer: req.peer.clone(),
            chat_title: title,
            chat_username,
            chat_type,
            start,
            end,
            export_html: req.export_html,
            export_json: req.export_json,
            download_media: req.download_media,
            output_dir,
            state: "running".to_string(),
            phase: "scanning".to_string(),
            messages: 0,
            media_total: 0,
            media_done: 0,
            media_failed: 0,
            media_skipped: 0,
            current: None,
            error: None,
            html_entry: None,
            json_path: None,
            failed_media: Vec::new(),
            created_at_ms: now,
            updated_at_ms: now,
        };
        {
            let mut jobs = self
                .backup_jobs
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            jobs.insert(0, record.clone());
            if jobs.len() > 60 {
                let keep = jobs.len() - 60;
                let removable: Vec<String> = jobs
                    .iter()
                    .skip(60)
                    .filter(|job| job.state != "running")
                    .map(|job| job.id.clone())
                    .collect();
                for id in removable.into_iter().take(keep) {
                    jobs.retain(|job| job.id != id);
                }
            }
        }
        self.persist_backup_jobs()?;
        let opts = backup_options_from_record(&record, self.current_backup_workers())?;
        let cancel = CancelToken::new();
        self.spawn_backup_job(record.clone(), engine, opts, cancel);
        Ok(record)
    }

    fn spawn_backup_job(
        &self,
        record: BackupJobRecord,
        engine: Arc<EngineHandle>,
        opts: ChatBackupOptions,
        cancel: CancelToken,
    ) {
        let job_id = record.id.clone();
        self.backup_active
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(job_id.clone(), cancel.clone());
        let jobs = Arc::clone(&self.backup_jobs);
        let active = Arc::clone(&self.backup_active);
        let app = self.app.get().cloned();
        let store_path = backup_store_path(&self.data_dir);
        let cb_jobs = Arc::clone(&jobs);
        let cb_app = app.clone();
        let cb_job_id = job_id.clone();
        tauri::async_runtime::spawn(async move {
            let progress = move |prog: ChatBackupProgress| {
                let updated = {
                    let mut guard = cb_jobs.lock().unwrap_or_else(|p| p.into_inner());
                    guard.iter_mut().find(|job| job.id == cb_job_id).map(|job| {
                        job.phase = prog.phase.clone();
                        job.messages = prog.messages;
                        job.media_total = prog.media_total;
                        job.media_done = prog.media_done;
                        job.media_failed = prog.media_failed;
                        job.media_skipped = prog.media_skipped;
                        job.current = prog.current.clone();
                        job.updated_at_ms = now_ms_secs();
                        job.clone()
                    })
                };
                if let (Some(job), Some(app)) = (updated, cb_app.as_ref()) {
                    let _ = app.emit("backup://progress", &job);
                }
            };
            let result: Result<ChatBackupSummary, EngineError> =
                run_chat_backup(&engine, opts, &cancel, &progress).await;
            active
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&job_id);
            let finished = {
                let mut guard = jobs.lock().unwrap_or_else(|p| p.into_inner());
                guard.iter_mut().find(|job| job.id == job_id).map(|job| {
                    match &result {
                        Ok(summary) => {
                            job.state = "completed".to_string();
                            job.phase = "completed".to_string();
                            job.messages = summary.messages;
                            job.media_total = summary.media_total;
                            job.media_done = summary.media_done;
                            job.media_failed = summary.media_failed;
                            job.media_skipped = summary.media_skipped;
                            job.current = None;
                            job.error = None;
                            job.html_entry = summary
                                .html_entry
                                .as_ref()
                                .map(|path| path.display().to_string());
                            job.json_path = summary
                                .json_path
                                .as_ref()
                                .map(|path| path.display().to_string());
                            job.failed_media = summary.failed_media.clone();
                        }
                        Err(err) if err.is_canceled() => {
                            job.state = "paused".to_string();
                            job.current = None;
                            job.error = None;
                        }
                        Err(err) => {
                            if job.state == "paused" {
                                // A reconnect/namespace switch paused the job right before
                                // the old engine shut down; keep it resumable.
                                job.current = None;
                            } else {
                                job.state = "failed".to_string();
                                job.current = None;
                                job.error = Some(format!("备份导出失败：{err}"));
                            }
                        }
                    }
                    job.updated_at_ms = now_ms_secs();
                    job.clone()
                })
            };
            if let Some(job) = &finished {
                let snapshot = jobs.lock().unwrap_or_else(|p| p.into_inner()).clone();
                let _ = save_backup_jobs(&store_path, &snapshot);
                if let Some(app) = app.as_ref() {
                    let _ = app.emit("backup://finished", job);
                }
            }
        });
    }

    pub fn pause_backup_job(&self, job_id: String) -> Result<BackupJobRecord, String> {
        let updated = {
            let mut jobs = self
                .backup_jobs
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let job = jobs
                .iter_mut()
                .find(|job| job.id == job_id)
                .ok_or("备份任务不存在")?;
            if job.state != "running" {
                return Err("该备份任务当前不在运行中".to_string());
            }
            job.state = "paused".to_string();
            job.current = None;
            job.updated_at_ms = now_ms_secs();
            job.clone()
        };
        let token = self
            .backup_active
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&job_id)
            .cloned();
        if let Some(token) = token {
            token.cancel();
        }
        self.persist_backup_jobs()?;
        if let Some(app) = self.app.get() {
            let _ = app.emit("backup://finished", &updated);
        }
        Ok(updated)
    }

    pub async fn resume_backup_job(&self, job_id: String) -> Result<BackupJobRecord, String> {
        self.ensure_ready()?;
        let record = self
            .backup_jobs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .find(|job| job.id == job_id)
            .cloned()
            .ok_or("备份任务不存在")?;
        if !matches!(record.state.as_str(), "paused" | "failed") {
            return Err("只有已暂停或失败的备份任务可以继续".to_string());
        }
        let (engine, namespace) = {
            let guard = self.inner.lock().await;
            let inner = guard.as_ref().ok_or("引擎未初始化")?;
            (Arc::clone(&inner.engine), inner.namespace.to_string())
        };
        if record.namespace != namespace {
            return Err(format!(
                "该备份属于命名空间 {}，请先在「账号」页切换到该账号再继续导出",
                record.namespace
            ));
        }
        let opts = backup_options_from_record(&record, self.current_backup_workers())?;
        let updated = {
            let mut jobs = self
                .backup_jobs
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let job = jobs
                .iter_mut()
                .find(|job| job.id == job_id)
                .ok_or("备份任务不存在")?;
            job.state = "running".to_string();
            job.error = None;
            job.current = None;
            job.updated_at_ms = now_ms_secs();
            job.clone()
        };
        self.persist_backup_jobs()?;
        let cancel = CancelToken::new();
        self.spawn_backup_job(updated.clone(), engine, opts, cancel);
        Ok(updated)
    }

    pub fn remove_backup_job(&self, job_id: String) -> Result<(), String> {
        if let Some(token) = self
            .backup_active
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&job_id)
            .cloned()
        {
            token.cancel();
        }
        {
            let mut jobs = self
                .backup_jobs
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let before = jobs.len();
            jobs.retain(|job| job.id != job_id);
            if jobs.len() == before {
                return Err("备份任务不存在".to_string());
            }
        }
        self.persist_backup_jobs()
    }

    pub fn open_backup_dir(&self, job_id: String) -> Result<(), String> {
        let dir = self
            .backup_jobs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .find(|job| job.id == job_id)
            .map(|job| PathBuf::from(&job.output_dir))
            .ok_or("备份任务不存在")?;
        if !dir.is_dir() {
            return Err("导出目录已不存在".to_string());
        }
        open_directory_in_file_manager(&dir)
    }
}

fn nonempty(value: Option<String>) -> Option<String> {
    let value = value?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn thumbnail_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Detects bare channel/group profile links (`https://t.me/<name>` without a message ID),
/// which cannot be downloaded directly. Returns a localized hint for the user.
fn bare_channel_link_hint(source: &str) -> Option<String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return None;
    }
    let no_scheme = trimmed
        .split_once("://")
        .map_or(trimmed, |(_, rest)| rest);
    let host_end = no_scheme.find(['/', '?', '#']).unwrap_or(no_scheme.len());
    let host = no_scheme[..host_end].to_ascii_lowercase();
    if !matches!(
        host.as_str(),
        "t.me" | "www.t.me" | "telegram.me" | "www.telegram.me" | "telegram.dog"
    ) {
        return None;
    }
    let after_host = &no_scheme[host_end..];
    let path = after_host.split(['?', '#']).next().unwrap_or("");
    let segs: Vec<&str> = path.split('/').filter(|seg| !seg.is_empty()).collect();
    match segs.as_slice() {
        [] => Some(format!(
            "「{trimmed}」没有指定会话。请使用具体消息链接 https://t.me/<用户名>/<消息ID>，或到「会话」页浏览并下载。"
        )),
        [first] if first.starts_with('+') || *first == "joinchat" => Some(format!(
            "「{trimmed}」是群组/频道邀请链接，不能直接下载。请先在 Telegram 中加入该会话，再到「会话」页浏览并下载媒体。"
        )),
        [first] if *first == "c" || *first == "s" => Some(format!(
            "「{trimmed}」缺少消息 ID。请改用 https://t.me/{first}/<会话ID>/<消息ID>，或到「会话」页浏览下载。"
        )),
        [first] => {
            let user = first.trim_start_matches('@');
            Some(format!(
                "「{trimmed}」是频道/群组主页链接，还缺少消息 ID。请改用 https://t.me/{user}/<消息ID>，或到「会话」页搜索 @{user} 选中该会话后直接下载媒体。"
            ))
        }
        [first, second] if *first == "c" || *first == "joinchat" => Some(format!(
            "「{trimmed}」缺少消息 ID。请补全为 https://t.me/{first}/{second}/<消息ID>，或到「会话」页浏览下载。"
        )),
        [first, second] if *first == "s" => {
            let user = second.trim_start_matches('@');
            Some(format!(
                "「{trimmed}」是频道预览链接，还缺少消息 ID。请改用 https://t.me/{user}/<消息ID>，或到「会话」页搜索 @{user} 选中该会话后直接下载媒体。"
            ))
        }
        _ => None,
    }
}

fn reject_bare_channel_links(sources: &[String]) -> Result<(), String> {
    for source in sources {
        if let Some(hint) = bare_channel_link_hint(source) {
            return Err(hint);
        }
    }
    Ok(())
}

fn media_cache_key(peer: &PeerRefData, message_id: i32) -> String {
    format!("{:?}:{}:{}", peer.kind, peer.id, message_id)
}

fn media_kind(media: &tdl_protocol::MediaSummary) -> &'static str {
    if matches!(media.location, tdl_protocol::FileLocation::Photo { .. }) {
        return "photo";
    }
    let mime = media
        .mime_type
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    if mime.starts_with("video/") {
        "video"
    } else if mime.starts_with("audio/") {
        "audio"
    } else if mime.starts_with("image/") {
        "image"
    } else {
        "file"
    }
}

fn media_item_dto(msg: &MessageSummary, media: &tdl_protocol::MediaSummary) -> MediaItemDto {
    let file_name = media
        .file_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| fallback_media_name(media, ".unknown"));
    let caption: String = msg.text.chars().take(200).collect();
    MediaItemDto {
        message_id: msg.id,
        date: msg.date,
        grouped_id: msg.grouped_id,
        kind: media_kind(media).to_string(),
        file_name,
        mime_type: media.mime_type.clone(),
        size: media.size,
        caption,
        has_thumbnail: media.thumbnail.is_some(),
    }
}

/// Longest chat-title prefix used in a backup folder name. Kept short so the
/// `_YYYYMMDD-HHMMSS` suffix and any nested export files stay well clear of
/// Windows path limits.
const BACKUP_TITLE_MAX_CHARS: usize = 80;

/// Sanitizes a chat title for `<title>_<timestamp>` backup directories: Windows
/// forbidden characters and control characters become spaces, whitespace runs
/// collapse to one space, leading/trailing spaces and dots are trimmed, and the
/// title is capped at [`BACKUP_TITLE_MAX_CHARS`] characters.
fn sanitize_backup_title(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    let mut last_space = false;
    for ch in raw.chars() {
        let invalid = matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            || ch.is_control();
        let out = if invalid || ch.is_whitespace() { ' ' } else { ch };
        if out == ' ' {
            if !last_space && !cleaned.is_empty() {
                cleaned.push(' ');
                last_space = true;
            }
        } else {
            cleaned.push(out);
            last_space = false;
        }
    }
    let trimmed = cleaned.trim_matches(|c: char| c == ' ' || c == '.');
    let limited: String = trimmed.chars().take(BACKUP_TITLE_MAX_CHARS).collect();
    let final_name = limited.trim_matches(|c: char| c == ' ' || c == '.');
    if final_name.is_empty() {
        "未命名会话".to_string()
    } else {
        final_name.to_string()
    }
}

fn sanitize_component(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c == '/' || c == '\\' || c == '\0' || (c as u32) < 0x20 {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    let limited: String = trimmed.chars().take(180).collect();
    let final_name = limited.trim().trim_matches('.').trim();
    if final_name.is_empty() {
        "download.bin".to_string()
    } else {
        final_name.to_string()
    }
}

fn fs_create_dir_all(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)
}

fn open_directory_in_file_manager(dir: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut cmd = std::process::Command::new("explorer.exe");
        cmd.arg(dir);
        cmd
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut cmd = std::process::Command::new("open");
        cmd.arg(dir);
        cmd
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut cmd = std::process::Command::new("xdg-open");
        cmd.arg(dir);
        cmd
    };
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| map_err("无法打开导出目录", e))
}

/// Default root for chat backups: `TDLN_EXPORT_DIR` if set, otherwise
/// `Downloads\TDL Next Export` under the user profile.
fn default_export_dir() -> PathBuf {
    if let Ok(value) = std::env::var("TDLN_EXPORT_DIR") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
    match home {
        Some(home) => {
            let downloads = home.join("Downloads");
            let base = if downloads.is_dir() { downloads } else { home };
            base.join("TDL Next Export")
        }
        None => PathBuf::from("exports"),
    }
}

/// Default folder proposed by the GUI: `TDLN_DOWNLOAD_DIR` if set, otherwise
/// `Downloads\TDL Next` under the user profile.
fn default_download_dir() -> PathBuf {
    if let Ok(value) = std::env::var("TDLN_DOWNLOAD_DIR") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
    match home {
        Some(home) => {
            let downloads = home.join("Downloads");
            let base = if downloads.is_dir() { downloads } else { home };
            base.join("TDL Next")
        }
        None => PathBuf::from("downloads"),
    }
}

fn normalize_exts(input: &[String]) -> Vec<String> {
    input
        .iter()
        .flat_map(|raw| raw.split(|c: char| c == ',' || c.is_whitespace()))
        .map(|token| {
            token
                .trim()
                .trim_start_matches('.')
                .to_ascii_lowercase()
        })
        .filter(|token| !token.is_empty())
        .collect()
}

fn normalize_mimes(input: &[String]) -> Vec<String> {
    input
        .iter()
        .flat_map(|raw| raw.split(|c: char| c == ',' || c.is_whitespace()))
        .map(|token| token.trim().to_ascii_lowercase())
        .filter(|token| !token.is_empty())
        .collect()
}

fn build_download_options(namespace: &Namespace, req: DownloadRequest) -> Result<DownloadOptions, String> {
    let sources: Vec<String> = req
        .sources
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if sources.is_empty() {
        return Err("请至少填写一个 Telegram 消息链接或导出 JSON 文件路径".to_string());
    }
    let dir = req
        .dir
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_download_dir);
    let template = req.template.unwrap_or_default();
    let min_size = req.min_size.filter(|v| *v > 0);
    let max_size = req.max_size.filter(|v| *v > 0);
    if let (Some(min), Some(max)) = (min_size, max_size)
        && min > max
    {
        return Err("最小大小不能大于最大大小".to_string());
    }
    let include_exts = normalize_exts(&req.include_exts);
    let exclude_exts = normalize_exts(&req.exclude_exts);
    if !include_exts.is_empty() && !exclude_exts.is_empty() {
        return Err("“只下载这些扩展名”和“排除这些扩展名”不能同时使用".to_string());
    }
    Ok(DownloadOptions {
        namespace: namespace.clone(),
        dir,
        template,
        sources,
        include_exts,
        exclude_exts,
        mime_filters: normalize_mimes(&req.mime_filters),
        min_size,
        max_size,
        rewrite_ext: req.rewrite_ext,
        skip_same: req.skip_same,
        desc: req.desc,
        takeout: req.takeout,
        group: req.group,
        continue_resume: !req.restart,
        restart: req.restart,
        overwrite: req.overwrite,
    })
}

#[cfg(test)]
mod backup_title_tests {
    use super::{BACKUP_TITLE_MAX_CHARS, sanitize_backup_title};

    #[test]
    fn replaces_windows_forbidden_chars_with_spaces() {
        assert_eq!(
            sanitize_backup_title("A/B:C*D?\"E<F>G|H\\I"),
            "A B C D E F G H I"
        );
        assert_eq!(
            sanitize_backup_title("频道|名称: 第 2 期\t?*"),
            "频道 名称 第 2 期"
        );
    }

    #[test]
    fn collapses_spaces_and_trims_edges() {
        assert_eq!(sanitize_backup_title("  多个   空格  "), "多个 空格");
        assert_eq!(sanitize_backup_title("..隐藏.目录...  "), "隐藏.目录");
        assert_eq!(sanitize_backup_title("  名字 / 带斜杠  "), "名字 带斜杠");
    }

    #[test]
    fn falls_back_when_nothing_remains() {
        assert_eq!(sanitize_backup_title(""), "未命名会话");
        assert_eq!(sanitize_backup_title(" /\\:*?\"<>|  "), "未命名会话");
        assert_eq!(sanitize_backup_title("...  ..."), "未命名会话");
    }

    #[test]
    fn caps_length_for_safe_directories() {
        let long = format!("{}  /  {}", "a".repeat(90), "b".repeat(90));
        let sanitized = sanitize_backup_title(&long);
        assert_eq!(sanitized.chars().count(), BACKUP_TITLE_MAX_CHARS);
        assert!(!sanitized.ends_with(' ') && !sanitized.ends_with('.'));
        let edge = format!("{}  /  tail", "x".repeat(BACKUP_TITLE_MAX_CHARS - 1));
        let sanitized = sanitize_backup_title(&edge);
        assert_eq!(sanitized.chars().count(), BACKUP_TITLE_MAX_CHARS - 1);
        assert_eq!(sanitized, "x".repeat(BACKUP_TITLE_MAX_CHARS - 1));
    }
}


#[cfg(test)]
mod tuning_tests {
    use super::{
        GuiTuning, auto_pool_size, effective_backup_workers, effective_pool_size, tuning_from_gui,
        tuning_in_range,
    };

    #[test]
    fn auto_pool_formula_matches_documented_presets() {
        assert_eq!(auto_pool_size(4, 8, 4), 16);
        assert_eq!(auto_pool_size(10, 16, 10), 40);
        assert_eq!(auto_pool_size(15, 16, 15), 60);
        assert_eq!(auto_pool_size(20, 16, 20), 64);
        assert_eq!(auto_pool_size(1, 1, 1), 16);
    }

    #[test]
    fn tuning_defaults_to_high_preset_and_follows_backup_workers() {
        let values = tuning_from_gui(None);
        assert_eq!(values.threads, 16);
        assert_eq!(values.limit, 10);
        assert!(!values.adaptive);
        assert!(values.pool_auto);
        assert!(!values.obey_app_config_queue);
        assert_eq!(effective_backup_workers(&values), 10);
        assert_eq!(effective_pool_size(&values), 40);
        assert!(tuning_in_range(&values).is_ok());

        let explicit = tuning_from_gui(Some(&GuiTuning {
            threads: Some(8),
            limit: Some(6),
            backup_workers: Some(12),
            pool_auto: Some(false),
            pool_size: Some(24),
            ..GuiTuning::default()
        }));
        assert_eq!(explicit.backup_workers, Some(12));
        assert_eq!(effective_backup_workers(&explicit), 12);
        assert_eq!(effective_pool_size(&explicit), 24);
    }

    #[test]
    fn tuning_rejects_out_of_range_values() {
        let mut values = tuning_from_gui(None);
        values.threads = 0;
        assert!(tuning_in_range(&values).is_err());
        let mut values = tuning_from_gui(None);
        values.limit = 65;
        assert!(tuning_in_range(&values).is_err());
        let mut values = tuning_from_gui(None);
        values.backup_workers = Some(0);
        assert!(tuning_in_range(&values).is_err());
    }
}
