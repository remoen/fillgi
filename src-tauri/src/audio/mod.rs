//! 오디오 캡처. 각 소스는 자기 스레드에서 16kHz mono f32 청크를 만들어 하나의 채널로 보낸다.

#[cfg(windows)]
pub mod loopback;
pub mod mic;
pub mod resample;
#[cfg(target_os = "macos")]
pub mod sck;
pub mod wav;

/// 프로그램/시스템 소리 캡처 구현: macOS는 ScreenCaptureKit, Windows는 WASAPI 프로세스 루프백
#[cfg(windows)]
pub use loopback as platform;
#[cfg(target_os = "macos")]
pub use sck as platform;

use std::any::Any;
use std::sync::mpsc;
use std::thread::JoinHandle;

use anyhow::{anyhow, Result};
use serde::Serialize;

/// 저장/전사 공통 샘플레이트
pub const SAMPLE_RATE: u32 = 16_000;

pub enum Msg {
    Chunk { source: usize, samples: Vec<f32> },
    Finish,
}

pub type ChunkSender = mpsc::Sender<Msg>;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioApp {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSources {
    pub inputs: Vec<InputDevice>,
    pub apps: Vec<AudioApp>,
    pub system_available: bool,
    /// 프로그램/시스템 소리를 쓸 수 없는 이유 (권한 거부 등)
    pub system_error: Option<String>,
}

pub fn list_sources() -> AudioSources {
    let inputs = mic::list_inputs().unwrap_or_else(|e| {
        log::warn!("입력 장치 목록 실패: {e:#}");
        Vec::new()
    });

    #[cfg(target_os = "macos")]
    let (apps, system_error) = match sck::list_apps() {
        Ok(apps) => (apps, None),
        Err(e) => {
            log::warn!("ScreenCaptureKit 사용 불가: {e:#}");
            (Vec::new(), Some("화면 및 시스템 오디오 녹음 권한이 필요합니다.".to_string()))
        }
    };
    // Windows는 권한이 필요 없어서 목록을 못 읽어도 시스템 소리는 쓸 수 있다
    #[cfg(windows)]
    let (apps, system_error) = match loopback::list_apps() {
        Ok(apps) => (apps, None),
        Err(e) => {
            log::warn!("프로그램 목록 실패: {e:#}");
            (Vec::new(), None)
        }
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let (apps, system_error) =
        (Vec::new(), Some("이 운영체제에서는 아직 지원하지 않습니다.".to_string()));

    AudioSources { inputs, apps, system_available: system_error.is_none(), system_error }
}

/// 실행 중인 캡처. `stop()`하면 스레드가 스트림을 정리하고 종료한다.
pub struct CaptureHandle {
    stop: mpsc::Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl CaptureHandle {
    pub fn stop(mut self) {
        let _ = self.stop.send(());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// `setup`을 전용 스레드에서 실행한다. setup이 반환한 guard(스트림)는 stop 될 때까지 그 스레드에 살아 있다.
/// 플랫폼 스트림 객체가 `Send`가 아니어도 되도록 생성과 해제를 같은 스레드에서 한다.
pub fn spawn_capture<F>(name: &str, setup: F) -> Result<CaptureHandle>
where
    F: FnOnce() -> Result<Box<dyn Any>> + Send + 'static,
{
    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let thread = std::thread::Builder::new()
        .name(format!("capture-{name}"))
        .spawn(move || match setup() {
            Ok(guard) => {
                let _ = ready_tx.send(Ok(()));
                let _ = stop_rx.recv();
                drop(guard);
            }
            Err(e) => {
                let _ = ready_tx.send(Err(format!("{e:#}")));
            }
        })?;

    match ready_rx.recv() {
        Ok(Ok(())) => Ok(CaptureHandle { stop: stop_tx, thread: Some(thread) }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(anyhow!(e))
        }
        Err(_) => Err(anyhow!("캡처 스레드가 비정상 종료되었습니다")),
    }
}

/// 여러 채널 interleaved 샘플을 mono로
pub fn downmix(data: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return data.to_vec();
    }
    data.chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

#[cfg(test)]
mod smoke {
    use super::*;

    #[test]
    #[ignore = "실제 오디오 장치/권한 필요"]
    fn capture_two_seconds() {
        let sources = list_sources();
        println!("inputs: {:?}", sources.inputs.iter().map(|d| &d.name).collect::<Vec<_>>());
        println!("apps: {:?}", sources.apps.iter().map(|a| &a.name).collect::<Vec<_>>());
        println!("system available: {}", sources.system_available);

        let (tx, rx) = mpsc::channel();
        let mut handles = vec![];
        match mic::start(None, 0, tx.clone()) {
            Ok(h) => handles.push(h),
            Err(e) => println!("mic error: {e:#}"),
        }
        #[cfg(any(target_os = "macos", windows))]
        match platform::start(platform::Target::System, 1, tx.clone()) {
            Ok(h) => handles.push(h),
            Err(e) => println!("system error: {e:#}"),
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
        handles.into_iter().for_each(CaptureHandle::stop);
        drop(tx);
        let mut counts = [0usize; 2];
        let mut peaks = [0f32; 2];
        while let Ok(Msg::Chunk { source, samples }) = rx.try_recv() {
            counts[source] += samples.len();
            peaks[source] = samples.iter().fold(peaks[source], |m, s| m.max(s.abs()));
        }
        println!("mic samples: {} (peak {:.3}), system samples: {} (peak {:.3})", counts[0], peaks[0], counts[1], peaks[1]);
    }
}
