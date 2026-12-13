//! 녹음: 열려 있는 필기에 선택된 소스를 동시에 캡처해 소스별 트랙으로 저장한다.
//! 정지하면 트랙을 믹스해 필기 음성(audio.wav) 뒤에 이어 붙인다. 기존 전사/요약은 건드리지 않는다.
//!
//! 모델을 고르면 소스마다 전사 워커(transcribe.rs)를 붙여 실시간으로 받아 적고,
//! 정지할 때 확정 세그먼트를 transcript.md 뒤에 시간순으로 이어 쓴다.

use std::path::Path;
use std::sync::atomic::AtomicU32;
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::Instant;

use anyhow::{anyhow, bail, Context, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::audio::{self, wav, CaptureHandle, Msg, SAMPLE_RATE};
use crate::notes::{self, NoteMeta, NoteSource, NoteStore, Recording, SourceKind, Track};
use crate::transcribe::{self, Worker, WorkerConfig};

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum CaptureSource {
    Input { device_id: Option<String> },
    App { app_id: String },
    System,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingConfig {
    pub model_id: Option<String>,
    pub language: Option<String>,
    pub sources: Vec<CaptureSource>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RecorderStatus {
    Idle,
    Loading { model_id: Option<String> },
    Recording { note_id: String, started_at: i64, transcribing: bool },
    Error { message: String },
}

pub fn emit_status(app: &AppHandle, status: RecorderStatus) {
    let _ = app.emit("recorder:status", status);
}

struct Active {
    note_id: String,
    recording: Recording,
    /// 각 트랙의 소스 종류 (믹스 대상 판단용)
    kinds: Vec<SourceKind>,
    captures: Vec<CaptureHandle>,
    tx: mpsc::Sender<Msg>,
    writer: JoinHandle<Result<Vec<u64>>>,
    workers: Vec<Worker>,
}

#[derive(Default)]
pub struct Recorder {
    active: Mutex<Option<Active>>,
}

fn describe(source: &CaptureSource) -> NoteSource {
    let (id, kind, label) = match source {
        CaptureSource::Input { device_id } => {
            ("input".to_string(), SourceKind::Input, audio::mic::label(device_id.as_deref()))
        }
        #[cfg(any(target_os = "macos", windows))]
        CaptureSource::App { app_id } => {
            (format!("app:{app_id}"), SourceKind::App, audio::platform::app_name(app_id))
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        CaptureSource::App { app_id } => (format!("app:{app_id}"), SourceKind::App, app_id.clone()),
        CaptureSource::System => ("system".to_string(), SourceKind::System, "시스템 오디오".to_string()),
    };
    NoteSource { id, kind, label }
}

fn start_capture(source: &CaptureSource, index: usize, tx: audio::ChunkSender) -> Result<CaptureHandle> {
    match source {
        CaptureSource::Input { device_id } => audio::mic::start(device_id.clone(), index, tx),
        #[cfg(any(target_os = "macos", windows))]
        CaptureSource::App { app_id } => {
            audio::platform::start(audio::platform::Target::App(app_id.clone()), index, tx)
        }
        #[cfg(any(target_os = "macos", windows))]
        CaptureSource::System => audio::platform::start(audio::platform::Target::System, index, tx),
        #[cfg(not(any(target_os = "macos", windows)))]
        _ => bail!("이 운영체제에서는 아직 프로그램/시스템 소리 캡처를 지원하지 않습니다"),
    }
}

impl Recorder {
    pub fn start(
        &self,
        app: &AppHandle,
        store: &NoteStore,
        models_dir: &Path,
        note_id: &str,
        config: RecordingConfig,
    ) -> Result<NoteMeta> {
        let mut active = self.active.lock();
        if active.is_some() {
            bail!("이미 녹음 중입니다.");
        }
        if config.sources.is_empty() {
            bail!("입력 소스를 하나 이상 선택하세요.");
        }

        let original = store.meta(note_id)?;
        let mut meta = original.clone();
        let index = meta.recordings.len();
        let sources: Vec<NoteSource> = config.sources.iter().map(describe).collect();
        let tracks: Vec<Track> = sources
            .iter()
            .map(|s| Track { source_id: s.id.clone(), file: notes::track_file_name(index, &s.id) })
            .collect();
        let kinds: Vec<SourceKind> = sources.iter().map(|s| s.kind).collect();
        let ids: Vec<String> = sources.iter().map(|s| s.id.clone()).collect();
        for source in sources {
            meta.upsert_source(source);
        }
        if config.model_id.is_some() {
            meta.model_id = config.model_id.clone();
        }
        // Loading 상태를 보내기 전에 만들어 둔다 (여기서 실패하면 되돌릴 것이 없다)
        let tracks_dir = store.tracks_dir(note_id)?;
        store.save_meta(&meta)?;
        emit_status(app, RecorderStatus::Loading { model_id: config.model_id.clone() });

        // 모델을 고른 경우 소스마다 전사 워커를 띄운다 (모델도 소스마다 로드)
        let workers = match &config.model_id {
            None => Vec::new(),
            Some(model_id) => {
                let spawned = (|| -> Result<Vec<Worker>> {
                    let model = transcribe::find_model(models_dir, model_id)?;
                    let models = transcribe::load_models(&model, ids.len())?;
                    let next_id = Arc::new(AtomicU32::new(store.get(note_id)?.transcript.len() as u32));
                    models
                        .into_iter()
                        .zip(&ids)
                        .map(|(model, source_id)| {
                            transcribe::spawn(
                                model,
                                WorkerConfig {
                                    app: app.clone(),
                                    note_id: note_id.to_string(),
                                    source_id: source_id.clone(),
                                    language: config.language.clone(),
                                    offset_ms: meta.duration_ms,
                                    next_id: next_id.clone(),
                                },
                            )
                        })
                        .collect()
                })();
                match spawned {
                    Ok(workers) => workers,
                    Err(e) => {
                        let _ = store.save_meta(&original);
                        emit_status(app, RecorderStatus::Idle);
                        return Err(e);
                    }
                }
            }
        };
        let transcribing = !workers.is_empty();
        let stt: Vec<_> = if transcribing {
            workers.iter().map(|w| Some(w.tx.clone())).collect()
        } else {
            vec![None; ids.len()]
        };

        let paths: Vec<_> = tracks.iter().map(|t| tracks_dir.join(&t.file)).collect();
        let (tx, rx) = mpsc::channel::<Msg>();
        let start = Instant::now();
        let spawned = {
            let (paths, app) = (paths.clone(), app.clone());
            std::thread::Builder::new()
                .name("recorder-writer".into())
                .spawn(move || wav::record_tracks(rx, paths, ids, stt, start, app))
        };
        let writer = match spawned {
            Ok(writer) => writer,
            Err(e) => {
                workers.into_iter().for_each(|w| drop(w.join()));
                let _ = store.save_meta(&original);
                emit_status(app, RecorderStatus::Idle);
                return Err(e.into());
            }
        };

        let mut captures = Vec::new();
        for (i, source) in config.sources.iter().enumerate() {
            match start_capture(source, i, tx.clone()) {
                Ok(handle) => captures.push(handle),
                Err(e) => {
                    captures.into_iter().for_each(CaptureHandle::stop);
                    let _ = tx.send(Msg::Finish);
                    let _ = writer.join();
                    workers.into_iter().for_each(|w| drop(w.join()));
                    paths.iter().for_each(|p| drop(std::fs::remove_file(p)));
                    let _ = store.save_meta(&original);
                    emit_status(app, RecorderStatus::Idle);
                    return Err(e.context(format!("{} 캡처 실패", describe(source).label)));
                }
            }
        }

        let started_at = notes::now_ms();
        emit_status(
            app,
            RecorderStatus::Recording { note_id: note_id.to_string(), started_at, transcribing },
        );
        *active = Some(Active {
            note_id: note_id.to_string(),
            recording: Recording { started_at, offset_ms: meta.duration_ms, duration_ms: 0, tracks },
            kinds,
            captures,
            tx,
            writer,
            workers,
        });
        Ok(meta)
    }

    pub fn stop(&self, app: &AppHandle, store: &NoteStore) -> Result<()> {
        let Some(active) = self.active.lock().take() else {
            bail!("녹음 중이 아닙니다.");
        };
        let Active { note_id, mut recording, kinds, captures, tx, writer, workers } = active;

        let result = (|| -> Result<()> {
            captures.into_iter().for_each(CaptureHandle::stop);
            let _ = tx.send(Msg::Finish);
            let written = writer.join().map_err(|_| anyhow!("녹음 스레드가 비정상 종료되었습니다"))??;
            // 트랙 기록이 끝나면 워커 입력이 닫히고, 워커는 남은 오디오를 확정한 뒤 끝난다
            let new_segments: Vec<_> = workers.into_iter().flat_map(Worker::join).collect();

            // 시스템 소리에는 이미 모든 프로그램 소리가 들어 있으므로 함께 고른 앱 트랙은 믹스에서 뺀다
            let tracks_dir = store.tracks_dir(&note_id)?;
            let has_system = kinds.contains(&SourceKind::System);
            let mix_tracks: Vec<_> = recording
                .tracks
                .iter()
                .zip(&kinds)
                .filter(|(_, kind)| !(has_system && **kind == SourceKind::App))
                .map(|(t, _)| tracks_dir.join(&t.file))
                .collect();
            let session_mix = tracks_dir.join("mix.tmp.wav");
            wav::mix(&mix_tracks, &session_mix).context("음성 믹스 실패")?;

            let offset = recording.offset_ms * SAMPLE_RATE as u64 / 1000;
            let total = wav::append(&store.audio_path(&note_id)?, &session_mix, offset)
                .context("음성 저장 실패");
            let _ = std::fs::remove_file(&session_mix);
            let total = total?;

            let samples = written.iter().copied().max().unwrap_or(0);
            recording.duration_ms = samples * 1000 / SAMPLE_RATE as u64;
            // 녹음 중 제목/소스가 바뀌었을 수 있으므로 디스크의 최신 meta에 반영한다
            let mut meta = store.meta(&note_id)?;
            meta.duration_ms = total * 1000 / SAMPLE_RATE as u64;
            meta.recordings.push(recording);
            store.save_meta(&meta)?;

            if !new_segments.is_empty() {
                let mut segments = store.get(&note_id)?.transcript;
                segments.extend(new_segments);
                segments.sort_by_key(|s| (s.start_ms, s.end_ms));
                for (i, seg) in segments.iter_mut().enumerate() {
                    seg.id = i as u32;
                }
                store.write_transcript(&meta, &segments)?;
            }
            Ok(())
        })();

        match &result {
            Ok(()) => emit_status(app, RecorderStatus::Idle),
            Err(e) => emit_status(app, RecorderStatus::Error { message: format!("{e:#}") }),
        }
        result
    }

    pub fn recording_note(&self) -> Option<String> {
        self.active.lock().as_ref().map(|a| a.note_id.clone())
    }
}
