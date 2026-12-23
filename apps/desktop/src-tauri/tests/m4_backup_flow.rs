//! Offline E2E for the desktop backup-export commands (state layer).

use std::time::Duration;

use tdl_desktop_lib::state::{AuthStep, BackupRequest, DesktopState, PeerRefDto};
use tdl_testkit::{MockMessageExtras, MockMessageSpec, MockTelegramCluster};

async fn wait_until<F, Fut>(timeout_ms: u64, mut check: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_millis(timeout_ms) {
        if check().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    false
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desktop_chat_backup_job_runs_completes_and_persists() {
    let cluster = MockTelegramCluster::start().await;
    cluster.seed_default_e2e().await;
    cluster
        .configure_auth(|cfg| {
            cfg.expected_phone_code = "12345".to_string();
            cfg.user_id = 1001;
        })
        .await;
    let payload = MockTelegramCluster::deterministic_bytes(32_768, 21);
    cluster.seed_file(5_000, payload.clone()).await;
    cluster
        .seed_message_rich(
            MockMessageSpec::new(2001, 50, "clip caption").with_file(5_000, "clip.bin"),
            MockMessageExtras {
                mime_type: Some("video/mp4".into()),
                from_id: Some(1001),
                ..Default::default()
            },
        )
        .await;
    cluster
        .seed_message_rich(
            MockMessageSpec::new(2001, 51, "hello backup"),
            MockMessageExtras {
                from_id: Some(1001),
                has_media: false,
                ..Default::default()
            },
        )
        .await;

    let dc1_port = *cluster.dc_ports().get("1").expect("mock DC1 port");
    let tmp = tempfile::tempdir().expect("tempdir");
    // SAFETY: single test in this binary; environment is set before the state opens.
    unsafe {
        std::env::set_var("TDLN_DATA_DIR", tmp.path().join("state"));
        std::env::set_var("TDLN_MTPROTO_ENDPOINT", format!("127.0.0.1:{dc1_port}"));
        std::env::set_var("TDLN_TEST_DC_PUBKEY", cluster.dc_public_key_pem());
        std::env::set_var("TDLN_NO_SYSTEM_PROXY", "1");
        std::env::remove_var("TDLN_PROXY");
        std::env::remove_var("TDLN_NS");
        std::env::remove_var("TDLN_DOWNLOAD_DIR");
        std::env::remove_var("TDLN_EXPORT_DIR");
    }

    let state = DesktopState::open().await;
    state
        .login_code_start("+15550001001".to_string())
        .await
        .expect("send code");
    let step = state
        .login_code_complete("12345".to_string())
        .await
        .expect("complete login");
    assert!(matches!(step, AuthStep::Success { .. }));

    let defaults = state.backup_defaults().await.expect("backup defaults");
    assert!(defaults.signed_in);
    assert!(defaults.default_dir.contains("TDL Next Export"), "{}", defaults.default_dir);

    let dialogs = state.list_dialogs().await.expect("dialogs");
    let channel = dialogs
        .iter()
        .find(|d| d.peer.id == 2001)
        .expect("seeded channel dialog");

    // Validation is enforced before any job is created.
    let bad_format = state
        .start_backup_export(BackupRequest {
            peer: PeerRefDto::from(channel.peer.clone()),
            chat_title: Some(channel.title.clone()),
            chat_username: channel.username.clone(),
            chat_type: Some("channel".into()),
            start: None,
            end: None,
            export_html: false,
            export_json: false,
            download_media: false,
            output_dir: None,
        })
        .await
        .expect_err("no format must fail");
    assert!(bad_format.contains("至少选择一种导出格式"), "{bad_format}");
    let bad_range = state
        .start_backup_export(BackupRequest {
            peer: PeerRefDto::from(channel.peer.clone()),
            chat_title: Some(channel.title.clone()),
            chat_username: channel.username.clone(),
            chat_type: Some("channel".into()),
            start: Some(2_000),
            end: Some(1_000),
            export_html: true,
            export_json: false,
            download_media: false,
            output_dir: None,
        })
        .await
        .expect_err("reversed range must fail");
    assert!(bad_range.contains("开始时间不能晚于结束时间"), "{bad_range}");
    assert!(state.list_backup_jobs().is_empty());

    // Start a real export into a custom root, using a title with Windows-forbidden chars.
    let raw_title = "Test/Channel: 测试?*\"<>| 频道";
    let expected_dir_prefix = "Test Channel 测试 频道_";
    let export_root = tmp.path().join("exports");
    let job = state
        .start_backup_export(BackupRequest {
            peer: PeerRefDto::from(channel.peer.clone()),
            chat_title: Some(raw_title.to_string()),
            chat_username: channel.username.clone(),
            chat_type: Some("channel".into()),
            start: None,
            end: None,
            export_html: true,
            export_json: true,
            download_media: true,
            output_dir: Some(export_root.display().to_string()),
        })
        .await
        .expect("start backup export");
    assert_eq!(job.state, "running");
    assert!(job.output_dir.starts_with(&export_root.display().to_string()), "{}", job.output_dir);
    let folder_name = std::path::Path::new(&job.output_dir)
        .file_name()
        .and_then(|name| name.to_str())
        .expect("export folder name");
    assert!(
        folder_name.starts_with(expected_dir_prefix),
        "sanitized folder name was {folder_name:?}"
    );
    assert!(
        !folder_name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']),
        "sanitized folder name kept forbidden characters: {folder_name:?}"
    );

    let finished = wait_until(20_000, || {
        let state = &state;
        let job_id = job.id.clone();
        async move {
            state
                .list_backup_jobs()
                .into_iter()
                .find(|j| j.id == job_id)
                .is_some_and(|j| j.state == "completed" || j.state == "failed")
        }
    })
    .await;
    assert!(finished, "backup job did not reach a terminal state");
    let done = state
        .list_backup_jobs()
        .into_iter()
        .find(|j| j.id == job.id)
        .expect("job record");
    assert_eq!(done.state, "completed", "error: {:?}", done.error);
    assert_eq!(done.messages, 3, "default #10 plus seeded #50/#51");
    assert_eq!(done.media_total, 1);
    assert_eq!(done.media_done, 1);
    assert_eq!(done.media_failed, 0);
    assert!(done.failed_media.is_empty());

    let out_dir = std::path::PathBuf::from(&done.output_dir);
    assert!(done.html_entry.as_deref().is_some_and(|p| p.ends_with("index.html")));
    assert!(done.json_path.as_deref().is_some_and(|p| p.ends_with("export.json")));
    assert!(out_dir.join("index.html").is_file());
    assert!(out_dir.join("page_0001.html").is_file());
    assert!(out_dir.join("assets/style.css").is_file());
    assert!(out_dir.join("data/export.json").is_file());
    assert!(!out_dir.join(".tdln-export").exists());

    let doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out_dir.join("data/export.json")).unwrap()).unwrap();
    assert_eq!(doc["schema"], "tdl-next.chat-backup");
    assert_eq!(doc["chat"]["title"], raw_title);
    assert_eq!(doc["chat"]["id"], "2001");
    let messages = doc["messages"].as_array().unwrap();
    let ids: Vec<i64> = messages.iter().map(|m| m["id"].as_i64().unwrap()).collect();
    assert_eq!(ids, vec![10, 50, 51], "default seeded message #10 plus #50/#51");
    let video = messages.iter().find(|m| m["id"] == 50).unwrap();
    assert_eq!(video["media"]["kind"], "video");
    let rel = video["media"]["file"].as_str().expect("media file path");
    assert_eq!(std::fs::read(out_dir.join(rel)).unwrap(), payload);
    let html = std::fs::read_to_string(out_dir.join("page_0001.html")).unwrap();
    assert!(html.contains("clip.bin"));
    assert!(html.contains("hello backup"));

    // Registry persists to <data_dir>/backups.json.
    let registry = std::fs::read_to_string(tmp.path().join("state").join("backups.json")).unwrap();
    assert!(registry.contains(&job.id), "{registry}");

    // Removing the record keeps exported files on disk.
    state.remove_backup_job(job.id.clone()).expect("remove job");
    assert!(state.list_backup_jobs().is_empty());
    assert!(out_dir.join("index.html").is_file());
    let err = state
        .remove_backup_job(job.id.clone())
        .expect_err("removing twice must error");
    assert!(err.contains("不存在"), "{err}");
}
