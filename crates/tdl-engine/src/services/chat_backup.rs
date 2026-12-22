//! Single-chat full backup export: rich message scan, optional resumable media
//! download, JSON/HTML rendering and crash-safe resume state.
//!
//! This is intentionally separate from [`crate::services::chat::export`] (the slim
//! `chat export` JSON that feeds `dl -f`) and from the account/namespace snapshot
//! service in `services::backup`.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tdl_core::MediaDescriptor;
use tdl_protocol::{BackupMessage, BackupSender, HistoryQuery, MediaSummary, PeerRefData};

use crate::engine::EngineHandle;
use crate::error::EngineError;
use crate::scheduler::KernelDownloadRequest;
use crate::services::mime::fallback_media_name;
use crate::services::retry_rpc;
use crate::CancelToken;

mod render;

const STATE_SCHEMA: &str = "tdl-next.chat-backup-state";
const STATE_VERSION: u32 = 1;
const WORK_DIR_NAME: &str = ".tdln-export";

const PHASE_SCANNING: &str = "scanning";
const PHASE_MEDIA: &str = "media";
const PHASE_RENDERING: &str = "rendering";
const PHASE_COMPLETED: &str = "completed";

/// Headless options for [`run_chat_backup`].
#[derive(Debug, Clone)]
pub struct ChatBackupOptions {
    pub peer: PeerRefData,
    pub chat_title: String,
    pub chat_username: Option<String>,
    /// Compact peer type for the export header (`user`, `chat`, `channel`).
    pub chat_type: String,
    /// Inclusive Unix-second range; `None` means unbounded on that side.
    pub start: Option<i32>,
    pub end: Option<i32>,
    pub output_dir: PathBuf,
    pub export_html: bool,
    pub export_json: bool,
    pub download_media: bool,
    /// Optional per-file size cap in bytes (hook for future UI controls; `None` = no cap).
    pub max_media_bytes: Option<u64>,
    /// App version shown in generated HTML/manifest (falls back to engine version).
    pub app_version: Option<String>,
}

/// Progress snapshot pushed on every scan page / media file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatBackupProgress {
    pub phase: String,
    pub messages: usize,
    pub media_total: usize,
    pub media_done: usize,
    pub media_failed: usize,
    #[serde(default)]
    pub media_skipped: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
}

/// Result of a finished export.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatBackupSummary {
    pub output_dir: PathBuf,
    pub html_entry: Option<PathBuf>,
    pub json_path: Option<PathBuf>,
    pub messages: usize,
    pub media_total: usize,
    pub media_done: usize,
    pub media_failed: usize,
    #[serde(default)]
    pub media_skipped: usize,
    pub failed_media: Vec<String>,
    pub resumed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ExportState {
    schema: String,
    version: u32,
    namespace: String,
    peer: PeerRefData,
    chat_title: String,
    chat_username: Option<String>,
    chat_type: String,
    start: Option<i32>,
    end: Option<i32>,
    export_html: bool,
    export_json: bool,
    download_media: bool,
    phase: String,
    scan_done: bool,
    cursor_offset_id: i32,
    cursor_offset_date: i32,
    messages: usize,
    media_total: usize,
    senders: BTreeMap<String, BackupSender>,
    created_at_ms: i64,
    updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MediaIndexEntry {
    message_id: i32,
    kind: String,
    file_name: String,
    relative_path: String,
    media: MediaSummary,
}

/// Per-file outcome appended to `media_status.jsonl` (last line per message wins).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct MediaStatus {
    pub(super) message_id: i32,
    pub(super) status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) error: Option<String>,
}

fn state_path(work: &Path) -> PathBuf {
    work.join("state.json")
}
fn messages_path(work: &Path) -> PathBuf {
    work.join("messages.jsonl")
}
fn media_index_path(work: &Path) -> PathBuf {
    work.join("media_index.jsonl")
}
fn media_status_path(work: &Path) -> PathBuf {
    work.join("media_status.jsonl")
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn save_state(work: &Path, state: &ExportState) -> Result<(), EngineError> {
    let path = state_path(work);
    let tmp = work.join("state.json.tmp");
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|e| EngineError::Io(format!("序列化导出状态失败: {e}")))?;
    fs::write(&tmp, bytes)
        .map_err(|e| EngineError::Io(format!("写入 {} 失败: {e}", tmp.display())))?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path)
        .map_err(|e| EngineError::Io(format!("保存 {} 失败: {e}", path.display())))?;
    Ok(())
}

