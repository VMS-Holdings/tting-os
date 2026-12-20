//! 듣기 한 번: 마이크를 열고, 소리 크기 · 말의 시작과 끝 · 받아쓴 글을 사건으로 알린다.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Map;
use tting_task_manager_base::{AppError, AppResult};

use crate::capture;
use crate::listen::{Heard, Listener};
use crate::model;
use crate::resample::Resampler;
use crate::transcribe::{Transcriber, joiner};

const PROGRESS_EVERY: Duration = Duration::from_millis(100);
const UNKNOWN_ERROR: &str = "voice.error.unknown";

/// 화면으로 가는 사건. `{ "kind": "level", "value": 0.4 }` 모양으로 나간다. `Level` 은 1초에 20번, 말소리가 없으면 0 이다.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    Level {
        value: f32,
    },
    Speech {
        on: bool,
    },
    /// 끝난 말 하나를 받아쓴 글. 못 알아들었으면 빈 글. `Speech { on: false }` 마다 하나씩 온다.
    Final {
        text: String,
    },
    Model {
        done: u64,
        total: u64,
    },
    State {
        listening: bool,
    },
    Error {
        key: &'static str,
    },
}

pub type Sink = Arc<dyn Fn(Event) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct ModelStatus {
    pub name: &'static str,
    pub present: bool,
    pub bytes: u64,
    pub downloading: Option<Progress>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Status {
    pub model: ModelStatus,
    pub listening: bool,
}

enum Control {
    Samples(Vec<f32>),
    Fail(&'static str),
    Stop,
}

struct Job {
    samples: Vec<f32>,
    last: bool,
}

struct Session {
    language: String,
    control: Sender<Control>,
    /// 켜지면 이 듣기는 끝난 것이다. 받아쓰던 것도 그만둔다.
    ended: Arc<AtomicBool>,
    listening: JoinHandle<()>,
    writing: JoinHandle<()>,
}

struct Inner {
    dir: PathBuf,
    downloading: Mutex<Option<u64>>,
    session: Mutex<Option<Session>>,
}

#[derive(Clone)]
pub struct Voice(Arc<Inner>);

fn key_of(e: &AppError) -> &'static str {
    e.key().unwrap_or(UNKNOWN_ERROR)
}

impl Voice {
    pub fn new(dir: PathBuf) -> Self {
        Self(Arc::new(Inner {
            dir,
            downloading: Mutex::new(None),
            session: Mutex::new(None),
        }))
    }

    fn session(&self) -> MutexGuard<'_, Option<Session>> {
        self.0.session.lock().expect("voice session lock")
    }

    fn downloading(&self) -> MutexGuard<'_, Option<u64>> {
        self.0.downloading.lock().expect("voice download lock")
    }

    pub fn status(&self) -> Status {
        let downloading = self.downloading().map(|done| Progress {
            done,
            total: model::TOTAL_BYTES,
        });
        let session = self.session();
        Status {
            model: ModelStatus {
                name: model::NAME,
                present: model::present(&self.0.dir),
                bytes: model::TOTAL_BYTES,
                downloading,
            },
            listening: session.as_ref().is_some_and(Session::alive),
        }
    }

    /// 모델이 없으면 뒤에서 받는다. 받는 중에 다시 불러도 한 번만 받는다. tokio 런타임 안에서 부른다.
    pub fn download_model(&self, sink: Sink) {
        let total = model::TOTAL_BYTES;
        if model::present(&self.0.dir) {
            return sink(Event::Model { done: total, total });
        }
        {
            let mut downloading = self.downloading();
            if downloading.is_some() {
                return;
            }
            *downloading = Some(model::received(&self.0.dir));
        }
        let voice = self.clone();
        tokio::spawn(async move {
            let last: Mutex<Option<Instant>> = Mutex::new(None);
            let progress = |done: u64| {
                *voice.downloading() = Some(done);
                let mut last = last.lock().expect("progress lock");
                if last.is_none_or(|t| t.elapsed() >= PROGRESS_EVERY) {
                    *last = Some(Instant::now());
                    sink(Event::Model { done, total });
                }
            };
            let result = model::download(&voice.0.dir, &progress).await;
            *voice.downloading() = None;
            match result {
                Ok(()) => sink(Event::Model { done: total, total }),
                Err(e) => {
                    tracing::warn!(error = %e, "speech model download failed");
                    sink(Event::Error { key: key_of(&e) });
                }
            }
        });
    }

    /// 같은 언어로 이미 듣고 있으면 그대로 둔다. 마이크 허락을 처음 물을 때는 사용자가 고를 때까지 기다린다.
    pub fn start(&self, language: &str, sink: Sink) -> AppResult<()> {
        if !model::present(&self.0.dir) {
            return Err(AppError::not_found("the speech model is not downloaded")
                .with_key("voice.error.model_missing", Map::new()));
        }
        if !tting_task_manager_platform::mic_allowed() {
            return Err(AppError::forbidden("microphone access is not allowed")
                .with_key("voice.error.mic_denied", Map::new()));
        }
        let mut session = self.session();
        if session
            .as_ref()
            .is_some_and(|s| s.alive() && s.language == language)
        {
            sink(Event::State { listening: true });
            return Ok(());
        }
        if let Some(old) = session.take() {
            old.end();
        }
        *session = Some(Session::open(&self.0.dir, language, sink)?);
        Ok(())
    }

    /// 듣기를 멈추고 마이크와 모델을 놓을 때까지 기다린다. 듣고 있지 않으면 아무 일도 없다.
    pub fn stop(&self) {
        let session = self.session().take();
        if let Some(s) = session {
            s.end();
        }
    }
}

