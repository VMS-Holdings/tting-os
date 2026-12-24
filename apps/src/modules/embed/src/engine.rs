//! 모델 계산. XLM-RoBERTa 꼴 인코더(6층 · 384 · 머리 12) 를 한 글씩 돌려 첫 토큰의 벡터를 길이 1로 맞춰 낸다.
//!
//! 낱말 표(25만 줄, 192MB)는 메모리에 올리지 않고 쓰는 줄만 파일에서 읽는다.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;

use candle_core::{D, Device, Tensor};
use half::bf16;
use serde::Deserialize;
use tokenizers::Tokenizer;
use tting_task_manager_base::{AppError, AppResult};

use crate::model::{TOKENIZER, WEIGHTS};

pub(crate) const HIDDEN: usize = 384;
const HEADS: usize = 12;
const HEAD: usize = HIDDEN / HEADS;
const LAYERS: usize = 6;
const NORM_EPS: f64 = 1e-12;
/// 모델이 한 번에 읽는 토큰 수(처음 · 끝 표시 포함). 넘는 글은 앞에서부터 이만큼만 읽는다.
const MAX_TOKENS: usize = 512;
/// 자리 번호는 채움 토큰 번호 다음부터 센다 (XLM-RoBERTa).
const FIRST_POSITION: usize = 2;
/// BF16 한 값의 바이트 수.
const WIDTH: usize = 2;

fn broken(e: impl std::fmt::Display) -> AppError {
    AppError::internal(format!("embedding model: {e}"))
}

#[derive(Deserialize)]
struct Entry {
    dtype: String,
    shape: Vec<usize>,
    data_offsets: (u64, u64),
}

/// safetensors 파일: 머리말(JSON)에 텐서마다 자리가 적혀 있다.
struct Weights {
    file: File,
    data_at: u64,
    entries: BTreeMap<String, Entry>,
}

impl Weights {
    fn open(path: &Path) -> AppResult<Self> {
        let mut file = File::open(path).map_err(broken)?;
        let mut len = [0u8; 8];
        file.read_exact(&mut len).map_err(broken)?;
        let len = u64::from_le_bytes(len);
        let mut head = vec![0u8; usize::try_from(len).map_err(broken)?];
        file.read_exact(&mut head).map_err(broken)?;
        let mut all: BTreeMap<String, serde_json::Value> =
            serde_json::from_slice(&head).map_err(broken)?;
        all.remove("__metadata__");
        let entries = all
            .into_iter()
            .map(|(k, v)| Ok((k, serde_json::from_value(v).map_err(broken)?)))
            .collect::<AppResult<_>>()?;
        Ok(Self {
            file,
            data_at: 8 + len,
            entries,
        })
    }

    fn entry(&self, name: &str) -> AppResult<&Entry> {
        let e = self
            .entries
            .get(name)
            .ok_or_else(|| broken(format!("{name} is missing")))?;
        if e.dtype != "BF16" {
            return Err(broken(format!("{name} is {}, not BF16", e.dtype)));
        }
        Ok(e)
    }

    fn floats(&mut self, name: &str) -> AppResult<(Vec<f32>, Vec<usize>)> {
        let e = self.entry(name)?;
        let (from, shape) = (self.data_at + e.data_offsets.0, e.shape.clone());
        let mut raw = vec![0u8; shape.iter().product::<usize>() * WIDTH];
        self.file.seek(SeekFrom::Start(from)).map_err(broken)?;
        self.file.read_exact(&mut raw).map_err(broken)?;
        Ok((to_f32(&raw), shape))
    }

    fn vector(&mut self, name: &str) -> AppResult<Tensor> {
        let (v, shape) = self.floats(name)?;
        Tensor::from_vec(v, shape[0], &Device::Cpu).map_err(broken)
    }

    fn linear(&mut self, prefix: &str) -> AppResult<Linear> {
        let (v, shape) = self.floats(&format!("{prefix}.weight"))?;
        let w = Tensor::from_vec(v, (shape[0], shape[1]), &Device::Cpu).map_err(broken)?;
        Ok(Linear {
            weight_t: w.t().and_then(|t| t.contiguous()).map_err(broken)?,
            bias: self.vector(&format!("{prefix}.bias"))?,
        })
    }

    fn norm(&mut self, prefix: &str) -> AppResult<Norm> {
        Ok(Norm {
            weight: self.vector(&format!("{prefix}.weight"))?,
            bias: self.vector(&format!("{prefix}.bias"))?,
        })
    }
}

fn to_f32(raw: &[u8]) -> Vec<f32> {
    raw.as_chunks::<WIDTH>()
        .0
        .iter()
        .map(|c| bf16::from_le_bytes(*c).to_f32())
        .collect()
}

struct Linear {
    /// (들어오는 크기, 나가는 크기)
    weight_t: Tensor,
    bias: Tensor,
}

impl Linear {
    fn apply(&self, x: &Tensor) -> candle_core::Result<Tensor> {
        x.matmul(&self.weight_t)?.broadcast_add(&self.bias)
    }
}

struct Norm {
    weight: Tensor,
    bias: Tensor,
}

impl Norm {
    fn apply(&self, x: &Tensor) -> candle_core::Result<Tensor> {
        let centered = x.broadcast_sub(&x.mean_keepdim(D::Minus1)?)?;
        let variance = centered.sqr()?.mean_keepdim(D::Minus1)?;
        centered
            .broadcast_div(&(variance + NORM_EPS)?.sqrt()?)?
            .broadcast_mul(&self.weight)?
            .broadcast_add(&self.bias)
    }
}

