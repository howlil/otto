mod agent;
mod diagnostics;
mod ipc;
mod lifecycle;
mod platform;
mod shell;

use std::{path::PathBuf, time::Duration};
use tauri::Manager;

fn build_async_runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(6)
        .thread_keep_alive(Duration::from_secs(10))
        .enable_all()
        .build()
}

fn lifecycle_store(app: &tauri::App) -> lifecycle::LifecycleStore {
    if let Some(override_path) = std::env::var_os("OTTO_LIFECYCLE_STATE_PATH")
        && !override_path.is_empty()
    {
        return lifecycle::LifecycleStore::file(PathBuf::from(override_path));
    }
    match app.path().app_local_data_dir() {
        Ok(path) => lifecycle::LifecycleStore::file(path.join("restricted-state.json")),
        Err(_) => lifecycle::LifecycleStore::memory(),
    }
}

pub fn run() {
    #[cfg(windows)]
    if let Some(code) = ipc::lifecycle::try_handle_cli_control() {
        std::process::exit(code);
    }

    #[cfg(windows)]
    let _instance_guard = match platform::windows::single_instance::acquire() {
        Ok(Some(guard)) => guard,
        Ok(None) => return,
        Err(error) => {
            eprintln!("Unable to initialize Otto single-instance guard: {error}");
            std::process::exit(1);
        }
    };

    let _async_runtime = match build_async_runtime() {
        Ok(runtime) => {
            tauri::async_runtime::set(runtime.handle().clone());
            Some(runtime)
        }
        Err(error) => {
            eprintln!("Unable to initialize bounded Otto async runtime: {error}");
            None
        }
    };

    tauri::Builder::default()
        .manage(ipc::notch::NotchHostState::default())
        .manage(ipc::overlay::OverlayVisibilityState::default())
        .manage(ipc::agent::AgentSubscriptions::default())
        .invoke_handler(tauri::generate_handler![
            ipc::app::app_quit,
            ipc::lifecycle::lifecycle_status,
            ipc::lifecycle::lifecycle_enter_restricted,
            ipc::lifecycle::lifecycle_restore_normal,
            ipc::shell_shortcut::shell_shortcut,
            ipc::shell_shortcut::shell_hide_shortcut,
            ipc::overlay::overlay_protection_status,
            ipc::overlay::overlay_set_capture_protection,
            ipc::overlay::overlay_ui_hidden,
            ipc::overlay::overlay_set_ui_hidden,
            ipc::overlay::overlay_set_memory_mode,
            ipc::agent::agent_snapshot,
            ipc::agent::agent_history_list,
            ipc::agent::agent_history_export_markdown,
            ipc::agent::agent_history_pin,
            ipc::agent::agent_history_peek,
            ipc::agent::agent_history_open,
            ipc::agent::agent_history_rename,
            ipc::agent::agent_history_delete,
            ipc::agent::agent_history_delete_all,
            ipc::agent::agent_provider_catalog,
            ipc::agent::agent_refresh_provider_catalog,
            ipc::agent::agent_provider_readiness,
            ipc::agent::agent_cancel_provider_readiness,
            ipc::agent::agent_runtime_prefs,
            ipc::agent::agent_toggle_pinned_model,
            ipc::agent::agent_select_provider,
            ipc::agent::agent_warm_provider,
            ipc::agent::agent_select_runtime_options,
            ipc::agent::agent_subscribe,
            ipc::agent::agent_unsubscribe,
            ipc::agent::agent_ask,
            ipc::agent::agent_retry_last,
            ipc::agent::agent_edit_and_rerun,
            ipc::agent::agent_fork_edit_turn,
            ipc::agent::agent_continue_stopped,
            ipc::agent::agent_queue_followup,
            ipc::agent::agent_clear_queued_followup,
            ipc::agent::agent_respond_permission,
            ipc::agent::agent_set_guidance,
            ipc::agent::agent_stop,
            ipc::agent::agent_new_chat,
            ipc::agent_capture::agent_configure_capture_shortcut,
            ipc::agent_capture::agent_configure_text_capture_shortcut,
            ipc::quick_preview::agent_configure_quick_preview,
            ipc::quick_preview::agent_configure_quick_preview_follow_cursor,
            ipc::quick_preview::agent_configure_quick_preview_shortcut,
            ipc::quick_preview::agent_configure_insert_shortcut,
            ipc::quick_preview::agent_configure_followup_shortcut,
            ipc::quick_preview::agent_set_notch_expanded,
            ipc::agent_capture::agent_configure_capture_source,
            ipc::agent_capture::agent_configure_capture_mouse_trigger,
            ipc::agent_capture::agent_configure_capture_auto_send,
            ipc::agent_capture::agent_stage_image,
            ipc::agent_capture::agent_clear_staged_capture,
            ipc::agent_capture::agent_remove_staged_capture,
            ipc::agent_capture::agent_update_staged_text,
            ipc::agent_capture::agent_stage_quote,
            ipc::agent_capture::agent_stage_history_context,
            ipc::agent_capture::agent_staged_image_preview,
            ipc::agent_capture::agent_capture_target_title,
            ipc::agent_capture::agent_capture_now,
            ipc::agent_capture::agent_insert_text,
            ipc::notch::notch_configure_host,
            ipc::notch::notch_set_region,
            ipc::notch_window::notch_finish_drag,
            ipc::otto_os::otto_os_active,
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.manage(platform::macos::display::DisplayWatch::start(
                app.handle().clone(),
            )?);
            #[cfg(windows)]
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;

            if let Ok(path) = app.path().app_local_data_dir() {
                diagnostics::init(path.join("otto-diagnostics.log"));
            }
            diagnostics::record("app", "startup", None);

            let coordinator = lifecycle::LifecycleCoordinator::new(lifecycle_store(app));
            let initially_restricted = coordinator.is_restricted();
            let restricted_gate = coordinator.restricted_gate();
            app.manage(coordinator);

            #[cfg(windows)]
            platform::windows::capture::set_automation_suspended(initially_restricted);

            let agent = match app.path().app_local_data_dir() {
                Ok(path) => agent::AgentRuntime::persistent_with_history(
                    path.join("agent-active.marker"),
                    path.join("conversations.json"),
                ),
                Err(_) => agent::AgentRuntime::new(),
            }
            .with_restricted_gate(restricted_gate);
            ipc::agent::start_recovery_observer(&agent);
            app.manage(agent);

            #[cfg(windows)]
            {
                let handle = app.handle().clone();
                let hwnd = app
                    .get_webview_window("main")
                    .and_then(|window| window.hwnd().ok())
                    .map(|hwnd| hwnd.0 as isize);
                let follower = handle.clone();
                app.manage(platform::windows::otto_os::start(
                    handle,
                    hwnd,
                    initially_restricted,
                    move |presence| {
                        hwnd.is_some_and(|hwnd| {
                            ipc::notch_follow::follow(&follower, hwnd, presence)
                        })
                    },
                ));
            }
            #[cfg(windows)]
            {
                let preview_handle = app.handle().clone();
                let preview = platform::windows::capture::QuickPreviewOverlay::start_with_handler(
                    std::sync::Arc::new(move |action| {
                        ipc::quick_preview::handle_quick_preview_action(&preview_handle, action);
                    }),
                );
                if initially_restricted {
                    let _ = preview.set_restricted(true);
                }
                app.manage(preview);
                ipc::quick_preview::start_quick_preview_observer(
                    app.handle().clone(),
                    app.state::<agent::AgentRuntime>().inner(),
                );
                app.manage(platform::windows::capture::start_hotkey(
                    app.handle().clone(),
                    initially_restricted,
                ));
            }
            #[cfg(windows)]
            {
                app.manage(platform::windows::shell_shortcut::start(
                    app.handle().clone(),
                    initially_restricted,
                )?);
            }
            #[cfg(windows)]
            {
                let control_handler = std::sync::Arc::new(ipc::lifecycle::AppControlHandler::new(
                    app.handle().clone(),
                ));
                if let Ok(control_host) =
                    platform::windows::control_host::LifecycleControlHost::start(
                        control_handler,
                        initially_restricted,
                    )
                {
                    app.manage(control_host);
                }
            }
            if let Some(window) = app.get_webview_window("main") {
                #[cfg(windows)]
                {
                    if let Err(error) = platform::windows::overlay::configure(&window) {
                        eprintln!("Otto capture protection unavailable: {error}");
                    }
                    platform::windows::memory::install_process_failed_handler(&window);
                    if initially_restricted {
                        let _ = platform::windows::overlay::hide_overlay_window(&window);
                        let _ = platform::windows::memory::suspend_webview(&window);
                    }
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to start Otto")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                tauri::async_runtime::block_on(ipc::lifecycle::shutdown_runtime(app));
                #[cfg(target_os = "macos")]
                app.unmanage::<platform::macos::display::DisplayWatch>();
            }
        });
}