fn read_jsonl<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Vec<T>, EngineError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content = fs::read_to_string(path)
        .map_err(|e| EngineError::Io(format!("读取 {} 失败: {e}", path.display())))?;
    let lines: Vec<&str> = content.split('\n').collect();
    let mut out = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        match serde_json::from_str::<T>(line) {
            Ok(value) => out.push(value),
            // A crash can leave a partial trailing line; everything before it is intact.
            Err(_) if index + 1 == lines.len() => break,
            Err(e) => {
                return Err(EngineError::Io(format!(
                    "解析 {} 第 {} 行失败: {e}",
                    path.display(),
                    index + 1
                )));
            }
        }
    }
    Ok(out)
}

fn append_block(path: &Path, block: &str) -> Result<(), EngineError> {
    if block.is_empty() {
        return Ok(());
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| EngineError::Io(format!("打开 {} 失败: {e}", path.display())))?;
    file.write_all(block.as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|e| EngineError::Io(format!("写入 {} 失败: {e}", path.display())))
}

fn load_media_statuses(work: &Path) -> Result<BTreeMap<i32, MediaStatus>, EngineError> {
    let mut map = BTreeMap::new();
    for status in read_jsonl::<MediaStatus>(&media_status_path(work))? {
        map.insert(status.message_id, status);
    }
    Ok(map)
}

fn append_media_status(
    work: &Path,
    statuses: &mut BTreeMap<i32, MediaStatus>,
    status: MediaStatus,
) -> Result<(), EngineError> {
    let mut line = serde_json::to_string(&status)
        .map_err(|e| EngineError::Io(format!("序列化媒体状态失败: {e}")))?;
    line.push('\n');
    append_block(&media_status_path(work), &line)?;
    statuses.insert(status.message_id, status);
    Ok(())
}

fn sanitize_file_name(raw: &str) -> String {
    let replaced: String = raw
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = replaced.trim().trim_end_matches(['.', ' ']).to_string();
    let name = if trimmed.is_empty() {
        "file".to_string()
    } else {
        trimmed
    };
    if name.chars().count() <= 120 {
        return name;
    }
    // Keep a short tail/extension when truncating long names.
    let ext = Path::new(&name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .filter(|e| e.len() <= 16)
        .unwrap_or_default();
    let base_len = 120usize.saturating_sub(ext.chars().count());
    let stem: String = name.chars().take(base_len).collect();
    format!("{}{}", stem.trim_end(), ext)
}

fn build_media_entry(
    message_id: i32,
    kind: &str,
    summary: &MediaSummary,
) -> Result<MediaIndexEntry, EngineError> {
    let raw_name = summary
        .file_name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| fallback_media_name(summary, ".bin"));
    let safe = sanitize_file_name(&raw_name);
    let bucket = match kind {
        "photo" => "photos",
        "video" | "round_video" | "gif" => "videos",
        "voice" | "audio" => "audio",
        "sticker" => "stickers",
        _ => "files",
    };
    let relative_path = format!("media/{bucket}/{message_id:08}_{safe}");
    Ok(MediaIndexEntry {
        message_id,
        kind: kind.to_string(),
        file_name: safe,
        relative_path,
        media: summary.clone(),
    })
}

fn file_matches(dest: &Path, expected: Option<u64>) -> bool {
    match (fs::metadata(dest), expected) {
        (Ok(meta), Some(size)) => meta.is_file() && meta.len() == size,
        (Ok(meta), None) => meta.is_file() && meta.len() > 0,
        _ => false,
    }
}

