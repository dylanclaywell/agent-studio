mod attention;
mod backlog;
mod commands;
mod comments;
mod error;
mod fonts;
mod git;
#[cfg(windows)]
mod job;
mod launch;
mod mcp;
mod modes;
mod hooks;
mod intake;
mod notify;
mod outbox;
mod plugin;
mod pm;
mod review;
mod reviews;
mod run;
mod scratchpad;
mod sessions;
mod settings;
mod specs;
mod staged;
mod store;
mod terminal;
mod vscode;
mod worktree;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_notification::{ActionPerformed, NotificationExt};

use sessions::AppEvent;

/// Dev builds say so: they run beside the installed app.
const APP_TITLE: &str = if cfg!(debug_assertions) { "Agent Studio (dev)" } else { "Agent Studio" };

/// Where the app keeps its database and hook files. Dev builds (`pnpm tauri dev`) use a
/// folder of their own, so they never share sessions or hook files with the installed
/// app: two copies opening the same session would both write to its conversation.
fn data_dir(app_data: &Path, dev: bool) -> PathBuf {
    if dev { app_data.join("dev") } else { app_data.to_path_buf() }
}

/// Shows how much is waiting on the user in the window title.
pub(crate) fn refresh_window_title(app: &AppHandle) {
    let count = app
        .try_state::<commands::StoreState>()
        .and_then(|s| s.lock().ok().and_then(|st| notify::waiting_count(&st).ok()))
        .unwrap_or(0);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_title(&notify::window_title(APP_TITLE, count));
    }
}

/// Raises an OS notification, while the window is in the background, for a new
/// blocking item, a finished turn or a newly staged session; keeps the title's count current.
fn on_session_event(app: &AppHandle, notifier: &Mutex<notify::Notifier>, e: &AppEvent) {
    if ["attention-changed", "staged-changed"].contains(&e.name) {
        refresh_window_title(app);
    }
    let focused = app
        .get_webview_window("main")
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false);
    let Some(notice) = notifier.lock().ok().and_then(|mut n| match e.name {
        "attention-changed" => n.on_change(&e.payload["item"], focused),
        "session-status" => n.on_status(&e.payload, focused),
        "staged-changed" => notify::on_staged(&e.payload, focused),
        _ => None,
    }) else {
        return;
    };
    let name = app.try_state::<commands::StoreState>().and_then(|s| {
        let store = s.lock().ok()?;
        match &notice.target {
            notify::Target::Terminal { session_id } | notify::Target::Review { session_id } => {
                store.get_session(session_id).ok().map(|s| s.branch_name)
            }
            notify::Target::Repository { repo_id } => store.get_repository(repo_id).ok().map(|r| r.name),
        }
    });
    let result = app
        .notification()
        .builder()
        .title(name.as_deref().unwrap_or(APP_TITLE))
        .body(&notice.summary)
        .extra(TARGET, &notice.target)
        .show();
    if let Err(e) = result {
        eprintln!("could not show a notification: {e}");
    }
}

/// The key a notification carries its `notify::Target` under.
const TARGET: &str = "target";

/// What a clicked notification is about. None if it can't be read.
fn clicked_target(action: &ActionPerformed) -> Option<notify::Target> {
    let target = action.notification()?.extra().get(TARGET)?;
    serde_json::from_value(target.clone()).ok()
}

