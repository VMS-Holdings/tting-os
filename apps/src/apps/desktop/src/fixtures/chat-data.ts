// 대화 · Run 트랜스크립트 씨앗 (chat · runs 묶음 공용)
import { emitLocal } from '../api'
import type { Approval, ChatEvent, Message, Meta } from '../api-types'
import { EMPTY, iso, LINKED, SESSIONS, SIDE, WAITS } from './data'
import { changed } from './changed'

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

/** 서버가 저장하는 모양: 글은 `<이름>: <요약>`, 나머지는 `meta.tool` */
const tool = (session: string, id: string, name: string, summary: string, minAgo?: number, extra: Meta = {}) =>
  push(session, 'tool', `${name}: ${summary}`, { tool: { id, name, input: {}, parent: null, isError: false, done: true, ...extra } }, minAgo)

export const toolMeta = (m: Message) => (m.meta.tool ?? {}) as Meta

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
tool('S3001', 'tc3', 'Agent', 'Skim past billing PRs (background)', 19, { background: false })
tool('S3001', 'tc3a', 'Grep', '"rollup" in acme/ads-billing — 2 matches', 18, { parent: 'tc3' })
push(
  'S3001',
  'assistant',
  'The weekly rollup is a different topic from the current Runs, so **I\'ll hand it to a new Run.** Approve to start it with the spec below.\n\n> Goal: add a view that rolls `daily_settlement` up by week (Mon–Sun)\n> Done when: migration + tests + 1 PR',
  {},
  18,
)
export const APPROVALS = new Map<string, Approval[]>([
  [
    'S3001',
    [
      {
        request_id: 'ap-1',
        tool: 'run_request',
        input: { task: '#T1001', role: 'developer', note: 'Add weekly billing rollup view — Mon–Sun, migration + tests + PR' },
        description: 'Start a new Run to handle the weekly rollup.',
      },
    ],
  ],
])
if (EMPTY) APPROVALS.clear()
if (WAITS) {
  push('S3301', 'user', 'Which scopes can go?', {}, 7)
  push('S3301', 'assistant', 'Only `chat:write` is used. I can ask the channel owner before removing the rest.', {}, 6)
  APPROVALS.set('S3301', [{ request_id: 'ap-31', tool: 'queue_output', input: { kind: 'slack_dm', to: '#ads-alerts', text: 'Removing users:read from the alert bot' }, description: 'Tell #ads-alerts about the scope change.' }])
  APPROVALS.set('S3306', [{ request_id: 'ap-36', tool: 'queue_output', input: { kind: 'slack_dm', to: '#ads-report', text: 'The index is in' }, description: 'Tell #ads-report the index is in.' }])
}

push('S3002', 'user', 'Which direction is the conversion rate card mockup going?', {}, 90)
push('S3002', 'assistant', 'The mockup Run made two card variants (big number · sparkline). Open **Results** in the Run to take a look and leave comments.', {}, 88)
tool('S3002', 'w1', 'Write', '/Users/alex/.tting/workspace/acme/cvr-card-notes.md', 87)
push('S3002', 'assistant', 'I wrote the decision notes to a document. Leave comments on it and I will apply them.', {}, 86)

push('S3008', 'user', 'Is keeping impression logs for 180 days worth the cost?', {}, 10)
push(
  'S3008',
  'assistant',
  'Yes, if billing disputes go back more than a quarter. Storage grows from about **1.2 TB to 2.4 TB**, roughly $28 more a month on S3 Standard-IA.\n\n- Disputes older than 90 days last year: 7\n- Queries stay fast if the extra 90 days move to a cold prefix',
  {},
  8,
)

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
push(
  'S3003',
  'assistant',
  'Saved the filled form to `/Users/alex/.tting/workspace/out/자금조달계획서_조용진.pdf`.\n\nThe query is at /Users/alex/.tting/workspace/out/billing.sql:12에 있어요. Rates are in [the Q1 sheet](<file:///Users/alex/My%20Files/rates%20Q1.xlsx>) and the spec is on [the docs site](https://example.com/spec.pdf).',
  {},
  179,
)
push(
  'S3003',
  'assistant',
  'The dedupe step is `acme/src/dedupe.ts:42`, its test is ./acme/test/dedupe.test.ts:7에 있어요, and ../notes/rules.md explains why. The window is in [the config](acme/config.yml#L7). Use day and/or hour. The old acme/src/dedupe-old.ts is gone. Not files: example.com/a.html, feat/v1.2, `@acme/ui.css`.',
  {},
  178,
)

