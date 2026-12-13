//! 프론트엔드에서 호출하는 명령. 계약은 docs/ipc-contract.md, src/lib/ipc/types.ts 참고.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use fillgi_stt::catalog::{self, CatalogModel};

use crate::audio::{self, AudioSources};
use crate::downloads::Downloads;
use crate::notes::{Note, NoteMeta, NotePatch, NoteStore};
use crate::recorder::{Recorder, RecordingConfig};
use crate::settings::{self, Settings};
use crate::{importer, paths, summary};

type CmdResult<T> = Result<T, String>;

fn err(e: anyhow::Error) -> String {
    format!("{e:#}")
}

fn store(app: &AppHandle) -> CmdResult<NoteStore> {
    Ok(NoteStore::new(paths::notes_dir(app).map_err(err)?))
}

/// 블로킹 작업(파일/오디오)을 tokio 워커 밖에서 실행
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

// ── 모델 / 소스 ──

#[tauri::command]
pub fn list_models(app: AppHandle) -> CmdResult<Vec<fillgi_stt::ModelInfo>> {
    let (models, broken) =
        fillgi_stt::registry::scan(&paths::models_dir(&app).map_err(err)?).map_err(|e| e.to_string())?;
    for e in broken {
        log::warn!("모델을 읽을 수 없습니다: {e}");
    }
    Ok(models.into_iter().map(|m| m.info).collect())
}

/// 앱에서 받을 수 있는 모델 목록 (설치 여부 포함)
#[tauri::command]
pub fn list_catalog(app: AppHandle) -> CmdResult<Vec<CatalogModel>> {
    Ok(catalog::list(&paths::models_dir(&app).map_err(err)?))
}

/// 모델을 받아 모델 폴더에 설치한다. 진행 상황은 `model:download` 이벤트. 취소하면 false.
#[tauri::command]
pub async fn download_model(app: AppHandle, id: String) -> CmdResult<bool> {
    blocking(move || app.state::<Downloads>().download(&app, &id)).await
}

#[tauri::command]
pub fn cancel_download(downloads: State<'_, Downloads>, id: String) -> CmdResult<()> {
    downloads.cancel(&id);
    Ok(())
}

#[tauri::command]
pub async fn list_audio_sources() -> CmdResult<AudioSources> {
    blocking(|| Ok(audio::list_sources())).await
}

// ── 필기 ──

#[tauri::command]
pub fn list_notes(app: AppHandle) -> CmdResult<Vec<NoteMeta>> {
    store(&app)?.list().map_err(err)
}

#[tauri::command]
pub fn get_note(app: AppHandle, id: String) -> CmdResult<Note> {
    store(&app)?.get(&id).map_err(err)
}

#[tauri::command]
pub fn update_note(app: AppHandle, id: String, patch: NotePatch) -> CmdResult<NoteMeta> {
    store(&app)?.update(&id, patch).map_err(err)
}

#[tauri::command]
pub fn delete_note(app: AppHandle, recorder: State<'_, Recorder>, id: String) -> CmdResult<()> {
    if recorder.recording_note().as_deref() == Some(id.as_str()) {
        return Err("녹음 중인 필기는 삭제할 수 없습니다.".into());
    }
    store(&app)?.delete(&id).map_err(err)
}

#[tauri::command]
pub fn create_note(app: AppHandle, title: String) -> CmdResult<NoteMeta> {
    let meta = NoteMeta::new(title);
    store(&app)?.create(&meta).map_err(err)?;
    Ok(meta)
}

#[tauri::command]
pub async fn import_audio(app: AppHandle, path: String, title: Option<String>) -> CmdResult<NoteMeta> {
    let store = store(&app)?;
    blocking(move || importer::import(&store, &PathBuf::from(path), title)).await
}

#[tauri::command]
pub async fn generate_summary(app: AppHandle, id: String) -> CmdResult<String> {
    let store = store(&app)?;
    let note = store.get(&id).map_err(err)?;
    let settings = settings::load(&app).map_err(err)?;
    let text = summary::generate(&settings.summary, &note).await.map_err(err)?;
    store.write_summary(&id, &text).map_err(err)?;
    Ok(text)
}

