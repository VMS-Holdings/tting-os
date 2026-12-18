//! 보이스 모드 엔진: 마이크 소리의 크기와 말의 시작 · 끝을 재고, 끝난 말을 이 컴퓨터의 Whisper 로 글로 바꾼다.

mod capture;
mod engine;
mod level;
mod listen;
mod model;
#[cfg(test)]
mod real;
mod resample;
mod segment;
mod transcribe;

pub use engine::{Event, ModelStatus, Progress, Sink, Status, Voice};
