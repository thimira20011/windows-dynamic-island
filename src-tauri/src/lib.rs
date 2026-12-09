//! Tauri v2 application bootstrap, capped async runtime, system tray, and graceful shutdown.

mod audio;
mod capture;
mod clipboard_win;
mod command_bar;
mod commands;
mod crypto;
mod dock;
mod media_smtc;
mod monitors;
mod scheduler;
mod shelf_ole;
mod startup;
mod state;
mod stats;
mod toggles;
mod updater_win;
mod window;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64};
use std::sync::{Arc, Mutex};

use island_core::IslandStore;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, WindowEvent};
use tokio_util::sync::CancellationToken;

use crate::audio::spawn_audio_worker;
use crate::capture::CaptureManager;
use crate::command_bar::{CommandIndex, spawn_command_hotkey_listener};
use crate::commands::{add_paths_to_shelf, sync_shelf_activity};
use crate::media_smtc::spawn_media_worker;
use crate::monitors::{ActivityHub, spawn_all_monitors};
use crate::scheduler::SchedulerHandle;
use crate::state::{AppState, RuntimeFlags};
use crate::stats::spawn_telemetry_worker;
use crate::window::{OverlayState, cleanup_appbar, init_overlay};

fn database_path(app: &AppHandle) -> Result<PathBuf, std::io::Error> {
    if let Ok(dir) = app.path().app_local_data_dir() {
        return Ok(dir.join("island.db"));
    }
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        return Ok(PathBuf::from(local_app_data)
            .join("dev.thimira.windows-dynamic-island")
            .join("island.db"));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        return Ok(PathBuf::from(profile)
            .join(".windows-dynamic-island")
            .join("island.db"));
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "unable to resolve private local data directory for island.db",
    ))
}

fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