fn summaries_counts(
    entries: &BTreeMap<i32, &MediaIndexEntry>,
    statuses: &BTreeMap<i32, MediaStatus>,
    output_dir: &Path,
) -> (usize, usize, usize, Vec<String>) {
    let mut done = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;
    let mut failures = Vec::new();
    for (id, entry) in entries {
        match statuses.get(id) {
            Some(status) if status.status == "done" => {
                if file_matches(&output_dir.join(&entry.relative_path), entry.media.size) {
                    done += 1;
                } else {
                    failed += 1;
                    failures.push(format!("{}：输出文件缺失或大小不符", entry.file_name));
                }
            }
            Some(status) if status.status == "skipped" => {
                skipped += 1;
            }
            Some(status) if status.status == "failed" => {
                failed += 1;
                failures.push(format!(
                    "{}：{}",
                    entry.file_name,
                    status.error.as_deref().unwrap_or("下载失败")
                ));
            }
            _ => {}
        }
    }
    (done, failed, skipped, failures)
}

fn summary_from_files(
    opts: &ChatBackupOptions,
    state: &ExportState,
    statuses: &BTreeMap<i32, MediaStatus>,
    resumed: bool,
) -> Result<ChatBackupSummary, EngineError> {
    let entries: Vec<MediaIndexEntry> = read_jsonl(&media_index_path(&opts.output_dir.join(WORK_DIR_NAME)))?;
    let unique: BTreeMap<i32, &MediaIndexEntry> = entries.iter().map(|e| (e.message_id, e)).collect();
    let (media_done, media_failed, media_skipped, failed_media) =
        summaries_counts(&unique, statuses, &opts.output_dir);
    let messages: Vec<BackupMessage> = read_jsonl(&messages_path(&opts.output_dir.join(WORK_DIR_NAME)))?;
    let unique_messages: BTreeMap<i32, &BackupMessage> = messages.iter().map(|m| (m.id, m)).collect();
    Ok(ChatBackupSummary {
        output_dir: opts.output_dir.clone(),
        html_entry: opts.export_html.then(|| opts.output_dir.join("index.html")),
        json_path: opts.export_json.then(|| opts.output_dir.join("data").join("export.json")),
        messages: unique_messages.len().max(state.messages),
        media_total: unique.len(),
        media_done,
        media_failed,
        media_skipped,
        failed_media,
        resumed,
    })
}

