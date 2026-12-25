//! Single-chat full backup export: rich message scan, optional resumable media
//! download, JSON/HTML rendering and crash-safe resume state.
//!
//! This is intentionally separate from [`crate::services::chat::export`] (the slim
//! `chat export` JSON that feeds `dl -f`) and from the account/namespace snapshot
//! service in `services::backup`.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tdl_core::{MediaDescriptor, TransferId};
use tdl_protocol::{
    BackupMessage, BackupSender, HistoryQuery, MediaSummary, PeerRefData,
};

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

/// History pages fetched concurrently during the scan phase. Pages are partitioned
/// into disjoint message-ID ranges so the scan is not serialized behind one RPC at a time.
const SCAN_WORKERS: usize = 6;
/// Number of pages between durable checkpoints (log fsync + state.json).
const SCAN_CHECKPOINT_PAGES: usize = 8;
/// Retries per media file after a transient download error (e.g. an RPC timeout),
/// beyond the first attempt. Backoff is `2s * attempt` between tries.
const MEDIA_FILE_RETRIES: usize = 2;
/// Buffered media status lines before flushing/syncing media_status.jsonl.
const MEDIA_STATUS_FLUSH_EVERY: usize = 16;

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
    /// Media files downloaded concurrently in the media phase (1–64).
    pub media_workers: usize,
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
    /// Parallel scan work units. Empty on states written by v1.1.0 builds, which
    /// have a single `cursor_offset_id`; those are upgraded on resume.
    #[serde(default)]
    scan_ranges: Vec<ScanRangeState>,
    created_at_ms: i64,
    updated_at_ms: i64,
}

/// One disjoint message-ID interval `[lo, hi)` scanned concurrently with the others.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ScanRangeState {
    lo: i32,
    hi: i32,
    /// Next `offset_id` (ids strictly below it are still pending); 0 means start at `hi`.
    #[serde(default)]
    next_offset_id: i32,
    #[serde(default)]
    done: bool,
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

fn open_append(path: &Path) -> Result<BufWriter<File>, EngineError> {
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| EngineError::Io(format!("打开 {} 失败: {e}", path.display())))?;
    Ok(BufWriter::with_capacity(64 * 1024, file))
}

fn flush_writer(writer: &mut BufWriter<File>, label: &str) -> Result<(), EngineError> {
    writer
        .flush()
        .map_err(|e| EngineError::Io(format!("刷新{label}失败: {e}")))?;
    writer
        .get_ref()
        .sync_data()
        .map_err(|e| EngineError::Io(format!("同步{label}失败: {e}")))
}

fn flush_export_logs(
    message_writer: &mut BufWriter<File>,
    media_writer: &mut BufWriter<File>,
    work_dir: &Path,
    state: &mut ExportState,
) -> Result<(), EngineError> {
    flush_writer(message_writer, "消息日志")?;
    flush_writer(media_writer, "媒体索引")?;
    state.updated_at_ms = now_ms();
    save_state(work_dir, state)
}

fn load_media_statuses(work: &Path) -> Result<BTreeMap<i32, MediaStatus>, EngineError> {
    let mut map = BTreeMap::new();
    for status in read_jsonl::<MediaStatus>(&media_status_path(work))? {
        map.insert(status.message_id, status);
    }
    Ok(map)
}

/// Partitions the remaining IDs `[0, max_id)` into up to [`SCAN_WORKERS`] disjoint
/// intervals that can be paged concurrently. Small histories stay in one range.
fn split_scan_ranges(max_id: i32) -> Vec<ScanRangeState> {
    if max_id <= 0 {
        return Vec::new();
    }
    let workers = if max_id < 500 {
        1
    } else {
        SCAN_WORKERS.min(max_id as usize)
    } as i64;
    let mut ranges = Vec::with_capacity(workers as usize);
    for k in 0..workers {
        let lo = (i64::from(max_id) * k / workers) as i32;
        let hi = (i64::from(max_id) * (k + 1) / workers) as i32;
        if hi > lo {
            ranges.push(ScanRangeState {
                lo,
                hi,
                next_offset_id: 0,
                done: false,
            });
        }
    }
    ranges
}

