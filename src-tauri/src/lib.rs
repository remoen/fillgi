mod audio;
mod commands;
mod downloads;
mod importer;
mod notes;
mod paths;
mod recorder;
mod settings;
mod summary;
mod transcribe;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  tauri::Builder::default()
    .plugin(tauri_plugin_dialog::init())
    .plugin(tauri_plugin_opener::init())
    .manage(recorder::Recorder::default())
    .manage(downloads::Downloads::default())
    .setup(|app| {
      if cfg!(debug_assertions) {
        app.handle().plugin(
          tauri_plugin_log::Builder::default()
            .level(log::LevelFilter::Info)
            .build(),
        )?;
      }
      Ok(())
    })
    .invoke_handler(tauri::generate_handler![
      commands::list_models,
      commands::list_catalog,
      commands::download_model,
      commands::cancel_download,
      commands::list_audio_sources,
      commands::list_notes,
      commands::get_note,
      commands::update_note,
      commands::create_note,
      commands::delete_note,
      commands::import_audio,
      commands::generate_summary,
      commands::start_recording,
      commands::stop_recording,
      commands::get_settings,
      commands::update_settings,
      commands::read_theme_file,
      commands::write_theme_file,
      commands::app_paths,
      commands::open_dir,
      commands::open_privacy_settings,
    ])
    .run(tauri::generate_context!())
    .expect("error while building tauri application");
}
