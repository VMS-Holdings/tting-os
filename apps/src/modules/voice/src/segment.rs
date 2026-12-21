//! 말의 시작과 끝: 말소리 틀이 잇달아 나오면 시작, 그 뒤 말소리 없는 틀이 1.2초 이어지면 끝.

use std::collections::VecDeque;

use crate::level::{FRAME, FRAMES_PER_SECOND};

const START_WINDOW_FRAMES: usize = 6;
/// 구간 안에 말소리 틀이 이만큼 있으면 말이 시작됐다. 자판 · 문 닫는 소리처럼 짧은 소리는 걸러진다.
const START_VOICED_FRAMES: usize = 4;
const END_SILENCE_FRAMES: usize = FRAMES_PER_SECOND * 12 / 10;
/// 시작으로 본 때보다 앞선 소리와, 마지막 말소리 뒤의 소리를 이만큼 붙인다.
/// 작은 목소리는 첫머리와 끝맺음(「~해 줘」)이 말소리로 보이지 않아, 짧게 붙이면 그만큼 잘려 나간다.
/// 더 길게 붙이면 「네」 같은 한 마디를 Whisper 가 다른 말로 적는다.
const LEAD_FRAMES: usize = FRAMES_PER_SECOND / 2;
const TAIL_FRAMES: usize = FRAMES_PER_SECOND / 2;
/// Whisper 는 30초씩 읽는다. 말이 그만큼 길어지면 조용한 곳에서 잘라 먼저 넘긴다.
const PART_FRAMES: usize = 28 * FRAMES_PER_SECOND;
/// 자를 곳을 끝에서 이만큼 안에서 찾는다. 없으면 그 자리에서 자른다.
const PART_SEARCH_FRAMES: usize = 8 * FRAMES_PER_SECOND;

#[derive(Debug, PartialEq)]
pub(crate) enum Mark {
    Start,
    Part(Vec<f32>),
    /// 말이 끝났다. 남은 소리에 말소리가 없으면 비어 있다.
    End(Vec<f32>),
}

#[derive(Default)]
pub(crate) struct Segmenter {
    lead: VecDeque<f32>,
    window: VecDeque<bool>,
    audio: Vec<f32>,
    speaking: bool,
    silent: usize,
    voiced: usize,
    /// 가장 최근의 조용한 틀이 끝난 자리.
    quiet_at: usize,
}

impl Segmenter {
    pub(crate) fn speaking(&self) -> bool {
        self.speaking
    }

    pub(crate) fn push(&mut self, frame: &[f32], voiced: bool) -> Option<Mark> {
        if self.speaking {
            self.hear(frame, voiced)
        } else {
            self.wait(frame, voiced)
        }
    }

    fn wait(&mut self, frame: &[f32], voiced: bool) -> Option<Mark> {
        self.lead.extend(frame);
        let over = self
            .lead
            .len()
            .saturating_sub((LEAD_FRAMES + START_WINDOW_FRAMES) * FRAME);
        self.lead.drain(..over);
        self.window.push_back(voiced);
        if self.window.len() > START_WINDOW_FRAMES {
            self.window.pop_front();
        }
        let heard = self.window.iter().filter(|v| **v).count();
        if heard < START_VOICED_FRAMES {
            return None;
        }
        self.speaking = true;
        self.audio = self.lead.drain(..).collect();
        self.window.clear();
        self.silent = 0;
        self.voiced = heard;
        self.quiet_at = 0;
        Some(Mark::Start)
    }