/// Stable task ID for one backup media file, derived from namespace + output dir +
/// message ID so a paused download resumes its `.part` staging file with the same task
/// row across runs, while separate exports never collide.
fn backup_media_task_id(namespace: &str, output_dir: &Path, message_id: i32) -> TransferId {
    fn fnv1a(seed: u64, bytes: &[u8]) -> u64 {
        let mut hash = seed;
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }
    let mut key = Vec::with_capacity(64);
    key.extend_from_slice(namespace.as_bytes());
    key.push(0);
    key.extend_from_slice(output_dir.to_string_lossy().as_bytes());
    key.push(0);
    key.extend_from_slice(&message_id.to_le_bytes());
    let low = fnv1a(0xcbf2_9ce4_8422_2325, &key);
    let high = fnv1a(0x9e37_79b9_7f4a_7c15, &key);
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&low.to_le_bytes());
    bytes[8..].copy_from_slice(&high.to_le_bytes());
    // Deterministic (non-v4) marker so these IDs cannot be mistaken for random task IDs.
    bytes[0] = (bytes[0] & 0x3f) | 0x80;
    if bytes.iter().all(|&byte| byte == 0) {
        bytes[15] = 1;
    }
    TransferId::from_bytes(bytes)
}

/// Filters one page of messages by the export range/seen sets, stamps media entries and
/// serializes JSONL lines. Shared by the initial page and the concurrent range workers.
#[allow(clippy::too_many_arguments)]
fn ingest_page(
    state: &mut ExportState,
    seen_messages: &mut HashSet<i32>,
    seen_media: &mut HashSet<i32>,
    start: Option<i32>,
    end: Option<i32>,
    messages: Vec<BackupMessage>,
    senders: Vec<BackupSender>,
) -> Result<(String, String, bool), EngineError> {
    let mut message_lines = String::new();
    let mut media_lines = String::new();
    let mut reached_start = false;
    let mut new_messages: Vec<i32> = Vec::new();
    let mut new_media: Vec<i32> = Vec::new();
    let mut pending_messages: HashSet<i32> = HashSet::new();
    let mut pending_media: HashSet<i32> = HashSet::new();

    for message in messages {
        if start.is_some_and(|s| message.date < s) {
            reached_start = true;
            break;
        }
        if end.is_some_and(|e| message.date > e) {
            continue;
        }
        if seen_messages.contains(&message.id) || !pending_messages.insert(message.id) {
            continue;
        }
        if let Some(download) = message.download.clone()
            && !seen_media.contains(&message.id)
            && pending_media.insert(message.id)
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
            new_media.push(message.id);
        }
        message_lines.push_str(
            &serde_json::to_string(&message)
                .map_err(|e| EngineError::Io(format!("序列化备份消息失败: {e}")))?,
        );
        message_lines.push('\n');
        new_messages.push(message.id);
    }

    for id in new_messages {
        seen_messages.insert(id);
    }
    for id in new_media {
        seen_media.insert(id);
    }
    state.messages = state.messages.max(seen_messages.len());
    state.media_total = seen_media.len();
    for sender in senders {
        state.senders.entry(sender.key.clone()).or_insert(sender);
    }
    Ok((message_lines, media_lines, reached_start))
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

// ---------------- Phase 1: concurrent history scan ----------------

struct ScanWorker {
    engine: EngineHandle,
    cancel: CancelToken,
    peer: PeerRefData,
    start: Option<i32>,
    end: Option<i32>,
    range_index: usize,
    lo: i32,
    hi: i32,
    offset_id: i32,
}

struct ScanPageOutcome {
    range_index: usize,
    next_offset_id: i32,
    done: bool,
    messages: Vec<BackupMessage>,
    senders: Vec<BackupSender>,
}

enum ScanEvent {
    Page(ScanPageOutcome),
    Canceled,
    Failed(EngineError),
}

