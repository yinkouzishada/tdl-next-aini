//! Desktop runtime state: owns the embedded headless `tdl-engine` and exposes
//! login, account and chat operations as serializable DTOs.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tdl_core::{AppConfig, AppProfile, Namespace};
use tdl_engine::{
    AccountSummary, CancelToken, ChatDialogRecord, DownloadOptions, EngineConfig, EngineError,
    EngineHandle, LoginStepOutcome, OpenNamespaceOptions, QrStepOutcome, TdataImportOptions,
    TdataInspection, TwoFactorChallenge, inspect_tdata,
};
use tdl_protocol::{CodeToken, GrammersBackend};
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
        let base_profile = app.app_profile.clone();
        let ntp = app.ntp_server.clone();
        let cfg = EngineConfig::from_app_config(app)
            .map_err(|e| map_err("引擎配置无效", e))?;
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
        let (engine, backend) = inner
            .engine
            .reopen_for_namespace(target, &self.base_profile, self.ntp.clone(), &inner.cancel)
            .await
            .map_err(|e| map_err("切换账号失败", e))?;
        let old_engine = std::mem::replace(&mut inner.engine, Arc::new(engine));
        let old_backend = std::mem::replace(&mut inner.backend, backend);
        inner.namespace = target.clone();
        inner.pending = PendingAuth::default();
        self.restart_bridge(&inner.engine);
        old_backend.shutdown().await;
        if let Ok(handle) = Arc::try_unwrap(old_engine) {
            let _ = handle.shutdown().await;
        }
        Ok(())
    }

    pub async fn logout_current(&self) -> Result<BootstrapInfo, String> {
        self.ensure_ready()?;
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
