//! 마이크 입력 정리: 모노로 합치기, 모델 샘플레이트로 바꾸기, 입력 레벨 계산

use serde::Serialize;

/// 인터리브된 멀티채널(L R L R ...)을 모노로
pub fn downmix(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }
    interleaved
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

/// 실시간 스트림용 선형 보간 리샘플러.
/// 조각을 나눠 넣어도 이어지도록 이전 조각의 마지막 샘플과 위치를 기억함.
#[derive(Debug, Clone)]
pub struct Resampler {
    from: u32,
    to: u32,
    /// 다음 출력 샘플의 입력 기준 위치 (이전 조각 마지막 샘플 = -1.0 ~ 0.0 구간)
    pos: f64,
    last: Option<f32>,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        Self {
            from,
            to,
            pos: 0.0,
            last: None,
        }
    }

    pub fn is_passthrough(&self) -> bool {
        self.from == self.to
    }

    pub fn process(&mut self, input: &[f32]) -> Vec<f32> {
        if self.is_passthrough() || input.is_empty() {
            return input.to_vec();
        }
        let step = self.from as f64 / self.to as f64;
        let mut out = Vec::with_capacity((input.len() as f64 / step) as usize + 2);
        // 이전 조각 마지막 샘플을 index -1로 두고 보간
        let last = self.last.unwrap_or(input[0]);
        let len = input.len() as isize;
        // i가 끝을 넘으면 마지막 샘플 (pos가 정확히 마지막 샘플에 떨어질 때 frac=0이라 결과는 같음)
        let sample = |i: isize| -> f32 {
            if i < 0 {
                last
            } else {
                input[i.min(len - 1) as usize]
            }
        };
        let n = input.len() as f64;
        while self.pos <= n - 1.0 {
            let i = self.pos.floor();
            let frac = (self.pos - i) as f32;
            let a = sample(i as isize);
            let b = sample(i as isize + 1);
            out.push(a + (b - a) * frac);
            self.pos += step;
        }
        self.pos -= n;
        self.last = input.last().copied();
        out
    }
}

/// 한 번에 바꾸기 (파일 입력용)
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    Resampler::new(from, to).process(input)
}

/// 프론트엔드 `AudioLevel`과 같은 모양
#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioLevel {
    pub rms: f32,
    pub peak: f32,
}

pub fn level(samples: &[f32]) -> AudioLevel {
    if samples.is_empty() {
        return AudioLevel::default();
    }
    let mut sum = 0.0f64;
    let mut peak = 0.0f32;
    for &s in samples {
        sum += (s as f64) * (s as f64);
        peak = peak.max(s.abs());
    }
    AudioLevel {
        rms: ((sum / samples.len() as f64).sqrt() as f32).min(1.0),
        peak: peak.min(1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, rate: u32, secs: f32) -> Vec<f32> {
        let n = (rate as f32 * secs) as usize;
        (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin())
            .collect()
    }

    #[test]
    fn downmix_stereo() {
        assert_eq!(downmix(&[1.0, 0.0, 0.5, 0.5], 2), vec![0.5, 0.5]);
        assert_eq!(downmix(&[0.3, 0.1], 1), vec![0.3, 0.1]);
    }

    #[test]
    fn resample_length() {
        let x = sine(440.0, 48000, 1.0);
        let y = resample(&x, 48000, 16000);
        assert!((y.len() as i64 - 16000).abs() <= 1, "len {}", y.len());
    }

    // 조각내서 넣은 결과 = 한 번에 넣은 결과
    #[test]
    fn resample_streaming_matches_batch() {
        let x = sine(300.0, 44100, 0.5);
        let whole = resample(&x, 44100, 16000);
        let mut r = Resampler::new(44100, 16000);
        let mut parts = Vec::new();
        for chunk in x.chunks(441) {
            parts.extend(r.process(chunk));
        }
        assert_eq!(whole.len(), parts.len());
        for (a, b) in whole.iter().zip(&parts) {
            assert!((a - b).abs() < 1e-5);
        }
    }

    // 업샘플링에서 위치가 조각 끝 샘플에 정확히 떨어지는 경우 (실제로 났던 버그)
    #[test]
    fn upsample_chunks_no_panic() {
        let x = sine(200.0, 16000, 2.0);
        let mut r = Resampler::new(16000, 48000);
        let mut n = 0;
        for chunk in x.chunks(1600) {
            n += r.process(chunk).len();
        }
        assert!((n as i64 - 96000).abs() <= 3, "len {n}");
        let mut r = Resampler::new(16000, 48000);
        for chunk in x.chunks(7) {
            r.process(chunk);
        }
    }

    #[test]
    fn resample_keeps_frequency() {
        // 48k 440Hz -> 16k 로 바꾼 뒤에도 같은 사인파인지
        let y = resample(&sine(440.0, 48000, 0.2), 48000, 16000);
        let expect = sine(440.0, 16000, 0.2);
        let err: f32 = y
            .iter()
            .zip(&expect)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(err < 0.01, "max err {err}");
    }

    #[test]
    fn level_values() {
        let l = level(&[0.5, -0.5, 0.5, -0.5]);
        assert!((l.rms - 0.5).abs() < 1e-6);
        assert!((l.peak - 0.5).abs() < 1e-6);
        assert_eq!(level(&[]), AudioLevel::default());
    }
}