async fn run_scan_worker(worker: ScanWorker, tx: tokio::sync::mpsc::Sender<ScanEvent>) {
    let mut offset_id = worker.offset_id;
    loop {
        if worker.cancel.is_cancelled() {
            let _ = tx.send(ScanEvent::Canceled).await;
            return;
        }
        let query = HistoryQuery {
            offset_id,
            offset_date: 0,
            add_offset: 0,
            limit: 100,
            min_id: 0,
            takeout_id: None,
        };
        let page = match retry_rpc(&worker.engine, None, &worker.cancel, || {
            worker.engine.backend().get_backup_page(&worker.peer, query.clone())
        })
        .await
        {
            Ok(page) => page,
            Err(err) if err.is_canceled() => {
                let _ = tx.send(ScanEvent::Canceled).await;
                return;
            }
            Err(err) => {
                let _ = tx.send(ScanEvent::Failed(err)).await;
                return;
            }
        };

        let raw_last = page.raw_last_id;
        let mut reached_start = false;
        let mut below_range = false;
        let mut kept = Vec::new();
        for message in page.messages {
            // Pages are ordered newest-first, so once the start bound is crossed every
            // remaining entry in this range is outside the export window.
            if worker.start.is_some_and(|s| message.date < s) {
                reached_start = true;
                break;
            }
            if worker.end.is_some_and(|e| message.date > e) {
                continue;
            }
            if message.id >= worker.hi {
                continue;
            }
            if message.id < worker.lo {
                below_range = true;
                continue;
            }
            kept.push(message);
        }
        let done = raw_last <= 0 || reached_start || below_range || raw_last <= worker.lo;
        if !done && raw_last >= offset_id {
            let _ = tx
                .send(ScanEvent::Failed(EngineError::Protocol(
                    "备份历史分页游标没有前进".to_string(),
                )))
                .await;
            return;
        }
        let outcome = ScanPageOutcome {
            range_index: worker.range_index,
            next_offset_id: if done { 0 } else { raw_last },
            done,
            messages: kept,
            senders: page.senders,
        };
        if tx.send(ScanEvent::Page(outcome)).await.is_err() {
            return;
        }
        if done {
            return;
        }
        offset_id = raw_last;
    }
}

