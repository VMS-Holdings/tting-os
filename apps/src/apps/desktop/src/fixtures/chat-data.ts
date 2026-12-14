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

push('S3001', 'user', 'Where are we on the billing report automation?', {}, 140)
push(
  'S3001',
  'assistant',
  '**Run A** is reworking the daily aggregation query right now, and **Run B** has finished a draft of the Slack message format.\n\n- Run A: adding the impression dedupe CTE\n- Run B: waiting on results (1 open question)\n\nYou can answer the question from Run B\'s workspace.',
  {},
  139,
)
push('S3001', 'user', 'Can you also do the weekly rollup? Hand that off separately.', {}, 20)
tool('S3001', 'tc1', 'get_item', '#T1001 · 2 live Runs', 19)
tool('S3001', 'tc2', 'list_runs', 'task=#T1001 → R4001 working, R4002 done', 19)
tool('S3001', 'tc3', 'Agent', 'Skim past billing PRs (background)', 19, { background: true })
push('S3001', 'tool', null, { tool_id: 'tc3a', name: 'Grep', summary: '"rollup" in acme/ads-billing — 2 matches', parent: 'tc3', is_error: false, done: true }, 18)
push(
  'S3001',
  'assistant',
  'The weekly rollup is a different topic from the current Runs, so **I\'ll hand it to a new Run.** Approve to start it with the spec below.\n\n> Goal: add a view that rolls `daily_settlement` up by week (Mon–Sun)\n> Done when: migration + tests + 1 PR',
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
    input: { task: '#T1001', role: 'developer', note: 'Add weekly billing rollup view — Mon–Sun, migration + tests + PR' },
    description: 'Start a new Run to handle the weekly rollup.',
    answered: null,
  },
  18,
)

push('S3002', 'user', 'Which direction is the conversion rate card mockup going?', {}, 90)
push('S3002', 'assistant', 'The mockup Run made two card variants (big number · sparkline). Use **Open preview** in the workspace to take a look and leave comments.', {}, 88)

push('S3004', 'user', 'Figure out why the pixel fires twice', {}, 60)
push('S3004', 'assistant', 'I started a Run, but it stopped on a worktree conflict. Use `Restart session` to start over on a fresh branch.', {}, 49)

// 자유 대화

push('S3003', 'user', 'Give me SQL for daily impression totals per advertiser from the impressions table', {}, 200)
push(
  'S3003',
  'assistant',
  'Here you go.\n\n```sql\nSELECT advertiser_id, day, SUM(count) AS impressions\nFROM impressions\nWHERE day >= current_date - 7\nGROUP BY 1, 2\nORDER BY 2 DESC, 3 DESC;\n```\n\n`day` is indexed, so a 7-day range runs fast.',
  {},
  199,
)
push('S3003', 'user', 'How do I exclude duplicate impressions?', {}, 182)
push('S3003', 'assistant', 'Apply `DISTINCT ON` over `(advertiser_id, user_key, creative_id, minute)`, then sum. This is separate from the conversion pixel duplicates.', {}, 180)

push('S3005', 'user', 'Can you look into why pnpm test is slow?', {}, 330)
tool('S3005', 'tm1', 'Bash', 'pnpm vitest --reporter=verbose (38s)', 328)
push('S3005', 'assistant', 'It spins up a fresh jsdom environment for every file. Run the pure-function tests under node with `environmentMatchGlobs` and the time drops by half.', {}, 320)
push('S3005', 'system', null, { loop_break: true, is_error: true }, 305)

push('S3006', 'user', 'How long does a Neo4j index rebuild take?', {}, 60 * 26 + 5)
push('S3006', 'assistant', 'About **40 seconds** for 1,284 nodes and 3,902 relationships. Around 3 minutes if you regenerate embeddings too.', {}, 60 * 26)

// Run 트랜스크립트 (실행 로그 · 서브에이전트 트리)

push('S3101', 'user', 'Write the daily ad billing aggregation query and register it as a batch job. Done when: 1 PR + a capture of the run output.', {}, 118)
push('S3101', 'assistant', 'Plan: review existing query → impression dedupe CTE → register batch job → test. Starting now.', {}, 117)
tool('S3101', 'r1', 'Read', 'sql/daily_settlement.sql', 116)
tool('S3101', 'r2', 'Grep', '"impressions" in jobs/ — 6 matches', 115)
tool('S3101', 'r3', 'Agent', 'Investigate dedupe rules (subagent)', 114)
push('S3101', 'tool', null, { tool_id: 'r3a', name: 'Read', summary: 'docs/dedupe-policy.md', parent: 'r3', is_error: false, done: true }, 113)
push('S3101', 'tool', null, { tool_id: 'r3b', name: 'Bash', summary: 'psql -c "select count(*) …" (read-only)', parent: 'r3', is_error: false, done: true }, 112)
push('S3101', 'tool', null, { tool_id: 'r3c', name: 'Agent', summary: 'Compare log samples (nested subagent)', parent: 'r3', is_error: false, done: true }, 111)
push('S3101', 'tool', null, { tool_id: 'r3c1', name: 'Grep', summary: 'user_key duplicate pattern — 3,204 matches', parent: 'r3c', is_error: false, done: true }, 110)
push('S3101', 'assistant', 'Confirmed the dedupe key is `(advertiser, user_key, creative, minute)`. Adding the CTE.', {}, 100)
tool('S3101', 'r4', 'Edit', 'sql/daily_settlement.sql (+18 −4)', 60)
tool('S3101', 'r5', 'Bash', 'cargo test -p settlement — 12 passed', 30)
tool('S3101', 'r6', 'Edit', 'jobs/schedule.yml (+6)', 4, { done: false })

push('S3102', 'user', 'Design the message format for posting the aggregation results to Slack #ads-report daily at 09:00.', {}, 60)
tool('S3102', 'b1', 'Read', 'templates/slack/*.json', 55)
push('S3102', 'assistant', 'Drafted the Block Kit layout. With many advertisers it may hit the length limit, so I left a question.', {}, 26)

push('S3103', 'user', 'Build the campaign dashboard conversion rate card mockup in HTML. Add a data-anchor to each section.', {}, 120)
tool('S3103', 'd1', 'Write', 'preview.html (2 card variants)', 80)
push('S3103', 'assistant', 'Mockup is up. Leave comments and I\'ll apply them.', {}, 70)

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
    push(sid, 'tool', null, { tool_id: tid, name: 'Read', summary: 'Check related files', parent: null, is_error: false, done: false })
    chat({ type: 'tool', sessionId: sid, id: tid, name: 'Read', input: {}, parent: null })
  })
  later((at += 500), () => {
    const m = MESSAGES[sid]?.find((x) => x.meta.tool_id === tid)
    if (m) m.meta.done = true
    chat({ type: 'tool_result', sessionId: sid, id: tid, isError: false, parent: null })
    push(sid, 'tool', null, { tool_id: aid, name: 'Agent', summary: 'Find supporting evidence (subagent)', parent: null, is_error: false, done: false })
    chat({ type: 'tool', sessionId: sid, id: aid, name: 'Agent', input: {}, parent: null })
  })
  later((at += 500), () => {
    push(sid, 'tool', null, { tool_id: `${aid}1`, name: 'Grep', summary: '"settlement" — 4 matches', parent: aid, is_error: false, done: true })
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
