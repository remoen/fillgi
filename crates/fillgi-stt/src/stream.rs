//! 실시간 전사: 마이크 오디오를 조금씩 넣으면 partial / final 이벤트를 돌려줌
//!
//! Whisper 같은 청크 모델을 실시간처럼 쓰는 방식:
//! - 말소리가 시작되면 버퍼에 모으고, `partial_interval_ms`마다 지금까지 모인 걸 전사해서 partial
//! - 말이 끊기거나(`silence_ms` 동안 조용) 너무 길어지면(`max_segment_ms`) 확정해서 final
//! - 말소리가 없는 동안은 전사하지 않음 (Whisper가 무음에서 헛소리하는 걸 막음)
//!
//! src-tauri는 이 이벤트에 sessionId만 붙여서 `transcript:partial` / `transcript:final`로 보내면 됨.

use crate::audio::{AudioLevel, Resampler, level};
use crate::error::Result;
use crate::recognizer::Recognizer;

#[derive(Debug, Clone)]
pub struct StreamConfig {
    /// 마이크 샘플레이트 (보통 48000 / 44100)
    pub input_sample_rate: u32,
    /// None이면 자동 감지
    pub language: Option<String>,
    /// partial 전사 간격. 0이면 partial 안 보냄
    pub partial_interval_ms: u64,
    /// 이만큼 조용하면 문장 끝으로 봄
    pub silence_ms: u64,
    /// 한 세그먼트 최대 길이 (모델 최대 길이보다 길면 모델 기준으로 줄어듦)
    pub max_segment_ms: u64,
    /// 이 RMS보다 크면 말소리로 봄
    pub speech_threshold: f32,
    /// 말 시작 앞부분이 잘리지 않게 붙여두는 길이
    pub pre_roll_ms: u64,
    /// 이보다 짧은 소리는 무시 (기침, 클릭 소리)
    pub min_speech_ms: u64,
}

