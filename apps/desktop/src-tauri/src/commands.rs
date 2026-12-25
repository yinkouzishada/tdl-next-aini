//! Tauri command surface for the M1 milestone: accounts, login, chats.

use tauri::{AppHandle, Emitter, State};

use crate::state::{
    ActionStartedDto, AuthStep, BackupDefaultsDto, BackupJobRecord, BackupRequest, BootstrapInfo,
    ChatsPayload, DesktopState, DialogDto, DownloadDefaultsDto, DownloadFinishedPayload,
    DownloadPreviewDto, DownloadRequest, ForwardFinishedPayload, ForwardRequest, MediaPageDto,
    MediaStartedDto, NetworkSettingsDto, PeerRefDto, PreparedDto, ResumeTransferDto, ServeInfoDto,
    RetryFailedTransfersDto, ServeRequest, StartDownloadDto, TdataInspectDto, TransferRecordsDto,
    TransferRecordsQuery, TransferSettingsDto, TransferSettingsUpdate, TransfersPayload,
    UploadFinishedPayload, UploadRequest,
};

fn emit_session_changed(app: &AppHandle) {
    let _ = app.emit("session://changed", ());
}

#[tauri::command]
pub async fn get_bootstrap(state: State<'_, DesktopState>) -> Result<BootstrapInfo, String> {
    state.bootstrap().await
}

#[tauri::command]
pub async fn switch_account(
    app: AppHandle,
    state: State<'_, DesktopState>,
    namespace: String,
) -> Result<BootstrapInfo, String> {
    let info = state.switch_account(namespace).await?;
    emit_session_changed(&app);
    Ok(info)
}

