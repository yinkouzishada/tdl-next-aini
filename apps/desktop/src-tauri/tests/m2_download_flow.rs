//! Offline E2E for the M2 "new download" backend: preview, start job, poll outcome.

use std::time::Duration;

use tdl_desktop_lib::state::{AuthStep, DesktopState, DownloadRequest};
use tdl_testkit::{MockMessageSpec, MockTelegramCluster};

fn request(sources: Vec<String>, dir: String) -> DownloadRequest {
    DownloadRequest {
        sources,
        dir: Some(dir),
        template: None,
        include_exts: Vec::new(),
        exclude_exts: Vec::new(),
        mime_filters: Vec::new(),
        min_size: None,
        max_size: None,
        rewrite_ext: false,
        skip_same: false,
        desc: false,
        takeout: false,
        group: false,
        restart: false,
        overwrite: false,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_then_download_seeded_mock_file() {
    let cluster = MockTelegramCluster::start().await;
    cluster.seed_default_e2e().await;
    cluster
        .configure_auth(|cfg| {
            cfg.expected_phone_code = "12345".to_string();
            cfg.user_id = 1001;
        })
        .await;

    let payload = MockTelegramCluster::deterministic_bytes(32_768, 7);
    cluster.seed_file(5000, payload.clone()).await;
    cluster
        .seed_message(MockMessageSpec::new(2001, 50, "file item").with_file(5000, "payload.bin"))
        .await;

    let ports = cluster.dc_ports();
    let dc1_port = *ports.get("1").expect("mock DC1 port");
    let tmp = tempfile::tempdir().expect("tempdir");

    // SAFETY: single test in this binary; environment is set before the engine opens.
    unsafe {
        std::env::set_var("TDLN_DATA_DIR", tmp.path().join("state"));
        std::env::set_var("TDLN_MTPROTO_ENDPOINT", format!("127.0.0.1:{dc1_port}"));
        std::env::set_var("TDLN_TEST_DC_PUBKEY", cluster.dc_public_key_pem());
        std::env::set_var("TDLN_NO_SYSTEM_PROXY", "1");
        std::env::remove_var("TDLN_PROXY");
        std::env::remove_var("TDLN_NS");
        std::env::remove_var("TDLN_DOWNLOAD_DIR");
    }

    let state = DesktopState::open().await;

    // sign in with the code flow (mock accepts "12345")
    let sent = state
        .login_code_start("+15550001001".to_string())
        .await
        .expect("send code");
    assert!(matches!(sent, AuthStep::CodeSent));
    let step = state
        .login_code_complete("12345".to_string())
        .await
        .expect("complete");
    assert!(matches!(step, AuthStep::Success { .. }));

    let defaults = state.download_defaults().await.expect("defaults");
    assert!(defaults.signed_in);
    assert_eq!(defaults.namespace, "default");
    assert_eq!(defaults.data_dir, tmp.path().join("state").display().to_string());
    assert!(!defaults.default_dir.is_empty());
    assert!(!defaults.template.is_empty());

    let url = "https://t.me/c/2001/50".to_string();

    // 1) preview with an uppercase extension filter resolves the file and normalizes the filter
    let mut filtered = request(vec![url.clone()], tmp.path().join("out-preview").display().to_string());
    filtered.include_exts = vec!["BIN".to_string()];
    let preview = state.preview_download(filtered).await.expect("preview");
    assert_eq!(preview.items.len(), 1, "one planned item");
    assert_eq!(preview.items[0].peer_id, 2001);
    assert_eq!(preview.items[0].message_id, 50);
    assert_eq!(preview.items[0].total_bytes, Some(32_768));
    assert!(
        preview.items[0].destination.ends_with("payload.bin"),
        "destination {}",
        preview.items[0].destination
    );
    // preview must not create the destination file
    assert!(!std::path::Path::new(&preview.items[0].destination).exists());

    // 2) exclusion filters everything out
    let mut excluded = request(vec![url.clone()], tmp.path().join("out-preview2").display().to_string());
    excluded.include_exts = vec!["jpg".to_string()];
    let preview_empty = state.preview_download(excluded).await.expect("preview empty");
    assert!(preview_empty.items.is_empty());
    assert_eq!(preview_empty.skipped_filtered, 1);

    // 3) conflicting include/exclude is rejected client-side (no RPC)
    let mut conflict = request(vec![url.clone()], "unused".to_string());
    conflict.include_exts = vec!["bin".to_string()];
    conflict.exclude_exts = vec!["bin".to_string()];
    let err = state.preview_download(conflict).await.expect_err("conflict");
    assert!(err.contains("不能同时使用"), "{err}");

    // 4) start the job and poll until it completes
    let out_dir = tmp.path().join("out-download");
    let started = state
        .start_download(request(vec![url.clone()], out_dir.display().to_string()))
        .await
        .expect("start download");
    assert_eq!(started.job_id, "dl-1");

    let mut finished = None;
    for _ in 0..150 {
        if let Some(payload) = state.get_download_job(started.job_id.clone()).await {
            finished = Some(payload);
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let finished = finished.expect("job should finish within 30s");
    assert!(finished.ok, "download failed: {:?}", finished.error);
    assert_eq!(finished.completed.len(), 1);
    let done = &finished.completed[0];
    assert_eq!(done.total_bytes, 32_768);
    let path = std::path::Path::new(&done.destination);
    assert!(path.exists(), "destination {} missing", done.destination);
    assert_eq!(std::fs::read(path).expect("read download"), payload);
    assert!(finished.failed.is_empty());

    // 5) second run with skip_same skips the already downloaded file
    let mut again = request(vec![url], out_dir.display().to_string());
    again.skip_same = true;
    let second = state.start_download(again).await.expect("second start");
    let mut second_done = None;
    for _ in 0..100 {
        if let Some(payload) = state.get_download_job(second.job_id.clone()).await {
            second_done = Some(payload);
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let second_done = second_done.expect("second job should finish");
    assert!(second_done.ok);
    assert!(second_done.completed.is_empty());
    assert_eq!(second_done.skipped_existing, 1);
}
