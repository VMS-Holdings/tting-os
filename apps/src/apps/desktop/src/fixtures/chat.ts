// chat.* · agents.* 고정 자료
import type { AgentsOverview, Session } from '../api-types'
import { MESSAGES, push, simulateReply } from './chat-data'
import { day, findTask, iso, newId, SESSIONS } from './data'
import { FixtureError, type Handlers } from './types'

const session = (id: string): Session => {
  const s = SESSIONS.find((x) => x.id === id)
  if (!s) throw new FixtureError('not_found', `대화 ${id}`)
  return s
}

const CHAT_MODELS = ['claude-opus-5-5', 'claude-sonnet-5-5', 'claude-haiku-5-5', 'agy:gemini-4-neon-high', 'agy:gemini-4-flash']

export const AGENTS: AgentsOverview = {
  providers: [
    {
      id: 'claude',
      installed: true,
      primary: 'work',
      accounts: [
        { name: 'work', email: 'alex@acme.example', usage_cached_at: null },
        { name: 'personal', email: 'alex@example.org', usage_cached_at: iso(180) },
      ],
      usage: [
        { label: '5시간 창', percent: 42, resets_at: iso(-130) },
        { label: '주간', percent: 71, resets_at: iso(-60 * 24 * 3) },
        { label: 'Opus 주간', percent: 93, resets_at: iso(-60 * 24 * 3) },
      ],
    },
    {
      id: 'agy',
      installed: true,
      primary: 'acme',
      accounts: [{ name: 'acme', email: 'alex@acme.example', usage_cached_at: null }],
      usage: [
        { label: 'Gemini 4 Pro', percent: 18, resets_at: iso(-300) },
        { label: 'Gemini 4 Flash', percent: 5, resets_at: iso(-300) },
      ],
    },
    {
      id: 'codex',
      installed: true,
      primary: 'main',
      accounts: [{ name: 'main', email: 'alex@acme.example', usage_cached_at: iso(1440) }],
      usage: [{ label: '주간', percent: 12, resets_at: null }],
    },
    { id: 'grok', installed: false, primary: null, accounts: [], usage: [] },
  ],
  system_models: { conversation: 'claude-opus-5-5', run: 'claude-opus-5-5', judge: 'claude-sonnet-5-5', batch: 'agy:gemini-4-flash' },
  chat_models: CHAT_MODELS,
}

const REPLIES = [
  '확인했어요. 지금 살아 있는 Run 이 같은 주제를 다루고 있어서, **새 Run 대신 그 작업대에 후속 지시**를 보내는 게 좋아요.\n\n- 보낼 지시: "주 단위 롤업은 이번 PR 범위에서 빼고 TODO 로 남겨 줘"',
  '정리하면 이래요.\n\n1. 집계 기준은 KST 자정\n2. 중복 노출은 분 단위로 제거\n3. 결과는 Slack #ads-report 로\n\n더 필요한 게 있으면 말씀해 주세요.',
]
let replyN = 0