/// Scans all pending ranges with concurrent workers; the coordinator owns all disk
/// writes, dedupe sets, progress callbacks and durable checkpoints.
#[allow(clippy::too_many_arguments)]
async fn scan_ranges(
    engine: &EngineHandle,
    opts: &ChatBackupOptions,
    work_dir: &Path,
    state: &mut ExportState,
    seen_messages: &mut HashSet<i32>,
    seen_media: &mut HashSet<i32>,
    message_writer: &mut BufWriter<File>,
    media_writer: &mut BufWriter<File>,
    cancel: &CancelToken,
    progress: &(dyn Fn(ChatBackupProgress) + Send + Sync),
) -> Result<(), EngineError> {
    let pending: Vec<usize> = state
        .scan_ranges
        .iter()
        .enumerate()
        .filter(|(_, range)| !range.done)
        .map(|(index, _)| index)
        .collect();
    if pending.is_empty() {
        return Ok(());
    }

    let scan_cancel = cancel.child_token();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<ScanEvent>(64);
    let mut handles = Vec::with_capacity(pending.len());
    for &index in &pending {
        let range = &state.scan_ranges[index];
        let worker = ScanWorker {
            engine: engine.clone(),
            cancel: scan_cancel.clone(),
            peer: opts.peer.clone(),
            start: opts.start,
            end: opts.end,
            range_index: index,
            lo: range.lo,
            hi: range.hi,
            offset_id: if range.next_offset_id > 0 {
                range.next_offset_id
            } else {
                range.hi
            },
        };
        let worker_tx = tx.clone();
        handles.push(tokio::spawn(async move {
            run_scan_worker(worker, worker_tx).await;
        }));
    }
    drop(tx);

    let mut active = pending.len();
    let mut pages_since_checkpoint = 0usize;
    let mut last_checkpoint = Instant::now();
    let mut last_progress = Instant::now() - Duration::from_secs(1);
    let mut failure: Option<EngineError> = None;
    let mut canceled = false;

    while active > 0 {
        let event = match rx.recv().await {
            Some(event) => event,
            None => {
                failure = Some(EngineError::Io("扫描工作线程意外退出".to_string()));
                break;
            }
        };
        match event {
            ScanEvent::Page(outcome) => {
                let (message_lines, media_lines, reached_start) = match ingest_page(
                    state,
                    seen_messages,
                    seen_media,
                    opts.start,
                    opts.end,
                    outcome.messages,
                    outcome.senders,
                ) {
                    Ok(ingested) => ingested,
                    Err(err) => {
                        failure = Some(err);
                        break;
                    }
                };
                if let Err(err) = message_writer
                    .write_all(message_lines.as_bytes())
                    .and_then(|_| media_writer.write_all(media_lines.as_bytes()))
                    .map_err(|e| EngineError::Io(format!("写入导出日志失败: {e}")))
                {
                    failure = Some(err);
                    break;
                }
                let range = &mut state.scan_ranges[outcome.range_index];
                range.next_offset_id = outcome.next_offset_id;
                range.done = outcome.done || reached_start;
                if outcome.done {
                    active -= 1;
                }
                pages_since_checkpoint += 1;
                let now = Instant::now();
                let range_done = outcome.done;
                if pages_since_checkpoint >= SCAN_CHECKPOINT_PAGES
                    || now.duration_since(last_checkpoint) >= Duration::from_millis(800)
                    || active == 0
                    || range_done
                {
                    if let Err(err) =
                        flush_export_logs(message_writer, media_writer, work_dir, state)
                    {
                        failure = Some(err);
                        break;
                    }
                    pages_since_checkpoint = 0;
                    last_checkpoint = now;
                }
                if active == 0 || now.duration_since(last_progress) >= Duration::from_millis(120) {
                    last_progress = now;
                    progress(ChatBackupProgress {
                        phase: PHASE_SCANNING.to_string(),
                        messages: state.messages,
                        media_total: state.media_total,
                        ..Default::default()
                    });
                }
            }
            ScanEvent::Canceled => {
                canceled = true;
                break;
            }
            ScanEvent::Failed(err) => {
                failure = Some(err);
                break;
            }
        }
    }

    drop(rx);
    if canceled || failure.is_some() {
        scan_cancel.cancel();
        for handle in &handles {
            handle.abort();
        }
        // Keep whatever was already ingested durable so a later resume skips it.
        let _ = flush_export_logs(message_writer, media_writer, work_dir, state);
        return Err(if canceled {
            EngineError::Canceled
        } else {
            failure.unwrap_or(EngineError::Canceled)
        });
    }
    for handle in handles {
        let _ = handle.await;
    }
    flush_export_logs(message_writer, media_writer, work_dir, state)?;
    Ok(())
}

// ---------------- Phase 2: concurrent media downloads ----------------

struct MediaWork {
    entry: MediaIndexEntry,
    dest: PathBuf,
    base_dir: PathBuf,
    file_name: PathBuf,
    task_id: TransferId,
}

#[derive(Clone)]
struct MediaSnapshot {
    done: usize,
    failed: usize,
    skipped: usize,
    current: Option<String>,
}

struct MediaState {
    statuses: BTreeMap<i32, MediaStatus>,
    writer: BufWriter<File>,
    unflushed: usize,
    done: usize,
    failed: usize,
    skipped: usize,
}

impl MediaState {
    fn snapshot(&self, current: Option<String>) -> MediaSnapshot {
        MediaSnapshot {
            done: self.done,
            failed: self.failed,
            skipped: self.skipped,
            current,
        }
    }

    fn record(&mut self, status: MediaStatus) -> Result<MediaSnapshot, EngineError> {
        let mut line = serde_json::to_string(&status)
            .map_err(|e| EngineError::Io(format!("序列化媒体状态失败: {e}")))?;
        line.push('\n');
        self.writer
            .write_all(line.as_bytes())
            .map_err(|e| EngineError::Io(format!("写入媒体状态日志失败: {e}")))?;
        match status.status.as_str() {
            "done" => self.done += 1,
            "skipped" => self.skipped += 1,
            "failed" => self.failed += 1,
            _ => {}
        }
        let current = Some(status.path.as_deref().map(str::to_string).unwrap_or_else(|| status.message_id.to_string()));
        self.statuses.insert(status.message_id, status);
        self.unflushed += 1;
        if self.unflushed >= MEDIA_STATUS_FLUSH_EVERY {
            self.flush()?;
        }
        Ok(self.snapshot(current))
    }

