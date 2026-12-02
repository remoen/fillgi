//! 녹음 중 실시간 전사. 소스마다 워커 스레드 하나가 `fillgi_stt::StreamingTranscriber`를 돌린다.
//! 트랙 기록 스레드가 보낸 오디오(16kHz mono, 무음 패딩 포함)를 받아
//! `transcript:partial` / `transcript:final` 이벤트를 보내고, 확정 세그먼트를 모아 돌려준다.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

use anyhow::{anyhow, Context, Result};
use fillgi_stt::recognizer::{self, LoadOptions};
use fillgi_stt::{registry, InstalledModel, Recognizer, StreamConfig, StreamEvent, StreamingTranscriber};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::audio::SAMPLE_RATE;
use crate::notes::Segment;

pub fn find_model(models_dir: &Path, model_id: &str) -> Result<InstalledModel> {
    let (models, _broken) = registry::scan(models_dir)?;
    models
        .into_iter()
        .find(|m| m.info.id == model_id)
        .with_context(|| format!("설치된 모델을 찾을 수 없습니다: {model_id}"))
}

/// 소스 수만큼 모델을 로드한다. 동시에 돌므로 CPU 스레드를 나눠 준다.
pub fn load_models(model: &InstalledModel, count: usize) -> Result<Vec<Box<dyn Recognizer>>> {
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let opts = LoadOptions { threads: Some((cores / count.max(1)).max(1)), ..Default::default() };
    (0..count)
        .map(|_| recognizer::load(model, &opts).map_err(|e| anyhow!("모델 로드 실패: {e}")))
        .collect()
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PartialPayload<'a> {
    note_id: &'a str,
    source_id: &'a str,
    text: &'a str,
    start_ms: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct FinalPayload<'a> {
    note_id: &'a str,
    #[serde(flatten)]
    segment: &'a Segment,
}

pub struct Worker {
    pub tx: mpsc::Sender<Vec<f32>>,
    handle: JoinHandle<Vec<Segment>>,
}

impl Worker {
    /// 입력 채널이 닫힌 뒤(트랙 기록 종료) 남은 오디오까지 확정한 세그먼트를 돌려준다
    pub fn join(self) -> Vec<Segment> {
        drop(self.tx);
        self.handle.join().unwrap_or_default()
    }
}

pub struct WorkerConfig {
    pub app: AppHandle,
    pub note_id: String,
    pub source_id: String,
    pub language: Option<String>,
    /// 필기 음성 기준 시작 위치 (이전 녹음 길이)
    pub offset_ms: u64,
    /// 필기 안에서 세그먼트 id를 이어서 매기기 위한 공용 카운터
    pub next_id: Arc<AtomicU32>,
}

pub fn spawn(model: Box<dyn Recognizer>, cfg: WorkerConfig) -> Result<Worker> {
    let (tx, rx) = mpsc::channel::<Vec<f32>>();
    let handle = std::thread::Builder::new()
        .name(format!("stt-{}", cfg.source_id))
        .spawn(move || {
            let mut stt = StreamingTranscriber::new(
                model,
                StreamConfig {
                    input_sample_rate: SAMPLE_RATE,
                    language: cfg.language.clone(),
                    ..Default::default()
                },
            );
            let mut segments = Vec::new();
            while let Ok(samples) = rx.recv() {
                match stt.push(&samples) {
                    Ok((_, events)) => handle_events(&cfg, events, &mut segments),
                    Err(e) => log::warn!("[{}] 전사 오류: {e}", cfg.source_id),
                }
            }
            match stt.flush() {
                Ok(events) => handle_events(&cfg, events, &mut segments),
                Err(e) => log::warn!("[{}] 전사 마무리 오류: {e}", cfg.source_id),
            }
            segments
        })?;
    Ok(Worker { tx, handle })
}

