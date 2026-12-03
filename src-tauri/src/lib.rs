mod attention;
mod commands;
mod controller;
mod error;
mod git;
mod launch;
mod modes;
mod process;
mod protocol;
mod sessions;
mod store;
mod worktree;

use std::sync::{Arc, Mutex};

use tauri::{Emitter, Manager, RunEvent};

use sessions::{AppEvent, SessionManager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let db_path = app.path().app_data_dir()?.join("agent-studio.db");
            let store = store::Store::open(&db_path)?;
            attention::recover(&store)?;
            let store = Arc::new(Mutex::new(store));

            let handle = app.handle().clone();
            let emit: sessions::Emitter = Arc::new(move |e: AppEvent| {
                if let Err(err) = handle.emit(e.name, e.payload) {
                    eprintln!("could not emit {}: {err}", e.name);
                }
            });
            app.manage(SessionManager::new(
                store.clone(),
                sessions::cli_launcher(),
                emit,
            ));
            app.manage(store);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::add_repository,
            commands::list_repositories,
            commands::preview_worktree,
            commands::create_session,
            commands::list_sessions,
            commands::list_attention,
            commands::default_working_mode,
            commands::remove_session,
            commands::send_message,
            commands::interrupt_session,
            commands::stop_session,
            commands::respond_permission,
            commands::set_permission_mode,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app, event| {
        // Never leave CLI processes running after the app closes.
        if let RunEvent::Exit = event {
            app.state::<SessionManager>().stop_all();
        }
    });
}
