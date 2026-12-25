//! Offline E2E for the single-chat backup/export pipeline (scan + media + resume + HTML/JSON).

use std::path::Path;
use std::sync::{Arc, Mutex};

use tdl_core::AppConfig;
use tdl_engine::{
    ChatBackupOptions, ChatBackupProgress, ChatBackupSummary, EngineError, run_chat_backup,
};
use tdl_protocol::{PeerIdKind, PeerRefData};
use tdl_testkit::{
    GenericFaultAction, GenericFaultRule, MockMessageExtras, MockMessageSpec, MockTelegramCluster,
};

use crate::common::setup_engine;

const CHANNEL_ID: i64 = 2001;
const CHANNEL_HASH: i64 = 222_233_334_444;
const RANGE_START: i32 = 1_700_100_000;
const RANGE_END: i32 = 1_700_200_000;

async fn seed_cluster() -> (MockTelegramCluster, Vec<u8>) {
    let cluster = MockTelegramCluster::start().await;
    cluster.seed_default_e2e().await;
    let payload = MockTelegramCluster::deterministic_bytes(32_768, 77);
    cluster.seed_file(5_000, payload.clone()).await;

    // Older text message outside the [RANGE_START, RANGE_END] window.
    cluster
        .seed_message_rich(
            MockMessageSpec::new(CHANNEL_ID, 40, "too old"),
            MockMessageExtras {
                date: Some(RANGE_START - 10_000),
                from_id: Some(1001),
                has_media: false,
                ..Default::default()
            },
        )
        .await;
    // In-range video message with downloadable media.
    cluster
        .seed_message_rich(
            MockMessageSpec::new(CHANNEL_ID, 50, "clip caption").with_file(5_000, "clip.bin"),
            MockMessageExtras {
                date: Some(RANGE_START),
                from_id: Some(1001),
                mime_type: Some("video/mp4".into()),
                ..Default::default()
            },
        )
        .await;
    // In-range text message with HTML-sensitive text and a reply to #50.
    cluster
        .seed_message_rich(
            MockMessageSpec::new(CHANNEL_ID, 55, "<script>alert(1)</script> & <b>bold</b>"),
            MockMessageExtras {
                date: Some(RANGE_START + 50_000),
                from_id: Some(1001),
                reply_to_msg_id: Some(50),
                has_media: false,
                ..Default::default()
            },
        )
        .await;
    // In-range service message.
    cluster
        .seed_message_rich(
            MockMessageSpec::new(CHANNEL_ID, 60, ""),
            MockMessageExtras {
                date: Some(RANGE_END),
                service: true,
                has_media: false,
                ..Default::default()
            },
        )
        .await;
    // Newer message outside the window.
    cluster
        .seed_message_rich(
            MockMessageSpec::new(CHANNEL_ID, 70, "too new"),
            MockMessageExtras {
                date: Some(RANGE_END + 10_000),
                from_id: Some(1001),
                has_media: false,
                ..Default::default()
            },
        )
        .await;
    (cluster, payload)
}

fn options(output: &Path, start: Option<i32>, end: Option<i32>) -> ChatBackupOptions {
    ChatBackupOptions {
        peer: PeerRefData {
            id: CHANNEL_ID,
            kind: PeerIdKind::Channel,
            access_hash: Some(CHANNEL_HASH),
        },
        chat_title: "Test Channel 测试频道".to_string(),
        chat_username: Some("testchannel".to_string()),
        chat_type: "channel".to_string(),
        start,
        end,
        output_dir: output.to_path_buf(),
        export_html: true,
        export_json: true,
        download_media: true,
        max_media_bytes: None,
        app_version: None,
        media_workers: 4,
    }
}

