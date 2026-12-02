//! 기존 음성 파일로 필기 만들기: 디코딩 → 16kHz mono → tracks/00-file.wav + audio.wav

use std::fs::File;
use std::path::Path;

use anyhow::{bail, Context, Result};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::audio::resample::Resampler;
use crate::audio::{downmix, wav, SAMPLE_RATE};
use crate::notes::{self, NoteMeta, NoteSource, NoteStore, Recording, SourceKind, Track};

/// 파일을 디코딩해 writer에 쓴다. 쓴 샘플 수를 반환.
fn decode_into(path: &Path, writer: &mut wav::Writer) -> Result<u64> {
    let file = File::open(path).with_context(|| format!("파일을 열 수 없습니다: {}", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .context("지원하지 않는 음성 형식입니다")?;
    let mut format = probed.format;
    let track = format.default_track().context("음성 트랙이 없습니다")?;
    let track_id = track.id;
    let rate = track.codec_params.sample_rate.context("샘플레이트를 알 수 없습니다")?;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .context("지원하지 않는 코덱입니다")?;

    let mut resampler = Resampler::new(rate, SAMPLE_RATE);
    let mut buf: Option<SampleBuffer<f32>> = None;
    let mut written = 0u64;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymError::DecodeError(e)) => {
                log::warn!("디코딩 오류 건너뜀: {e}");
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        let spec = *decoded.spec();
        if buf.as_ref().is_none_or(|b| b.capacity() < decoded.capacity()) {
            buf = Some(SampleBuffer::new(decoded.capacity() as u64, spec));
        }
        let b = buf.as_mut().expect("buffer");
        b.copy_interleaved_ref(decoded);
        let mono = downmix(b.samples(), spec.channels.count());
        let out = resampler.process(&mono);
        wav::write_samples(writer, &out)?;
        written += out.len() as u64;
    }
    Ok(written)
}

pub fn import(store: &NoteStore, path: &Path, title: Option<String>) -> Result<NoteMeta> {
    if !path.is_file() {
        bail!("파일이 없습니다: {}", path.display());
    }
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();

    let track_file = notes::track_file_name(0, "file");
    let mut meta = NoteMeta::new(title.filter(|t| !t.trim().is_empty()).unwrap_or(stem));
    meta.sources.push(NoteSource { id: "file".into(), kind: SourceKind::File, label: file_name });
    store.create(&meta)?;

    let result = (|| -> Result<u64> {
        let track = store.tracks_dir(&meta.id)?.join(&track_file);
        let mut writer = hound::WavWriter::create(&track, wav::spec())?;
        let written = decode_into(path, &mut writer)?;
        writer.finalize()?;
        if written == 0 {
            bail!("음성 데이터가 없습니다");
        }
        std::fs::copy(&track, store.audio_path(&meta.id)?)?;
        Ok(written)
    })();

    match result {
        Ok(written) => {
            meta.duration_ms = written * 1000 / SAMPLE_RATE as u64;
            meta.recordings.push(Recording {
                started_at: meta.created_at,
                offset_ms: 0,
                duration_ms: meta.duration_ms,
                tracks: vec![Track { source_id: "file".into(), file: track_file }],
            });
            store.save_meta(&meta)?;
            Ok(meta)
        }
        Err(e) => {
            let _ = store.delete(&meta.id);
            Err(e)
        }
    }
}
