//! Whisper log-mel 스펙트로그램.
//!
//! HuggingFace `WhisperFeatureExtractor`와 같은 계산:
//! 1. 오디오를 chunk 길이(30초)로 0 패딩
//! 2. STFT (hann 창, 양쪽 reflect 패딩, |X|^2)
//! 3. slaney mel 필터 곱하기
//! 4. log10 -> (최댓값 - 8) 아래는 자르기 -> (x + 4) / 4
//! 5. 마지막 프레임 버림

use rustfft::{FftPlanner, num_complex::Complex};
use std::sync::Arc;

pub struct MelExtractor {
    n_fft: usize,
    hop: usize,
    n_mels: usize,
    n_samples: usize,
    window: Vec<f32>,
    /// [n_mels][n_fft/2 + 1]
    filters: Vec<Vec<f32>>,
    fft: Arc<dyn rustfft::Fft<f32>>,
}

impl MelExtractor {
    pub fn new(
        sample_rate: u32,
        n_fft: usize,
        hop: usize,
        n_mels: usize,
        chunk_seconds: u32,
    ) -> Self {
        // periodic hann (torch.hann_window 기본값)
        let window = (0..n_fft)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n_fft as f64).cos())
            .map(|w| w as f32)
            .collect();
        let filters = mel_filters(sample_rate as f64, n_fft, n_mels);
        let fft = FftPlanner::new().plan_fft_forward(n_fft);
        Self {
            n_fft,
            hop,
            n_mels,
            n_samples: sample_rate as usize * chunk_seconds as usize,
            window,
            filters,
            fft,
        }
    }

    pub fn n_mels(&self) -> usize {
        self.n_mels
    }

    /// 한 번에 넣을 수 있는 최대 샘플 수 (30초)
    pub fn n_samples(&self) -> usize {
        self.n_samples
    }

    /// 출력 프레임 수 (30초 -> 3000)
    pub fn n_frames(&self) -> usize {
        self.n_samples / self.hop
    }

    /// 오디오 -> [n_mels * n_frames] (행 우선, 모델 입력 [1, n_mels, n_frames])
    pub fn compute(&self, audio: &[f32]) -> Vec<f32> {
        // 1. 30초로 맞추기
        let mut x = vec![0.0f32; self.n_samples];
        let n = audio.len().min(self.n_samples);
        x[..n].copy_from_slice(&audio[..n]);

        // 2. reflect 패딩 (center=True)
        let pad = self.n_fft / 2;
        let mut padded = Vec::with_capacity(x.len() + 2 * pad);
        padded.extend((1..=pad).rev().map(|i| x[i]));
        padded.extend_from_slice(&x);
        let len = x.len();
        padded.extend((1..=pad).map(|i| x[len - 1 - i]));

        let n_bins = self.n_fft / 2 + 1;
        let n_frames = self.n_frames(); // 마지막 프레임은 버리므로 1 + len/hop - 1
        let mut power = vec![0.0f32; n_bins * n_frames]; // [frame][bin]
        let mut buf = vec![Complex::new(0.0f32, 0.0); self.n_fft];
        for f in 0..n_frames {
            let start = f * self.hop;
            for (i, c) in buf.iter_mut().enumerate() {
                *c = Complex::new(padded[start + i] * self.window[i], 0.0);
            }
            self.fft.process(&mut buf);
            for b in 0..n_bins {
                power[f * n_bins + b] = buf[b].norm_sqr();
            }
        }

        // 3~4. mel + log
        let mut out = vec![0.0f32; self.n_mels * n_frames];
        let mut max = f32::NEG_INFINITY;
        for (m, filt) in self.filters.iter().enumerate() {
            for f in 0..n_frames {
                let p = &power[f * n_bins..(f + 1) * n_bins];
                let v: f32 = filt.iter().zip(p).map(|(a, b)| a * b).sum();
                let v = v.max(1e-10).log10();
                max = max.max(v);
                out[m * n_frames + f] = v;
            }
        }
        let floor = max - 8.0;
        for v in out.iter_mut() {
            *v = (v.max(floor) + 4.0) / 4.0;
        }
        out
    }
}

fn hz_to_mel(f: f64) -> f64 {
    // slaney: 1kHz 아래는 선형, 위는 로그
    let f_sp = 200.0 / 3.0;
    let min_log_hz = 1000.0;
    let min_log_mel = min_log_hz / f_sp;
    let logstep = (6.4f64).ln() / 27.0;
    if f >= min_log_hz {
        min_log_mel + (f / min_log_hz).ln() / logstep
    } else {
        f / f_sp
    }
}

fn mel_to_hz(m: f64) -> f64 {
    let f_sp = 200.0 / 3.0;
    let min_log_hz = 1000.0;
    let min_log_mel = min_log_hz / f_sp;
    let logstep = (6.4f64).ln() / 27.0;
    if m >= min_log_mel {
        min_log_hz * (logstep * (m - min_log_mel)).exp()
    } else {
        f_sp * m
    }
}

/// librosa.filters.mel(sr, n_fft, n_mels, htk=False, norm="slaney")
fn mel_filters(sr: f64, n_fft: usize, n_mels: usize) -> Vec<Vec<f32>> {
    let n_bins = n_fft / 2 + 1;
    let fft_freqs: Vec<f64> = (0..n_bins).map(|i| i as f64 * sr / n_fft as f64).collect();
    let mel_min = hz_to_mel(0.0);
    let mel_max = hz_to_mel(sr / 2.0);
    let mel_f: Vec<f64> = (0..n_mels + 2)
        .map(|i| mel_to_hz(mel_min + (mel_max - mel_min) * i as f64 / (n_mels + 1) as f64))
        .collect();

    (0..n_mels)
        .map(|m| {
            let (lo, center, hi) = (mel_f[m], mel_f[m + 1], mel_f[m + 2]);
            let enorm = 2.0 / (hi - lo);
            fft_freqs
                .iter()
                .map(|&f| {
                    let lower = (f - lo) / (center - lo);
                    let upper = (hi - f) / (hi - center);
                    (lower.min(upper).max(0.0) * enorm) as f32
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mel_scale_roundtrip() {
        for f in [0.0, 300.0, 999.0, 1000.0, 4000.0, 8000.0] {
            assert!((mel_to_hz(hz_to_mel(f)) - f).abs() < 1e-6);
        }
    }

    #[test]
    fn shape_and_range() {
        let m = MelExtractor::new(16000, 400, 160, 80, 30);
        assert_eq!(m.n_frames(), 3000);
        let audio: Vec<f32> = (0..16000).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        let out = m.compute(&audio);
        assert_eq!(out.len(), 80 * 3000);
        assert!(out.iter().all(|v| v.is_finite()));
        // 정규화 후 범위: (max-8+4)/4 ~ (max+4)/4 -> 폭은 정확히 2
        let max = out.iter().cloned().fold(f32::MIN, f32::max);
        let min = out.iter().cloned().fold(f32::MAX, f32::min);
        assert!(max - min <= 2.0 + 1e-5);
    }

    #[test]
    fn filters_shape() {
        let f = mel_filters(16000.0, 400, 128);
        assert_eq!(f.len(), 128);
        assert_eq!(f[0].len(), 201);
        // 모든 필터가 최소 한 칸은 0보다 큼
        assert!(f.iter().all(|row| row.iter().any(|&v| v > 0.0)));
    }
}
