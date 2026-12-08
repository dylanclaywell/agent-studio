mod attention;
mod commands;
mod comments;
mod controller;
mod error;
mod git;
mod history;
mod launch;
mod modes;
mod hooks;
mod notify;
mod outbox;
mod process;
mod protocol;
mod review;
mod reviews;
mod sessions;
mod settings;
mod specs;
mod store;
mod terminal;
mod worktree;

use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_notification::NotificationExt;

use sessions::{AppEvent, SessionManager};

const APP_TITLE: &str = "Agent Studio";

/// Shows the number of open attention items in the window title.
pub(crate) fn refresh_window_title(app: &AppHandle) {
    let count = app
        .try_state::<commands::StoreState>()
        .and_then(|s| s.lock().ok().and_then(|st| st.open_attention().ok()))
        .map_or(0, |items| items.len());
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_title(&notify::window_title(APP_TITLE, count));
    }
}

/// Raises an OS notification for a new blocking item while the window is in the
/// background, and keeps the title's count current.
fn on_attention_changed(app: &AppHandle, notifier: &Mutex<notify::Notifier>, payload: &serde_json::Value) {
    refresh_window_title(app);
    let focused = app
        .get_webview_window("main")
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false);
    let Some(notice) = notifier
        .lock()
        .ok()
        .and_then(|mut n| n.on_change(&payload["item"], focused))
    else {
        return;
    };
    let branch = app
        .try_state::<commands::StoreState>()
        .and_then(|s| s.lock().ok().and_then(|st| st.get_session(&notice.session_id).ok()))
        .map(|s| s.branch_name);
    let result = app
        .notification()
        .builder()
        .title(branch.as_deref().unwrap_or(APP_TITLE))
        .body(&notice.summary)
        .show();
    if let Err(e) = result {
        eprintln!("could not show a notification: {e}");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            let db_path = app_data.join("agent-studio.db");
            let store = store::Store::open(&db_path)?;
            attention::recover(&store)?;
            let store = Arc::new(Mutex::new(store));

            let handle = app.handle().clone();
            let notifier = Mutex::new(notify::Notifier::default());
            // Called without the store lock held, so the handlers below can read it.
            let emit: sessions::Emitter = Arc::new(move |e: AppEvent| {
                if e.name == "attention-changed" {
                    on_attention_changed(&handle, &notifier, &e.payload);
                }
                if let Err(err) = handle.emit(e.name, e.payload) {
                    eprintln!("could not emit {}: {err}", e.name);
                }
            });
            app.manage(SessionManager::new(
                store.clone(),
                sessions::cli_launcher(),
                emit.clone(),
            ));
            let terminals = terminal::TerminalManager::new(emit.clone());
            app.manage(outbox::Courier::new(store.clone(), terminals.writer(), emit));
            app.manage(terminals);
            app.manage(hooks::HookReceiver::start(hooks::settings_dir(&app_data))?);
            app.manage(store);
            // Startup recovery may have opened items.
            refresh_window_title(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::add_repository,
            commands::list_repositories,
            commands::preview_worktree,
            commands::create_session,
            commands::list_sessions,
            commands::list_attention,
            commands::chat_history_cutoff,
            commands::chat_history,
            commands::list_specs,
            commands::read_spec,
            commands::list_changes,
            commands::file_diff,
            commands::list_comments,
            commands::add_comment,
            commands::edit_comment,
            commands::delete_comment,
            commands::submit_review,
            commands::resolve_comment,
            commands::reply_to_comment,
            commands::list_settings_files,
            commands::open_settings_file,
            commands::create_local_settings,
            commands::default_working_mode,
            commands::remove_session,
            commands::send_message,
            commands::interrupt_session,
            commands::stop_session,
            commands::respond_permission,
            commands::set_permission_mode,
            commands::open_terminal,
            commands::write_terminal,
            commands::resize_terminal,
            commands::close_terminal,
            commands::terminal_outbox,
            commands::put_in_terminal_input,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app, event| {
        // Never leave CLI processes running after the app closes.
        if let RunEvent::Exit = event {
            app.state::<SessionManager>().stop_all();
            app.state::<terminal::TerminalManager>().close_all();
        }
    });
}
