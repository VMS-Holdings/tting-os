//! 16 kHz 소리를 받아 소리 크기 · 말의 시작과 끝 · 끝난 말의 소리로 바꾼다.

use crate::level::{FRAME, FRAMES_PER_SECOND, LEVELS_PER_SECOND, Meter, Smooth};
use crate::segment::{Mark, Segmenter};

const FRAMES_PER_LEVEL: usize = FRAMES_PER_SECOND / LEVELS_PER_SECOND;

#[derive(Debug, PartialEq)]
pub(crate) enum Heard {
    Level(f32),
    Speech(bool),
    Audio { samples: Vec<f32>, last: bool },
}

#[derive(Default)]
pub(crate) struct Listener {
    pending: Vec<f32>,
    meter: Meter,
    smooth: Smooth,
    segmenter: Segmenter,
    frames: usize,
}

impl Listener {
    pub(crate) fn push(&mut self, samples: &[f32], out: &mut Vec<Heard>) {
        self.pending.extend_from_slice(samples);
        let pending = std::mem::take(&mut self.pending);
        let (frames, rest) = pending.as_chunks::<FRAME>();
        for frame in frames {
            self.frame(frame, out);
        }
        self.pending.extend_from_slice(rest);
    }

    fn frame(&mut self, frame: &[f32], out: &mut Vec<Heard>) {
        let m = self.meter.measure(frame, self.segmenter.speaking());
        match self.segmenter.push(frame, m.voiced) {
            Some(Mark::Start) => out.push(Heard::Speech(true)),
            Some(Mark::Part(samples)) => out.push(Heard::Audio {
                samples,
                last: false,
            }),
            Some(Mark::End(samples)) => {
                out.push(Heard::Speech(false));
                out.push(Heard::Audio {
                    samples,
                    last: true,
                });
            }
            None => {}
        }
        // 말로 확인되기 전의 소리(자판 · 문 소리)는 막대를 움직이지 않는다
        let level = if self.segmenter.speaking() {
            m.level
        } else {
            0.0
        };
        let level = self.smooth.next(level);
        self.frames += 1;
        if self.frames.is_multiple_of(FRAMES_PER_LEVEL) {
            out.push(Heard::Level(level));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::tests::{noise, rms, speech, tone};
    use crate::resample::SAMPLE_RATE;

    const SECOND: usize = SAMPLE_RATE as usize;

    fn hear(sound: &[f32]) -> Vec<Heard> {
        let mut l = Listener::default();
        let mut out = vec![];
        // 마이크가 주는 조각은 틀 크기와 맞지 않는다
        for chunk in sound.chunks(441) {
            l.push(chunk, &mut out);
        }
        out
    }

    fn levels(heard: &[Heard]) -> Vec<f32> {
        heard
            .iter()
            .filter_map(|h| match h {
                Heard::Level(v) => Some(*v),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn with_nobody_speaking_the_level_stays_at_zero_and_nothing_is_heard() {
        let mut seed = 1;
        for amp in [0.0, 0.001, 0.01] {
            let heard = hear(&noise(&mut seed, SECOND * 10, amp));
            let levels = levels(&heard);
            assert_eq!(levels.len(), 10 * LEVELS_PER_SECOND);
            assert!(levels.iter().all(|v| *v == 0.0), "{amp}");
            assert_eq!(heard.len(), levels.len(), "{amp}");
        }
    }

    #[test]
    fn typing_does_not_move_the_level() {
        let mut seed = 2;
        let mut sound = noise(&mut seed, SECOND * 2, 0.001);
        for _ in 0..20 {
            sound.extend(tone(160, 2000.0, 0.5));
            sound.extend(noise(&mut seed, SECOND / 6, 0.001));
        }
        let heard = hear(&sound);
        assert!(levels(&heard).iter().all(|v| *v == 0.0));
        assert!(!heard.contains(&Heard::Speech(true)));
    }

    #[test]
    fn a_tone_burst_is_one_utterance_and_the_level_follows_it() {
        let mut seed = 3;
        let mut sound = noise(&mut seed, SECOND * 2, 0.001);
        sound.extend(tone(SECOND, 300.0, 0.1));
        sound.extend(noise(&mut seed, SECOND * 3, 0.001));
        let heard = hear(&sound);
        let marks: Vec<&Heard> = heard
            .iter()
            .filter(|h| !matches!(h, Heard::Level(_)))
            .collect();
        let [
            Heard::Speech(true),
            Heard::Speech(false),
            Heard::Audio {
                samples,
                last: true,
            },
        ] = &marks[..]
        else {
            panic!("{marks:?}");
        };
        let secs = samples.len() as f32 / SECOND as f32;
        // 1초짜리 소리 + 앞뒤 0.5초
        assert!((1.9..2.2).contains(&secs), "{secs}");
        let levels = levels(&heard);
        let at = |secs: f32| levels[(secs * LEVELS_PER_SECOND as f32) as usize];
        assert_eq!(at(1.9), 0.0);
        assert!(at(2.5) > 0.5 && at(2.9) > 0.5, "{} {}", at(2.5), at(2.9));
        // 말이 그친 뒤 0.5초면 막대가 내려가 있다. 말이 끝났다고 보기(1.2초) 전이다
        assert!(
            levels[(3.5 * LEVELS_PER_SECOND as f32) as usize..]
                .iter()
                .all(|v| *v == 0.0)
        );
    }

    /// 작은 목소리: 첫머리와 끝맺음은 방 소음보다 조금 클 뿐이다. 그 부분까지 받아쓰기에 넘어가야 한다.
    #[test]
    fn the_faint_start_and_end_of_a_quiet_voice_are_kept() {
        const FAINT: f32 = 0.0022;
        let mut seed = 5;
        let mut sound = noise(&mut seed, SECOND * 2, 0.0008);
        sound.extend(tone(SECOND, 300.0, FAINT));
        sound.extend(tone(SECOND, 300.0, 0.012));
        sound.extend(tone(SECOND * 3 / 2, 300.0, FAINT));
        sound.extend(noise(&mut seed, SECOND * 3, 0.0008));
        let audio: Vec<Vec<f32>> = hear(&sound)
            .into_iter()
            .filter_map(|h| match h {
                Heard::Audio { samples, .. } => Some(samples),
                _ => None,
            })
            .collect();
        let [samples] = &audio[..] else {
            panic!("{}", audio.len());
        };
        let faint = samples
            .as_chunks::<FRAME>()
            .0
            .iter()
            .filter(|f| (0.0012..0.004).contains(&rms(f.as_slice())))
            .count();
        assert_eq!(faint, FRAMES_PER_SECOND * 5 / 2);
    }

    #[test]
    fn two_sentences_with_a_long_pause_are_two_utterances() {
        let mut seed = 4;
        let mut sound = noise(&mut seed, SECOND, 0.001);
        for _ in 0..2 {
            sound.extend(speech(&mut seed, 2, 0.1));
            sound.extend(noise(&mut seed, SECOND * 2, 0.001));
        }
        let ends = hear(&sound)
            .iter()
            .filter(|h| matches!(h, Heard::Audio { last: true, .. }))
            .count();
        assert_eq!(ends, 2);
    }
}
