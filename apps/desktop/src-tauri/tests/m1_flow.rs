//! Offline end-to-end check for the M1 desktop state layer against the in-repo
//! mock Telegram cluster (no network, no real account).

use tdl_desktop_lib::state::{AuthStep, DesktopState};
use tdl_testkit::MockTelegramCluster;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn code_login_lists_accounts_and_chats_then_logs_out() {
    let cluster = MockTelegramCluster::start().await;
    cluster.seed_default_e2e().await;
    cluster
        .configure_auth(|cfg| {
            cfg.expected_phone_code = "12345".to_string();
            cfg.user_id = 1001;
        })
        .await;

    let ports = cluster.dc_ports();
    let dc1_port = *ports.get("1").expect("mock DC1 port");
    let tmp = tempfile::tempdir().expect("tempdir");

    // SAFETY: this test binary contains a single test and sets the environment before
    // the desktop state opens its engine; nothing else runs concurrently.
    unsafe {
        std::env::set_var("TDLN_DATA_DIR", tmp.path());
        std::env::set_var("TDLN_MTPROTO_ENDPOINT", format!("127.0.0.1:{dc1_port}"));
        std::env::set_var("TDLN_TEST_DC_PUBKEY", cluster.dc_public_key_pem());
        std::env::set_var("TDLN_NO_SYSTEM_PROXY", "1");
        std::env::remove_var("TDLN_PROXY");
        std::env::remove_var("TDLN_NS");
    }

    let state = DesktopState::open().await;

    let boot = state.bootstrap().await.expect("engine should bootstrap");
    assert!(!boot.signed_in, "fresh data dir must start signed out");
    assert!(boot.accounts.is_empty());
    assert_eq!(boot.namespace, "default");

    // 1) phone code login
    let sent = state
        .login_code_start("+15550001001".to_string())
        .await
        .expect("code request");
    assert!(matches!(sent, AuthStep::CodeSent));

    let step = state
        .login_code_complete("12345".to_string())
        .await
        .expect("code completion");
    match step {
        AuthStep::Success { session } => {
            assert_eq!(session.namespace, "default");
            assert_eq!(session.user_id, 1001);
            assert_eq!(session.username.as_deref(), Some("mockuser"));
            assert_eq!(session.first_name.as_deref(), Some("Mock"));
        }
        other => panic!("expected success, got {other:?}"),
    }

    // 2) accounts are listed and the namespace is signed in
    let boot = state.bootstrap().await.expect("bootstrap after login");
    assert!(boot.signed_in);
    assert_eq!(boot.accounts.len(), 1);
    let account = &boot.accounts[0];
    assert!(account.is_current);
    assert_eq!(account.namespace, "default");
    assert_eq!(account.user_id, Some(1001));
    assert_eq!(account.username.as_deref(), Some("mockuser"));

    // 3) chats list resolves seeded dialogs
    let payload = state.list_chats().await.expect("chat list");
    assert_eq!(payload.namespace, "default");
    assert!(
        payload
            .chats
            .iter()
            .any(|c| c.visible_name.contains("Test Channel")),
        "expected seeded channel in chat list, got {:?}",
        payload.chats.iter().map(|c| &c.visible_name).collect::<Vec<_>>()
    );

    // 4) logout revokes the session and clears the account list
    let boot = state.logout_current().await.expect("logout");
    assert!(!boot.signed_in);
    assert!(boot.accounts.is_empty());
}