struct Wire {
    control: Sender<Control>,
    inbox: Receiver<Control>,
    rate: u32,
}

impl Session {
    fn open(dir: &Path, language: &str, sink: Sink) -> AppResult<Self> {
        let (control, inbox) = mpsc::channel();
        let (samples, lost) = (control.clone(), control.clone());
        let mic = capture::open(
            move |s| {
                let _ = samples.send(Control::Samples(s));
            },
            move || {
                let _ = lost.send(Control::Fail("voice.error.mic_lost"));
            },
        )?;
        let wire = Wire {
            control,
            inbox,
            rate: mic.rate,
        };
        Self::run(dir, language, sink, wire, mic)
    }

    fn run(
        dir: &Path,
        language: &str,
        sink: Sink,
        wire: Wire,
        mic: impl Send + 'static,
    ) -> AppResult<Self> {
        let Wire {
            control,
            inbox,
            rate,
        } = wire;
        let ended = Arc::new(AtomicBool::new(false));
        let (jobs, queue) = mpsc::channel();
        let writer = Writer {
            dir: dir.to_path_buf(),
            language: language.to_string(),
            sink: sink.clone(),
            ended: ended.clone(),
            control: control.clone(),
        };
        let writing = thread("voice.write", move || writer.run(queue))?;
        let flag = ended.clone();
        let listening = thread("voice.listen", move || {
            sink(Event::State { listening: true });
            let failed = listen(rate, inbox, jobs, &sink);
            flag.store(true, Ordering::SeqCst);
            // 마이크를 닫은 뒤에 끝났다고 알린다
            drop(mic);
            if let Some(key) = failed {
                sink(Event::Error { key });
            }
            sink(Event::State { listening: false });
        })?;
        Ok(Self {
            language: language.to_string(),
            control,
            ended,
            listening,
            writing,
        })
    }

    fn alive(&self) -> bool {
        !self.ended.load(Ordering::SeqCst)
    }

    /// 마이크가 닫히고 모델이 메모리에서 내려간 뒤에 돌아온다.
    /// 모델을 든 채 프로세스가 끝나면 whisper.cpp 의 Metal 쪽이 abort 한다.
    fn end(self) {
        self.ended.store(true, Ordering::SeqCst);
        let _ = self.control.send(Control::Stop);
        for worker in [self.listening, self.writing] {
            if worker.join().is_err() {
                tracing::warn!("voice worker panicked");
            }
        }
    }
}

fn thread(name: &str, run: impl FnOnce() + Send + 'static) -> AppResult<JoinHandle<()>> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(run)
        .map_err(AppError::internal)
}

/// 멈추라고 할 때까지 소리를 재서 알리고, 끝난 말은 받아쓰는 쪽으로 넘긴다. 실패로 끝났으면 그 문구 키.
fn listen(
    rate: u32,
    inbox: Receiver<Control>,
    jobs: Sender<Job>,
    sink: &Sink,
) -> Option<&'static str> {
    let mut resampler = Resampler::new(rate);
    let mut listener = Listener::default();
    let (mut samples, mut heard) = (Vec::new(), Vec::new());
    loop {
        match inbox.recv() {
            Ok(Control::Samples(raw)) => {
                samples.clear();
                resampler.push(&raw, &mut samples);
                listener.push(&samples, &mut heard);
                for h in heard.drain(..) {
                    match h {
                        Heard::Level(value) => sink(Event::Level { value }),
                        Heard::Speech(on) => sink(Event::Speech { on }),
                        Heard::Audio { samples, last } => {
                            let _ = jobs.send(Job { samples, last });
                        }
                    }
                }
            }
            Ok(Control::Fail(key)) => return Some(key),
            Ok(Control::Stop) | Err(_) => return None,
        }
    }
}

/// 받아쓰는 쪽. 모델은 듣는 동안만 메모리에 둔다.
struct Writer {
    dir: PathBuf,
    language: String,
    sink: Sink,
    ended: Arc<AtomicBool>,
    control: Sender<Control>,
}