/// Brings the window to the front, restoring it if it's minimized.
fn show_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    // Restored first: focusing a minimized window does nothing.
    let shown = window.unminimize().and_then(|()| window.show()).and_then(|()| window.set_focus());
    if let Err(e) = shown {
        eprintln!("could not bring the window forward: {e}");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let app_data = data_dir(&app.path().app_data_dir()?, cfg!(debug_assertions));
            // A failed install doesn't stop the app: sessions then launch without the
            // planning skills.
            let plugin = plugin::Install::in_app_data(&app_data);
            if let Err(e) = plugin.install(plugin::DEFAULTS) {
                eprintln!("could not install the planning skills: {e}");
            }
            app.manage(plugin);
            let db_path = app_data.join("agent-studio.db");
            let store = store::Store::open(&db_path)?;
            attention::recover(&store)?;
            pm::ensure_all(&store)?;
            let store = Arc::new(Mutex::new(store));

            // Registered before anything can notify: the plugin only reports clicks on
            // notifications shown after this.
            let handle = app.handle().clone();
            app.notification().on_action(move |action| {
                if action.action_id() != "tap" {
                    return;
                }
                show_window(&handle);
                if let Some(target) = clicked_target(action)
                    && let Err(e) = handle.emit("notification-opened", target)
                {
                    eprintln!("could not open the notification's view: {e}");
                }
            })?;

            let handle = app.handle().clone();
            let notifier = Mutex::new(notify::Notifier::default());
            // Called without the store lock held, so the handlers below can read it.
            let emit: sessions::Emitter = Arc::new(move |e: AppEvent| {
                on_session_event(&handle, &notifier, &e);
                if let Err(err) = handle.emit(e.name, e.payload) {
                    eprintln!("could not emit {}: {err}", e.name);
                }
            });
            let terminals = terminal::TerminalManager::new(emit.clone());
            app.manage(outbox::Courier::new(store.clone(), terminals.writer(), emit.clone()));
            app.manage(run::RunManager::new(emit.clone()));
            app.manage(emit);
            app.manage(terminals);
            app.manage(hooks::HookReceiver::start(hooks::settings_dir(&app_data))?);
            app.manage(store);
            // Startup recovery may have opened items.
            refresh_window_title(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            fonts::list_fonts,
            commands::add_repository,
            commands::inspect_folder,
            commands::set_up_repository,
            commands::create_project,
            commands::list_repositories,
            commands::claude_config_dir,
            commands::set_claude_config_dir,
            commands::set_repository_claude_config_dir,
            commands::preview_worktree,
            commands::create_session,
            commands::list_sessions,
            commands::list_staged,
            commands::dismiss_staged,
            commands::list_attention,
            commands::list_specs,
            commands::spec_progress,
            commands::read_spec,
            commands::list_changes,
            commands::list_commits,
            commands::file_diff,
            commands::list_comments,
            commands::add_comment,
            commands::edit_comment,
            commands::delete_comment,
            commands::submit_review,
            commands::resolve_comment,
            commands::reopen_comment,
            commands::list_reviews,
            commands::reply_to_comment,
            commands::list_settings_files,
            commands::open_settings_file,
            commands::create_local_settings,
            commands::open_shell,
            commands::open_in_vscode,
            commands::open_folder_in_vscode,
            commands::list_run_configurations,
            commands::set_run_configurations,
            commands::list_runs,
            commands::start_runs,
            commands::restart_run,
            commands::stop_run,
            commands::stop_runs,
            commands::write_run,
            commands::resize_run,
            commands::open_session_folder,
            commands::open_scratchpad,
            commands::rename_branch,
            commands::load_backlog,
            commands::choose_backlog_file,
            commands::draft_feature,
            commands::default_working_mode,
            commands::remove_session,
            commands::remove_repository,
            commands::list_planning_skills,
            commands::read_planning_skill,
            commands::save_planning_skill,
            commands::reset_planning_skill,
            commands::reset_planning_skills,
            commands::open_planning_skill,
            commands::open_terminal,
            commands::write_terminal,
            commands::resize_terminal,
            commands::close_terminal,
            commands::end_terminal,
            commands::terminal_outbox,
            commands::put_in_terminal_input,
            commands::send_terminal_outbox_anyway,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app, event| {
        // Never leave agents or dev servers running after the app closes.
        if let RunEvent::Exit = event {
            app.state::<terminal::TerminalManager>().close_all();
            app.state::<run::RunManager>().stop_all();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_builds_keep_their_data_apart_from_the_installed_app() {
        let base = Path::new("C:/Users/u/AppData/Roaming/com.agentstudio.desktop");
        assert_eq!(data_dir(base, false), base);
        assert_eq!(data_dir(base, true), base.join("dev"));
    }

    /// A click as the plugin reports it, carrying the `extra` the notification was shown with.
    fn click(extra: serde_json::Value) -> ActionPerformed {
        let notification = serde_json::json!({ "id": 1, "title": "feat/x", "extra": extra });
        let action = serde_json::json!({ "actionId": "tap", "inputValue": null, "notification": notification });
        serde_json::from_value(action).unwrap()
    }

    #[test]
    fn a_click_gives_back_the_notifications_target() {
        let targets = [
            notify::Target::Terminal { session_id: "s1".into() },
            notify::Target::Review { session_id: "s1".into() },
            notify::Target::Repository { repo_id: "r1".into() },
        ];
        for target in targets {
            let action = click(serde_json::json!({ TARGET: &target }));
            assert_eq!(clicked_target(&action), Some(target));
        }
        // The shape src/notificationTarget.ts reads.
        assert_eq!(
            serde_json::to_value(notify::Target::Review { session_id: "s1".into() }).unwrap(),
            serde_json::json!({ "view": "review", "sessionId": "s1" })
        );
    }

    #[test]
    fn a_click_without_a_readable_target_is_ignored() {
        assert_eq!(clicked_target(&click(serde_json::json!({}))), None);
        assert_eq!(clicked_target(&click(serde_json::json!({ TARGET: { "view": "new" } }))), None);
        let bare = serde_json::json!({ "actionId": "tap", "inputValue": null, "notification": null });
        assert_eq!(clicked_target(&serde_json::from_value(bare).unwrap()), None);
    }
}
