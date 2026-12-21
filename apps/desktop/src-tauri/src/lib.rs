//! TDL Next desktop application shell (Tauri 2).
//!
//! Embeds the headless `tdl-engine` in-process (plan A). M1 adds account management,
//! the login wizard (QR / phone code / Telegram Desktop import) and the chat list.

mod commands;
pub mod state;

use tauri::Manager;

use state::DesktopState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            let state = tauri::async_runtime::block_on(DesktopState::open());
            tauri::async_runtime::block_on(state.attach_app(handle));
            app.manage(state);
            Ok(())
        })
        .invoke_handler(commands::handler())
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