export default {
  'chat.rooms': ({ date, task }) => {
    let items = SESSIONS.filter((s) => s.kind !== 'run' && !s.done_at)
    if (task) items = items.filter((s) => s.task_ref === task || `#${s.task_id}` === task)
    if (date) items = items.filter((s) => s.date === date)
    return { items: [...items].sort((a, b) => b.last_at.localeCompare(a.last_at)) }
  },
  'chat.room': ({ session: id }) => session(id),
  'chat.create': ({ task, model, title }) => {
    const id = newId('S')
    const tid = task ? task.replace(/^#/, '') : null
    const s: Session = {
      id,
      kind: tid ? 'app' : 'free',
      task_id: tid,
      task_ref: tid ? `#${tid}` : null,
      date: day(0),
      title: title ?? (tid ? (findTask(tid)?.title ?? null) : null),
      model: model ?? 'claude-opus-5-5',
      engine: model?.startsWith('agy:') ? 'agy' : 'claude',
      started_at: new Date().toISOString(),
      last_at: new Date().toISOString(),
      turns: 0,
      cost_usd: 0,
      done_at: null,
    }
    SESSIONS.unshift(s)
    MESSAGES[id] = []
    return s
  },
  'chat.messages': ({ session: id, before_seq, limit = 200 }) => {
    let items = MESSAGES[id] ?? []
    if (before_seq) items = items.filter((m) => m.seq < before_seq)
    return { items: items.slice(-limit) }
  },
  'chat.send': ({ session: id, text }) => {
    session(id)
    push(id, 'user', text)
    simulateReply(id, REPLIES[replyN++ % REPLIES.length]!)
    return { ok: true }
  },
  'chat.stop': () => ({ ok: true }),
  'chat.approve': ({ session: id, request_id, allow }) => {
    const m = MESSAGES[id]?.find((x) => x.meta.request_id === request_id)
    if (!m) throw new FixtureError('not_found', `승인 요청 ${request_id}`)
    m.meta.answered = allow ? 'allow' : 'deny'
    if (allow) simulateReply(id, '승인 고마워요. 새 Run 을 띄웠어요 — 오른쪽 Run 목록에서 진행을 볼 수 있어요.')
    return { ok: true }
  },
  'chat.set_model': ({ session: id, model }) => {
    const s = session(id)
    const eng = model.startsWith('agy:') ? 'agy' : 'claude'
    if (s.turns > 0 && eng !== s.engine) throw new FixtureError('conflict', '대화가 시작된 방은 같은 엔진 모델로만 바꿀 수 있어요')
    s.model = model
    s.engine = eng
    return { ok: true }
  },
  'chat.set_done': ({ session: id, done }) => {
    session(id).done_at = done ? new Date().toISOString() : null
    return { ok: true }
  },
  'chat.delete': ({ session: id }) => {
    const i = SESSIONS.findIndex((s) => s.id === id)
    if (i >= 0) SESSIONS.splice(i, 1)
    return { ok: true }
  },
  'chat.trace': ({ tool_id }) => {
    const m = Object.values(MESSAGES)
      .flat()
      .find((x) => x.meta.tool_id === tool_id)
    const name = String(m?.meta.name ?? '')
    if (name === 'Edit' || name === 'Write')
      return {
        kind: 'changes',
        file: String(m?.meta.summary ?? '').split(' ')[0],
        diff: [
          '@@ -12,7 +12,18 @@',
          ' WITH base AS (',
          '-  SELECT advertiser_id, day, count',
          '+  SELECT DISTINCT ON (advertiser_id, user_key, creative_id, date_trunc(\'minute\', at))',
          '+    advertiser_id, day, count',
          '   FROM impressions',
          '-  WHERE day = $1',
          '+  WHERE day = $1 -- KST 자정 기준',
          ' )',
        ].join('\n'),
      }
    if (name === 'Bash')
      return {
        kind: 'command',
        command: String(m?.meta.summary ?? 'cargo test'),
        output: 'running 12 tests\n............\ntest result: ok. 12 passed; 0 failed; 0 ignored\n',
        exit_code: 0,
      }
    return { kind: 'mcp', server: 'tting-os', tool: name || 'get_item', input: { ref: '#T1001' }, output: '{"title":"광고 정산 리포트 자동화","live_runs":2}' }
  },
  'chat.processes': () => ({
    items: [
      { pid: 48211, session: 'S3101', kind: 'run', started_at: iso(118) },
      { pid: 48390, session: 'S3001', kind: 'app', started_at: iso(20) },
    ],
  }),
  'agents.overview': () => AGENTS,
  'agents.set_system_model': ({ role, model }) => {
    AGENTS.system_models[role] = model
    return { ok: true }
  },
  'agents.switch': ({ provider, account }) => {
    const p = AGENTS.providers.find((x) => x.id === provider)
    if (!p || !p.accounts.some((a) => a.name === account)) throw new FixtureError('not_found', `${provider}/${account}`)
    p.primary = account
    return { ok: true }
  },
} satisfies Handlers