impl Default for StreamConfig {
    fn default() -> Self {
        Self {
            input_sample_rate: 16000,
            language: None,
            partial_interval_ms: 1500,
            silence_ms: 700,
            max_segment_ms: 20_000,
            speech_threshold: 0.01,
            pre_roll_ms: 300,
            min_speech_ms: 250,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    /// 확정 전 텍스트. 다음 partial이나 final이 덮어씀
    Partial { text: String, start_ms: u64 },
    /// 확정된 세그먼트. id는 세션 안에서 0부터 1씩 증가
    Final {
        id: u64,
        text: String,
        start_ms: u64,
        end_ms: u64,
    },
}

pub struct StreamingTranscriber {
    model: Box<dyn Recognizer>,
    cfg: StreamConfig,
    rate: u32,
    resampler: Resampler,
    /// 현재 세그먼트 오디오 (모델 샘플레이트)
    buf: Vec<f32>,
    /// buf[0]의 세션 기준 위치 (샘플)
    buf_start: u64,
    /// 지금까지 받은 전체 샘플 수 (모델 샘플레이트)
    total: u64,
    speech_samples: usize,
    silence_samples: usize,
    since_partial: usize,
    last_partial: String,
    next_id: u64,
    /// 음량 판정용 프레임 조각 (30ms 단위로 판단)
    frame: Vec<f32>,
}

const FRAME_MS: u64 = 30;

impl StreamingTranscriber {
    pub fn new(model: Box<dyn Recognizer>, cfg: StreamConfig) -> Self {
        let rate = model.info().sample_rate;
        let resampler = Resampler::new(cfg.input_sample_rate, rate);
        Self {
            model,
            cfg,
            rate,
            resampler,
            buf: Vec::new(),
            buf_start: 0,
            total: 0,
            speech_samples: 0,
            silence_samples: 0,
            since_partial: 0,
            last_partial: String::new(),
            next_id: 0,
            frame: Vec::new(),
        }
    }

    pub fn model(&self) -> &dyn Recognizer {
        self.model.as_ref()
    }

    fn ms_to_samples(&self, ms: u64) -> usize {
        (ms * self.rate as u64 / 1000) as usize
    }

    fn samples_to_ms(&self, n: u64) -> u64 {
        n * 1000 / self.rate as u64
    }

    fn in_speech(&self) -> bool {
        self.speech_samples > 0
    }

    /// 마이크 오디오(모노, 입력 샘플레이트)를 넣음. 입력 레벨과 생긴 이벤트를 돌려줌.
    pub fn push(&mut self, input: &[f32]) -> Result<(AudioLevel, Vec<StreamEvent>)> {
        let lvl = level(input);
        let samples = self.resampler.process(input);
        let mut events = Vec::new();
        let frame_len = self.ms_to_samples(FRAME_MS).max(1);

        for s in samples {
            self.frame.push(s);
            if self.frame.len() < frame_len {
                continue;
            }
            let frame = std::mem::take(&mut self.frame);
            self.feed_frame(&frame, &mut events)?;
        }
        Ok((lvl, events))
    }

    fn feed_frame(&mut self, frame: &[f32], events: &mut Vec<StreamEvent>) -> Result<()> {
        let loud = level(frame).rms >= self.cfg.speech_threshold;
        self.total += frame.len() as u64;
        self.buf.extend_from_slice(frame);

        if !self.in_speech() {
            if loud {
                self.speech_samples = frame.len();
                self.silence_samples = 0;
                self.since_partial = 0;
            } else {
                // 말 시작 전에는 pre-roll만 남기고 버림
                let keep = self.ms_to_samples(self.cfg.pre_roll_ms);
                if self.buf.len() > keep {
                    let drop = self.buf.len() - keep;
                    self.buf.drain(..drop);
                    self.buf_start += drop as u64;
                }
            }
            return Ok(());
        }

        if loud {
            self.speech_samples += frame.len();
            self.silence_samples = 0;
        } else {
            self.silence_samples += frame.len();
        }
        self.since_partial += frame.len();

        let max_len = self
            .ms_to_samples(self.cfg.max_segment_ms)
            .min(self.model.max_samples());
        if self.silence_samples >= self.ms_to_samples(self.cfg.silence_ms)
            || self.buf.len() >= max_len
        {
            self.finalize(events)?;
        } else if self.cfg.partial_interval_ms > 0
            && self.since_partial >= self.ms_to_samples(self.cfg.partial_interval_ms)
        {
            self.since_partial = 0;
            let text = self
                .model
                .transcribe_chunk(&self.buf, self.cfg.language.as_deref())?;
            if !text.is_empty() && text != self.last_partial {
                self.last_partial = text.clone();
                events.push(StreamEvent::Partial {
                    text,
                    start_ms: self.samples_to_ms(self.buf_start),
                });
            }
        }
        Ok(())
    }

    fn finalize(&mut self, events: &mut Vec<StreamEvent>) -> Result<()> {
        let start = self.buf_start;
        let end = start + self.buf.len() as u64;
        let enough = self.speech_samples >= self.ms_to_samples(self.cfg.min_speech_ms);
        // 모델 호출 전에 상태를 비운다: 전사가 실패해도 같은 구간을 매 프레임 다시 돌리지 않도록
        let buf = std::mem::take(&mut self.buf);
        self.buf_start = end;
        self.speech_samples = 0;
        self.silence_samples = 0;
        self.since_partial = 0;
        self.last_partial.clear();
        if enough && !buf.is_empty() {
            let text = self
                .model
                .transcribe_chunk(&buf, self.cfg.language.as_deref())?;
            if !text.is_empty() {
                events.push(StreamEvent::Final {
                    id: self.next_id,
                    text,
                    start_ms: self.samples_to_ms(start),
                    end_ms: self.samples_to_ms(end),
                });
                self.next_id += 1;
            }
        }
        Ok(())
    }

    /// 정지할 때 호출: 남은 오디오를 확정
    pub fn flush(&mut self) -> Result<Vec<StreamEvent>> {
        let mut events = Vec::new();
        if !self.frame.is_empty() {
            let frame = std::mem::take(&mut self.frame);
            self.feed_frame(&frame, &mut events)?;
        }
        if self.in_speech() {
            self.finalize(&mut events)?;
        }
        Ok(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::ModelFamily;
    use crate::registry::ModelInfo;

    /// 받은 오디오 길이를 글자로 돌려주는 가짜 모델
    struct Fake {
        info: ModelInfo,
        calls: usize,
    }

    impl Recognizer for Fake {
        fn info(&self) -> &ModelInfo {
            &self.info
        }
        fn max_samples(&self) -> usize {
            16000 * 30
        }
        fn transcribe_chunk(&mut self, s: &[f32], _: Option<&str>) -> Result<String> {
            self.calls += 1;
            Ok(format!("{}ms", s.len() / 16))
        }
    }

    fn fake() -> Box<dyn Recognizer> {
        Box::new(Fake {
            info: ModelInfo {
                id: "fake".into(),
                name: "fake".into(),
                family: ModelFamily::EncoderDecoder,
                languages: vec![],
                sample_rate: 16000,
                streaming: false,
                size_bytes: 0,
            },
            calls: 0,
        })
    }

    fn tone(ms: usize) -> Vec<f32> {
        (0..ms * 16).map(|i| (i as f32 * 0.1).sin() * 0.3).collect()
    }

    fn silence(ms: usize) -> Vec<f32> {
        vec![0.0; ms * 16]
    }

    fn run(st: &mut StreamingTranscriber, audio: &[f32]) -> Vec<StreamEvent> {
        let mut ev = Vec::new();
        for c in audio.chunks(1600) {
            ev.extend(st.push(c).unwrap().1);
        }
        ev
    }

    fn finals(ev: &[StreamEvent]) -> Vec<(u64, u64, u64)> {
        ev.iter()
            .filter_map(|e| match e {
                StreamEvent::Final {
                    id,
                    start_ms,
                    end_ms,
                    ..
                } => Some((*id, *start_ms, *end_ms)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn silence_only_produces_nothing() {
        let mut st = StreamingTranscriber::new(fake(), StreamConfig::default());
        let ev = run(&mut st, &silence(5000));
        assert!(ev.is_empty());
        assert!(st.flush().unwrap().is_empty());
    }

    #[test]
    fn two_utterances_two_finals_with_times() {
        let cfg = StreamConfig {
            partial_interval_ms: 0,
            ..Default::default()
        };
        let mut st = StreamingTranscriber::new(fake(), cfg);
        let mut audio = silence(1000);
        audio.extend(tone(1200)); // 1.0s ~ 2.2s
        audio.extend(silence(1500));
        audio.extend(tone(900)); // 3.7s ~ 4.6s
        audio.extend(silence(1000));
        let mut ev = run(&mut st, &audio);
        ev.extend(st.flush().unwrap());
        let f = finals(&ev);
        assert_eq!(f.len(), 2, "{ev:?}");
        assert_eq!(f[0].0, 0);
        assert_eq!(f[1].0, 1);
        // pre-roll 300ms 포함해서 시작
        assert!((650..=1000).contains(&f[0].1), "start {}", f[0].1);
        assert!(f[0].2 >= 2200 && f[0].2 <= 3000, "end {}", f[0].2);
        assert!(f[1].1 >= f[0].2);
        assert!(f[1].1 <= 3700);
    }

    #[test]
    fn partials_before_final() {
        let cfg = StreamConfig {
            partial_interval_ms: 500,
            ..Default::default()
        };
        let mut st = StreamingTranscriber::new(fake(), cfg);
        let mut audio = tone(2000);
        audio.extend(silence(1000));
        let ev = run(&mut st, &audio);
        let first_final = ev
            .iter()
            .position(|e| matches!(e, StreamEvent::Final { .. }))
            .unwrap();
        let partials = ev[..first_final]
            .iter()
            .filter(|e| matches!(e, StreamEvent::Partial { .. }))
            .count();
        assert!(partials >= 2, "{ev:?}");
    }

    #[test]
    fn long_speech_is_split() {
        let cfg = StreamConfig {
            partial_interval_ms: 0,
            max_segment_ms: 5000,
            ..Default::default()
        };
        let mut st = StreamingTranscriber::new(fake(), cfg);
        let mut ev = run(&mut st, &tone(12_000));
        ev.extend(st.flush().unwrap());
        assert_eq!(finals(&ev).len(), 3);
    }

    #[test]
    fn short_click_ignored() {
        let cfg = StreamConfig {
            partial_interval_ms: 0,
            ..Default::default()
        };
        let mut st = StreamingTranscriber::new(fake(), cfg);
        let mut audio = silence(500);
        audio.extend(tone(60));
        audio.extend(silence(1500));
        let mut ev = run(&mut st, &audio);
        ev.extend(st.flush().unwrap());
        assert!(finals(&ev).is_empty());
    }

    #[test]
    fn resamples_48k_input() {
        let cfg = StreamConfig {
            input_sample_rate: 48000,
            partial_interval_ms: 0,
            ..Default::default()
        };
        let mut st = StreamingTranscriber::new(fake(), cfg);
        let t: Vec<f32> = (0..48000).map(|i| (i as f32 * 0.03).sin() * 0.3).collect();
        let mut ev = Vec::new();
        for c in t.chunks(4800) {
            ev.extend(st.push(c).unwrap().1);
        }
        ev.extend(st.flush().unwrap());
        let f = finals(&ev);
        assert_eq!(f.len(), 1);
        // 1초 소리 -> 끝 위치가 약 1000ms
        assert!((950..=1050).contains(&f[0].2), "{f:?}");
    }
}