#[tokio::test]
async fn chat_backup_exports_range_media_json_and_html() {
    let (cluster, payload) = seed_cluster().await;
    let (tmp, engine, _backend) = setup_engine(&cluster, AppConfig::default()).await;
    let out_dir = tmp.path().join("backup");
    let progress_log: Arc<Mutex<Vec<ChatBackupProgress>>> = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&progress_log);
    let progress = move |p: ChatBackupProgress| {
        log.lock().unwrap().push(p);
    };
    let cancel = engine.cancel_token();
    let summary = run_chat_backup(
        &engine,
        options(&out_dir, Some(RANGE_START), Some(RANGE_END)),
        &cancel,
        &progress,
    )
    .await
    .expect("backup export");

    assert_eq!(summary.messages, 3, "range should include #50, #55, #60");
    assert_eq!(summary.media_total, 1);
    assert_eq!(summary.media_done, 1);
    assert_eq!(summary.media_failed, 0);
    assert!(!summary.resumed);
    assert!(summary.json_path.is_some());
    assert!(summary.html_entry.is_some());
    assert!(summary.failed_media.is_empty());

    // Internal resume logs are cleaned up after a successful export.
    assert!(!out_dir.join(".tdln-export").exists());

    let export_path = out_dir.join("data/export.json");
    let doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&export_path).expect("read export.json"))
            .expect("valid json");
    assert_eq!(doc["schema"], "tdl-next.chat-backup");
    assert_eq!(doc["chat"]["title"], "Test Channel 测试频道");
    assert_eq!(doc["chat"]["id"], "2001");
    assert_eq!(doc["range"]["start"], RANGE_START);
    assert_eq!(doc["range"]["end"], RANGE_END);
    assert_eq!(doc["stats"]["messages"], 3);
    assert_eq!(doc["stats"]["media_downloaded"], 1);

    let senders = doc["senders"].as_array().expect("senders array");
    let sender = senders
        .iter()
        .find(|s| s["key"] == "user:1001")
        .expect("sender user:1001");
    assert_eq!(sender["name"], "Mock User");
    assert_eq!(sender["username"], "mockuser");

    let messages = doc["messages"].as_array().expect("messages array");
    let ids: Vec<i64> = messages
        .iter()
        .map(|m| m["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids, vec![50, 55, 60], "messages sorted chronologically");

    let video = &messages[0];
    assert_eq!(video["kind"], "message");
    assert_eq!(video["from_name"], "Mock User");
    assert_eq!(video["text"], "clip caption");
    assert_eq!(video["reply_to_message_id"], serde_json::Value::Null);
    assert_eq!(video["media"]["kind"], "video");
    assert_eq!(video["media"]["file_name"], "clip.bin");
    assert_eq!(video["media"]["mime_type"], "video/mp4");
    assert_eq!(video["media"]["size"], payload.len() as u64);
    let rel_file = video["media"]["file"].as_str().expect("downloaded file path");
    assert!(
        rel_file.starts_with("media/videos/") && rel_file.ends_with("clip.bin"),
        "{rel_file}"
    );
    let media_bytes = std::fs::read(out_dir.join(rel_file)).expect("downloaded media");
    assert_eq!(media_bytes, payload);

    let text_msg = &messages[1];
    assert_eq!(text_msg["text"], "<script>alert(1)</script> & <b>bold</b>");
    assert_eq!(text_msg["reply_to_message_id"], 50);

    let service = &messages[2];
    assert_eq!(service["kind"], "service");
    assert_eq!(service["service_text"], "服务消息");
    assert!(service["media"].is_null());

    // HTML index, page, stylesheet and safe escaping.
    let index_html = std::fs::read_to_string(out_dir.join("index.html")).expect("index.html");
    assert!(index_html.contains("Test Channel 测试频道"));
    assert!(index_html.contains("page_0001.html"));
    let page_html = std::fs::read_to_string(out_dir.join("page_0001.html")).expect("page html");
    assert!(page_html.contains("&lt;script&gt;alert(1)&lt;/script&gt; &amp; &lt;b&gt;bold&lt;/b&gt;"));
    assert!(!page_html.contains("<script>alert(1)</script>"));
    assert!(page_html.contains("<video"));
    assert!(page_html.contains("clip.bin"));
    assert!(page_html.contains("服务消息"));
    assert!(page_html.contains("href=\"page_0001.html#msg-50\""));
    assert!(page_html.contains("src=\"media/videos/"), "media link in html");
    assert!(out_dir.join("assets/style.css").is_file());
    assert!(out_dir.join("data/manifest.json").is_file());
    // Message #60 (service) has no media block, and #40/#70 are filtered out.
    assert!(!page_html.contains("too old"));
    assert!(!page_html.contains("too new"));

    // Progress included scan, media and rendering phases.
    let phases: Vec<String> = progress_log
        .lock()
        .unwrap()
        .iter()
        .map(|p| p.phase.clone())
        .collect();
    assert!(phases.iter().any(|p| p == "scanning"));
    assert!(phases.iter().any(|p| p == "media"));
    assert!(phases.iter().any(|p| p == "rendering"));
    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn chat_backup_pauses_and_resumes_without_duplicates() {
    let (cluster, payload) = seed_cluster().await;
    let (tmp, engine, _backend) = setup_engine(&cluster, AppConfig::default()).await;
    let out_dir = tmp.path().join("resume-backup");
    let opts = || options(&out_dir, Some(RANGE_START), Some(RANGE_START));

    // First attempt: cancel as soon as the media phase starts (after scanning finished).
    let cancel = engine.cancel_token();
    let cancel_from_progress = cancel.clone();
    let progress = move |p: ChatBackupProgress| {
        if p.phase == "media" && p.media_total > 0 {
            cancel_from_progress.cancel();
        }
    };
    let err = run_chat_backup(&engine, opts(), &cancel, &progress)
        .await
        .expect_err("first run should be canceled");
    assert!(matches!(err, EngineError::Canceled), "{err:?}");

    // Checkpoint logs remain for resuming; the media file was not downloaded yet.
    let work_dir = out_dir.join(".tdln-export");
    assert!(work_dir.join("state.json").is_file());
    let state: serde_json::Value =
        serde_json::from_slice(&std::fs::read(work_dir.join("state.json")).unwrap()).unwrap();
    assert_eq!(state["scan_done"], true);
    assert_eq!(state["media_total"], 1);
    assert!(!out_dir.join("data/export.json").exists());
    let media_dir = out_dir.join("media");
    assert!(!media_dir.exists() || std::fs::read_dir(&media_dir).unwrap().next().is_none());

    // Second attempt: resume from the checkpoint, finish scanning/media/rendering.
    let progress2 = |_p: ChatBackupProgress| {};
    let summary: ChatBackupSummary = run_chat_backup(
        &engine,
        opts(),
        &engine.cancel_token(),
        &progress2,
    )
    .await
    .expect("resume export");
    assert!(summary.resumed);
    assert_eq!(summary.messages, 1, "no duplicate messages after resume");
    assert_eq!(summary.media_total, 1);
    assert_eq!(summary.media_done, 1);
    assert_eq!(summary.media_failed, 0);
    assert!(!work_dir.exists(), "work dir cleaned after completion");

    let doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out_dir.join("data/export.json")).unwrap()).unwrap();
    let messages = doc["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["id"], 50);
    let rel_file = messages[0]["media"]["file"].as_str().unwrap();
    assert_eq!(std::fs::read(out_dir.join(rel_file)).unwrap(), payload);

    // Reopening with different options against the same directory is rejected while resumable.
    let mismatch_dir = tmp.path().join("mismatch");
    let first_cancel = engine.cancel_token();
    let cancel_from_progress2 = first_cancel.clone();
    let progress3 = move |p: ChatBackupProgress| {
        if p.phase == "media" {
            cancel_from_progress2.cancel();
        }
    };
    let _ = run_chat_backup(
        &engine,
        options(&mismatch_dir, Some(RANGE_START), Some(RANGE_START)),
        &first_cancel,
        &progress3,
    )
    .await;
    let mut different = options(&mismatch_dir, Some(RANGE_START), Some(RANGE_END));
    different.download_media = false;
    let err = run_chat_backup(&engine, different, &engine.cancel_token(), &|_| {})
        .await
        .expect_err("option mismatch must be rejected");
    assert!(
        err.to_string().contains("输出目录里已有不同"),
        "{err}"
    );

    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn chat_backup_json_only_and_media_metadata_mode() {
    let (cluster, _payload) = seed_cluster().await;
    let (tmp, engine, _backend) = setup_engine(&cluster, AppConfig::default()).await;
    let out_dir = tmp.path().join("json-only");
    let mut opts = options(&out_dir, Some(RANGE_START), Some(RANGE_END));
    opts.export_html = false;
    opts.download_media = false;
    let summary = run_chat_backup(&engine, opts, &engine.cancel_token(), &|_| {})
        .await
        .expect("json-only export");
    assert_eq!(summary.messages, 3);
    assert_eq!(summary.media_total, 1);
    assert_eq!(summary.media_done, 0);
    assert!(summary.html_entry.is_none());
    assert!(out_dir.join("data/export.json").is_file());
    assert!(!out_dir.join("index.html").exists());
    assert!(!out_dir.join("assets/style.css").exists());
    assert!(!out_dir.join("media").exists());

    let doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out_dir.join("data/export.json")).unwrap()).unwrap();
    let messages = doc["messages"].as_array().unwrap();
    let video = messages.iter().find(|m| m["id"] == 50).unwrap();
    assert_eq!(video["media"]["kind"], "video");
    assert_eq!(video["media"]["file_name"], "clip.bin");
    assert_eq!(video["media"]["size"], 32_768);
    assert!(video["media"].get("file").is_none(), "metadata-only has no file path");
    assert_eq!(doc["stats"]["media_downloaded"], 0);
    engine.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn chat_backup_parallel_scan_covers_large_history_with_start_bound() {
    const BASE: i32 = 1_700_000_000;
    const FIRST_ID: i32 = 1000;
    const LAST_ID: i32 = 1619;
    const START_ID: i32 = 1100;

    let cluster = MockTelegramCluster::start().await;
    cluster.seed_default_e2e().await;
    for id in FIRST_ID..=LAST_ID {
        cluster
            .seed_message_rich(
                MockMessageSpec::new(CHANNEL_ID, id, format!("msg {id}")),
                MockMessageExtras {
                    date: Some(BASE + id),
                    from_id: Some(1001),
                    has_media: false,
                    ..Default::default()
                },
            )
            .await;
    }
    let (tmp, engine, _backend) = setup_engine(&cluster, AppConfig::default()).await;
    let out_dir = tmp.path().join("parallel-scan");
    let mut opts = options(&out_dir, Some(BASE + START_ID), None);
    opts.download_media = false;
    opts.export_html = false;
    let summary = run_chat_backup(&engine, opts, &engine.cancel_token(), &|_| {})
        .await
        .expect("parallel scan export");
    let expected = (LAST_ID - START_ID + 1) as usize;
    assert_eq!(summary.messages, expected);
    assert_eq!(summary.media_total, 0);

    let doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out_dir.join("data/export.json")).unwrap()).unwrap();
    let messages = doc["messages"].as_array().unwrap();
    assert_eq!(messages.len(), expected);
    let ids: Vec<i64> = messages
        .iter()
        .map(|message| message["id"].as_i64().unwrap())
        .collect();
    let expected_ids: Vec<i64> = (i64::from(START_ID)..=i64::from(LAST_ID)).collect();
    assert_eq!(ids, expected_ids, "all messages present once, sorted ascending");
    engine.shutdown().await.expect("shutdown");
}


