// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod commands;
mod keyring_store;
mod ocr;
mod picture;

use std::sync::Arc;

use tauri::Manager;
use tauri_plugin_global_shortcut::ShortcutState;
use tauri_plugin_window_state::StateFlags;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        // Decorations are not restored: a state saved by the old framed window would bring the frame back.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::all() & !StateFlags::DECORATIONS)
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        // The Save dialog for translated pictures, opened from Rust (`picture::picture_save`).
        .plugin(tauri_plugin_dialog::init())
        // The only global shortcut is the clipboard toggle, registered in `clipboard::init`.
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        clipboard::toggle_from_shortcut(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let secrets = keyring_store::platform_secrets(&config_dir)?;
            let state = commands::AppState::new(config_dir, Arc::new(secrets));
            // Before anything can produce a message (the shortcut registration below, for one).
            commands::apply_ui_language(&state.settings.lock().unwrap());
            app.manage(state);
            clipboard::init(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::set_api_key,
            commands::list_languages,
            commands::list_engines,
            commands::list_fonts,
            commands::detect,
            commands::resolve,
            commands::translate,
            commands::cancel,
            commands::set_last_engine,
            commands::set_clipboard_watch,
            commands::history_list,
            commands::history_save,
            commands::history_star,
            commands::history_delete,
            picture::picture_read,
            picture::picture_translate,
            picture::picture_ai,
            picture::picture_save,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Translator");
}
