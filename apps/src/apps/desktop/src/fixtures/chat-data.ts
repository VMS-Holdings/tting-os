// 대화 · Run 트랜스크립트 씨앗 (chat · runs 묶음 공용)
import { emitLocal } from '../api'
import type { ChatEvent, Message, Meta } from '../api-types'
import { iso, SESSIONS } from './data'

export const MESSAGES: Record<string, Message[]> = {}

export function push(session: string, role: string, text: string | null, meta: Meta = {}, minAgo?: number): Message {
  const list = (MESSAGES[session] ??= [])
  const m: Message = {
    session_id: session,
    seq: list.length + 1,
    role,
    text,
    meta,
    at: minAgo === undefined ? new Date().toISOString() : iso(minAgo),
  }
  list.push(m)
  const s = SESSIONS.find((x) => x.id === session)
  if (s) {
    s.last_at = m.at
    if (role === 'user') s.turns += 1
  }
  return m
}

const tool = (session: string, id: string, name: string, summary: string, minAgo: number, extra: Meta = {}) =>
  push(session, 'tool', null, { tool_id: id, name, summary, parent: null, is_error: false, done: true, ...extra }, minAgo)

// 할 일 대화 (Task Chat = 조종석)

push('S3001', 'user', '정산 리포트 자동화 어디까지 됐어?', {}, 140)
push(
  'S3001',
  'assistant',
  '지금 **Run A** 가 일 단위 집계 쿼리를 고치는 중이고, **Run B** 는 Slack 메시지 형식 초안을 끝냈어요.\n\n- Run A: 중복 노출 제거 CTE 추가 단계\n- Run B: 결과 대기 (질문 1건)\n\n질문은 Run B 작업대에서 답해 주시면 돼요.',
  {},
  139,
)
push('S3001', 'user', '주 단위 롤업도 같이 해 줄 수 있어? 이건 따로 맡겨 줘.', {}, 20)
tool('S3001', 'tc1', 'get_item', '#T1001 · 살아 있는 Run 2개', 19)
tool('S3001', 'tc2', 'list_runs', 'task=#T1001 → R4001 working, R4002 done', 19)
tool('S3001', 'tc3', 'Agent', '지난 정산 PR 훑기 (백그라운드)', 19, { background: true })
push('S3001', 'tool', null, { tool_id: 'tc3a', name: 'Grep', summary: '"rollup" in acme/ads-billing — 2건', parent: 'tc3', is_error: false, done: true }, 18)
push(
  'S3001',
  'assistant',
  '주 단위 롤업은 지금 Run 들과 주제가 달라서 **새 Run 으로 맡길게요.** 아래 명세로 띄우려면 승인해 주세요.\n\n> 목표: `daily_settlement` 를 주 단위(월~일, KST)로 롤업하는 뷰 추가\n> 끝난 모습: 마이그레이션 + 테스트 + PR 1개',
  {},
  18,
)
push(
  'S3001',
  'approval',
  null,
  {
    request_id: 'ap-1',
    tool: 'run_request',
    input: { task: '#T1001', role: 'developer', note: '주 단위 정산 롤업 뷰 추가 — 월~일 KST, 마이그레이션 + 테스트 + PR' },
    description: '새 Run 을 띄워 주 단위 롤업을 맡깁니다.',
    answered: null,
  },
  18,
)

push('S3002', 'user', '전환율 카드 시안은 어떤 방향으로 가고 있어?', {}, 90)
push('S3002', 'assistant', '시안 Run 이 카드 2종(큰 숫자형 · 스파크라인형)을 만들었어요. 작업대에서 **Open preview** 로 보고 코멘트를 남겨 주세요.', {}, 88)

push('S3004', 'user', '픽셀이 왜 두 번 발화되는지 찾아줘', {}, 60)
push('S3004', 'assistant', 'Run 을 띄웠는데 worktree 충돌로 멈췄어요. `Restart session` 으로 새 브랜치에서 다시 시작할 수 있어요.', {}, 49)

// 자유 대화

push('S3003', 'user', 'impressions 테이블에서 광고주별 일 노출 합계 SQL 알려줘', {}, 200)
push(
  'S3003',
  'assistant',
  '이렇게 하면 돼요.\n\n```sql\nSELECT advertiser_id, day, SUM(count) AS impressions\nFROM impressions\nWHERE day >= current_date - 7\nGROUP BY 1, 2\nORDER BY 2 DESC, 3 DESC;\n```\n\n`day` 에 인덱스가 있어서 7일 범위는 빠르게 돌아요.',
  {},
  199,
)
push('S3003', 'user', '중복 노출은 어떻게 빼?', {}, 182)
push('S3003', 'assistant', '`(advertiser_id, user_key, creative_id, minute)` 묶음으로 `DISTINCT ON` 한 뒤 합산하세요. 전환 추적 픽셀 쪽 중복과는 별개예요.', {}, 180)

push('S3005', 'user', 'pnpm test 가 왜 느린지 봐 줘', {}, 330)
tool('S3005', 'tm1', 'Bash', 'pnpm vitest --reporter=verbose (38s)', 328)
push('S3005', 'assistant', 'jsdom 환경을 파일마다 새로 만들고 있어요. `environmentMatchGlobs` 로 순수 함수 테스트는 node 로 돌리면 절반으로 줄어요.', {}, 320)
push('S3005', 'system', null, { loop_break: true, is_error: true }, 305)

