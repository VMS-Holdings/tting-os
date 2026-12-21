//! 소리 크기: 25 ms 틀마다 RMS 를 dBFS 로 재고, 주변 소음 바닥보다 얼마나 큰지로 말소리인지 가린다.

use std::collections::VecDeque;

use crate::resample::SAMPLE_RATE;

pub(crate) const FRAME: usize = SAMPLE_RATE as usize / FRAMES_PER_SECOND;
pub(crate) const FRAMES_PER_SECOND: usize = 40;
pub(crate) const LEVELS_PER_SECOND: usize = 20;

const NOISE_WINDOW_FRAMES: usize = 3 * FRAMES_PER_SECOND;
/// 구간에서 이만큼 조용한 쪽의 틀을 소음 바닥으로 본다. 말 사이의 틈이 여기에 든다.
const NOISE_PERCENTILE: f32 = 0.1;
/// 처음 이만큼은 바닥을 재기만 한다.
const WARMUP_FRAMES: usize = FRAMES_PER_SECOND * 3 / 10;
const NOISE_MIN_DB: f32 = -75.0;
const NOISE_MAX_DB: f32 = -30.0;
/// 말하는 동안 바닥이 1초에 오를 수 있는 폭. 긴 말이 바닥을 끌어올려 스스로 끊기지 않게 한다.
const NOISE_RISE_IN_SPEECH_DB: f32 = 1.5;
/// 구간의 큰 틀과 작은 틀이 이만큼도 차이 나지 않으면 말이 아니라 새로 생긴 소음이다. 바닥이 바로 따라간다.
const STEADY_SPREAD_DB: f32 = 6.0;
/// 소음 바닥보다 이만큼 크면 말소리다. 말하는 중에는 약한 소리마디가 끊기지 않게 조금 낮춰 본다.
const VOICE_OVER_NOISE_DB: f32 = 8.0;
const VOICE_OVER_NOISE_IN_SPEECH_DB: f32 = 6.0;
/// 이보다 작은 소리는 바닥이 아무리 낮아도 말소리로 보지 않는다.
/// 조용한 방의 바닥(-67 dB 쯤) + 8 dB 보다 높이면 작은 목소리의 약한 소리마디가 모두 침묵이 된다.
const VOICE_MIN_DB: f32 = -60.0;
const FULL_DB: f32 = -14.0;
const SILENT_DB: f32 = -120.0;
/// 책상 울림 · 바람 같은 낮은 소리와 마이크의 직류 성분을 재기 전에 덜어 낸다 (100 Hz 아래, 두 번 거른다).
const HIGH_PASS: f32 = 0.962;

const ATTACK: f32 = 0.6;
const RELEASE: f32 = 0.3;
/// 이보다 작아진 값은 0 으로 낸다. 말이 없으면 막대가 멈춰 있어야 한다.
const LEVEL_FLOOR: f32 = 0.02;

