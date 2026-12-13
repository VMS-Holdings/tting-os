---
name: app-mcp-tools-knowledge
description: 앱 MCP 의 지식·메모리 도구 설명 (remember · review_knowledge · resolve_conflict · check_duplicate_work · get_team_memory · trace_history · memory_health · search_knowledge).
---
# 지식 도구

확정 지식은 vault 의 OKF 파일(`knowledge/` · `user/`)이 정본이고, 후보는 Today 의 Check 칸에서 사람이 확정한다. 할 일을 만들기 전에는 `check_duplicate_work`, 작업을 시작할 때는 `get_team_memory`, "예전에 왜 바꿨지" 같은 질문에는 `trace_history` 를 먼저 부른다.

## remember
한 문장 지식을 후보 기억으로 넣는다 (14일, 확인되면 vault 파일로 확정). 같은 내용이면 출처만 합치고, 같은 `fact_key` 의 다른 값이면 범위(qualifiers)·시점을 따져 자동 대체·공존·충돌로 나눈다. 사람이 확정한 지식은 자동으로 덮어쓰지 않는다.

## remember.args.text
지식 한 문장 (첫 줄이 제목). 비밀·토큰·사람 평가는 넣지 않는다.

## remember.args.kind
종류: decision(결정) · rule(규칙) · policy(정책) · fact(확정 상태, fact_key·value 권장) · promise(약속) · claim · preference · feedback(사람별, user 번들).

## remember.args.subject
대상 사람 handle 또는 주제. preference · feedback 이면 사람 handle.

## remember.args.topic
topic (repo 이름 우선). 비우면 subject.

## remember.args.quote
근거 원문 인용.

## remember.args.source_url
원문 URL.

## remember.args.source_ref
원문 참조 (`memory:<id>` · `output:<id>` 등).

## remember.args.vault
기록할 vault. 비우면 기본 vault.

## remember.args.origin
어디서 왔는지: remember(대화) · run · output · enrich(memory 보강).

## remember.args.fact_key
`<domain>:<subject>.<attribute>` (예: `ai-tting:search.mode`). 기계적 충돌·대체 판정 키.

## remember.args.value
fact_key 의 값.

## remember.args.qualifiers
적용 범위 `{ scope, env, repo, applies_to[] }`. env 가 다르면 충돌이 아니라 공존이다.

## remember.args.phenomenon_at
실제로 일어난(결정된) 시각, ISO 8601+시간대.

## review_knowledge
후보를 확정(confirm)·반려(reject)·고정(pin) 한다. 확정하면 vault 에 OKF 파일을 쓰고 log.md · 목차를 고친 뒤 kg 에 반영한다. pin 은 모든 세션에 상시 주입된다 (최대 20건 / 2,000자).

## review_knowledge.args.id
후보 id (`knowledge.pending` · `remember` 결과의 id).

## review_knowledge.args.verdict
confirm · reject · pin.

## resolve_conflict
사람 판정이 필요한 충돌(Check 칸)을 정리한다.

## resolve_conflict.args.id
충돌 id (`chk_...`).

## resolve_conflict.args.resolution
keep_a(새 것 a 를 살리고 b 를 대체) · keep_b(기존 b 유지, a 반려) · coexist(범위가 달라 둘 다 유지) · dismiss(관련 없음).

## check_duplicate_work
새 할 일이 이미 있는지 본다 (CQ-1). 출처 URL·이슈 키·제목 유사도, 의미 벡터, 같은 repo·topic 을 합쳐 판정한다. verdict: duplicate(이미 진행 중) · follow_up(끝난 일의 후속) · ambiguous(애매, 사용자에게 확인) · subtask · new. 막지 말고 근거와 함께 알려 준다.

## check_duplicate_work.args.title
새 할 일 제목.

## check_duplicate_work.args.description
설명.

## check_duplicate_work.args.repo
repo 이름.

## check_duplicate_work.args.topic
topic.

## check_duplicate_work.args.origin_urls
원문 URL 목록 (Linear · GitHub · Slack).

## get_team_memory
팀이 정한 결정·규칙·사실을 조건(qualifiers)과 함께 가져온다 (CQ-2). confirmed · candidates · disputed 로 나눠 주고, 검증 기한이 지난 것은 `needs_reverify` 로 표시한다. team · external 에서는 개인 vault 가 서버에서 차단된다.

## get_team_memory.args.repo
repo.

## get_team_memory.args.topic
topic.

## get_team_memory.args.env
환경 (alpha · prod …). 다른 env 전용 지식은 뺀다.

## get_team_memory.args.query
찾을 말 (시맨틱 보강).

## get_team_memory.args.audience
결과를 쓸 곳: personal(나만) · team(기본) · external(외부 공유).

## get_team_memory.args.limit
최대 개수 (기본 30, 최대 100).

## trace_history
과거 결정 계보와 작업 이력을 시간순으로 본다 (CQ-3). supersedes · same_work_as · derived_from 등을 5홉까지 따라가고, as_of 시점 이전 것만 남길 수 있다.

## trace_history.args.query
찾을 말 · urn_id · fact_key.

## trace_history.args.node_key
노드 키 (알면 query 대신).

## trace_history.args.as_of
이 시각 기준 스냅샷 (ISO 8601).

## trace_history.args.limit
최대 개수 (기본 30, 최대 100).

## memory_health
메모리 건강검진 (OQuaRE 3축): 정확성(검증 오류·열린 충돌) · 완전성(urn_id·시간축·qualifiers 채움률, 고아 노드, 임베딩 커버리지) · 최신성(stale, hot/warm/cold).

## search_knowledge
지식·할 일·일화·대화 4버킷 하이브리드 검색 (어휘 + 의미 + 그래프 + 최신성). 대화 로그가 확정 지식을 밀어내지 않도록 버킷별 쿼터를 둔다.

## search_knowledge.args.query
찾을 말.

## search_knowledge.args.audience
personal · team(기본) · external. team · external 은 개인 vault 를 뺀다.

## search_knowledge.args.repo
맥락 repo (qualifiers 일치 가중).

## search_knowledge.args.env
맥락 env (qualifiers 일치 가중).

## search_knowledge.args.semantic
의미 검색 사용 (기본 true, 임베더가 없으면 자동으로 꺼진다).

## search_knowledge.args.limit
최대 개수 (기본 20).