#[tauri::command]
pub async fn logout_current(
    app: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<BootstrapInfo, String> {
    let info = state.logout_current().await?;
    emit_session_changed(&app);
    Ok(info)
}

#[tauri::command]
pub async fn login_prepare(
    state: State<'_, DesktopState>,
    namespace: String,
) -> Result<PreparedDto, String> {
    state.login_prepare(namespace).await
}

#[tauri::command]
pub async fn login_code_start(
    state: State<'_, DesktopState>,
    phone: String,
) -> Result<AuthStep, String> {
    state.login_code_start(phone).await
}

#[tauri::command]
pub async fn login_code_complete(
    app: AppHandle,
    state: State<'_, DesktopState>,
    code: String,
) -> Result<AuthStep, String> {
    let step = state.login_code_complete(code).await?;
    if matches!(step, AuthStep::Success { .. }) {
        emit_session_changed(&app);
    }
    Ok(step)
}

#[tauri::command]
pub async fn login_qr_step(
    app: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<AuthStep, String> {
    let step = state.login_qr_step().await?;
    if matches!(step, AuthStep::Success { .. }) {
        emit_session_changed(&app);
    }
    Ok(step)
}

#[tauri::command]
pub async fn login_password(
    app: AppHandle,
    state: State<'_, DesktopState>,
    password: String,
) -> Result<AuthStep, String> {
    let step = state.login_password(password).await?;
    if matches!(step, AuthStep::Success { .. }) {
        emit_session_changed(&app);
    }
    Ok(step)
}

#[tauri::command]
pub async fn login_cancel(state: State<'_, DesktopState>) -> Result<(), String> {
    state.login_cancel().await
}

#[tauri::command]
pub async fn inspect_desktop(
    state: State<'_, DesktopState>,
    path: Option<String>,
    passcode: String,
) -> Result<TdataInspectDto, String> {
    state.inspect_desktop(path, passcode).await
}

#[tauri::command]
pub async fn import_desktop(
    app: AppHandle,
    state: State<'_, DesktopState>,
    path: Option<String>,
    passcode: String,
    account_index: Option<u32>,
    user_id: Option<i64>,
    logout_desktop: bool,
) -> Result<AuthStep, String> {
    let step = state
        .import_desktop(path, passcode, account_index, user_id, logout_desktop)
        .await?;
    if matches!(step, AuthStep::Success { .. }) {
        emit_session_changed(&app);
    }
    Ok(step)
}

#[tauri::command]
pub async fn list_chats(state: State<'_, DesktopState>) -> Result<ChatsPayload, String> {
    state.list_chats().await
}

#[tauri::command]
pub async fn get_download_defaults(state: State<'_, DesktopState>) -> Result<DownloadDefaultsDto, String> {
    state.download_defaults().await
}

#[tauri::command]
pub async fn preview_download(
    state: State<'_, DesktopState>,
    req: DownloadRequest,
) -> Result<DownloadPreviewDto, String> {
    state.preview_download(req).await
}

#[tauri::command]
pub async fn start_download(
    state: State<'_, DesktopState>,
    req: DownloadRequest,
) -> Result<StartDownloadDto, String> {
    state.start_download(req).await
}

#[tauri::command]
pub async fn cancel_download(state: State<'_, DesktopState>, job_id: String) -> Result<(), String> {
    state.cancel_download(&job_id)
}

#[tauri::command]
pub async fn get_download_job(
    state: State<'_, DesktopState>,
    job_id: String,
) -> Result<Option<DownloadFinishedPayload>, String> {
    Ok(state.get_download_job(job_id).await)
}

#[tauri::command]
pub async fn list_transfers(state: State<'_, DesktopState>) -> Result<TransfersPayload, String> {
    state.list_transfers().await
}

#[tauri::command]
pub async fn list_transfer_records(
    state: State<'_, DesktopState>,
    req: TransferRecordsQuery,
) -> Result<TransferRecordsDto, String> {
    state.list_transfer_records(req).await
}

#[tauri::command]
pub async fn pause_transfer(state: State<'_, DesktopState>, task_id: String) -> Result<(), String> {
    state.pause_transfer(task_id).await
}

#[tauri::command]
pub async fn cancel_transfer(state: State<'_, DesktopState>, task_id: String) -> Result<(), String> {
    state.cancel_transfer(task_id).await
}

#[tauri::command]
pub async fn resume_transfer(
    state: State<'_, DesktopState>,
    task_id: String,
) -> Result<ResumeTransferDto, String> {
    state.resume_transfer(task_id).await
}

#[tauri::command]
pub async fn retry_failed_transfers(
    state: State<'_, DesktopState>,
) -> Result<RetryFailedTransfersDto, String> {
    state.retry_failed_transfers().await
}

#[tauri::command]
pub async fn get_network_settings(
    state: State<'_, DesktopState>,
) -> Result<NetworkSettingsDto, String> {
    state.get_network_settings().await
}

#[tauri::command]
pub async fn set_network_proxy(
    state: State<'_, DesktopState>,
    input: String,
) -> Result<NetworkSettingsDto, String> {
    state.set_network_proxy(input).await
}

#[tauri::command]
pub async fn get_transfer_settings(
    state: State<'_, DesktopState>,
) -> Result<TransferSettingsDto, String> {
    state.get_transfer_settings().await
}

#[tauri::command]
pub async fn set_transfer_settings(
    state: State<'_, DesktopState>,
    req: TransferSettingsUpdate,
) -> Result<TransferSettingsDto, String> {
    state.set_transfer_settings(req).await
}

#[tauri::command]
pub async fn get_media_thumbnail(
    state: State<'_, DesktopState>,
    peer: PeerRefDto,
    message_id: i32,
) -> Result<Option<String>, String> {
    state.get_media_thumbnail(peer, message_id).await
}

#[tauri::command]
pub async fn list_dialogs(state: State<'_, DesktopState>) -> Result<Vec<DialogDto>, String> {
    state.list_dialogs().await
}

#[tauri::command]
pub async fn list_media(
    state: State<'_, DesktopState>,
    peer: PeerRefDto,
    before: i32,
) -> Result<MediaPageDto, String> {
    state.list_media(peer, before).await
}

#[tauri::command]
pub async fn download_chat_media(
    state: State<'_, DesktopState>,
    peer: PeerRefDto,
    message_id: i32,
    dir: Option<String>,
) -> Result<MediaStartedDto, String> {
    state.download_chat_media(peer, message_id, dir).await
}

#[tauri::command]
pub async fn start_upload(
    state: State<'_, DesktopState>,
    req: UploadRequest,
) -> Result<ActionStartedDto, String> {
    state.start_upload(req).await
}

#[tauri::command]
pub async fn get_upload_job(
    state: State<'_, DesktopState>,
    job_id: String,
) -> Result<Option<UploadFinishedPayload>, String> {
    Ok(state.get_upload_job(job_id).await)
}

#[tauri::command]
pub async fn start_forward(
    state: State<'_, DesktopState>,
    req: ForwardRequest,
) -> Result<ActionStartedDto, String> {
    state.start_forward(req).await
}

#[tauri::command]
pub async fn get_forward_job(
    state: State<'_, DesktopState>,
    job_id: String,
) -> Result<Option<ForwardFinishedPayload>, String> {
    Ok(state.get_forward_job(job_id).await)
}

#[tauri::command]
pub async fn start_serve(
    state: State<'_, DesktopState>,
    req: ServeRequest,
) -> Result<ServeInfoDto, String> {
    state.start_serve(req).await
}

#[tauri::command]
pub async fn stop_serve(state: State<'_, DesktopState>) -> Result<(), String> {
    state.stop_serve().await
}

#[tauri::command]
pub fn get_serve_info(state: State<'_, DesktopState>) -> Option<ServeInfoDto> {
    state.get_serve_info()
}

#[tauri::command]
pub async fn get_backup_defaults(state: State<'_, DesktopState>) -> Result<BackupDefaultsDto, String> {
    state.backup_defaults().await
}

#[tauri::command]
pub fn list_backup_jobs(state: State<'_, DesktopState>) -> Vec<BackupJobRecord> {
    state.list_backup_jobs()
}

#[tauri::command]
pub async fn start_backup_export(
    state: State<'_, DesktopState>,
    req: BackupRequest,
) -> Result<BackupJobRecord, String> {
    state.start_backup_export(req).await
}

#[tauri::command]
pub fn pause_backup_job(
    state: State<'_, DesktopState>,
    job_id: String,
) -> Result<BackupJobRecord, String> {
    state.pause_backup_job(job_id)
}

#[tauri::command]
pub async fn resume_backup_job(
    state: State<'_, DesktopState>,
    job_id: String,
) -> Result<BackupJobRecord, String> {
    state.resume_backup_job(job_id).await
}

#[tauri::command]
pub fn remove_backup_job(state: State<'_, DesktopState>, job_id: String) -> Result<(), String> {
    state.remove_backup_job(job_id)
}

#[tauri::command]
pub fn open_backup_dir(state: State<'_, DesktopState>, job_id: String) -> Result<(), String> {
    state.open_backup_dir(job_id)
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        get_bootstrap,
        switch_account,
        logout_current,
        login_prepare,
        login_code_start,
        login_code_complete,
        login_qr_step,
        login_password,
        login_cancel,
        inspect_desktop,
        import_desktop,
        list_chats,
        get_download_defaults,
        preview_download,
        start_download,
        cancel_download,
        get_download_job,
        list_transfers,
        list_transfer_records,
        pause_transfer,
        cancel_transfer,
        resume_transfer,
        retry_failed_transfers,
        get_network_settings,
        set_network_proxy,
        get_transfer_settings,
        set_transfer_settings,
        get_media_thumbnail,
        list_dialogs,
        list_media,
        download_chat_media,
        start_upload,
        get_upload_job,
        start_forward,
        get_forward_job,
        start_serve,
        stop_serve,
        get_serve_info,
        get_backup_defaults,
        list_backup_jobs,
        start_backup_export,
        pause_backup_job,
        resume_backup_job,
        remove_backup_job,
        open_backup_dir,
    ]
}
