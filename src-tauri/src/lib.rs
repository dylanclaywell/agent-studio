mod commands;
mod error;
mod git;
mod store;

use std::sync::Mutex;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let db_path = app.path().app_data_dir()?.join("agent-studio.db");
            let store = store::Store::open(&db_path)?;
            app.manage(Mutex::new(store));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::add_repository,
            commands::list_repositories,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