fn db(rms: f32) -> f32 {
    (20.0 * rms.max(1e-6).log10()).max(SILENT_DB)
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Measure {
    pub(crate) voiced: bool,
    pub(crate) level: f32,
}

#[derive(Default)]
pub(crate) struct Meter {
    recent: VecDeque<f32>,
    sorted: Vec<f32>,
    noise: Option<f32>,
    high_pass: [HighPass; 2],
}

#[derive(Default)]
struct HighPass {
    prev_in: f32,
    prev_out: f32,
}

impl HighPass {
    fn next(&mut self, x: f32) -> f32 {
        let y = HIGH_PASS * (self.prev_out + x - self.prev_in);
        self.prev_in = x;
        self.prev_out = y;
        y
    }
}

impl Meter {
    pub(crate) fn measure(&mut self, frame: &[f32], speaking: bool) -> Measure {
        let loud = db(self.filtered_rms(frame));
        self.recent.push_back(loud);
        if self.recent.len() > NOISE_WINDOW_FRAMES {
            self.recent.pop_front();
        }
        let noise = self.track_noise(speaking);
        if self.recent.len() <= WARMUP_FRAMES {
            return Measure {
                voiced: false,
                level: 0.0,
            };
        }
        let over = if speaking {
            VOICE_OVER_NOISE_IN_SPEECH_DB
        } else {
            VOICE_OVER_NOISE_DB
        };
        let gate = (noise + over).max(VOICE_MIN_DB);
        let voiced = loud > gate;
        let level = if voiced {
            ((loud - gate) / (FULL_DB - gate)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Measure { voiced, level }
    }

    fn filtered_rms(&mut self, frame: &[f32]) -> f32 {
        let mut sum = 0.0;
        for &x in frame {
            let y = self.high_pass.iter_mut().fold(x, |x, f| f.next(x));
            sum += y * y;
        }
        (sum / frame.len().max(1) as f32).sqrt()
    }

    fn track_noise(&mut self, speaking: bool) -> f32 {
        self.sorted.clear();
        self.sorted.extend(self.recent.iter());
        self.sorted.sort_by(f32::total_cmp);
        let at = |p: f32| self.sorted[((self.sorted.len() - 1) as f32 * p) as usize];
        let low = at(NOISE_PERCENTILE).clamp(NOISE_MIN_DB, NOISE_MAX_DB);
        let varies = at(1.0 - NOISE_PERCENTILE) - at(NOISE_PERCENTILE) >= STEADY_SPREAD_DB;
        let noise = match self.noise {
            Some(was) if speaking && varies && low > was => {
                low.min(was + NOISE_RISE_IN_SPEECH_DB / FRAMES_PER_SECOND as f32)
            }
            _ => low,
        };
        self.noise = Some(noise);
        noise
    }
}

/// 막대가 떨지 않게 다듬는다: 커질 때는 빨리, 작아질 때는 천천히 따라가고 끝은 0 에 붙인다.
#[derive(Default)]
pub(crate) struct Smooth(f32);

impl Smooth {
    pub(crate) fn next(&mut self, level: f32) -> f32 {
        let k = if level > self.0 { ATTACK } else { RELEASE };
        self.0 += (level - self.0) * k;
        if level == 0.0 && self.0 < LEVEL_FLOOR {
            self.0 = 0.0;
        }
        self.0
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    /// 시험용 소리: `amp` 크기의 흰 소음.
    pub(crate) fn noise(seed: &mut u32, n: usize, amp: f32) -> Vec<f32> {
        (0..n)
            .map(|_| {
                *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((*seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * amp
            })
            .collect()
    }

    pub(crate) fn tone(n: usize, hz: f32, amp: f32) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / SAMPLE_RATE as f32).sin() * amp)
            .collect()
    }

    fn run(meter: &mut Meter, samples: &[f32], speaking: bool) -> Vec<Measure> {
        let (frames, _) = samples.as_chunks::<FRAME>();
        frames.iter().map(|f| meter.measure(f, speaking)).collect()
    }

    #[test]
    fn silence_and_steady_room_noise_read_zero() {
        let mut seed = 7;
        for amp in [0.0, 0.0005, 0.003, 0.02] {
            let mut meter = Meter::default();
            let got = run(&mut meter, &noise(&mut seed, 16_000 * 5, amp), false);
            assert!(got.iter().all(|m| !m.voiced && m.level == 0.0), "{amp}");
        }
    }

    #[test]
    fn a_voice_over_the_room_reads_by_how_loud_it_is() {
        let mut seed = 3;
        let room = noise(&mut seed, 16_000 * 2, 0.002);
        let mut levels = vec![];
        for amp in [0.02, 0.08, 0.3] {
            let mut meter = Meter::default();
            run(&mut meter, &room, false);
            let got = run(&mut meter, &tone(16_000 / 2, 300.0, amp), true);
            assert!(got.iter().all(|m| m.voiced), "{amp}");
            levels.push(got.last().unwrap().level);
        }
        assert!(levels[0] > 0.1 && levels[0] < levels[1] && levels[1] < levels[2]);
        assert!(levels[2] > 0.9, "{levels:?}");
    }

    #[test]
    fn a_faint_sound_counts_as_a_voice_only_while_speaking() {
        // 소음 바닥보다 7 dB 큰 소리
        let faint = 0.004 / 3f32.sqrt() * 10f32.powf(7.0 / 20.0) * 2f32.sqrt();
        for speaking in [false, true] {
            let mut seed = 13;
            let mut meter = Meter::default();
            run(&mut meter, &noise(&mut seed, 16_000 * 2, 0.004), false);
            let got = run(&mut meter, &tone(16_000 / 4, 300.0, faint), speaking);
            assert!(got.iter().all(|m| m.voiced == speaking), "{speaking}");
        }
    }

    /// 틈이 거의 없이 이어지는 말: 큰 소리와 작은 소리가 번갈아 나오고 0.4초에 한 틀만 쉰다.
    pub(crate) fn speech(seed: &mut u32, secs: usize, amp: f32) -> Vec<f32> {
        let mut out = vec![];
        for _ in 0..secs * FRAMES_PER_SECOND / 16 {
            out.extend(tone(FRAME * 4, 300.0, amp));
            out.extend(tone(FRAME * 3, 300.0, amp / 5.0));
            out.extend(tone(FRAME * 4, 300.0, amp));
            out.extend(tone(FRAME * 4, 300.0, amp / 5.0));
            out.extend(noise(seed, FRAME, 0.001));
        }
        out
    }

    #[test]
    fn noise_that_gets_louder_and_stays_becomes_the_new_floor() {
        for speaking in [false, true] {
            let mut seed = 11;
            let mut meter = Meter::default();
            run(&mut meter, &noise(&mut seed, 16_000 * 2, 0.001), false);
            let louder = run(&mut meter, &noise(&mut seed, 16_000 * 5, 0.01), speaking);
            assert!(louder[0].voiced);
            assert!(louder[NOISE_WINDOW_FRAMES..].iter().all(|m| !m.voiced));
        }
    }

    #[test]
    fn a_long_sentence_does_not_raise_the_floor_under_itself() {
        let mut seed = 5;
        let mut meter = Meter::default();
        run(&mut meter, &noise(&mut seed, 16_000 * 2, 0.001), false);
        let got = run(&mut meter, &speech(&mut seed, 20, 0.1), true);
        let loud = |secs: usize| got[secs * FRAMES_PER_SECOND];
        assert!(loud(5).level > 0.6, "{:?}", loud(5));
        assert!(got.chunks(16).all(|c| c[0].voiced && c[8].voiced));
    }

    #[test]
    fn low_rumble_and_a_constant_offset_are_not_a_voice() {
        let mut seed = 9;
        let mut meter = Meter::default();
        run(&mut meter, &noise(&mut seed, 16_000 * 2, 0.001), false);
        let got = run(&mut meter, &tone(16_000, 15.0, 0.05), false);
        assert!(got.iter().all(|m| !m.voiced));
        let offset: Vec<f32> = noise(&mut seed, 16_000, 0.001)
            .iter()
            .map(|s| s + 0.1)
            .collect();
        let got = run(&mut meter, &offset, false);
        assert!(got[2..].iter().all(|m| !m.voiced));
    }

    #[test]
    fn the_bar_falls_back_to_exactly_zero() {
        let mut s = Smooth::default();
        assert!(s.next(0.8) > 0.4);
        let after: Vec<f32> = (0..20).map(|_| s.next(0.0)).collect();
        assert!(after[0] > 0.0 && after.windows(2).all(|w| w[1] <= w[0]));
        assert_eq!(after[19], 0.0);
    }
}