    fn flush(&mut self) -> Result<(), EngineError> {
        if self.unflushed == 0 {
            return Ok(());
        }
        flush_writer(&mut self.writer, "媒体状态日志")?;
        self.unflushed = 0;
        Ok(())
    }
}

struct MediaShared {
    items: Vec<MediaWork>,
    next: AtomicUsize,
    inner: StdMutex<MediaState>,
}

async fn run_media_worker(
    engine: EngineHandle,
    opts: ChatBackupOptions,
    shared: Arc<MediaShared>,
    cancel: CancelToken,
    tx: tokio::sync::mpsc::Sender<MediaSnapshot>,
) -> Result<(), EngineError> {
    enum Step {
        Ready(MediaSnapshot),
        Download,
    }

    loop {
        if cancel.is_cancelled() {
            return Ok(());
        }
        let index = shared.next.fetch_add(1, Ordering::Relaxed);
        let Some(work) = shared.items.get(index) else {
            return Ok(());
        };
        let entry = &work.entry;

        let step = {
            let mut guard = shared
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let existing = guard
                .statuses
                .get(&entry.message_id)
                .map(|status| status.status.clone());
            match existing.as_deref() {
                Some("done") if file_matches(&work.dest, entry.media.size) => {
                    guard.done += 1;
                    Step::Ready(guard.snapshot(Some(entry.file_name.clone())))
                }
                Some("skipped") => {
                    guard.skipped += 1;
                    Step::Ready(guard.snapshot(Some(entry.file_name.clone())))
                }
                _ => {
                    if file_matches(&work.dest, entry.media.size) {
                        let snapshot = guard.record(MediaStatus {
                            message_id: entry.message_id,
                            status: "done".to_string(),
                            path: Some(entry.relative_path.clone()),
                            bytes: fs::metadata(&work.dest).ok().map(|meta| meta.len()),
                            error: None,
                        })?;
                        Step::Ready(snapshot)
                    } else if opts
                        .max_media_bytes
                        .is_some_and(|limit| entry.media.size.is_some_and(|size| size > limit))
                    {
                        let snapshot = guard.record(MediaStatus {
                            message_id: entry.message_id,
                            status: "skipped".to_string(),
                            path: None,
                            bytes: None,
                            error: Some("超过单文件大小上限".to_string()),
                        })?;
                        Step::Ready(snapshot)
                    } else {
                        Step::Download
                    }
                }
            }
        };

        let snapshot = match step {
            Step::Ready(snapshot) => snapshot,
            Step::Download => {
                let request = KernelDownloadRequest {
                    task_id: Some(work.task_id),
                    namespace: engine.config().app.namespace.clone(),
                    media: MediaDescriptor {
                        file_name: Some(entry.file_name.clone()),
                        mime_type: entry.media.mime_type.clone(),
                        size: entry.media.size,
                        location: entry.media.location.clone(),
                        origin: entry.media.origin.clone(),
                    },
                    base_dir: work.base_dir.clone(),
                    relative_path: work.file_name.clone(),
                    create_base_dir: true,
                    overwrite: work.dest.exists(),
                    restart: false,
                    pause_on_cancel: true,
                    takeout: None,
                    exempt_task_limit: true,
                };
                let mut retries = 0usize;
                let outcome = loop {
                    match engine.run_download(request.clone(), cancel.clone()).await {
                        Ok(result) => break Ok(result),
                        Err(err) if err.is_canceled() || cancel.is_cancelled() => return Ok(()),
                        Err(err) if err.is_retryable() && retries < MEDIA_FILE_RETRIES => {
                            retries += 1;
                            let delay = Duration::from_secs(2 * retries as u64);
                            tokio::select! {
                                () = tokio::time::sleep(delay) => {}
                                () = cancel.cancelled() => return Ok(()),
                            }
                        }
                        Err(err) => break Err(err),
                    }
                };
                match outcome {
                    Ok(result) => {
                        let mut guard = shared
                            .inner
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        guard.record(MediaStatus {
                            message_id: entry.message_id,
                            status: "done".to_string(),
                            path: Some(entry.relative_path.clone()),
                            bytes: Some(result.total_bytes),
                            error: None,
                        })?
                    }
                    Err(err) => {
                        let mut guard = shared
                            .inner
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        guard.record(MediaStatus {
                            message_id: entry.message_id,
                            status: "failed".to_string(),
                            path: None,
                            bytes: None,
                            error: Some(err.to_string()),
                        })?
                    }
                }
            }
        };
        if tx.send(snapshot).await.is_err() {
            return Ok(());
        }
    }
}

