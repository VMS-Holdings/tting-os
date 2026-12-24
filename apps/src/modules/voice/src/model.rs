//! 받아쓰기 모델 파일. `<home>/models/whisper/` 에 두고, 없으면 Hugging Face 에서 받는다.

use std::path::Path;

use tting_task_manager_base::AppResult;
use tting_task_manager_server_kit::model_files::{ErrorKeys, ModelFile, ModelFiles};

pub(crate) const NAME: &str = "large-v3-turbo-q5_0";

/// 말을 글로 바꾸는 모델. M3 Pro 에서 `say` 로 만든 한국어 명령 100개로 견주어 골랐다:
/// small 은 글자 오류 6%(소음을 섞으면 18%) · 한 마디 0.2초, 이 모델은 3%(7%) · 0.7초.
pub(crate) const WHISPER: ModelFile = ModelFile {
    file: "ggml-large-v3-turbo-q5_0.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
    bytes: 574_041_195,
    sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
};

/// 소리에 사람 말이 있는지 가리는 모델 (Silero VAD). Whisper 는 소음만 줘도 글을 지어낸다.
pub(crate) const SPEECH: ModelFile = ModelFile {
    file: "ggml-silero-v6.2.0.bin",
    url: "https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v6.2.0.bin",
    bytes: 885_098,
    sha256: "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987",
};

const FILES: ModelFiles = ModelFiles {
    files: &[&SPEECH, &WHISPER],
    keys: Some(ErrorKeys {
        download_failed: "voice.error.download_failed",
        unwritable: "voice.error.model_unwritable",
        corrupt: "voice.error.model_corrupt",
    }),
};
pub(crate) const TOTAL_BYTES: u64 = FILES.total_bytes();

pub(crate) fn present(dir: &Path) -> bool {
    FILES.present(dir)
}

pub(crate) fn received(dir: &Path) -> u64 {
    FILES.received(dir)
}

/// 받을 때와 내용이 달라진 파일을 지운다. 지운 것이 있으면 참.
pub(crate) fn remove_damaged(dir: &Path) -> bool {
    FILES.remove_damaged(dir)
}

/// 없는 파일을 받는다. `progress` 는 받은 바이트(모든 파일을 합쳐)를 알린다.
pub(crate) async fn download(dir: &Path, progress: &(dyn Fn(u64) + Send + Sync)) -> AppResult<()> {
    FILES.download(dir, progress).await
}
