//! 마이크의 샘플레이트를 Whisper 가 받는 16 kHz 로 바꾼다 (창을 씌운 sinc, 이어 붙여 넣을 수 있다).

use std::f64::consts::PI;

pub(crate) const SAMPLE_RATE: u32 = 16_000;
/// 한쪽에 두는 sinc 영점 수. 많을수록 8 kHz 위를 더 깎는다.
const ZEROS: f64 = 12.0;
/// 차단 주파수를 나이퀴스트보다 조금 아래에 둔다.
const CUTOFF: f64 = 0.92;

pub(crate) struct Resampler {
    step: f64,
    /// 입력 샘플 단위의 차단 주파수 (0.5 가 나이퀴스트).
    fc: f64,
    half: usize,
    buf: Vec<f32>,
    pos: f64,
}

impl Resampler {
    pub(crate) fn new(from: u32) -> Self {
        let step = f64::from(from) / f64::from(SAMPLE_RATE);
        let fc = 0.5 * CUTOFF / step.max(1.0);
        let half = (ZEROS / (2.0 * fc)).ceil() as usize;
        Self {
            step,
            fc,
            half,
            buf: vec![0.0; half],
            pos: half as f64,
        }
    }

    pub(crate) fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.step == 1.0 {
            out.extend_from_slice(input);
            return;
        }
        self.buf.extend_from_slice(input);
        while self.pos + (self.half as f64) < self.buf.len() as f64 {
            out.push(self.at(self.pos));
            self.pos += self.step;
        }
        let done = (self.pos as usize).saturating_sub(self.half);
        self.buf.drain(..done);
        self.pos -= done as f64;
    }

    fn at(&self, pos: f64) -> f32 {
        let center = pos.floor() as usize;
        let (mut sum, mut gain) = (0.0, 0.0);
        for k in center + 1 - self.half..=center + self.half {
            let u = pos - k as f64;
            let x = 2.0 * self.fc * u;
            let sinc = if x == 0.0 {
                1.0
            } else {
                (PI * x).sin() / (PI * x)
            };
            let hann = 0.5 + 0.5 * (PI * u / self.half as f64).cos();
            let w = sinc * hann;
            sum += w * f64::from(self.buf[k]);
            gain += w;
        }
        (sum / gain) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::tests::rms;

    fn tone(rate: u32, hz: f32, secs: f32) -> Vec<f32> {
        (0..(rate as f32 * secs) as usize)
            .map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    fn resample(rate: u32, input: &[f32]) -> Vec<f32> {
        let mut r = Resampler::new(rate);
        let mut out = Vec::new();
        // 마이크가 주는 대로 조각조각 넣는다
        for chunk in input.chunks(441) {
            r.push(chunk, &mut out);
        }
        out
    }

    #[test]
    fn a_voice_band_tone_keeps_its_length_and_loudness() {
        for rate in [44_100, 48_000, 24_000, 8_000] {
            let out = resample(rate, &tone(rate, 1000.0, 1.0));
            assert!(
                (out.len() as i64 - 16_000).abs() < 40,
                "{rate}: {}",
                out.len()
            );
            let loud = rms(&out[1000..15_000]);
            assert!((loud - 0.707).abs() < 0.01, "{rate}: {loud}");
        }
    }

    #[test]
    fn what_16_khz_cannot_carry_is_removed() {
        let out = resample(48_000, &tone(48_000, 10_000.0, 1.0));
        assert!(rms(&out[1000..15_000]) < 0.01);
    }

    #[test]
    fn sixteen_khz_passes_through_untouched() {
        let input = tone(16_000, 440.0, 0.1);
        assert_eq!(resample(16_000, &input), input);
    }
}