/// Clamps the requested backup media workers to `1..=64` and to the number of files.
fn media_worker_count(requested: usize, media_total: usize) -> usize {
    requested.clamp(1, 64).min(media_total).max(1)
}

/// Downloads all pending media files with a worker pool sized by `opts.media_workers`;
/// per-file chunk concurrency still applies underneath.
#[allow(clippy::too_many_arguments)]
async fn download_media_parallel(
    engine: &EngineHandle,
    opts: &ChatBackupOptions,
    namespace: &str,
    work_dir: &Path,
    entries: &BTreeMap<i32, MediaIndexEntry>,
    statuses: &mut BTreeMap<i32, MediaStatus>,
    state: &mut ExportState,
    cancel: &CancelToken,
    progress: &(dyn Fn(ChatBackupProgress) + Send + Sync),
) -> Result<(), EngineError> {
    let media_total = entries.len();
    let mut items = Vec::with_capacity(media_total);
    for entry in entries.values() {
        let dest = opts.output_dir.join(&entry.relative_path);
        let base_dir = dest
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| opts.output_dir.clone());
        let file_name = dest
            .file_name()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&entry.file_name));
        let task_id = backup_media_task_id(namespace, &opts.output_dir, entry.message_id);
        items.push(MediaWork {
            entry: entry.clone(),
            dest,
            base_dir,
            file_name,
            task_id,
        });
    }
    if items.is_empty() {
        return Ok(());
    }

    let shared = Arc::new(MediaShared {
        items,
        next: AtomicUsize::new(0),
        inner: StdMutex::new(MediaState {
            statuses: statuses.clone(),
            writer: open_append(&media_status_path(work_dir))?,
            unflushed: 0,
            done: 0,
            failed: 0,
            skipped: 0,
        }),
    });

    let workers = media_worker_count(opts.media_workers, media_total);
    let (tx, mut rx) = tokio::sync::mpsc::channel::<MediaSnapshot>(256);
    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        handles.push(tokio::spawn(run_media_worker(
            engine.clone(),
            opts.clone(),
            Arc::clone(&shared),
            cancel.clone(),
            tx.clone(),
        )));
    }
    drop(tx);

    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut latest: Option<MediaSnapshot> = None;
    while let Some(snapshot) = rx.recv().await {
        latest = Some(snapshot);
        if last_emit.elapsed() >= Duration::from_millis(120) {
            last_emit = Instant::now();
            if let Some(snapshot) = &latest {
                progress(ChatBackupProgress {
                    phase: PHASE_MEDIA.to_string(),
                    messages: state.messages,
                    media_total,
                    media_done: snapshot.done,
                    media_failed: snapshot.failed,
                    media_skipped: snapshot.skipped,
                    current: snapshot.current.clone(),
                });
            }
        }
    }

    let mut worker_error: Option<EngineError> = None;
    for handle in handles {
        match handle.await {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                worker_error.get_or_insert(err);
            }
            Err(join_err) => {
                worker_error.get_or_insert(EngineError::Io(format!(
                    "媒体下载工作线程异常退出: {join_err}"
                )));
            }
        }
    }

    let (flush_result, snapshot, final_statuses) = {
        let mut guard = shared
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let flush_result = guard.flush();
        let snapshot = guard.snapshot(latest.and_then(|s| s.current));
        (flush_result, snapshot, guard.statuses.clone())
    };
    *statuses = final_statuses;
    if let Some(err) = worker_error {
        return Err(err);
    }
    flush_result?;
    if cancel.is_cancelled() {
        state.updated_at_ms = now_ms();
        save_state(work_dir, state)?;
        return Err(EngineError::Canceled);
    }
    progress(ChatBackupProgress {
        phase: PHASE_MEDIA.to_string(),
        messages: state.messages,
        media_total,
        media_done: snapshot.done,
        media_failed: snapshot.failed,
        media_skipped: snapshot.skipped,
        current: snapshot.current,
    });
    Ok(())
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
            namespace: namespace.clone(),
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
            scan_ranges: Vec::new(),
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

    // ---------------- Phase 1: concurrent history scan ----------------
    if !state.scan_done {
        state.phase = PHASE_SCANNING.to_string();
        let mut message_writer = open_append(&messages_path(&work_dir))?;
        let mut media_writer = open_append(&media_index_path(&work_dir))?;

        if state.scan_ranges.is_empty() && state.cursor_offset_id > 0 {
            // Upgrade a v1.1.0 checkpoint (single descending cursor) to range workers.
            state.scan_ranges = split_scan_ranges(state.cursor_offset_id);
            state.cursor_offset_date = 0;
            state.updated_at_ms = now_ms();
            save_state(&work_dir, &state)?;
        } else if state.scan_ranges.is_empty() {
            // Fresh export: fetch the newest page once to learn the ID ceiling, then split
            // the remaining IDs below it into disjoint ranges scanned in parallel.
            let query = HistoryQuery {
                offset_id: 0,
                offset_date: state.cursor_offset_date,
                add_offset: 0,
                limit: 100,
                min_id: 0,
                takeout_id: None,
            };
            let page = retry_rpc(engine, None, cancel, || {
                engine.backend().get_backup_page(&opts.peer, query.clone())
            })
            .await?;
            let (message_lines, media_lines, reached_start) = ingest_page(
                &mut state,
                &mut seen_messages,
                &mut seen_media,
                opts.start,
                opts.end,
                page.messages,
                page.senders,
            )?;
            message_writer
                .write_all(message_lines.as_bytes())
                .map_err(|e| EngineError::Io(format!("写入消息日志失败: {e}")))?;
            media_writer
                .write_all(media_lines.as_bytes())
                .map_err(|e| EngineError::Io(format!("写入媒体索引失败: {e}")))?;
            if page.raw_last_id <= 0 || reached_start {
                state.scan_done = true;
                state.scan_ranges.clear();
            } else {
                state.cursor_offset_id = page.raw_last_id;
                state.cursor_offset_date = 0;
                state.scan_ranges = split_scan_ranges(page.raw_last_id);
            }
            flush_export_logs(&mut message_writer, &mut media_writer, &work_dir, &mut state)?;
            progress(ChatBackupProgress {
                phase: PHASE_SCANNING.to_string(),
                messages: state.messages,
                media_total: state.media_total,
                ..Default::default()
            });
        }

        if !state.scan_done {
            scan_ranges(
                engine,
                &opts,
                &work_dir,
                &mut state,
                &mut seen_messages,
                &mut seen_media,
                &mut message_writer,
                &mut media_writer,
                cancel,
                progress,
            )
            .await?;
            if state.scan_ranges.iter().all(|range| range.done) {
                state.scan_done = true;
            } else {
                return Err(EngineError::Protocol("备份历史扫描未完成".to_string()));
            }
            state.updated_at_ms = now_ms();
            save_state(&work_dir, &state)?;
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
        download_media_parallel(
            engine,
            &opts,
            &namespace,
            &work_dir,
            &unique_entries,
            &mut statuses,
            &mut state,
            cancel,
            progress,
        )
        .await?;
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

#[cfg(test)]
mod tests {
    use super::media_worker_count;

    #[test]
    fn backup_media_worker_count_is_bounded() {
        assert_eq!(media_worker_count(10, 100), 10);
        assert_eq!(media_worker_count(10, 3), 3);
        assert_eq!(media_worker_count(0, 5), 1);
        assert_eq!(media_worker_count(999, 500), 64);
    }
}