struct Layer {
    query: Linear,
    key: Linear,
    value: Linear,
    attended: Linear,
    attended_norm: Norm,
    wide: Linear,
    narrow: Linear,
    out_norm: Norm,
}

impl Layer {
    fn apply(&self, x: &Tensor) -> candle_core::Result<Tensor> {
        let tokens = x.dim(0)?;
        let heads = |m: &Linear| {
            m.apply(x)?
                .reshape((tokens, HEADS, HEAD))?
                .transpose(0, 1)?
                .contiguous()
        };
        let (q, k, v) = (heads(&self.query)?, heads(&self.key)?, heads(&self.value)?);
        let scores = (q.matmul(&k.transpose(1, 2)?.contiguous()?)? / (HEAD as f64).sqrt())?;
        let exp = scores
            .broadcast_sub(&scores.max_keepdim(D::Minus1)?)?
            .exp()?;
        let weights = exp.broadcast_div(&exp.sum_keepdim(D::Minus1)?)?;
        let attended = weights
            .matmul(&v)?
            .transpose(0, 1)?
            .contiguous()?
            .reshape((tokens, HIDDEN))?;
        let x = self
            .attended_norm
            .apply(&(self.attended.apply(&attended)? + x)?)?;
        let wide = self.wide.apply(&x)?.gelu_erf()?;
        self.out_norm.apply(&(self.narrow.apply(&wide)? + &x)?)
    }
}

pub(crate) struct Engine {
    tokenizer: Tokenizer,
    /// 낱말 표를 읽는 파일과 그 표의 자리 · 줄 수.
    words: Mutex<File>,
    words_at: u64,
    vocab: usize,
    positions: Vec<f32>,
    kind: Vec<f32>,
    norm: Norm,
    layers: Vec<Layer>,
}

impl Engine {
    pub(crate) fn load(dir: &Path) -> AppResult<Self> {
        let tokenizer = Tokenizer::from_file(TOKENIZER.path(dir)).map_err(broken)?;
        let mut w = Weights::open(&WEIGHTS.path(dir))?;
        let words = w.entry("embeddings.word_embeddings.weight")?;
        let (words_at, vocab) = (w.data_at + words.data_offsets.0, words.shape[0]);
        let layers = (0..LAYERS)
            .map(|n| {
                let p = format!("encoder.layer.{n}");
                Ok(Layer {
                    query: w.linear(&format!("{p}.attention.self.query"))?,
                    key: w.linear(&format!("{p}.attention.self.key"))?,
                    value: w.linear(&format!("{p}.attention.self.value"))?,
                    attended: w.linear(&format!("{p}.attention.output.dense"))?,
                    attended_norm: w.norm(&format!("{p}.attention.output.LayerNorm"))?,
                    wide: w.linear(&format!("{p}.intermediate.dense"))?,
                    narrow: w.linear(&format!("{p}.output.dense"))?,
                    out_norm: w.norm(&format!("{p}.output.LayerNorm"))?,
                })
            })
            .collect::<AppResult<Vec<_>>>()?;
        Ok(Self {
            tokenizer,
            words_at,
            vocab,
            positions: w.floats("embeddings.position_embeddings.weight")?.0,
            kind: w.floats("embeddings.token_type_embeddings.weight")?.0,
            norm: w.norm("embeddings.LayerNorm")?,
            layers,
            words: Mutex::new(w.file),
        })
    }

    /// 토큰마다 낱말 · 자리 · 종류 벡터를 더한 것.
    fn rows(&self, ids: &[u32]) -> AppResult<Vec<f32>> {
        let mut file = self.words.lock().expect("embedding words lock");
        let mut raw = vec![0u8; HIDDEN * WIDTH];
        let mut out = Vec::with_capacity(ids.len() * HIDDEN);
        for (i, id) in ids.iter().enumerate() {
            let id = (*id as usize).min(self.vocab - 1);
            let at = self.words_at + (id * HIDDEN * WIDTH) as u64;
            file.seek(SeekFrom::Start(at)).map_err(broken)?;
            file.read_exact(&mut raw).map_err(broken)?;
            let position = &self.positions[(FIRST_POSITION + i) * HIDDEN..][..HIDDEN];
            out.extend(
                to_f32(&raw)
                    .iter()
                    .zip(position)
                    .zip(&self.kind[..HIDDEN])
                    .map(|((w, p), k)| w + p + k),
            );
        }
        Ok(out)
    }

    pub(crate) fn embed(&self, text: &str) -> AppResult<Vec<f32>> {
        let encoded = self.tokenizer.encode(text, true).map_err(broken)?;
        let mut ids = encoded.get_ids().to_vec();
        if ids.len() > MAX_TOKENS {
            let end = ids[ids.len() - 1];
            ids.truncate(MAX_TOKENS - 1);
            ids.push(end);
        }
        let rows = self.rows(&ids)?;
        let run = || -> candle_core::Result<Vec<f32>> {
            let mut x =
                self.norm
                    .apply(&Tensor::from_vec(rows, (ids.len(), HIDDEN), &Device::Cpu)?)?;
            for layer in &self.layers {
                x = layer.apply(&x)?;
            }
            x.narrow(0, 0, 1)?.flatten_all()?.to_vec1()
        };
        let mut first = run().map_err(broken)?;
        let length = first.iter().map(|v| v * v).sum::<f32>().sqrt();
        if length > 0.0 {
            first.iter_mut().for_each(|v| *v /= length);
        }
        Ok(first)
    }
}
