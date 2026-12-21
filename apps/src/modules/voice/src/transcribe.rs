//! Whisper(whisper.cpp)로 소리를 글로 바꾼다. 모델은 이 컴퓨터에서 돌고 소리는 밖으로 나가지 않는다.

use std::ffi::c_void;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Map;
use tting_task_manager_base::{AppError, AppResult};
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
    WhisperVadContext, WhisperVadContextParams, WhisperVadParams,
};

use crate::model;
use crate::resample::SAMPLE_RATE;

/// whisper.cpp 는 1초보다 짧은 소리를 읽지 않는다. 모자라면 침묵을 덧붙인다.
const MIN_SAMPLES: usize = SAMPLE_RATE as usize * 11 / 10;
const THREADS: i32 = 4;
const BEAMS: i32 = 5;
/// 말소리로 볼 확률과, 받아쓸 만큼 말이 들어 있다고 보는 길이. 「네」 한 마디가 0.3초쯤이다.
const SPEECH_THRESHOLD: f32 = 0.5;
const SPEECH_MIN_MS: i32 = 100;
const SPEECH_MIN_SECS: f32 = 0.15;
const CENTISECONDS_PER_SEC: f32 = 100.0;

/// 앱 언어(`ko` · `zh-Hans` · `pt-BR` …)의 Whisper 언어 코드. 모르는 언어는 Whisper 가 알아맞힌다.
pub(crate) fn whisper_language(app_language: &str) -> &'static str {
    let primary = app_language.split(['-', '_']).next().unwrap_or_default();
    match primary.to_ascii_lowercase().as_str() {
        "en" => "en",
        "ja" => "ja",
        "zh" => "zh",
        "ko" => "ko",
        "es" => "es",
        "fr" => "fr",
        "pt" => "pt",
        _ => "auto",
    }
}

/// 받아쓰기 앞에 놓아 말투와 글자를 잡아 주는 글.
/// 한국어는 이것으로 「~해 줘」 끝맺음의 오류가 절반으로 줄고, 중국어는 번체로 나오지 않는다.
fn prompt(language: &str) -> Option<&'static str> {
    match language {
        "ko" => Some("할 일 앱의 비서에게 시키는 말입니다. 이것 좀 해 줘. 저것도 알려 줘."),
        "zh" => Some("以下是普通话的句子。"),
        _ => None,
    }
}

pub(crate) fn joiner(app_language: &str) -> &'static str {
    match whisper_language(app_language) {
        "ja" | "zh" => "",
        _ => " ",
    }
}

fn load_failed(e: impl std::fmt::Display) -> AppError {
    AppError::internal(e).with_key("voice.error.model_failed", Map::new())
}

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::internal(e).with_key("voice.error.transcribe_failed", Map::new())
}

pub(crate) struct Transcriber {
    state: WhisperState,
    speech: WhisperVadContext,
    language: &'static str,
}

impl Transcriber {
    pub(crate) fn load(dir: &Path, app_language: &str) -> AppResult<Self> {
        whisper_rs::install_logging_hooks();
        let mut params = WhisperContextParameters::default();
        params.flash_attn(true);
        let context = WhisperContext::new_with_params(model::WHISPER.path(dir), params)
            .map_err(load_failed)?;
        let mut vad = WhisperVadContextParams::new();
        vad.set_n_threads(1);
        vad.set_use_gpu(false);
        let speech = model::SPEECH.path(dir);
        let speech = speech
            .to_str()
            .ok_or_else(|| load_failed("model path is not UTF-8"))?;
        Ok(Self {
            state: context.create_state().map_err(load_failed)?,
            speech: WhisperVadContext::new(speech, vad).map_err(load_failed)?,
            language: whisper_language(app_language),
        })
    }

