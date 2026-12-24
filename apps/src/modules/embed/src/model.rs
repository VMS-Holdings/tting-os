//! 임베딩 모델 파일. `<home>/models/embed/` 에 두고, 없으면 Hugging Face 에서 받는다.

use tting_task_manager_server_kit::model_files::{ModelFile, ModelFiles};

/// 뜻이 가까운 글을 찾는 모델 (IBM granite, Apache-2.0, 384차원). 이 맥에 쌓인 지식 709건에
/// 한국어 질문 · 한국어 검색어 · 영어 검색어 120개씩을 물어 5위 안에 정답이 든 비율로 골랐다:
/// multilingual-e5-small(471MB) 0.74 · 0.80 · 0.88, e5-base(1.1GB) 0.88 · 0.92 · 0.96, 이 모델(214MB) 0.96 · 0.99 · 0.98.
pub(crate) const NAME: &str = "granite-embedding-107m-multilingual";

pub(crate) const WEIGHTS: ModelFile = ModelFile {
    file: "model.safetensors",
    url: "https://huggingface.co/ibm-granite/granite-embedding-107m-multilingual/resolve/d6cffd338414d6a1c1f5decfad5fec62eebc90d5/model.safetensors",
    bytes: 214_000_232,
    sha256: "ae6f20cc5dc433041118c900b652d87532e1335dade78c37765f0b94d1161283",
};

pub(crate) const TOKENIZER: ModelFile = ModelFile {
    file: "tokenizer.json",
    url: "https://huggingface.co/ibm-granite/granite-embedding-107m-multilingual/resolve/d6cffd338414d6a1c1f5decfad5fec62eebc90d5/tokenizer.json",
    bytes: 9_081_382,
    sha256: "7fc9e475f2ac473f070052d92b0c46ec2b91d9cd672935feb6fd837a65d33f78",
};

/// 작은 것부터 받는다. 화면에 오류 문구를 따로 보이지 않으므로 키는 없다.
pub(crate) const FILES: ModelFiles = ModelFiles {
    files: &[&TOKENIZER, &WEIGHTS],
    keys: None,
};