impl Writer {
    fn run(self, queue: Receiver<Job>) {
        let mut transcriber = match Transcriber::load(&self.dir, &self.language) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!(error = %e, "speech model failed to load");
                // 깨진 파일은 지워 둔다. 화면이 다시 받게 한다.
                let key = match model::remove_damaged(&self.dir) {
                    true => "voice.error.model_corrupt",
                    false => key_of(&e),
                };
                let _ = self.control.send(Control::Fail(key));
                return;
            }
        };
        self.write(queue, |samples| {
            transcriber.transcribe(samples, &self.ended)
        });
    }

    /// 말 하나가 끝날 때마다 글이 비어도 `Final` 을 낸다. 화면은 그때까지 받아쓰는 중으로 보인다.
    fn write(&self, queue: Receiver<Job>, mut transcribe: impl FnMut(&[f32]) -> AppResult<String>) {
        let mut parts: Vec<String> = vec![];
        for job in queue {
            if self.ended.load(Ordering::SeqCst) {
                return;
            }
            if !job.samples.is_empty() {
                match transcribe(&job.samples) {
                    Ok(part) => parts.push(part),
                    Err(e) => {
                        tracing::warn!(error = %e, "transcription failed");
                        (self.sink)(Event::Error { key: key_of(&e) });
                    }
                }
            }
            if job.last {
                parts.retain(|p| !p.is_empty());
                let text = parts.join(joiner(&self.language));
                parts.clear();
                if !self.ended.load(Ordering::SeqCst) {
                    (self.sink)(Event::Final { text });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::level::LEVELS_PER_SECOND;
    use crate::level::tests::noise;
    use crate::real;
    use crate::resample::SAMPLE_RATE;

    const SECOND: usize = SAMPLE_RATE as usize;

    #[test]
    fn events_go_out_tagged_by_kind() {
        let shapes = [
            (
                Event::Level { value: 0.5 },
                json!({"kind": "level", "value": 0.5}),
            ),
            (
                Event::Speech { on: true },
                json!({"kind": "speech", "on": true}),
            ),
            (
                Event::Final {
                    text: "설정 열어 줘".into(),
                },
                json!({"kind": "final", "text": "설정 열어 줘"}),
            ),
            (
                Event::Model { done: 1, total: 2 },
                json!({"kind": "model", "done": 1, "total": 2}),
            ),
            (
                Event::State { listening: false },
                json!({"kind": "state", "listening": false}),
            ),
            (
                Event::Error {
                    key: "voice.error.mic_lost",
                },
                json!({"kind": "error", "key": "voice.error.mic_lost"}),
            ),
        ];
        for (event, shape) in shapes {
            assert_eq!(serde_json::to_value(event).unwrap(), shape);
        }
    }

    /// 마이크 없이 듣기 한 번을 돌린다. 소리는 돌려받은 길로 넣는다.
    fn session(dir: &Path, language: &str) -> (Session, Sender<Control>, Arc<Mutex<Vec<Event>>>) {
        let events = Arc::new(Mutex::new(vec![]));
        let seen = events.clone();
        let sink: Sink = Arc::new(move |e| seen.lock().unwrap().push(e));
        let (control, inbox) = mpsc::channel();
        let wire = Wire {
            control: control.clone(),
            inbox,
            rate: SAMPLE_RATE,
        };
        let session = Session::run(dir, language, sink, wire, ()).unwrap();
        (session, control, events)
    }

    fn wait_for(events: &Mutex<Vec<Event>>, wanted: impl Fn(&Event) -> bool) {
        let until = Instant::now() + Duration::from_secs(60);
        while !events.lock().unwrap().iter().any(&wanted) {
            assert!(Instant::now() < until, "{:?}", events.lock().unwrap());
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// 받아쓰는 쪽에 `jobs` 를 넣고 낸 사건을 돌려준다. 받아쓰기는 `heard` 가 대신한다.
    fn written(
        language: &str,
        jobs: Vec<Job>,
        heard: impl Fn(&[f32]) -> AppResult<String>,
        ended: bool,
    ) -> Vec<Event> {
        let events = Arc::new(Mutex::new(vec![]));
        let seen = events.clone();
        let (control, _inbox) = mpsc::channel();
        let writer = Writer {
            dir: PathBuf::new(),
            language: language.into(),
            sink: Arc::new(move |e| seen.lock().unwrap().push(e)),
            ended: Arc::new(AtomicBool::new(ended)),
            control,
        };
        let (queue, inbox) = mpsc::channel();
        for job in jobs {
            queue.send(job).unwrap();
        }
        drop(queue);
        writer.write(inbox, heard);
        events.lock().unwrap().clone()
    }

    fn job(sound: f32, last: bool) -> Job {
        let samples = vec![sound; 4];
        Job { samples, last }
    }

    fn text(text: &str) -> Event {
        Event::Final { text: text.into() }
    }

    #[test]
    fn every_finished_utterance_ends_with_one_final_even_when_nothing_was_understood() {
        // 소리 0.0 은 못 알아들은 것, 그 밖은 그 숫자가 글이다
        let heard = |s: &[f32]| match s[0] {
            0.0 => Ok(String::new()),
            n if n < 0.0 => {
                Err(AppError::internal("no").with_key("voice.error.transcribe_failed", Map::new()))
            }
            n => Ok(format!("{n}")),
        };
        let silent = Job {
            samples: vec![],
            last: true,
        };
        let jobs = vec![
            job(0.0, true),
            job(1.0, true),
            silent,
            job(2.0, false),
            job(0.0, false),
            job(3.0, true),
        ];
        assert_eq!(
            written("ko", jobs, heard, false),
            [text(""), text("1"), text(""), text("2 3")]
        );
        let jobs = vec![job(2.0, false), job(3.0, true)];
        assert_eq!(written("ja", jobs, heard, false), [text("23")]);
        let failed = Event::Error {
            key: "voice.error.transcribe_failed",
        };
        assert_eq!(
            written("ko", vec![job(-1.0, true)], heard, false),
            [failed, text("")]
        );
        // 멈춘 뒤에는 아무것도 내지 않는다
        assert!(written("ko", vec![job(1.0, true)], heard, true).is_empty());
    }

    #[test]
    fn a_model_that_cannot_be_loaded_ends_the_session_and_a_damaged_one_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let ended = |e: &Event| *e == Event::State { listening: false };
        let (s, _control, events) = session(dir.path(), "ko");
        wait_for(&events, ended);
        assert!(!s.alive());
        s.end();
        let failed = |key| {
            vec![
                Event::State { listening: true },
                Event::Error { key },
                Event::State { listening: false },
            ]
        };
        assert_eq!(*events.lock().unwrap(), failed("voice.error.model_failed"));

        for f in [model::WHISPER.file, model::SPEECH.file] {
            std::fs::write(dir.path().join(f), b"not a model").unwrap();
        }
        let (s, _control, events) = session(dir.path(), "ko");
        wait_for(&events, ended);
        s.end();
        assert_eq!(*events.lock().unwrap(), failed("voice.error.model_corrupt"));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    #[ignore]
    fn a_session_reports_the_level_and_the_text_and_then_lets_go() {
        let (Some(models), tmp) = (real::models(), tempfile::tempdir().unwrap()) else {
            return eprintln!("skipped: no speech model");
        };
        let Some(sound) = real::say(tmp.path(), "Yuna", "설정 열어 줘") else {
            return eprintln!("skipped: no `say`");
        };
        let (s, control, events) = session(&models, "ko");
        let mut seed = 5;
        let mut room = noise(&mut seed, SECOND, 0.001);
        room.extend(sound);
        room.extend(noise(&mut seed, SECOND * 2, 0.001));
        for chunk in room.chunks(480) {
            control.send(Control::Samples(chunk.to_vec())).unwrap();
        }
        wait_for(&events, |e| matches!(e, Event::Final { .. }));
        s.end();
        let events = events.lock().unwrap();
        let marks: Vec<&Event> = events
            .iter()
            .filter(|e| !matches!(e, Event::Level { .. }))
            .collect();
        let [
            Event::State { listening: true },
            Event::Speech { on: true },
            Event::Speech { on: false },
            Event::Final { text },
            Event::State { listening: false },
        ] = &marks[..]
        else {
            panic!("{marks:?}");
        };
        assert_eq!(real::letters(text), real::letters("설정 열어 줘"));
        let spoke = events
            .iter()
            .position(|e| *e == Event::Speech { on: true })
            .unwrap();
        let level = |e: &Event| match e {
            Event::Level { value } => Some(*value),
            _ => None,
        };
        assert!(events[..spoke].iter().filter_map(level).all(|v| v == 0.0));
        assert!(events[spoke..].iter().filter_map(level).any(|v| v > 0.3));
        let levels = events.iter().filter_map(level).count();
        assert_eq!(levels, room.len() * LEVELS_PER_SECOND / SECOND);
    }

    #[test]
    fn without_the_model_nothing_listens_and_start_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let voice = Voice::new(dir.path().join("models/whisper"));
        let status = serde_json::to_value(voice.status()).unwrap();
        assert_eq!(
            status,
            json!({
                "model": {
                    "name": "large-v3-turbo-q5_0", "present": false,
                    "bytes": model::TOTAL_BYTES, "downloading": null,
                },
                "listening": false,
            })
        );
        let e = voice.start("ko", Arc::new(|_| {})).unwrap_err();
        assert_eq!(e.key(), Some("voice.error.model_missing"));
        voice.stop();
        assert!(!voice.status().listening);
    }
}
