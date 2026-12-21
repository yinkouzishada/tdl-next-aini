//! Offline E2E for M3: dialogs/media browsing, chat-media download, upload, forward, serve.

use std::time::Duration;

use tdl_desktop_lib::state::{
    AuthStep, DesktopState, ForwardRequest, PeerRefDto, ServeRequest, UploadRequest,
};
use tdl_testkit::{
    MockChannelSpec, MockMessageExtras, MockMessageSpec, MockTelegramCluster,
};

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
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    false
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chat_media_upload_forward_and_serve_offline() {
    let cluster = MockTelegramCluster::start().await;
    cluster.seed_default_e2e().await;
    cluster
        .configure_auth(|cfg| {
            cfg.expected_phone_code = "12345".to_string();
            cfg.user_id = 1001;
        })
        .await;
    let payload = MockTelegramCluster::deterministic_bytes(32_768, 11);
    cluster.seed_file(5000, payload.clone()).await;
    cluster
        .seed_message_rich(
            MockMessageSpec::new(2001, 50, "clip caption").with_file(5000, "clip.bin"),
            MockMessageExtras {
                mime_type: Some("video/mp4".into()),
                ..Default::default()
            },
        )
        .await;
    cluster
        .seed_channel(MockChannelSpec::broadcast(
            2002,
            200_222,
            "Dest Channel",
            Some("destchan"),
        ))
        .await;
    // A real Telegram channel access_hash is a 64-bit integer far beyond 2^53.
    // Seeding one here keeps the IPC regression covered.
    const BIG_ACCESS_HASH: i64 = 7_456_812_345_678_901_234;
    cluster
        .seed_channel(MockChannelSpec::broadcast(
            2003,
            BIG_ACCESS_HASH,
            "Big Hash Channel",
            Some("bighash"),
        ))
        .await;
    cluster
        .seed_channel_participants(2003, "recent", vec![1001])
        .await;
    cluster.seed_file(5001, vec![0x5a; 4096]).await;
    cluster
        .seed_message_rich(
            MockMessageSpec::new(2003, 10, "big hash media").with_file(5001, "big-clip.bin"),
            MockMessageExtras {
                mime_type: Some("application/octet-stream".into()),
                ..Default::default()
            },
        )
        .await;

    let dc1_port = *cluster.dc_ports().get("1").expect("mock DC1 port");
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
    state
        .login_code_start("+15550001001".to_string())
        .await
        .expect("send code");
    let step = state
        .login_code_complete("12345".to_string())
        .await
        .expect("complete");
    assert!(matches!(step, AuthStep::Success { .. }));

    // 1) dialogs: seeded channel is listed with its peer identity
    let dialogs = state.list_dialogs().await.expect("dialogs");
    let channel = dialogs
        .iter()
        .find(|d| d.title.contains("Test Channel"))
        .expect("seeded channel dialog");
    assert_eq!(channel.peer.id, 2001);
    assert_eq!(channel.username.as_deref(), Some("testchannel"));
    assert!(channel.is_broadcast);

    // 2) media page: seeded video message appears and is cached
    let page = state.list_media(channel.peer.clone(), 0).await.expect("media page");
    assert!(page.scanned >= 2, "scanned {}", page.scanned);
    assert!(!page.has_more);
    assert_eq!(page.next_before, None);
    let item = page
        .media
        .iter()
        .find(|m| m.message_id == 50)
        .expect("seeded media message");
    assert_eq!(item.kind, "video");
    assert_eq!(item.file_name, "clip.bin");
    assert_eq!(item.size, Some(32_768));
    assert_eq!(item.mime_type.as_deref(), Some("video/mp4"));
    assert_eq!(item.caption, "clip caption");

    // 3) download media from the chat into a chosen directory
    let out_dir = tmp.path().join("chat-downloads");
    let started = state
        .download_chat_media(channel.peer.clone(), 50, Some(out_dir.display().to_string()))
        .await
        .expect("start chat media download");
    assert_eq!(started.name, "clip.bin");
    let target = out_dir.join("clip.bin");
    let expected_len = payload.len();
    let arrived = wait_until(15_000, || {
        let target = target.clone();
        async move {
            std::fs::metadata(&target).map(|m| m.len() as usize).unwrap_or(0) == expected_len
        }
    })
    .await;
    assert!(arrived, "chat media download did not complete");
    assert_eq!(std::fs::read(&target).expect("read media"), payload);

    // Unknown message id fails cleanly.
    let err = state
        .download_chat_media(channel.peer.clone(), 999, None)
        .await
        .expect_err("unknown media must fail");
    assert!(err.contains("媒体信息已过期"), "{err}");

    // 3b) 64-bit peer fields must cross the JSON-based IPC wire as decimal strings.
    // Before the fix access_hash was serialized as a JSON number and JavaScript rounded
    // 7456812345678901234 to 7456812345678901000, so Telegram replied CHANNEL_INVALID.
    assert_ne!(
        BIG_ACCESS_HASH as f64 as i64, BIG_ACCESS_HASH,
        "test constant must exceed JS Number precision"
    );
    let dialogs = state.list_dialogs().await.expect("dialogs with big hash");
    let big = dialogs
        .iter()
        .find(|d| d.title == "Big Hash Channel")
        .expect("big hash channel dialog");
    assert_eq!(big.peer.id, 2003);
    assert_eq!(big.peer.access_hash, Some(BIG_ACCESS_HASH));
    let wire = serde_json::to_value(big).expect("serialize dialog");
    assert!(
        wire["peer"]["id"].is_string(),
        "peer.id must be a string on the wire: {wire}"
    );
    assert_eq!(
        wire["peer"]["access_hash"].as_str(),
        Some(BIG_ACCESS_HASH.to_string().as_str()),
        "access_hash must be a decimal string on the wire: {wire}"
    );
    let round_trip: PeerRefDto =
        serde_json::from_str(&serde_json::to_string(&big.peer).expect("serialize peer"))
            .expect("deserialize peer");
    assert_eq!(round_trip.access_hash, Some(BIG_ACCESS_HASH));
    let big_page = state
        .list_media(round_trip, 0)
        .await
        .expect("media page on big hash channel");
    assert!(
        big_page
            .media
            .iter()
            .any(|m| m.message_id == 10 && m.file_name == "big-clip.bin"),
        "big hash channel media missing: {:?}",
        big_page.media
    );

    // 4) upload a local file to the channel
    let src_file = tmp.path().join("note.txt");
    std::fs::write(&src_file, b"hello upload body").expect("write source");
    let up_started = state
        .start_upload(UploadRequest {
            paths: vec![src_file.display().to_string()],
            chat: Some("testchannel".to_string()),
            topic_id: None,
            caption: Some("hello caption".to_string()),
            photo: false,
            group: false,
            remove: false,
            restart: false,
            include_exts: Vec::new(),
            exclude_exts: Vec::new(),
        })
        .await
        .expect("start upload");
    assert_eq!(up_started.job_id, "up-1");
    let mut up_payload = None;
    for _ in 0..75 {
        if let Some(p) = state.get_upload_job(up_started.job_id.clone()).await {
            up_payload = Some(p);
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let up = up_payload.expect("upload finished in time");
    assert!(up.ok, "upload failed: {:?}", up.error);
    assert_eq!(up.uploaded.len(), 1);
    assert_eq!(up.uploaded[0].source_path, src_file.display().to_string());
    assert!(!up.uploaded[0].sent_message_ids.is_empty());
    assert!(src_file.exists(), "source kept without --rm");

    // 5) forward: dry-run preview then a real direct forward to the second channel
    let dry = state
        .start_forward(ForwardRequest {
            from: vec!["https://t.me/c/2001/50".to_string()],
            to: Some("destchan".to_string()),
            topic_id: None,
            edit: None,
            mode: None,
            silent: false,
            single: false,
            desc: false,
            drop_author: false,
            drop_captions: false,
            dry_run: true,
        })
        .await
        .expect("start dry forward");
    let mut dry_payload = None;
    for _ in 0..75 {
        if let Some(p) = state.get_forward_job(dry.job_id.clone()).await {
            dry_payload = Some(p);
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let dry = dry_payload.expect("dry forward finished");
    assert!(dry.ok, "dry forward failed: {:?}", dry.error);
    assert_eq!(dry.dry_run_count, 1);
    assert_eq!(dry.dry_run_items.len(), 1);
    assert_eq!(dry.dry_run_items[0].to_peer_id, 2002);
    assert_eq!(dry.dry_run_items[0].message_ids, vec![50]);
    assert!(dry.sent_message_ids.is_empty());
    assert!(dry.forwarded_count == 0 && dry.cloned_count == 0);

    let real = state
        .start_forward(ForwardRequest {
            from: vec!["https://t.me/c/2001/50".to_string()],
            to: Some("destchan".to_string()),
            topic_id: None,
            edit: None,
            mode: Some("direct".to_string()),
            silent: false,
            single: false,
            desc: false,
            drop_author: false,
            drop_captions: false,
            dry_run: false,
        })
        .await
        .expect("start real forward");
    let mut real_payload = None;
    for _ in 0..75 {
        if let Some(p) = state.get_forward_job(real.job_id.clone()).await {
            real_payload = Some(p);
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let real = real_payload.expect("forward finished");
    assert!(real.ok, "forward failed: {:?}", real.error);
    assert!(
        real.forwarded_count + real.cloned_count >= 1,
        "forwarded {} cloned {}",
        real.forwarded_count,
        real.cloned_count
    );
    assert!(!real.sent_message_ids.is_empty());

    // 6) local serve streaming: starts on an ephemeral loopback port, then stops
    let info = state
        .start_serve(ServeRequest {
            sources: vec!["https://t.me/c/2001/50".to_string()],
            port: Some(0),
            takeout: false,
        })
        .await
        .expect("serve start");
    assert!(info.url.starts_with("http://127.0.0.1:"), "{}", info.url);
    assert!(info.port > 0);
    assert!(!info.token.is_empty());
    assert_eq!(info.allowlist_count, 1);
    assert_eq!(info.namespace, "default");
    let status = state.get_serve_info().expect("serve info present");
    assert_eq!(status.port, info.port);
    let dup = state
        .start_serve(ServeRequest {
            sources: vec!["https://t.me/c/2001/50".to_string()],
            port: None,
            takeout: false,
        })
        .await
        .expect_err("second serve must be rejected");
    assert!(dup.contains("已有推流会话"), "{dup}");
    state.stop_serve().await.expect("serve stop");
    assert!(state.get_serve_info().is_none());
}