#[tokio::test]
async fn chat_backup_retries_upload_getfile_timeout() {
    let cluster = MockTelegramCluster::start().await;
    cluster.seed_default_e2e().await;
    let payload = MockTelegramCluster::deterministic_bytes(32_768, 99);
    cluster.seed_file(5_001, payload.clone()).await;
    cluster
        .seed_message_rich(
            MockMessageSpec::new(CHANNEL_ID, 51, "timeout clip").with_file(5_001, "timeout.bin"),
            MockMessageExtras {
                date: Some(RANGE_START),
                from_id: Some(1001),
                mime_type: Some("application/octet-stream".into()),
                ..Default::default()
            },
        )
        .await;
    // First upload.getFile is rejected with Telegram's server-side file timeout (-503).
    cluster
        .faults
        .update(|faults| {
            let mut rule = GenericFaultRule::new("upload.getFile", GenericFaultAction::RpcError);
            rule.code = -503;
            rule.message = "Timeout caused by upload.getFile".to_string();
            rule.remaining = Some(1);
            faults.generic_rules.push(rule);
        })
        .await;

    let (tmp, engine, _backend) = setup_engine(&cluster, AppConfig::default()).await;
    let out_dir = tmp.path().join("timeout-retry");
    let mut opts = options(&out_dir, Some(RANGE_START), Some(RANGE_START));
    opts.export_html = false;
    let summary = run_chat_backup(&engine, opts, &engine.cancel_token(), &|_| {})
        .await
        .expect("backup should retry the timed-out chunk");
    assert_eq!(summary.media_total, 1);
    assert_eq!(summary.media_done, 1);
    assert_eq!(summary.media_failed, 0);
    assert!(summary.failed_media.is_empty());
    let doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out_dir.join("data/export.json")).unwrap()).unwrap();
    let rel = doc["messages"][0]["media"]["file"].as_str().expect("media path");
    assert_eq!(std::fs::read(out_dir.join(rel)).unwrap(), payload);
    engine.shutdown().await.expect("shutdown");
}