/// Runs (or resumes) a single-chat backup into `opts.output_dir`.
///
/// The export is resumable:
/// - scan cursor + sender directory are checkpointed in `.tdln-export/state.json`
///   after every history page, while messages/media descriptors append to JSONL logs;
/// - media files reuse the engine's chunked `.part` downloads (`run_download`), and
///   completed/failed/skipped files are logged in `media_status.jsonl`;
/// - HTML/JSON rendering runs at the end from the logs, so a crash before rendering
///   or during rendering can be resumed without re-fetching finished work.
///
/// Cancellation returns [`EngineError::Canceled`] and leaves state on disk for a
/// later call with the same `opts.output_dir`.
pub async fn run_chat_backup(
    engine: &EngineHandle,
    opts: ChatBackupOptions,
    cancel: &CancelToken,
    progress: &(dyn Fn(ChatBackupProgress) + Send + Sync),
) -> Result<ChatBackupSummary, EngineError> {
    if opts.output_dir.as_os_str().is_empty() {
        return Err(EngineError::InvalidInput("导出目录不能为空".to_string()));
    }
    if !opts.export_html && !opts.export_json {
        return Err(EngineError::InvalidInput(
            "至少选择一种导出格式（HTML 或 JSON）".to_string(),
        ));
    }
    if let (Some(start), Some(end)) = (opts.start, opts.end)
        && start > end
    {
        return Err(EngineError::InvalidInput(
            "开始时间不能晚于结束时间".to_string(),
        ));
    }

    fs::create_dir_all(&opts.output_dir)
        .map_err(|e| EngineError::Io(format!("创建导出目录失败: {e}")))?;
    let work_dir = opts.output_dir.join(WORK_DIR_NAME);
    fs::create_dir_all(&work_dir)
        .map_err(|e| EngineError::Io(format!("创建导出工作目录失败: {e}")))?;

    let namespace = engine.config().app.namespace.to_string();
    let state_file = state_path(&work_dir);
    let resumed = state_file.exists();
    let mut state = if state_file.exists() {
        let raw = fs::read(&state_file)
            .map_err(|e| EngineError::Io(format!("读取导出状态失败: {e}")))?;
        let state: ExportState = serde_json::from_slice(&raw)
            .map_err(|e| EngineError::InvalidInput(format!("导出状态文件损坏，无法续传: {e}")))?;
        if state.schema != STATE_SCHEMA || state.version != STATE_VERSION {
            return Err(EngineError::InvalidInput(
                "导出状态版本不兼容，请更换输出目录重新导出".to_string(),
            ));
        }
        if state.namespace != namespace
            || state.peer != opts.peer
            || state.start != opts.start
            || state.end != opts.end
            || state.export_html != opts.export_html
            || state.export_json != opts.export_json
            || state.download_media != opts.download_media
        {
            return Err(EngineError::InvalidInput(
                "输出目录里已有不同账号、会话或选项的导出任务；请更换输出目录，或删除其中的 .tdln-export 后重试"
                    .to_string(),
            ));
        }
        state
    } else {
        ExportState {
            schema: STATE_SCHEMA.to_string(),
            version: STATE_VERSION,
            namespace,
            peer: opts.peer.clone(),
            chat_title: opts.chat_title.clone(),
            chat_username: opts.chat_username.clone(),
            chat_type: opts.chat_type.clone(),
            start: opts.start,
            end: opts.end,
            export_html: opts.export_html,
            export_json: opts.export_json,
            download_media: opts.download_media,
            phase: PHASE_SCANNING.to_string(),
            scan_done: false,
            cursor_offset_id: 0,
            cursor_offset_date: opts.end.map(|e| e.saturating_add(1)).unwrap_or(0),
            messages: 0,
            media_total: 0,
            senders: BTreeMap::new(),
            created_at_ms: now_ms(),
            updated_at_ms: now_ms(),
        }
    };

    if state.phase == PHASE_COMPLETED {
        let statuses = load_media_statuses(&work_dir)?;
        return summary_from_files(&opts, &state, &statuses, true);
    }

    let existing_messages: Vec<BackupMessage> = read_jsonl(&messages_path(&work_dir))?;
    let mut seen_messages: HashSet<i32> = existing_messages.iter().map(|m| m.id).collect();
    drop(existing_messages);
    let existing_media: Vec<MediaIndexEntry> = read_jsonl(&media_index_path(&work_dir))?;
    let mut seen_media: HashSet<i32> = existing_media.iter().map(|m| m.message_id).collect();
    drop(existing_media);
    state.messages = seen_messages.len();
    state.media_total = seen_media.len();
    let mut statuses = load_media_statuses(&work_dir)?;

    // ---------------- Phase 1: scan history pages ----------------
    if !state.scan_done {
        state.phase = PHASE_SCANNING.to_string();
        let mut query = HistoryQuery {
            offset_id: state.cursor_offset_id,
            offset_date: state.cursor_offset_date,
            add_offset: 0,
            limit: 100,
            min_id: 0,
            takeout_id: None,
        };
        loop {
            if cancel.is_cancelled() {
                state.updated_at_ms = now_ms();
                save_state(&work_dir, &state)?;
                return Err(EngineError::Canceled);
            }
            let page = retry_rpc(engine, None, cancel, || {
                engine.backend().get_backup_page(&opts.peer, query)
            })
            .await?;

            let mut message_lines = String::new();
            let mut media_lines = String::new();
            let mut reached_start = false;

            for message in page.messages {
                if opts.start.is_some_and(|start| message.date < start) {
                    reached_start = true;
                    break;
                }
                if opts.end.is_some_and(|end| message.date > end) {
                    continue;
                }
                if !seen_messages.insert(message.id) {
                    continue;
                }
                if let Some(download) = message.download.clone()
                    && seen_media.insert(message.id)
                {
                    let kind = message
                        .media
                        .as_ref()
                        .map(|m| m.kind.as_str())
                        .unwrap_or("file");
                    let entry = build_media_entry(message.id, kind, &download)?;
                    media_lines.push_str(
                        &serde_json::to_string(&entry).map_err(|e| {
                            EngineError::Io(format!("序列化媒体索引失败: {e}"))
                        })?,
                    );
                    media_lines.push('\n');
                    state.media_total += 1;
                }
                message_lines.push_str(
                    &serde_json::to_string(&message)
                        .map_err(|e| EngineError::Io(format!("序列化备份消息失败: {e}")))?,
                );
                message_lines.push('\n');
                state.messages += 1;
            }
            for sender in page.senders {
                state.senders.entry(sender.key.clone()).or_insert(sender);
            }
            append_block(&messages_path(&work_dir), &message_lines)?;
            append_block(&media_index_path(&work_dir), &media_lines)?;

            if page.raw_last_id <= 0 || reached_start {
                state.scan_done = true;
            } else {
                let next_id = page.raw_last_id;
                if next_id <= 0 || (query.offset_id != 0 && next_id >= query.offset_id) {
                    return Err(EngineError::Protocol(
                        "备份历史分页游标没有前进".to_string(),
                    ));
                }
                query.offset_id = next_id;
                query.offset_date = 0;
                state.cursor_offset_id = next_id;
                state.cursor_offset_date = 0;
            }
            state.updated_at_ms = now_ms();
            save_state(&work_dir, &state)?;
            progress(ChatBackupProgress {
                phase: PHASE_SCANNING.to_string(),
                messages: state.messages,
                media_total: state.media_total,
                ..Default::default()
            });
            if state.scan_done {
                break;
            }
        }
    }

    // ---------------- Phase 2: media downloads ----------------
    let entries: Vec<MediaIndexEntry> = read_jsonl(&media_index_path(&work_dir))?;
    let unique_entries: BTreeMap<i32, MediaIndexEntry> = entries
        .into_iter()
        .map(|entry| (entry.message_id, entry))
        .collect();
    let media_total = unique_entries.len();

    if opts.download_media && media_total > 0 {
        state.phase = PHASE_MEDIA.to_string();
        state.media_total = media_total;
        state.updated_at_ms = now_ms();
        save_state(&work_dir, &state)?;
        progress(ChatBackupProgress {
            phase: PHASE_MEDIA.to_string(),
            messages: state.messages,
            media_total,
            ..Default::default()
        });

        let mut done = 0usize;
        let mut failed = 0usize;
        let mut skipped = 0usize;

        for entry in unique_entries.values() {
            if cancel.is_cancelled() {
                state.updated_at_ms = now_ms();
                save_state(&work_dir, &state)?;
                return Err(EngineError::Canceled);
            }
            let dest = opts.output_dir.join(&entry.relative_path);
            if let Some(status) = statuses.get(&entry.message_id) {
                if status.status == "done" && file_matches(&dest, entry.media.size) {
                    done += 1;
                    continue;
                }
                if status.status == "skipped" {
                    skipped += 1;
                    continue;
                }
            }
            if file_matches(&dest, entry.media.size) {
                append_media_status(
                    &work_dir,
                    &mut statuses,
                    MediaStatus {
                        message_id: entry.message_id,
                        status: "done".to_string(),
                        path: Some(entry.relative_path.clone()),
                        bytes: fs::metadata(&dest).ok().map(|m| m.len()),
                        error: None,
                    },
                )?;
                done += 1;
                continue;
            }
            if opts
                .max_media_bytes
                .is_some_and(|limit| entry.media.size.is_some_and(|size| size > limit))
            {
                append_media_status(
                    &work_dir,
                    &mut statuses,
                    MediaStatus {
                        message_id: entry.message_id,
                        status: "skipped".to_string(),
                        path: None,
                        bytes: None,
                        error: Some("超过单文件大小上限".to_string()),
                    },
                )?;
                skipped += 1;
                progress(ChatBackupProgress {
                    phase: PHASE_MEDIA.to_string(),
                    messages: state.messages,
                    media_total,
                    media_done: done,
                    media_failed: failed,
                    media_skipped: skipped,
                    current: Some(entry.file_name.clone()),
                });
                continue;
            }

            let base_dir = dest
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| opts.output_dir.clone());
            let file_name = dest
                .file_name()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(&entry.file_name));
            let overwrite = dest.exists();
            let request = KernelDownloadRequest {
                task_id: None,
                namespace: engine.config().app.namespace.clone(),
                media: MediaDescriptor {
                    file_name: Some(entry.file_name.clone()),
                    mime_type: entry.media.mime_type.clone(),
                    size: entry.media.size,
                    location: entry.media.location.clone(),
                    origin: entry.media.origin.clone(),
                },
                base_dir,
                relative_path: file_name,
                create_base_dir: true,
                overwrite,
                restart: false,
                pause_on_cancel: true,
                takeout: None,
            };
            match engine.run_download(request, cancel.clone()).await {
                Ok(result) => {
                    append_media_status(
                        &work_dir,
                        &mut statuses,
                        MediaStatus {
                            message_id: entry.message_id,
                            status: "done".to_string(),
                            path: Some(entry.relative_path.clone()),
                            bytes: Some(result.total_bytes),
                            error: None,
                        },
                    )?;
                    done += 1;
                }
                Err(err) if err.is_canceled() => {
                    state.updated_at_ms = now_ms();
                    save_state(&work_dir, &state)?;
                    return Err(EngineError::Canceled);
                }
                Err(err) => {
                    append_media_status(
                        &work_dir,
                        &mut statuses,
                        MediaStatus {
                            message_id: entry.message_id,
                            status: "failed".to_string(),
                            path: None,
                            bytes: None,
                            error: Some(err.to_string()),
                        },
                    )?;
                    failed += 1;
                }
            }
            progress(ChatBackupProgress {
                phase: PHASE_MEDIA.to_string(),
                messages: state.messages,
                media_total,
                media_done: done,
                media_failed: failed,
                media_skipped: skipped,
                current: Some(entry.file_name.clone()),
            });
        }
    }

    // ---------------- Phase 3: render JSON / HTML ----------------
    state.phase = PHASE_RENDERING.to_string();
    state.updated_at_ms = now_ms();
    save_state(&work_dir, &state)?;
    let (media_done, media_failed, media_skipped, _failed_media) =
        summaries_counts(&unique_entries.iter().map(|(k, v)| (*k, v)).collect(), &statuses, &opts.output_dir);
    progress(ChatBackupProgress {
        phase: PHASE_RENDERING.to_string(),
        messages: state.messages,
        media_total,
        media_done,
        media_failed,
        media_skipped,
        current: None,
    });

    let raw_messages: Vec<BackupMessage> = read_jsonl(&messages_path(&work_dir))?;
    let mut dedup: BTreeMap<i32, BackupMessage> = BTreeMap::new();
    for message in raw_messages {
        dedup.insert(message.id, message);
    }
    let mut messages: Vec<BackupMessage> = dedup.into_values().collect();

    render::render_outputs(&mut render::RenderContext {
        output_dir: &opts.output_dir,
        chat_title: &state.chat_title,
        chat_username: state.chat_username.as_deref(),
        chat_type: &state.chat_type,
        chat_id: state.peer.id,
        start: state.start,
        end: state.end,
        export_html: opts.export_html,
        export_json: opts.export_json,
        senders: &state.senders,
        statuses: &statuses,
        messages: &mut messages,
        media_total,
        media_done,
        media_failed,
        media_skipped,
        exported_at: now_unix(),
        app_version: opts
            .app_version
            .as_deref()
            .unwrap_or(env!("CARGO_PKG_VERSION")),
    })?;

    state.phase = PHASE_COMPLETED.to_string();
    state.updated_at_ms = now_ms();
    save_state(&work_dir, &state)?;
    let summary = summary_from_files(&opts, &state, &statuses, resumed)?;
    // Internal resume logs (and short-lived file references) are no longer needed.
    let _ = fs::remove_dir_all(&work_dir);
    Ok(summary)
}

// ---------------- UTC time helpers (shared with render + desktop dir naming) ----------------

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

pub(super) fn utc_parts(unix: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400) as u32;
    let (year, month, day) = civil_from_days(days);
    (year, month, day, secs / 3600, (secs % 3600) / 60, secs % 60)
}

/// `YYYYMMDD-HHMMSS` in UTC, used for unique backup directory names.
pub fn backup_dir_timestamp(unix: i64) -> String {
    let (y, mo, d, h, mi, s) = utc_parts(unix);
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}

/// `YYYY-MM-DD HH:MM:SS UTC` readable timestamp.
pub(super) fn format_utc(unix: i64) -> String {
    let (y, mo, d, h, mi, s) = utc_parts(unix);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC")
}

pub(super) fn format_utc_date(unix: i64) -> String {
    let (y, mo, d, _, _, _) = utc_parts(unix);
    format!("{y:04}-{mo:02}-{d:02}")
}
