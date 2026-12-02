//! 스트리밍 대역 제한 리샘플러 (Hann 창 windowed-sinc).
//! 음성용이라 정밀도보다 단순함을 택했다. 다운샘플링 시 aliasing은 cutoff로 막는다.

const HALF_TAPS: i64 = 16;

pub struct Resampler {
    /// 입력 샘플 / 출력 샘플
    step: f64,
    cutoff: f64,
    buf: Vec<f32>,
    /// buf[0]의 절대 입력 인덱스
    base: i64,
    /// 다음 출력 샘플의 절대 입력 위치
    next: f64,
}

impl Resampler {
    pub fn new(from_rate: u32, to_rate: u32) -> Self {
        let step = from_rate as f64 / to_rate as f64;
        Self {
            step,
            cutoff: (1.0 / step).min(1.0) * 0.95,
            buf: Vec::new(),
            base: 0,
            next: 0.0,
        }
    }

    pub fn is_passthrough(&self) -> bool {
        self.step == 1.0
    }

    fn kernel(&self, x: f64) -> f64 {
        let w = 0.5 + 0.5 * (std::f64::consts::PI * x / HALF_TAPS as f64).cos();
        let t = std::f64::consts::PI * self.cutoff * x;
        let sinc = if t.abs() < 1e-9 { 1.0 } else { t.sin() / t };
        self.cutoff * sinc * w
    }

    pub fn process(&mut self, input: &[f32]) -> Vec<f32> {
        if self.is_passthrough() {
            return input.to_vec();
        }
        self.buf.extend_from_slice(input);
        let end = self.base + self.buf.len() as i64;
        let mut out = Vec::with_capacity((input.len() as f64 / self.step) as usize + 1);

        while (self.next.floor() as i64) + HALF_TAPS < end {
            let center = self.next.floor() as i64;
            let mut acc = 0.0;
            for k in (center - HALF_TAPS + 1)..=(center + HALF_TAPS) {
                if k < self.base {
                    continue;
                }
                acc += self.buf[(k - self.base) as usize] as f64 * self.kernel(self.next - k as f64);
            }
            out.push(acc as f32);
            self.next += self.step;
        }

        // 다음 계산에 필요한 만큼만 남긴다
        let keep_from = (self.next.floor() as i64 - HALF_TAPS).max(self.base);
        let drop = (keep_from - self.base) as usize;
        self.buf.drain(..drop);
        self.base = keep_from;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_length_matches_ratio() {
        let mut r = Resampler::new(48_000, 16_000);
        let total: usize = (0..100).map(|_| r.process(&[0.5; 480]).len()).sum();
        // 48000 입력 → 약 16000 출력 (필터 지연만큼 덜 나온다)
        assert!((15_980..=16_000).contains(&total), "{total}");
    }

    #[test]
    fn preserves_dc_level() {
        let mut r = Resampler::new(44_100, 16_000);
        let out = r.process(&vec![0.5; 44_100]);
        let mid = &out[100..out.len() - 100];
        assert!(mid.iter().all(|v| (v - 0.5).abs() < 0.03), "{:?}", &mid[..4]);
    }
}