push('S3005', 'user', 'Can you look into why pnpm test is slow?', {}, 330)
tool('S3005', 'tm1', 'Bash', 'pnpm vitest --reporter=verbose (38s)', 328)
push('S3005', 'assistant', 'It spins up a fresh jsdom environment for every file. Run the pure-function tests under node with `environmentMatchGlobs` and the time drops by half.', {}, 320)
push('S3005', 'system', null, { loop_break: true, is_error: true }, 305)

push('S3006', 'user', 'How long does a Neo4j index rebuild take?', {}, 60 * 26 + 5)
push('S3006', 'assistant', 'About **40 seconds** for 1,284 nodes and 3,902 relationships. Around 3 minutes if you regenerate embeddings too.', {}, 60 * 26)
if (LINKED) {
  push('S3007', 'user', 'Fill in the loan plan form and save it as a PDF.', {}, 26)
  push('S3007', 'assistant', 'The PDF is saved under out/loan-plan.pdf.', {}, 25)
  push('S3007', 'user', 'Also add a task: tighten the Slack bot permissions.', {}, 22)
  push('S3007', 'assistant', 'Added #T1003 and handed it to a run.', {}, 20)
}

// Run 트랜스크립트 (실행 로그 · 서브에이전트 트리)

push('S3101', 'user', 'Write the daily ad billing aggregation query and register it as a batch job. Done when: 1 PR + a capture of the run output.', {}, 118)
push('S3101', 'assistant', 'Plan: review existing query → impression dedupe CTE → register batch job → test. Starting now.', {}, 117)
tool('S3101', 'r1', 'Read', 'sql/daily_settlement.sql', 116)
tool('S3101', 'r2', 'Grep', '"impressions" in jobs/ — 6 matches', 115)
tool('S3101', 'r3', 'Agent', 'Investigate dedupe rules (subagent)', 114)
tool('S3101', 'r3a', 'Read', 'docs/dedupe-policy.md', 113, { parent: 'r3' })
tool('S3101', 'r3b', 'Bash', 'psql -c "select count(*) …" (read-only)', 112, { parent: 'r3' })
tool('S3101', 'r3c', 'Agent', 'Compare log samples (nested subagent)', 111, { parent: 'r3' })
tool('S3101', 'r3c1', 'Grep', 'user_key duplicate pattern — 3,204 matches', 110, { parent: 'r3c' })
push('S3101', 'assistant', 'Confirmed the dedupe key is `(advertiser, user_key, creative, minute)`. Adding the CTE.', {}, 100)
tool('S3101', 'r4', 'Edit', 'sql/daily_settlement.sql (+18 −4)', 60)
tool('S3101', 'r5', 'Bash', 'cargo test -p settlement — 12 passed', 30)
tool('S3101', 'r6', 'Edit', 'jobs/schedule.yml (+6)', 4, { done: false })

push('S3102', 'user', 'Design the message format for posting the aggregation results to Slack #ads-report daily at 09:00.', {}, 60)
tool('S3102', 'b1', 'Read', 'templates/slack/*.json', 55)
tool('S3102', 'b2', 'run_draft', 'Billing report Slack message', 27)
tool('S3102', 'b3', 'run_done', 'Drafted the Slack Block Kit message', 27)
push('S3102', 'assistant', 'Drafted the Block Kit layout. With many advertisers it may hit the length limit, so I left a question.', {}, 26)

push('S3103', 'user', 'Build the campaign dashboard conversion rate card mockup in HTML. Add a data-anchor to each section.', {}, 120)
tool('S3103', 'd1', 'Write', 'preview.html (2 card variants)', 80)
tool('S3103', 'd2', 'run_done', 'Made two versions of the conversion rate card', 71)
push('S3103', 'assistant', 'Mockup is up. Leave comments and I\'ll apply them.', {}, 70)

// 흘려보내기 (고정 자료에서 대답 흉내)

function finish(session: string, id: string) {
  const m = MESSAGES[session]?.find((x) => toolMeta(x).id === id)
  if (m) toolMeta(m).done = true
}

const later = (ms: number, f: () => void) => setTimeout(f, ms)

function chat(e: ChatEvent) {
  emitLocal({ kind: 'chat', data: e })
}

/** 지금 답하고 있는 대화 (heading 「진행 중인 작업」에 뜬다) */
export const ANSWERING = new Set<string>(SIDE ? ['S3003'] : [])

