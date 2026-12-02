//! 앱 데이터 경로. 필기는 `$APPDATA/notes`, 모델은 `$APPDATA/models` 아래에 둔다.

use std::path::PathBuf;

use anyhow::Result;
use tauri::{AppHandle, Manager};

fn ensure(dir: PathBuf) -> Result<PathBuf> {
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn notes_dir(app: &AppHandle) -> Result<PathBuf> {
    ensure(app.path().app_data_dir()?.join("notes"))
}

pub fn models_dir(app: &AppHandle) -> Result<PathBuf> {
    ensure(app.path().app_data_dir()?.join("models"))
}

pub fn settings_file(app: &AppHandle) -> Result<PathBuf> {
    Ok(ensure(app.path().app_config_dir()?)?.join("settings.json"))
}
