//! 입력 장치(마이크) 캡처 — cpal

use std::any::Any;

use anyhow::{anyhow, bail, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

use super::resample::Resampler;
use super::{downmix, spawn_capture, CaptureHandle, ChunkSender, InputDevice, Msg, SAMPLE_RATE};

fn device_name(device: &cpal::Device) -> String {
    device
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|_| "알 수 없는 장치".into())
}

pub fn list_inputs() -> Result<Vec<InputDevice>> {
    let host = cpal::default_host();
    let default_id = host.default_input_device().and_then(|d| d.id().ok());
    let mut list = Vec::new();
    for device in host.input_devices()? {
        let Ok(id) = device.id() else { continue };
        list.push(InputDevice {
            is_default: Some(&id) == default_id.as_ref(),
            id: id.to_string(),
            name: device_name(&device),
        });
    }
    Ok(list)
}

/// 장치 이름 (필기에 기록할 라벨)
pub fn label(device_id: Option<&str>) -> String {
    find_device(device_id).map_or_else(|_| "마이크".into(), |d| device_name(&d))
}

fn find_device(device_id: Option<&str>) -> Result<cpal::Device> {
    let host = cpal::default_host();
    match device_id {
        Some(id) => {
            let id = id.parse().map_err(|e| anyhow!("잘못된 장치 id: {e}"))?;
            host.device_by_id(&id).context("입력 장치를 찾을 수 없습니다")
        }
        None => host.default_input_device().context("기본 입력 장치가 없습니다"),
    }
}

pub fn start(device_id: Option<String>, source: usize, tx: ChunkSender) -> Result<CaptureHandle> {
    spawn_capture("input", move || {
        let device = find_device(device_id.as_deref())?;
        let supported = device.default_input_config().context("입력 설정을 읽을 수 없습니다")?;
        let channels = supported.channels() as usize;
        let mut resampler = Resampler::new(supported.sample_rate(), SAMPLE_RATE);
        let sink = move |mono: Vec<f32>| {
            let samples = resampler.process(&mono);
            if !samples.is_empty() {
                let _ = tx.send(Msg::Chunk { source, samples });
            }
        };
        let config = supported.config();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, channels, sink)?,
            SampleFormat::I16 => build::<i16>(&device, config, channels, sink)?,
            SampleFormat::I32 => build::<i32>(&device, config, channels, sink)?,
            SampleFormat::U16 => build::<u16>(&device, config, channels, sink)?,
            other => bail!("지원하지 않는 샘플 형식: {other}"),
        };
        stream.play().context("마이크를 시작할 수 없습니다 (마이크 권한 확인)")?;
        Ok(Box::new(stream) as Box<dyn Any>)
    })
}

fn build<T>(
    device: &cpal::Device,
    config: StreamConfig,
    channels: usize,
    mut sink: impl FnMut(Vec<f32>) + Send + 'static,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    Ok(device.build_input_stream(
        config,
        move |data: &[T], _| {
            let floats: Vec<f32> = data.iter().map(|s| s.to_sample::<f32>()).collect();
            sink(downmix(&floats, channels));
        },
        |e| log::warn!("입력 스트림 오류: {e}"),
        None,
    )?)
}