    /// 사람 말이 없는 소리는 빈 글. `stop` 이 켜지면 읽던 것을 그만두고 빈 글을 돌려준다.
    pub(crate) fn transcribe(
        &mut self,
        samples: &[f32],
        stop: &Arc<AtomicBool>,
    ) -> AppResult<String> {
        if !self.has_speech(samples)? {
            return Ok(String::new());
        }
        let mut padded;
        let samples = if samples.len() < MIN_SAMPLES {
            padded = samples.to_vec();
            padded.resize(MIN_SAMPLES, 0.0);
            &padded[..]
        } else {
            samples
        };
        let mut p = FullParams::new(SamplingStrategy::BeamSearch {
            beam_size: BEAMS,
            patience: -1.0,
        });
        p.set_n_threads(THREADS);
        p.set_language(Some(self.language));
        p.set_translate(false);
        p.set_no_context(true);
        p.set_suppress_blank(true);
        p.set_suppress_nst(true);
        p.set_print_special(false);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_timestamps(false);
        let prompt = prompt(self.language);
        if let Some(text) = prompt {
            p.set_initial_prompt(text);
        }
        // SAFETY: `stop` 은 `full` 이 도는 동안 살아 있고, 불리는 쪽은 그 값을 읽기만 한다.
        // whisper-rs 0.16 의 `set_abort_callback_safe` 는 넘긴 클로저를 다른 타입으로 읽어 쓰지 않는다.
        unsafe {
            p.set_abort_callback(Some(stop_requested));
            p.set_abort_callback_user_data(Arc::as_ptr(stop) as *mut c_void);
        }
        let done = self.state.full(p, samples);
        if stop.load(Ordering::Relaxed) {
            return Ok(String::new());
        }
        done.map_err(failed)?;
        let mut text = String::new();
        for segment in self.state.as_iter() {
            text.push_str(&segment.to_str_lossy().map_err(failed)?);
        }
        let text = clean(&text);
        Ok(match prompt {
            Some(p) if echoes(&text, p) => String::new(),
            _ => text,
        })
    }

    fn has_speech(&mut self, samples: &[f32]) -> AppResult<bool> {
        let mut params = WhisperVadParams::new();
        params.set_threshold(SPEECH_THRESHOLD);
        params.set_min_speech_duration(SPEECH_MIN_MS);
        let segments = self
            .speech
            .segments_from_samples(params, samples)
            .map_err(failed)?;
        let centiseconds: f32 = segments.map(|s| s.end - s.start).sum();
        Ok(centiseconds / CENTISECONDS_PER_SEC >= SPEECH_MIN_SECS)
    }
}

unsafe extern "C" fn stop_requested(stop: *mut c_void) -> bool {
    // SAFETY: `transcribe` 가 넘긴 `AtomicBool` 이다.
    unsafe { &*(stop as *const AtomicBool) }.load(Ordering::Relaxed)
}

/// `[음악]` · `(박수)` · `♪` 처럼 말이 아닌 표시를 덜어 낸다. 글자가 남지 않으면 빈 글.
fn clean(text: &str) -> String {
    let mut out = String::new();
    let mut close = None;
    for c in text.chars() {
        match (close, c) {
            (Some(end), c) if c == end => close = None,
            (Some(_), _) => {}
            (None, '[') => close = Some(']'),
            (None, '(') => close = Some(')'),
            (None, '（') => close = Some('）'),
            (None, '♪' | '♫') => {}
            (None, c) => out.push(c),
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.chars().any(char::is_alphanumeric) {
        out
    } else {
        String::new()
    }
}

fn letters(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Whisper 는 알아듣지 못한 소리에 앞에 놓아 준 글의 문장을 그대로 되뇌기도 한다.
fn echoes(text: &str, prompt: &str) -> bool {
    let said = letters(text);
    !said.is_empty()
        && prompt
            .split(['.', '。'])
            .any(|sentence| letters(sentence) == said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_app_language_has_a_whisper_code() {
        let codes = ["en", "ja", "zh", "ko", "es", "fr", "pt"];
        let apps = ["en", "ja", "zh-Hans", "ko", "es", "fr", "pt-BR"];
        for (app, code) in apps.iter().zip(codes) {
            assert_eq!(whisper_language(app), code);
        }
        assert_eq!(whisper_language("pt_BR"), "pt");
        assert_eq!(whisper_language("ZH-hans"), "zh");
        assert_eq!(whisper_language("de"), "auto");
        assert_eq!(whisper_language(""), "auto");
        assert_eq!(
            (joiner("ja"), joiner("zh-Hans"), joiner("ko")),
            ("", "", " ")
        );
    }

    #[test]
    fn marks_that_are_not_speech_are_dropped() {
        assert_eq!(clean(" 설정 열어 줘.\n"), "설정 열어 줘.");
        assert_eq!(clean("[음악] 설정  열어 줘 (웃음)"), "설정 열어 줘");
        assert_eq!(clean("[BLANK_AUDIO]"), "");
        assert_eq!(clean(" (박수) ♪ ... "), "");
    }

    #[test]
    fn a_sentence_repeated_from_the_prompt_is_not_something_the_user_said() {
        let p = prompt("ko").unwrap();
        assert!(echoes("저것도 알려 줘.", p));
        assert!(echoes("이것 좀 해줘", p));
        assert!(!echoes("해 줘", p));
        assert!(!echoes("내일 일정 알려 줘.", p));
        assert!(!echoes("", p));
    }
}