fn handle_events(cfg: &WorkerConfig, events: Vec<StreamEvent>, out: &mut Vec<Segment>) {
    for event in events {
        match event {
            StreamEvent::Partial { text, start_ms } => {
                let _ = cfg.app.emit(
                    "transcript:partial",
                    PartialPayload {
                        note_id: &cfg.note_id,
                        source_id: &cfg.source_id,
                        text: &text,
                        start_ms: cfg.offset_ms + start_ms,
                    },
                );
            }
            StreamEvent::Final { text, start_ms, end_ms, .. } => {
                if text.trim().is_empty() {
                    continue;
                }
                let segment = Segment {
                    id: cfg.next_id.fetch_add(1, Ordering::Relaxed),
                    source_id: cfg.source_id.clone(),
                    text,
                    start_ms: cfg.offset_ms + start_ms,
                    end_ms: cfg.offset_ms + end_ms,
                };
                let _ = cfg
                    .app
                    .emit("transcript:final", FinalPayload { note_id: &cfg.note_id, segment: &segment });
                out.push(segment);
            }
        }
    }
}

#[cfg(test)]
mod bench {
    use super::*;

    /// FILLGI_TEST_MODEL_DIR=<모델 폴더> FILLGI_TEST_WAV=<16kHz wav> FILLGI_TEST_STREAMS=2
    /// cargo test -p fillgi concurrent_streams -- --ignored --nocapture
    #[test]
    #[ignore = "실제 모델과 음성 파일 필요"]
    fn concurrent_streams() {
        let dir = std::env::var("FILLGI_TEST_MODEL_DIR").expect("FILLGI_TEST_MODEL_DIR");
        let wav = std::env::var("FILLGI_TEST_WAV").expect("FILLGI_TEST_WAV");
        let n: usize = std::env::var("FILLGI_TEST_STREAMS").ok().and_then(|v| v.parse().ok()).unwrap_or(2);

        let audio: Vec<f32> = hound::WavReader::open(&wav)
            .unwrap()
            .samples::<i16>()
            .map(|s| s.unwrap() as f32 / i16::MAX as f32)
            .collect();
        let secs = audio.len() as f64 / SAMPLE_RATE as f64;

        let model = InstalledModel::open(Path::new(&dir)).unwrap();
        let t = std::time::Instant::now();
        let models = load_models(&model, n).unwrap();
        println!("모델 {}개 로드: {:.1}s", n, t.elapsed().as_secs_f64());

        let t = std::time::Instant::now();
        let handles: Vec<_> = models
            .into_iter()
            .enumerate()
            .map(|(i, model)| {
                let audio = audio.clone();
                std::thread::spawn(move || {
                    let mut stt = StreamingTranscriber::new(
                        model,
                        StreamConfig { input_sample_rate: SAMPLE_RATE, ..Default::default() },
                    );
                    let mut finals = Vec::new();
                    let mut partials = 0;
                    let mut events: Vec<StreamEvent> = Vec::new();
                    for chunk in audio.chunks(SAMPLE_RATE as usize / 10) {
                        events.extend(stt.push(chunk).unwrap().1);
                    }
                    events.extend(stt.flush().unwrap());
                    for e in events {
                        match e {
                            StreamEvent::Partial { .. } => partials += 1,
                            StreamEvent::Final { text, start_ms, end_ms, .. } => {
                                finals.push(format!("[{start_ms}-{end_ms}] {text}"))
                            }
                        }
                    }
                    (i, partials, finals)
                })
            })
            .collect();
        for h in handles {
            let (i, partials, finals) = h.join().unwrap();
            println!("스트림 {i}: partial {partials}회, final {}개", finals.len());
            for f in finals.iter().take(5) {
                println!("  {f}");
            }
        }
        let wall = t.elapsed().as_secs_f64();
        println!("음성 {secs:.1}s × {n}스트림 처리: {wall:.1}s (실시간 대비 {:.2}배 빠름)", secs / wall);
    }
}
