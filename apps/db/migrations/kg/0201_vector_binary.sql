-- b08 §6-5: hot 벡터가 많아지면 bit(1024) 해밍 HNSW 로 후보를 먼저 추리고 halfvec 로 재채점한다.
CREATE INDEX IF NOT EXISTS kg_embeddings_hot_bq
  ON kg_embeddings USING hnsw ((binary_quantize(vector)::bit(1024)) bit_hamming_ops)
  WHERE index_tier = 'hot';
