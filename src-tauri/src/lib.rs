mod commands;
// Not used outside tests until it is wired into the Tauri commands.
#[allow(dead_code)]
mod controller;
mod error;
mod git;
// `launch`, `process` and `protocol` are not used outside tests until the session
// controller lands.
#[allow(dead_code)]
mod launch;
mod modes;
#[allow(dead_code)]
mod process;
#[allow(dead_code)]
mod protocol;
mod store;
mod worktree;

use std::sync::Mutex;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let db_path = app.path().app_data_dir()?.join("agent-studio.db");
            let store = store::Store::open(&db_path)?;
            store.recover_interrupted_sessions()?;
            app.manage(Mutex::new(store));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::add_repository,
            commands::list_repositories,
            commands::preview_worktree,
            commands::create_session,
            commands::list_sessions,
            commands::default_working_mode,
            commands::remove_session,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