fn setup_tray(app: &AppHandle, cancel: CancellationToken) -> tauri::Result<()> {
    let toggle_pin = MenuItem::with_id(app, "toggle_pin", "Toggle Pin", true, None::<&str>)?;
    let open_settings =
        MenuItem::with_id(app, "open_settings", "Open Settings", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Island", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle_pin, &open_settings, &quit])?;

    let mut builder = TrayIconBuilder::with_id("island-tray")
        .menu(&menu)
        .tooltip("Windows Dynamic Island")
        .on_menu_event(move |app_handle, event| match event.id().as_ref() {
            "toggle_pin" => {
                let _ = app_handle.emit("island://tray-action", "togglePin");
            }
            "open_settings" => {
                let _ = app_handle.emit("island://tray-action", "openSettings");
            }
            "quit" => {
                cancel.cancel();
                cleanup_appbar();
                app_handle.exit(0);
            }
            _ => {}
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    let _ = builder.build(app)?;
    Ok(())
}

/// Launches the Windows Dynamic Island Tauri v2 desktop application.
pub fn run() {
    init_tracing();
    updater_win::cleanup_stale_update_backup();

    // Cap Tokio worker threads to 2 (instead of 1 per logical CPU core) to trim idle OS thread
    // stacks and virtual memory on high-core-count desktops without impacting UI latency.
    let _tokio_runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(8)
        .enable_all()
        .thread_name("island-tokio")
        .build()
    {
        Ok(rt) => {
            tauri::async_runtime::set(rt.handle().clone());
            Some(rt)
        }
        Err(err) => {
            tracing::warn!(error = %err, "failed to build custom Tokio runtime; falling back to Tauri default");
            None
        }
    };

    let builder = tauri::Builder::default()
        .setup(|app| {
            let app_handle = app.handle().clone();
            let cancel = CancellationToken::new();

            let db_path = database_path(&app_handle)?;
            let store_inner = IslandStore::open(&db_path).map_err(|err| {
                tracing::error!(error = %err, "failed to open local sqlite database");
                std::io::Error::other(err.to_string())
            })?;
            dock::seed_defaults_if_empty(&store_inner);
            let initial_settings = store_inner.load_settings().unwrap_or_default();
            let initial_shelf_count = store_inner.list_shelf_items().map(|v| v.len()).unwrap_or(0);
            let store = Arc::new(Mutex::new(store_inner));

            let flags = RuntimeFlags::from_settings(&initial_settings);
            let overlay = Arc::new(Mutex::new(OverlayState {
                auto_hide_fullscreen: initial_settings.auto_hide_fullscreen,
                tab_bar_protection: initial_settings.tab_bar_protection,
                scale: initial_settings.scale,
                preferred_monitor: initial_settings.preferred_monitor,
                ..Default::default()
            }));
            let last_external_hwnd = Arc::new(AtomicIsize::new(0));
            let ai_stream_cancel = Mutex::new(Arc::new(AtomicBool::new(false)));
            let ai_stream_generation = Arc::new(AtomicU64::new(0));
            let activity = ActivityHub::new(app_handle.clone());
            sync_shelf_activity(&activity, initial_shelf_count);

            let media = spawn_media_worker(
                app_handle.clone(),
                Arc::clone(&activity),
                Arc::clone(&flags.media_playing),
                cancel.clone(),
            );
            let audio = spawn_audio_worker(app_handle.clone(), Arc::clone(&flags), cancel.clone());
            let telemetry =
                spawn_telemetry_worker(app_handle.clone(), Arc::clone(&flags), cancel.clone());
            let scheduler = SchedulerHandle::spawn(
                app_handle.clone(),
                Arc::clone(&store),
                Arc::clone(&activity),
                cancel.clone(),
            );
            clipboard_win::spawn_clipboard_listener(
                app_handle.clone(),
                Arc::clone(&store),
                cancel.clone(),
            );
            spawn_all_monitors(Arc::clone(&activity), Arc::clone(&flags), cancel.clone());
            let hotkeys = spawn_command_hotkey_listener(
                app_handle.clone(),
                initial_settings.command_shortcut,
                cancel.clone(),
            );
            let capture = Arc::new(CaptureManager::new());
            let commands = CommandIndex::new();

            if let Some(island_win) = app.get_webview_window("island") {
                init_overlay(
                    app_handle.clone(),
                    &island_win,
                    Arc::clone(&overlay),
                    Arc::clone(&last_external_hwnd),
                    Arc::clone(&flags),
                    cancel.clone(),
                );

                // Native OS drag-and-drop onto the island stages dropped files straight to the Shelf.
                let drop_app = app_handle.clone();
                let drop_store = Arc::clone(&store);
                let drop_hub = Arc::clone(&activity);
                island_win.on_window_event(move |event| {
                    if let WindowEvent::DragDrop(dd) = event {
                        match dd {
                            DragDropEvent::Enter { .. } => {
                                let _ = drop_app.emit("island://shelf-drag-hover", true);
                            }
                            DragDropEvent::Leave => {
                                let _ = drop_app.emit("island://shelf-drag-hover", false);
                            }
                            DragDropEvent::Drop { paths, .. } => {
                                let _ = drop_app.emit("island://shelf-drag-hover", false);
                                let raw_paths: Vec<String> = paths
                                    .iter()
                                    .map(|p| p.to_string_lossy().into_owned())
                                    .collect();
                                let _ = add_paths_to_shelf(
                                    &raw_paths,
                                    &drop_store,
                                    &drop_hub,
                                    &drop_app,
                                );
                            }
                            _ => {}
                        }
                    }
                });
            } else {
                tracing::warn!("main 'island' webview window not found during setup");
            }

            if let Err(err) = setup_tray(&app_handle, cancel.clone()) {
                tracing::warn!(error = %err, "system tray initialization skipped");
            }

            app.manage(AppState {
                store,
                overlay,
                flags,
                last_external_hwnd,
                media,
                audio,
                activity,
                scheduler,
                capture,
                commands,
                hotkeys,
                ai_stream_cancel,
                ai_stream_generation,
                telemetry,
                cancel,
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap_state,
            commands::update_settings,
            commands::set_hit_region,
            commands::set_typing_focus,
            commands::set_island_visibility,
            commands::media::send_media_command,
            commands::media::set_audio_volume,
            commands::media::adjust_audio_volume,
            commands::media::toggle_audio_mute,
            commands::media::toggle_mic_mute,
            commands::media::set_audio_device,
            commands::media::refresh_audio,
            commands::media::get_synced_lyrics,
            commands::clipboard::list_clipboard,
            commands::clipboard::paste_clipboard_item,
            commands::clipboard::paste_clipboard_image,
            commands::clipboard::toggle_clipboard_pin,
            commands::clipboard::delete_clipboard_item,
            commands::clipboard::clear_unpinned_clipboard,
            commands::clipboard::strip_clipboard_plain_text,
            commands::clipboard::transform_text_tool,
            commands::clipboard::analyze_text_tool,
            commands::clipboard::pick_and_pin_app,
            commands::clipboard::launch_pinned_app,
            commands::clipboard::remove_pinned_app,
            commands::clipboard::pick_and_add_shelf_files,
            commands::clipboard::remove_shelf_item,
            commands::clipboard::clear_shelf_items,
            commands::clipboard::reveal_shelf_item,
            commands::clipboard::start_shelf_drag,
            commands::notes::create_note_folder,
            commands::notes::delete_note_folder,
            commands::notes::load_folder_note,
            commands::notes::save_note,
            commands::notes::timer_start,
            commands::notes::timer_pause,
            commands::notes::timer_add_minute,
            commands::notes::timer_reset,
            commands::notes::timer_set_preset,
            commands::notes::dismiss_timer_alert,
            commands::notes::create_natural_reminder,
            commands::notes::toggle_reminder_done,
            commands::notes::snooze_reminder,
            commands::notes::delete_reminder,
            commands::capture::start_capture_tool,
            commands::capture::get_capture_session,
            commands::capture::get_capture_image,
            commands::capture::cancel_capture_overlay,
            commands::capture::run_ocr_on_region,
            commands::capture::scan_qr_on_region,
            commands::capture::pick_screen_color,
            commands::capture::list_color_swatches,
            commands::capture::copy_annotated_png,
            commands::capture::save_annotated_png,
            commands::capture::send_annotated_png_to_shelf,
            commands::capture::start_screen_recording,
            commands::capture::stop_screen_recording,
            commands::system::get_quick_toggles,
            commands::system::set_quick_radio,
            commands::system::set_windows_dark_mode,
            commands::system::set_display_brightness,
            commands::system::open_vpn_settings,
            commands::system::search_weather_locations,
            commands::system::get_cached_weather,
            commands::system::get_weather_forecast,
            commands::system::set_weather_location,
            commands::system::search_command_apps,
            commands::system::launch_command_app,
            commands::system::eval_command_calc,
            commands::system::copy_plain_text,
            commands::system::open_external_url,
            commands::ai::get_ai_config,
            commands::ai::save_ai_config,
            commands::ai::list_ai_threads,
            commands::ai::create_ai_thread,
            commands::ai::delete_ai_thread,
            commands::ai::list_ai_messages,
            commands::ai::send_ai_message,
            commands::ai::cancel_ai_stream,
            commands::ai::test_ai_connection,
            commands::system::check_for_updates,
            commands::system::install_app_update,
            commands::get_monitors,
            commands::quit_app,
        ]);

    match builder.build(tauri::generate_context!()) {
        Ok(app) => {
            app.run(|_, event| {
                if matches!(
                    event,
                    tauri::RunEvent::Exit | tauri::RunEvent::ExitRequested { .. }
                ) {
                    cleanup_appbar();
                }
            });
        }
        Err(err) => {
            cleanup_appbar();
            tracing::error!(error = %err, "fatal error while running tauri application");
        }
    }
}
