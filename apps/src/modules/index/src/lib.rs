//! 원본(`app.sqlite` · `memory.sqlite`)에서 다시 만들 수 있는 파생 색인: 전문 검색(Tantivy + Lindera) ·
//! 벡터(usearch) · 그래프(`graph.sqlite` + petgraph), 그리고 outbox 를 읽어 셋을 맞추는 색인기.

mod analyzers;
pub mod embed_cache;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod graph;
mod graph_calc;
mod indexer;
pub mod manifest;
pub mod rrf;
mod set;
pub mod text;
pub mod vectors;

pub use graph::{Dir, Edge, GraphStore, Node, Step};
pub use graph_calc::{Community, GraphView};
pub use indexer::{Embed, Indexer, Item, OutboxRow, OutboxSource};
pub use rrf::{Bucket, Ranks};
pub use set::{IndexSet, Indexes, Status};
pub use text::{Doc, Filters, Hit, TextIndex};
pub use vectors::VectorIndex;

/// 벡터 차원과 형식(f16 · 코사인)은 저장소 결정으로 고정한다.
pub const EMBED_DIM: usize = 1024;