push('S3006', 'user', 'Neo4j 색인 다시 만들 때 얼마나 걸려?', {}, 60 * 26 + 5)
push('S3006', 'assistant', '노드 1,284 · 관계 3,902 기준으로 **약 40초** 걸려요. 임베딩을 다시 만들면 3분 정도예요.', {}, 60 * 26)

// Run 트랜스크립트 (실행 로그 · 서브에이전트 트리)

push('S3101', 'user', '일 단위 광고 정산 집계 쿼리를 작성하고 배치 잡으로 등록한다. 끝난 모습: PR 1개 + 실행 결과 캡처.', {}, 118)
push('S3101', 'assistant', '계획: 기존 쿼리 확인 → 중복 노출 제거 CTE → 배치 등록 → 테스트. 바로 시작할게요.', {}, 117)
tool('S3101', 'r1', 'Read', 'sql/daily_settlement.sql', 116)
tool('S3101', 'r2', 'Grep', '"impressions" in jobs/ — 6건', 115)
tool('S3101', 'r3', 'Agent', '중복 노출 규칙 조사 (서브에이전트)', 114)
push('S3101', 'tool', null, { tool_id: 'r3a', name: 'Read', summary: 'docs/dedupe-policy.md', parent: 'r3', is_error: false, done: true }, 113)
push('S3101', 'tool', null, { tool_id: 'r3b', name: 'Bash', summary: 'psql -c "select count(*) …" (읽기 전용)', parent: 'r3', is_error: false, done: true }, 112)
push('S3101', 'tool', null, { tool_id: 'r3c', name: 'Agent', summary: '로그 표본 비교 (중첩 서브에이전트)', parent: 'r3', is_error: false, done: true }, 111)
push('S3101', 'tool', null, { tool_id: 'r3c1', name: 'Grep', summary: 'user_key 중복 패턴 — 3,204건', parent: 'r3c', is_error: false, done: true }, 110)
push('S3101', 'assistant', '중복 기준은 `(advertiser, user_key, creative, minute)` 로 확인했어요. CTE 를 추가합니다.', {}, 100)
tool('S3101', 'r4', 'Edit', 'sql/daily_settlement.sql (+18 −4)', 60)
tool('S3101', 'r5', 'Bash', 'cargo test -p settlement — 12 passed', 30)
tool('S3101', 'r6', 'Edit', 'jobs/schedule.yml (+6)', 4, { done: false })

push('S3102', 'user', '집계 결과를 Slack #ads-report 에 매일 09:00 KST 로 보내는 메시지 형식을 만든다.', {}, 60)
tool('S3102', 'b1', 'Read', 'templates/slack/*.json', 55)
push('S3102', 'assistant', 'Block Kit 형식 초안을 만들었어요. 광고주가 많으면 길이 제한에 걸릴 수 있어 질문을 남겼어요.', {}, 26)

push('S3103', 'user', '캠페인 대시보드 전환율 카드 시안을 HTML 로 만든다. 각 섹션에 data-anchor.', {}, 120)
tool('S3103', 'd1', 'Write', 'preview.html (카드 2종)', 80)
push('S3103', 'assistant', '시안을 올렸어요. 코멘트 주시면 반영할게요.', {}, 70)

// 흘려보내기 (고정 자료에서 대답 흉내)

const later = (ms: number, f: () => void) => setTimeout(f, ms)

function chat(e: ChatEvent) {
  emitLocal({ kind: 'chat', data: e })
}

/** 사용자 말에 대한 가짜 대답: 글 조각 → 도구 → Agent 하위 단계 → 끝 */
export function simulateReply(session: string, reply: string): void {
  const sid = session
  const tid = `t${Date.now().toString(36)}`
  const aid = `${tid}a`
  let at = 300
  later(at, () => {
    push(sid, 'tool', null, { tool_id: tid, name: 'Read', summary: '관련 파일 확인', parent: null, is_error: false, done: false })
    chat({ type: 'tool', sessionId: sid, id: tid, name: 'Read', input: {}, parent: null })
  })
  later((at += 500), () => {
    const m = MESSAGES[sid]?.find((x) => x.meta.tool_id === tid)
    if (m) m.meta.done = true
    chat({ type: 'tool_result', sessionId: sid, id: tid, isError: false, parent: null })
    push(sid, 'tool', null, { tool_id: aid, name: 'Agent', summary: '근거 찾기 (서브에이전트)', parent: null, is_error: false, done: false })
    chat({ type: 'tool', sessionId: sid, id: aid, name: 'Agent', input: {}, parent: null })
  })
  later((at += 500), () => {
    push(sid, 'tool', null, { tool_id: `${aid}1`, name: 'Grep', summary: '"settlement" — 4건', parent: aid, is_error: false, done: true })
    chat({ type: 'tool', sessionId: sid, id: `${aid}1`, name: 'Grep', input: {}, parent: aid })
    chat({ type: 'tool_result', sessionId: sid, id: `${aid}1`, isError: false, parent: aid })
  })
  later((at += 400), () => {
    const m = MESSAGES[sid]?.find((x) => x.meta.tool_id === aid)
    if (m) m.meta.done = true
    chat({ type: 'tool_result', sessionId: sid, id: aid, isError: false, parent: null })
  })
  const chunks = reply.match(/.{1,14}/gsu) ?? [reply]
  for (const c of chunks) later((at += 70), () => chat({ type: 'text', sessionId: sid, text: c }))
  later((at += 200), () => {
    push(sid, 'assistant', reply)
    chat({ type: 'done', sessionId: sid, text: reply, costUsd: 0.04, isError: false, subtype: 'success', continues: false })
    emitLocal({ kind: 'changed', data: { scope: 'chats' } })
  })
}
