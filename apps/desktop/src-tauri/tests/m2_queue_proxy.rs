//! Offline E2E for M2 part 2: queue/history listing, task id validation and proxy settings.

use std::time::Duration;

use tdl_desktop_lib::state::{AuthStep, DesktopState, DownloadRequest, TransferRecordsQuery};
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
async fn queue_history_and_proxy_settings_offline() {
    let cluster = MockTelegramCluster::start().await;
    cluster.seed_default_e2e().await;
    cluster
        .configure_auth(|cfg| {
            cfg.expected_phone_code = "12345".to_string();
            cfg.user_id = 1001;
        })
        .await;
    let payload = MockTelegramCluster::deterministic_bytes(16_384, 3);
    cluster.seed_file(5000, payload.clone()).await;
    cluster
        .seed_message(MockMessageSpec::new(2001, 50, "queue item").with_file(5000, "queue.bin"))
        .await;

    let dc1_port = *cluster.dc_ports().get("1").expect("mock DC1 port");
    let tmp = tempfile::tempdir().expect("tempdir");
    let data_dir = tmp.path().join("state");
    // SAFETY: single test in this binary; environment is set before the engine opens.
    unsafe {
        std::env::set_var("TDLN_DATA_DIR", &data_dir);
        std::env::set_var("TDLN_MTPROTO_ENDPOINT", format!("127.0.0.1:{dc1_port}"));
        std::env::set_var("TDLN_TEST_DC_PUBKEY", cluster.dc_public_key_pem());
        std::env::set_var("TDLN_NO_SYSTEM_PROXY", "1");
        std::env::remove_var("TDLN_PROXY");
        std::env::remove_var("TDLN_NS");
        std::env::remove_var("TDLN_DOWNLOAD_DIR");
    }

    let state = DesktopState::open().await;
    state
        .login_code_start("+15550001001".to_string())
        .await
        .expect("send code");
    let step = state
        .login_code_complete("12345".to_string())
        .await
        .expect("complete");
    assert!(matches!(step, AuthStep::Success { .. }));

    // Empty queue before downloading anything.
    let before = state.list_transfers().await.expect("empty transfers");
    assert!(before.tasks.is_empty());
    assert!(before.history.is_empty());

    // Run one download to completion.
    let out_dir = tmp.path().join("out");
    let started = state
        .start_download(request(
            vec!["https://t.me/c/2001/50".to_string()],
            out_dir.display().to_string(),
        ))
        .await
        .expect("start download");
    let mut finished = None;
    for _ in 0..150 {
        if let Some(payload) = state.get_download_job(started.job_id.clone()).await {
            finished = Some(payload);
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let finished = finished.expect("download finished in time");
    assert!(finished.ok, "download failed: {:?}", finished.error);

    // History now contains the completed entry, queue is empty.
    let after = state.list_transfers().await.expect("transfers after download");
    assert_eq!(after.namespace, "default");
    assert!(after.tasks.is_empty(), "no unfinished tasks left: {:?}", after.tasks);
    assert_eq!(after.history.len(), 1);
    let entry = &after.history[0];
    assert_eq!(entry.kind, "Download");
    assert_eq!(entry.final_state, "Completed");
    assert_eq!(entry.total_bytes, 16_384);
    let dest = entry.destination.clone().expect("destination recorded");
    assert!(dest.ends_with("queue.bin"), "{dest}");
    assert!(std::path::Path::new(&dest).exists());
    assert_eq!(std::fs::read(&dest).expect("read"), payload);

    // Paginated grouped records: completed history page is populated, queue groups are empty.
    let completed_page = state
        .list_transfer_records(TransferRecordsQuery {
            category: Some("completed".to_string()),
            page: Some(1),
            page_size: Some(30),
        })
        .await
        .expect("completed page");
    assert_eq!(completed_page.category, "completed");
    assert_eq!(completed_page.total, 1);
    assert_eq!(completed_page.history.len(), 1);
    assert_eq!(completed_page.history[0].final_state, "Completed");
    assert!(completed_page.tasks.is_empty());
    assert_eq!(completed_page.counts.completed, 1);
    assert_eq!(completed_page.counts.failed, 0);
    assert_eq!(completed_page.counts.active, 0);

    let active_page = state
        .list_transfer_records(TransferRecordsQuery {
            category: Some("active".to_string()),
            page: Some(1),
            page_size: Some(30),
        })
        .await
        .expect("active page");
    assert_eq!(active_page.total, 0);
    assert!(active_page.tasks.is_empty());

    let failed_page = state
        .list_transfer_records(TransferRecordsQuery {
            category: Some("failed".to_string()),
            page: Some(1),
            page_size: Some(50),
        })
        .await
        .expect("failed page");
    assert_eq!(failed_page.total, 0);
    assert!(failed_page.tasks.is_empty());

    // Task control input validation.
    assert!(state.resume_transfer("not-a-task-id".to_string()).await.is_err());
    assert!(state.pause_transfer("not-a-task-id".to_string()).await.is_err());
    assert!(state.cancel_transfer("not-a-task-id".to_string()).await.is_err());

    // Network settings: defaults follow the (unset) environment, i.e. direct.
    let net = state.get_network_settings().await.expect("network settings");
    assert_eq!(net.mode, "auto");
    assert!(net.env_proxy.contains("直连"), "{}", net.env_proxy);
    assert!(net.effective.contains("直连"), "{}", net.effective);
    assert_eq!(net.namespace, "default");
    assert_eq!(net.data_dir, data_dir.display().to_string());
    assert_eq!(net.threads, 4);

    // Invalid proxy is rejected without touching the engine.
    let err = state
        .set_network_proxy("not-a-proxy-url".to_string())
        .await
        .expect_err("invalid proxy must fail");
    assert!(err.contains("代理地址无效"), "{err}");

    // Direct mode persists and keeps the engine usable.
    let direct = state.set_network_proxy("direct".to_string()).await.expect("direct");
    assert_eq!(direct.mode, "direct");
    assert!(direct.effective.contains("直连"), "{}", direct.effective);
    let saved = std::fs::read_to_string(data_dir.join("desktop.json")).expect("desktop.json");
    assert!(saved.contains("direct"), "{saved}");
    let chats = state.list_chats().await.expect("chats after proxy rebuild");
    assert!(chats.chats.iter().any(|c| c.visible_name.contains("Test Channel")));

    // Manual proxy: saved and reported as effective.
    let manual = state
        .set_network_proxy("socks5://127.0.0.1:1080".to_string())
        .await
        .expect("manual proxy");
    assert_eq!(manual.mode, "manual");
    assert_eq!(manual.url, "socks5://127.0.0.1:1080");
    assert!(manual.effective.contains("SOCKS5"), "{}", manual.effective);
    assert!(manual.effective.contains("127.0.0.1:1080"), "{}", manual.effective);
    let saved = std::fs::read_to_string(data_dir.join("desktop.json")).expect("desktop.json");
    assert!(saved.contains("socks5://127.0.0.1:1080"), "{saved}");

    // Back to environment-following mode.
    let auto = state.set_network_proxy(String::new()).await.expect("auto");
    assert_eq!(auto.mode, "auto");
    assert!(auto.effective.contains("直连"), "{}", auto.effective);
    let chats = state.list_chats().await.expect("chats after auto restore");
    assert!(!chats.chats.is_empty());

    // Transfer tuning defaults, validation, persistence and engine rebuild.
    let tuning = state.get_transfer_settings().await.expect("transfer settings");
    assert_eq!(tuning.threads, 4);
    assert_eq!(tuning.limit, 2);
    assert_eq!(tuning.pool_size, 8);
    assert!(tuning.adaptive);
    assert_eq!(tuning.default_threads, 4);
    assert_eq!(tuning.chunk_size, 524_288);

    let err = state
        .set_transfer_settings(0, 2, 8, true)
        .await
        .expect_err("zero threads must be rejected");
    assert!(err.contains("1–64"), "{err}");

    let applied = state
        .set_transfer_settings(8, 3, 16, false)
        .await
        .expect("apply tuning");
    assert_eq!(applied.threads, 8);
    assert_eq!(applied.limit, 3);
    assert_eq!(applied.pool_size, 16);
    assert!(!applied.adaptive);
    let net = state.get_network_settings().await.expect("net after tuning");
    assert_eq!(net.threads, 8);
    assert_eq!(net.limit, 3);
    assert_eq!(net.pool_size, 16);
    let saved = std::fs::read_to_string(data_dir.join("desktop.json")).expect("desktop.json");
    assert!(saved.contains("\"threads\": 8"), "{saved}");
    assert!(saved.contains("\"adaptive\": false"), "{saved}");
    let chats = state.list_chats().await.expect("chats after tuning rebuild");
    assert!(!chats.chats.is_empty());

    // Tuning survives a proxy change (both share desktop.json).
    let direct = state.set_network_proxy("direct".to_string()).await.expect("direct again");
    assert_eq!(direct.threads, 8);
    let tuning = state.get_transfer_settings().await.expect("tuning after proxy");
    assert_eq!(tuning.limit, 3);
    assert!(!tuning.adaptive);
    let saved = std::fs::read_to_string(data_dir.join("desktop.json")).expect("desktop.json");
    assert!(saved.contains("\"pool_size\": 16"), "{saved}");

    // Bare channel/channel-id links get a localized hint instead of the raw parse error.
    for (link, expected) in [
        ("https://t.me/qdx77", "@qdx77"),
        ("t.me/qdx77/", "频道/群组主页链接"),
        ("https://t.me/c/1234567890", "缺少消息 ID"),
    ] {
        let err = state
            .preview_download(request(vec![link.to_string()], out_dir.display().to_string()))
            .await
            .expect_err("bare channel link must be rejected");
        assert!(err.contains(expected), "{link}: {err}");
        let err = state
            .start_download(request(vec![link.to_string()], out_dir.display().to_string()))
            .await
            .expect_err("bare channel link must be rejected on start");
        assert!(err.contains(expected), "{link}: {err}");
    }
}