    fn hear(&mut self, frame: &[f32], voiced: bool) -> Option<Mark> {
        self.audio.extend_from_slice(frame);
        if voiced {
            self.silent = 0;
            self.voiced += 1;
        } else {
            self.silent += 1;
            self.quiet_at = self.audio.len();
        }
        if self.silent >= END_SILENCE_FRAMES {
            self.speaking = false;
            let mut audio = std::mem::take(&mut self.audio);
            let cut = (END_SILENCE_FRAMES - TAIL_FRAMES) * FRAME;
            audio.truncate(audio.len().saturating_sub(cut));
            if std::mem::take(&mut self.voiced) == 0 {
                audio.clear();
            }
            return Some(Mark::End(audio));
        }
        if self.audio.len() < PART_FRAMES * FRAME {
            return None;
        }
        let near = self.quiet_at + PART_SEARCH_FRAMES * FRAME >= self.audio.len();
        let cut = if near && self.quiet_at > 0 {
            self.quiet_at
        } else {
            self.audio.len()
        };
        let rest = self.audio.split_off(cut);
        self.quiet_at = 0;
        // 조용한 틀 뒤에 남은 것은 모두 말소리 틀이다
        self.voiced = rest.len() / FRAME;
        Some(Mark::Part(std::mem::replace(&mut self.audio, rest)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIET: [f32; FRAME] = [0.0; FRAME];
    const LOUD: [f32; FRAME] = [0.5; FRAME];

    /// `v` 는 말소리 틀, `.` 은 조용한 틀.
    fn feed(seg: &mut Segmenter, pattern: &str) -> Vec<Mark> {
        pattern
            .chars()
            .filter_map(|c| match c {
                'v' => seg.push(&LOUD, true),
                _ => seg.push(&QUIET, false),
            })
            .collect()
    }

    fn secs(c: &str, s: f32) -> String {
        c.repeat((s * FRAMES_PER_SECOND as f32) as usize)
    }

    #[test]
    fn silence_and_short_noises_start_nothing() {
        let mut seg = Segmenter::default();
        assert!(feed(&mut seg, &secs(".", 10.0)).is_empty());
        // 자판 소리: 한 틀짜리 소리가 띄엄띄엄
        assert!(feed(&mut seg, &"v....".repeat(40)).is_empty());
        assert!(feed(&mut seg, &"vvv......".repeat(10)).is_empty());
        assert!(!seg.speaking());
    }

    #[test]
    fn one_burst_is_one_utterance_with_its_edges_kept() {
        let mut seg = Segmenter::default();
        let burst = [secs(".", 2.0), secs("v", 1.0), secs(".", 1.2)].concat();
        let marks = feed(&mut seg, &burst);
        let [Mark::Start, Mark::End(audio)] = &marks[..] else {
            panic!("{marks:?}");
        };
        let frames = audio.len() / FRAME;
        let lead = LEAD_FRAMES + START_WINDOW_FRAMES - START_VOICED_FRAMES;
        assert_eq!(frames, lead + FRAMES_PER_SECOND + TAIL_FRAMES);
        assert_eq!(audio[lead * FRAME - 1], 0.0);
        assert_eq!(audio[lead * FRAME], 0.5);
        assert_eq!(audio[(lead + FRAMES_PER_SECOND) * FRAME - 1], 0.5);
        assert!(!seg.speaking());
    }

    #[test]
    fn a_pause_shorter_than_the_hangover_stays_in_the_same_utterance() {
        let mut seg = Segmenter::default();
        let talk = [
            secs("v", 0.5),
            secs(".", 1.0),
            secs("v", 0.5),
            secs(".", 1.2),
        ];
        let marks = feed(&mut seg, &talk.concat());
        assert!(matches!(&marks[..], [Mark::Start, Mark::End(_)]));
        let again = feed(&mut seg, &[secs("v", 0.5), secs(".", 1.2)].concat());
        assert!(matches!(&again[..], [Mark::Start, Mark::End(_)]));
    }

    #[test]
    fn a_long_talk_is_handed_over_in_parts_cut_where_it_is_quiet() {
        let mut seg = Segmenter::default();
        // 2초마다 0.25초 쉬는 말 70초
        let phrase = [secs("v", 1.75), secs(".", 0.25)].concat();
        let talk = [phrase.repeat(35), secs(".", 1.2)].concat();
        let marks = feed(&mut seg, &talk);
        let [Mark::Start, Mark::Part(a), Mark::Part(b), Mark::End(c)] = &marks[..] else {
            panic!("{}", marks.len());
        };
        for part in [a, b] {
            assert_eq!(part.len(), PART_FRAMES * FRAME);
            assert_eq!(part[part.len() - 1], 0.0);
        }
        assert_eq!(c[0], 0.5);
        // 마지막 쉼 0.25초는 남기는 끝 침묵에 든다
        let heard = (a.len() + b.len() + c.len()) / FRAME;
        assert_eq!(heard, 70 * FRAMES_PER_SECOND - 10 + TAIL_FRAMES);
    }

    #[test]
    fn talk_with_no_quiet_place_is_cut_where_it_stands() {
        let mut seg = Segmenter::default();
        let marks = feed(&mut seg, &secs("v", 30.0));
        let [Mark::Start, Mark::Part(a)] = &marks[..] else {
            panic!("{}", marks.len());
        };
        assert_eq!(a.len(), PART_FRAMES * FRAME);
        // 넘긴 바로 뒤에 말이 끝나면 남은 소리는 넘기지 않는다
        let mut seg = Segmenter::default();
        let quiet_end = [secs("v", 26.8), secs(".", 1.2)].concat();
        let marks = feed(&mut seg, &quiet_end);
        assert!(matches!(&marks[..], [Mark::Start, Mark::End(_)]));
        let mut seg = Segmenter::default();
        let marks = feed(&mut seg, &[secs("v", 27.0), secs(".", 2.2)].concat());
        let [Mark::Start, Mark::Part(_), Mark::End(rest)] = &marks[..] else {
            panic!("{}", marks.len());
        };
        assert!(rest.is_empty());
    }
}
