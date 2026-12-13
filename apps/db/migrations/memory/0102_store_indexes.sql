-- store: 조회 색인 (스레드 · 채널 · 활동 주체 · 링크 dst kind).
CREATE INDEX IF NOT EXISTS items_thread_key ON items ((meta->>'thread_key')) WHERE meta ? 'thread_key';
CREATE INDEX IF NOT EXISTS items_channel ON items ((meta->>'channel_id'), created_at DESC) WHERE kind = 'message';
CREATE INDEX IF NOT EXISTS items_observed ON items (observed_at DESC);
CREATE INDEX IF NOT EXISTS items_url ON items (url) WHERE url IS NOT NULL;
CREATE INDEX IF NOT EXISTS activities_actor ON activities (actor_id, occurred_at DESC);
CREATE INDEX IF NOT EXISTS identities_person ON identities (person_id);
