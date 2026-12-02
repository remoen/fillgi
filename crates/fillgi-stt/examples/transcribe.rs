//! 엔진만 따로 테스트하는 예제 (앱 없이)
//!
//! ```sh
//! cargo run -p fillgi-stt --release --example transcribe -- models/whisper-small 녹음.wav
//! cargo run -p fillgi-stt --release --example transcribe -- models/whisper-small 녹음.wav --lang ko --stream
//! ```
//!
//! WAV만 읽음. mp3 등은 먼저 변환: `ffmpeg -i 녹음.mp3 -ar 16000 -ac 1 녹음.wav`

use fillgi_stt::{
    InstalledModel, LoadOptions, StreamConfig, StreamEvent, StreamingTranscriber, audio, recognizer,
};
use std::time::Instant;

fn main() {
    if let Err(e) = run() {
        eprintln!("오류: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("사용법: transcribe <모델 폴더> <파일.wav> [--lang ko] [--stream] [--threads N]");
        std::process::exit(2);
    }
    let opt = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let lang = opt("--lang");
    let threads = opt("--threads").map(|s| s.parse()).transpose()?;
    let stream = args.iter().any(|a| a == "--stream");

    let model = InstalledModel::open(args[0].as_ref())?;
    println!(
        "모델: {} ({}, {:.0}MB)",
        model.info.name,
        model.info.id,
        model.info.size_bytes as f64 / 1e6
    );

    let (samples, rate) = read_wav(&args[1])?;
    println!(
        "오디오: {:.1}초, {}Hz",
        samples.len() as f64 / rate as f64,
        rate
    );

    let t = Instant::now();
    let mut r = recognizer::load(
        &model,
        &LoadOptions {
            threads,
            ..Default::default()
        },
    )?;
    println!("로드: {:.1}초", t.elapsed().as_secs_f64());

    if !stream {
        let audio16 = audio::resample(&samples, rate, model.info.sample_rate);
        let t = Instant::now();
        let text = r.transcribe(&audio16, lang.as_deref())?;
        let secs = t.elapsed().as_secs_f64();
        println!(
            "전사: {secs:.1}초 (실시간 대비 {:.2}배)\n\n{text}",
            secs / (samples.len() as f64 / rate as f64)
        );
        return Ok(());
    }

    // 마이크처럼 100ms씩 넣어보기
    let cfg = StreamConfig {
        input_sample_rate: rate,
        language: lang,
        ..Default::default()
    };
    let mut st = StreamingTranscriber::new(r, cfg);
    let step = rate as usize / 10;
    for chunk in samples.chunks(step) {
        for e in st.push(chunk)?.1 {
            print_event(&e);
        }
    }
    for e in st.flush()? {
        print_event(&e);
    }
    Ok(())
}

fn print_event(e: &StreamEvent) {
    match e {
        StreamEvent::Partial { text, start_ms } => println!("  ... [{start_ms}ms] {text}"),
        StreamEvent::Final {
            id,
            text,
            start_ms,
            end_ms,
        } => println!("#{id} [{start_ms}-{end_ms}ms] {text}"),
    }
}

/// WAV -> 모노 f32
fn read_wav(path: &str) -> Result<(Vec<f32>, u32), Box<dyn std::error::Error>> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let max = (1i64 << (spec.bits_per_sample - 1)) as f32;
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| v as f32 / max))
                .collect::<Result<_, _>>()?
        }
    };
    Ok((
        audio::downmix(&interleaved, spec.channels as usize),
        spec.sample_rate,
    ))
}
