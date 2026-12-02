//! 소스별 트랙 기록과 재생용 믹스.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use anyhow::Result;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use super::{Msg, SAMPLE_RATE};

const LEVEL_INTERVAL: Duration = Duration::from_millis(50);
/// 소스가 이만큼 이상 뒤처지면(소리가 끊겨 버퍼가 안 온 경우) 무음으로 채워 시간축을 맞춘다
const GAP_TOLERANCE: u64 = SAMPLE_RATE as u64 / 2;

pub fn spec() -> hound::WavSpec {
    hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    }
}

pub type Writer = hound::WavWriter<BufWriter<File>>;

pub fn write_samples(writer: &mut Writer, samples: &[f32]) -> Result<()> {
    for s in samples {
        writer.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Level {
    rms: f32,
    peak: f32,
}

/// 진폭 → 0..1 (-60dBFS ~ 0dBFS)
fn to_meter(amplitude: f32) -> f32 {
    if amplitude <= 1e-6 {
        return 0.0;
    }
    ((20.0 * amplitude.log10() + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// 녹음 스레드: 청크를 트랙에 쓰고, 레벨을 `audio:levels`로 보낸다. `Msg::Finish`를 받으면 종료.
/// `stt`가 있는 소스는 트랙에 쓴 것과 같은 오디오(무음 패딩 포함)를 전사 워커에도 넘긴다.
/// 반환값은 트랙별로 쓴 샘플 수. 종료하면 전사 워커 입력이 닫힌다.
pub fn record_tracks(
    rx: Receiver<Msg>,
    tracks: Vec<PathBuf>,
    source_ids: Vec<String>,
    stt: Vec<Option<Sender<Vec<f32>>>>,
    start: Instant,
    app: AppHandle,
) -> Result<Vec<u64>> {
    let mut writers = tracks
        .iter()
        .map(|p| hound::WavWriter::create(p, spec()))
        .collect::<Result<Vec<_>, _>>()?;
    let mut written = vec![0u64; writers.len()];
    let mut levels = vec![Level::default(); writers.len()];
    let mut last_emit = Instant::now();

    loop {
        match rx.recv_timeout(LEVEL_INTERVAL) {
            Ok(Msg::Chunk { source, samples }) => {
                let Some(writer) = writers.get_mut(source) else { continue };
                let now = (start.elapsed().as_secs_f64() * SAMPLE_RATE as f64) as u64;
                let expected = now.saturating_sub(samples.len() as u64);
                if expected > written[source] + GAP_TOLERANCE || (written[source] == 0 && expected > 0) {
                    let pad = vec![0.0; (expected - written[source]) as usize];
                    write_samples(writer, &pad)?;
                    written[source] += pad.len() as u64;
                    if let Some(Some(tx)) = stt.get(source) {
                        let _ = tx.send(pad);
                    }
                }
                write_samples(writer, &samples)?;
                written[source] += samples.len() as u64;
                if let Some(Some(tx)) = stt.get(source) {
                    let _ = tx.send(samples.clone());
                }

                let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
                let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
                let level = &mut levels[source];
                level.rms = level.rms.max(to_meter(rms));
                level.peak = level.peak.max(to_meter(peak));
            }
            Ok(Msg::Finish) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }

        if last_emit.elapsed() >= LEVEL_INTERVAL {
            let payload: HashMap<&str, Level> =
                source_ids.iter().map(String::as_str).zip(levels.iter().copied()).collect();
            let _ = app.emit("audio:levels", payload);
            levels.fill(Level::default());
            last_emit = Instant::now();
        }
    }

    for w in writers {
        w.finalize()?;
    }
    Ok(written)
}

/// 여러 트랙을 더해 하나의 재생용 파일로 만든다
pub fn mix(tracks: &[PathBuf], out: &Path) -> Result<()> {
    let mut readers = tracks
        .iter()
        .map(hound::WavReader::open)
        .collect::<Result<Vec<_>, _>>()?;
    let mut iters: Vec<_> = readers.iter_mut().map(|r| r.samples::<i16>()).collect();
    let mut writer = hound::WavWriter::create(out, spec())?;
    loop {
        let mut any = false;
        let mut sum = 0i32;
        for it in iters.iter_mut() {
            if let Some(s) = it.next() {
                sum += s? as i32;
                any = true;
            }
        }
        if !any {
            break;
        }
        writer.write_sample(sum.clamp(i16::MIN as i32, i16::MAX as i32) as i16)?;
    }
    writer.finalize()?;
    Ok(())
}

/// `audio` 뒤에 `addition`을 이어 붙인다. `audio`가 `offset`보다 짧으면 그만큼 무음으로 채운다.
/// 반환값은 결과 파일의 샘플 수.
pub fn append(audio: &Path, addition: &Path, offset: u64) -> Result<u64> {
    let tmp = audio.with_extension("wav.tmp");
    let mut writer = hound::WavWriter::create(&tmp, spec())?;
    let mut written = 0u64;
    if audio.exists() {
        for s in hound::WavReader::open(audio)?.samples::<i16>() {
            writer.write_sample(s?)?;
            written += 1;
        }
    }
    while written < offset {
        writer.write_sample(0i16)?;
        written += 1;
    }
    for s in hound::WavReader::open(addition)?.samples::<i16>() {
        writer.write_sample(s?)?;
        written += 1;
    }
    writer.finalize()?;
    std::fs::rename(&tmp, audio)?;
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, samples: &[i16]) {
        let mut w = hound::WavWriter::create(path, spec()).unwrap();
        samples.iter().for_each(|s| w.write_sample(*s).unwrap());
        w.finalize().unwrap();
    }

    fn read(path: &Path) -> Vec<i16> {
        hound::WavReader::open(path).unwrap().samples::<i16>().map(Result::unwrap).collect()
    }

    #[test]
    fn mix_then_append() {
        let dir = std::env::temp_dir().join(format!("fillgi-wav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b, mixed, audio) =
            (dir.join("a.wav"), dir.join("b.wav"), dir.join("m.wav"), dir.join("audio.wav"));
        write(&a, &[100, 200, 300]);
        write(&b, &[1, 2]);

        mix(&[a.clone(), b], &mixed).unwrap();
        assert_eq!(read(&mixed), vec![101, 202, 300]);

        // 첫 녹음: 빈 필기에 붙이기
        assert_eq!(append(&audio, &mixed, 0).unwrap(), 3);
        // 두 번째 녹음: 오프셋 5까지 무음으로 채운 뒤 이어 붙이기
        assert_eq!(append(&audio, &a, 5).unwrap(), 8);
        assert_eq!(read(&audio), vec![101, 202, 300, 0, 0, 100, 200, 300]);

        std::fs::remove_dir_all(dir).unwrap();
    }
}
