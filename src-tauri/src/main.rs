// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod keyring_store;

use std::sync::Arc;

use tauri::Manager;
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
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let secrets = keyring_store::platform_secrets(&config_dir)?;
            app.manage(commands::AppState::new(config_dir, Arc::new(secrets)));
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running Translator");
}