/** 답이 끝난 뒤 아직 방을 열지 않은 대화 (서버의 `answered_at` > `seen_at`). `chat.seen` 이 지운다 */
export const UNSEEN = new Set<string>(EMPTY ? [] : SIDE ? ['S3008', 'S3006'] : ['S3008'])

/** 사용자 말에 대한 가짜 대답: 글 조각 → 도구 → Agent 하위 단계 → 끝 */
export function simulateReply(session: string, reply: string): void {
  const sid = session
  ANSWERING.add(sid)
  chat({ type: 'turn', sessionId: sid })
  const tid = `t${Date.now().toString(36)}`
  const aid = `${tid}a`
  let at = 300
  later(at, () => {
    tool(sid, tid, 'Read', 'Check related files', undefined, { done: false })
    chat({ type: 'tool', sessionId: sid, id: tid, name: 'Read', input: {}, parent: null })
  })
  later((at += 500), () => {
    finish(sid, tid)
    chat({ type: 'tool_result', sessionId: sid, id: tid, isError: false, parent: null })
    tool(sid, aid, 'Agent', 'Find supporting evidence (subagent)', undefined, { done: false })
    chat({ type: 'tool', sessionId: sid, id: aid, name: 'Agent', input: {}, parent: null })
  })
  later((at += 500), () => {
    tool(sid, `${aid}1`, 'Grep', '"settlement" — 4 matches', undefined, { parent: aid })
    chat({ type: 'tool', sessionId: sid, id: `${aid}1`, name: 'Grep', input: {}, parent: aid })
    chat({ type: 'tool_result', sessionId: sid, id: `${aid}1`, isError: false, parent: aid })
  })
  later((at += 400), () => {
    finish(sid, aid)
    chat({ type: 'tool_result', sessionId: sid, id: aid, isError: false, parent: null })
  })
  const chunks = reply.match(/.{1,14}/gsu) ?? [reply]
  for (const c of chunks) later((at += 70), () => chat({ type: 'text', sessionId: sid, text: c }))
  later((at += 200), () => {
    push(sid, 'assistant', reply)
    ANSWERING.delete(sid)
    UNSEEN.add(sid)
    chat({ type: 'done', sessionId: sid, text: reply, costUsd: 0.04, isError: false, subtype: 'success', continues: false })
    changed('chat')
  })
}

/** 글로 적은 상대 경로 → 있는 파일 (`chat.find_files`) */
const ACME = '/Users/alex/.tting/workspace/acme'
export const WRITTEN: Record<string, Record<string, string>> = {
  S3003: {
    'acme/src/dedupe.ts': `${ACME}/src/dedupe.ts`,
    './acme/test/dedupe.test.ts': `${ACME}/test/dedupe.test.ts`,
    '../notes/rules.md': '/Users/alex/.tting/notes/rules.md',
    'acme/config.yml': `${ACME}/config.yml`,
    'acme/report.html': `${ACME}/report.html`,
  },
  S3103: { 'src/rate-card.tsx': `${ACME}/web/git/runs/r4003/src/rate-card.tsx` },
}

/** 시험이 대화를 이어 쓴다 (`tting-task-manager-fixture:work`): 도구 단계 · 답을 n 줄 더하거나, 쓰는 중인 글을 보낸다 */
export interface Work {
  session: string
  steps?: number
  answers?: number
  text?: string
  /** 도구를 쓰기 전에 끝난 글: 서버처럼 도구 단계보다 먼저 기록에 남긴다 */
  say?: string
}

if (typeof window !== 'undefined')
  window.addEventListener('tting-task-manager-fixture:work', (e) => {
    const { session, steps = 0, answers = 0, text, say } = (e as CustomEvent<Work>).detail
    if (say) push(session, 'assistant', say)
    const every = answers ? Math.max(1, Math.floor((steps + answers) / answers)) : 0
    for (let i = 1; i <= steps + answers; i++) {
      const n = (MESSAGES[session]?.length ?? 0) + 1
      if (every && i % every === 0) push(session, 'assistant', `Note ${n}\n\nChecked the totals once more.`)
      else tool(session, `w${n}`, 'Bash', `step ${n}`)
    }
    if (text) chat({ type: 'text', sessionId: session, text })
    else chat({ type: 'tool', sessionId: session, id: `w${MESSAGES[session]?.length ?? 0}`, name: 'Bash', input: {}, parent: null })
  })