// ── 녹음 ──

#[tauri::command]
pub async fn start_recording(
    app: AppHandle,
    note_id: String,
    config: RecordingConfig,
) -> CmdResult<NoteMeta> {
    let store = store(&app)?;
    let models_dir = paths::models_dir(&app).map_err(err)?;
    blocking(move || app.state::<Recorder>().start(&app, &store, &models_dir, &note_id, config)).await
}

#[tauri::command]
pub async fn stop_recording(app: AppHandle) -> CmdResult<()> {
    let store = store(&app)?;
    blocking(move || app.state::<Recorder>().stop(&app, &store)).await
}

// ── 설정 ──

#[tauri::command]
pub fn get_settings(app: AppHandle) -> CmdResult<Settings> {
    settings::load(&app).map_err(err)
}

#[tauri::command]
pub fn update_settings(app: AppHandle, settings: Settings) -> CmdResult<Settings> {
    settings::save(&app, &settings).map_err(err)?;
    Ok(settings)
}

// ── 테마 파일 ──
// 경로는 사용자가 파일 대화상자에서 고른 것. 내용 검증은 프론트엔드(src/lib/theme/file.ts)가 한다.

const THEME_FILE_MAX_BYTES: u64 = 64 * 1024;

fn theme_file_path(path: &str) -> CmdResult<PathBuf> {
    let path = PathBuf::from(path);
    let is_json = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
    if !is_json {
        return Err("테마 파일은 .json 이어야 합니다.".into());
    }
    Ok(path)
}

#[tauri::command]
pub fn read_theme_file(path: String) -> CmdResult<String> {
    let path = theme_file_path(&path)?;
    let len = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if len > THEME_FILE_MAX_BYTES {
        return Err("테마 파일이 너무 큽니다.".into());
    }
    std::fs::read_to_string(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn write_theme_file(path: String, contents: String) -> CmdResult<()> {
    let path = theme_file_path(&path)?;
    if contents.len() as u64 > THEME_FILE_MAX_BYTES {
        return Err("테마 파일이 너무 큽니다.".into());
    }
    std::fs::write(&path, contents).map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPaths {
    notes_dir: String,
    models_dir: String,
}

#[tauri::command]
pub fn app_paths(app: AppHandle) -> CmdResult<AppPaths> {
    Ok(AppPaths {
        notes_dir: paths::notes_dir(&app).map_err(err)?.to_string_lossy().into_owned(),
        models_dir: paths::models_dir(&app).map_err(err)?.to_string_lossy().into_owned(),
    })
}

/// `notes` | `models` 폴더를 Finder/탐색기에서 연다
#[tauri::command]
pub fn open_dir(app: AppHandle, kind: String) -> CmdResult<()> {
    let dir = match kind.as_str() {
        "notes" => paths::notes_dir(&app),
        "models" => paths::models_dir(&app),
        _ => return Err(format!("알 수 없는 폴더: {kind}")),
    }
    .map_err(err)?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// 개인정보 보호 설정 열기: `microphone` | `screen` (화면 및 시스템 오디오 녹음, macOS만)
#[tauri::command]
pub fn open_privacy_settings(app: AppHandle, kind: String) -> CmdResult<()> {
    let url = privacy_settings_url(&kind)?;
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn privacy_settings_url(kind: &str) -> CmdResult<String> {
    match kind {
        "microphone" => Ok("ms-settings:privacy-microphone".into()),
        // Windows는 프로그램/시스템 소리 캡처에 권한이 필요 없다
        "screen" => Err("Windows에서는 따로 권한이 필요 없습니다".into()),
        _ => Err(format!("알 수 없는 설정: {kind}")),
    }
}

#[cfg(not(windows))]
fn privacy_settings_url(kind: &str) -> CmdResult<String> {
    let pane = match kind {
        "microphone" => "Privacy_Microphone",
        "screen" => "Privacy_ScreenCapture",
        _ => return Err(format!("알 수 없는 설정: {kind}")),
    };
    Ok(format!("x-apple.systempreferences:com.apple.preference.security?{pane}"))
}
