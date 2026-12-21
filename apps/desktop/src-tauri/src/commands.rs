//! Tauri command surface for the M1 milestone: accounts, login, chats.

use tauri::{AppHandle, Emitter, State};

use crate::state::{
    AuthStep, BootstrapInfo, ChatsPayload, DesktopState, PreparedDto, TdataInspectDto,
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
    ]
}
