//! 실제 모델로 하는 시험. 모델이 `~/.tting/models/whisper`(또는 `TTING_TASK_MANAGER_VOICE_MODELS`)에 있고 `say` 가 있는 macOS 에서만 돈다:
//! `cargo test -p tting-task-manager-voice --release -- --ignored --nocapture`

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use crate::level::tests::noise;
use crate::listen::{Heard, Listener};
use crate::model;
use crate::resample::SAMPLE_RATE;
use crate::transcribe::Transcriber;

const SECOND: usize = SAMPLE_RATE as usize;

pub(crate) fn models() -> Option<PathBuf> {
    let dir = std::env::var_os("TTING_TASK_MANAGER_VOICE_MODELS").map_or_else(
        || {
            tting_task_manager_platform::home_dir()
                .join("models")
                .join("whisper")
        },
        PathBuf::from,
    );
    model::present(&dir).then_some(dir)
}

/// `say` 가 읽은 소리 (16 kHz, 한 채널). `say` 가 없으면 `None`.
pub(crate) fn say(dir: &Path, voice: &str, text: &str) -> Option<Vec<f32>> {
    let (aiff, wav) = (dir.join("say.aiff"), dir.join("say.wav"));
    let said = Command::new("say")
        .args(["-v", voice, "-o"])
        .arg(&aiff)
        .arg(text)
        .status()
        .ok()?;
    assert!(said.success(), "say -v {voice}");
    let converted = Command::new("afconvert")
        .args(["-f", "WAVE", "-d", "LEI16@16000", "-c", "1"])
        .args([&aiff, &wav])
        .status()
        .unwrap();
    assert!(converted.success());
    Some(pcm(&std::fs::read(wav).unwrap()))
}

/// WAV 의 `data` 덩어리 (16비트). `afconvert` 는 그 앞에 다른 덩어리를 둔다.
fn pcm(wav: &[u8]) -> Vec<f32> {
    let mut at = 12;
    loop {
        let size = u32::from_le_bytes(wav[at + 4..at + 8].try_into().unwrap()) as usize;
        if &wav[at..at + 4] == b"data" {
            let (pairs, _) = wav[at + 8..at + 8 + size].as_chunks::<2>();
            return pairs
                .iter()
                .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
                .collect();
        }
        at += 8 + size + size % 2;
    }
}

/// 조용한 방에서 `sound` 가 난 것을 마이크가 주듯이 넣고, 끝난 말들을 돌려준다.
fn utterances(sound: &[f32]) -> Vec<Vec<f32>> {
    let mut seed = 1;
    let mut room = noise(&mut seed, SECOND, 0.001);
    room.extend(sound);
    room.extend(noise(&mut seed, SECOND * 2, 0.001));
    let mut listener = Listener::default();
    let mut heard = vec![];
    for chunk in room.chunks(480) {
        listener.push(chunk, &mut heard);
    }
    heard
        .into_iter()
        .filter_map(|h| match h {
            Heard::Audio { samples, .. } => Some(samples),
            _ => None,
        })
        .collect()
}

pub(crate) fn letters(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[test]
#[ignore]
fn spoken_commands_come_out_as_text() {
    let (Some(models), tmp) = (models(), tempfile::tempdir().unwrap()) else {
        return eprintln!("skipped: no speech model");
    };
    let never = Arc::new(AtomicBool::new(false));
    let commands = [
        ("ko", "Yuna", "설정 열어 줘"),
        ("ko", "Yuna", "주간 보고 초안 쓰는 할 일 만들어 줘"),
        ("ko", "Yuna", "네"),
        ("en", "Flo (English (US))", "Open settings."),
        ("ja", "Kyoko", "設定を開いて"),
        (
            "zh-Hans",
            "Flo (Chinese (China mainland))",
            "创建一个写周报草稿的任务",
        ),
        ("es", "Mónica", "Abre los ajustes"),
        ("fr", "Jacques", "Ouvre les réglages"),
        ("pt-BR", "Luciana", "Abra as configurações"),
    ];
    for (language, voice, text) in commands {
        let Some(sound) = say(tmp.path(), voice, text) else {
            return eprintln!("skipped: no `say`");
        };
        let t = Instant::now();
        let mut transcriber = Transcriber::load(&models, language).unwrap();
        let loaded = t.elapsed();
        let heard = utterances(&sound);
        assert_eq!(heard.len(), 1, "{text}");
        let t = Instant::now();
        let got = transcriber.transcribe(&heard[0], &never).unwrap();
        eprintln!(
            "{language}: {got:?} (load {loaded:.2?}, {:.2?})",
            t.elapsed()
        );
        assert_eq!(letters(&got), letters(text));
    }
}

#[test]
#[ignore]
fn a_stopped_session_gives_up_what_it_was_writing() {
    let (Some(models), tmp) = (models(), tempfile::tempdir().unwrap()) else {
        return eprintln!("skipped: no speech model");
    };
    let Some(sound) = say(tmp.path(), "Yuna", "설정 열어 줘") else {
        return eprintln!("skipped: no `say`");
    };
    let mut transcriber = Transcriber::load(&models, "ko").unwrap();
    let stopped = Arc::new(AtomicBool::new(true));
    assert_eq!(transcriber.transcribe(&sound, &stopped).unwrap(), "");
    // 그만둔 뒤에도 같은 모델로 다시 받아쓸 수 있다
    let going = Arc::new(AtomicBool::new(false));
    let got = transcriber.transcribe(&sound, &going).unwrap();
    assert_eq!(letters(&got), letters("설정 열어 줘"));
}

#[test]
#[ignore]
fn sounds_that_are_not_speech_come_out_as_nothing() {
    let Some(models) = models() else {
        return eprintln!("skipped: no speech model");
    };
    let never = Arc::new(AtomicBool::new(false));
    let mut transcriber = Transcriber::load(&models, "ko").unwrap();
    let mut seed = 9;
    let hiss = noise(&mut seed, SECOND * 2, 0.1);
    let knocks: Vec<f32> = (0..SECOND * 2)
        .map(|i| if i % 4000 < 1600 { hiss[i] * 3.0 } else { 0.0 })
        .collect();
    for sound in [hiss, knocks] {
        // 소리 크기만으로는 말처럼 보여 받아쓰기까지 온다
        let heard = utterances(&sound);
        assert!(!heard.is_empty());
        for audio in heard {
            assert_eq!(transcriber.transcribe(&audio, &never).unwrap(), "");
        }
    }
}
