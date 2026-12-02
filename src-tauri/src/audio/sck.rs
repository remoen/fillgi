//! 프로그램/시스템 소리 캡처 — macOS ScreenCaptureKit (macOS 13+).
//! "화면 및 시스템 오디오 녹음" 권한이 필요하다. 개발 중에는 터미널 앱에 권한을 준다.

use std::any::Any;
use std::collections::HashSet;

use anyhow::{anyhow, Context, Result};
use screencapturekit::prelude::*;

use super::{spawn_capture, AudioApp, CaptureHandle, ChunkSender, Msg, SAMPLE_RATE};

pub enum Target {
    System,
    App(String),
}

/// 창이 떠 있는 일반 앱 목록 (bundle id 기준 중복 제거)
pub fn list_apps() -> Result<Vec<AudioApp>> {
    let content = SCShareableContent::get().map_err(|e| anyhow!("{e:?}"))?;
    let snap = content.snapshot().context("앱 목록을 읽을 수 없습니다")?;
    let own_pid = std::process::id() as i32;

    let with_windows: HashSet<usize> = snap
        .windows
        .iter()
        .filter(|w| w.is_on_screen && w.window_layer == 0)
        .filter_map(|w| w.owning_app_index)
        .collect();

    let mut seen = HashSet::new();
    let mut apps: Vec<AudioApp> = snap
        .applications
        .iter()
        .enumerate()
        .filter(|(i, a)| {
            with_windows.contains(i) && a.process_id != own_pid && !a.bundle_identifier.is_empty()
        })
        .filter(|(_, a)| seen.insert(a.bundle_identifier.clone()))
        .map(|(_, a)| AudioApp { id: a.bundle_identifier.clone(), name: a.application_name.clone() })
        .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    Ok(apps)
}

pub fn app_name(bundle_id: &str) -> String {
    list_apps()
        .ok()
        .and_then(|apps| apps.into_iter().find(|a| a.id == bundle_id))
        .map_or_else(|| bundle_id.to_string(), |a| a.name)
}

struct AudioOut {
    source: usize,
    tx: ChunkSender,
}

impl SCStreamOutputTrait for AudioOut {
    fn did_output_sample_buffer(&self, sample: CMSampleBuffer, of_type: SCStreamOutputType) {
        if !matches!(of_type, SCStreamOutputType::Audio) {
            return;
        }
        let Ok(list) = sample.audio_buffer_list() else { return };
        // mono로 요청했으므로 첫 버퍼만 쓴다 (Float32 PCM)
        let Some(buffer) = list.get(0) else { return };
        let samples: Vec<f32> = buffer
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_ne_bytes(*b))
            .collect();
        if !samples.is_empty() {
            let _ = self.tx.send(Msg::Chunk { source: self.source, samples });
        }
    }
}

/// 비디오 출력을 받지 않으면 ScreenCaptureKit이 경고를 쏟아내므로 버리는 핸들러를 단다
struct DiscardScreen;

impl SCStreamOutputTrait for DiscardScreen {
    fn did_output_sample_buffer(&self, _: CMSampleBuffer, _: SCStreamOutputType) {}
}

struct StreamGuard(SCStream);

impl Drop for StreamGuard {
    fn drop(&mut self) {
        if let Err(e) = self.0.stop_capture() {
            log::warn!("ScreenCaptureKit 정지 실패: {e:?}");
        }
    }
}

pub fn start(target: Target, source: usize, tx: ChunkSender) -> Result<CaptureHandle> {
    let name = match &target {
        Target::System => "system".to_string(),
        Target::App(id) => format!("app-{id}"),
    };
    spawn_capture(&name, move || {
        let content = SCShareableContent::get()
            .map_err(|e| anyhow!("화면 및 시스템 오디오 녹음 권한이 필요합니다 ({e:?})"))?;
        let displays = content.displays();
        let display = displays.first().context("디스플레이를 찾을 수 없습니다")?;

        let filter = match &target {
            Target::System => SCContentFilter::create()
                .with_display(display)
                .with_excluding_windows(&[])
                .build(),
            Target::App(bundle_id) => {
                let apps = content.applications();
                let app = apps
                    .iter()
                    .find(|a| &a.bundle_identifier() == bundle_id)
                    .with_context(|| format!("실행 중인 프로그램을 찾을 수 없습니다: {bundle_id}"))?;
                SCContentFilter::create()
                    .with_display(display)
                    .with_including_applications(&[app], &[])
                    .build()
            }
        }
        .map_err(|e| anyhow!("캡처 필터 생성 실패: {e:?}"))?;

        let config = SCStreamConfiguration::new()
            .with_width(2)
            .with_height(2)
            .with_captures_audio(true)
            .with_sample_rate(SAMPLE_RATE as i32)
            .with_channel_count(1)
            .with_excludes_current_process_audio(true);

        let mut stream = SCStream::new(&filter, &config).map_err(|e| anyhow!("{e:?}"))?;
        stream
            .add_output_handler(DiscardScreen, SCStreamOutputType::Screen)
            .map_err(|e| anyhow!("{e:?}"))?;
        stream
            .add_output_handler(AudioOut { source, tx }, SCStreamOutputType::Audio)
            .map_err(|e| anyhow!("{e:?}"))?;
        stream
            .start_capture()
            .map_err(|e| anyhow!("캡처를 시작할 수 없습니다 (권한 확인): {e:?}"))?;
        Ok(Box::new(StreamGuard(stream)) as Box<dyn Any>)
    })
}
