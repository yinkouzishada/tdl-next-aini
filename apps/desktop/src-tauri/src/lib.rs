//! TDL Next desktop application shell (Tauri 2).
//!
//! The transfer engine is embedded in this process (see `tdl-engine`); M0 only boots the
//! window. Command handlers and the engine bridge are added from M1 onwards.

pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running Tauri application");
}
