// 고정 자료 모드의 공용 씨앗 자료. 여러 묶음(app · chat · runs · trigger …)이 같은 할 일을 가리키도록 여기 둔다.
import type { Connection, Item, Person, Run, Session, TaskStatus } from '../api-types'
import { NO_TOKENS, TOKEN_SEEDS } from './tokens'

/** 고정 자료의 모양: `?seed=empty` 는 처음 켠 상태(할 일도 연결도 없음), `?seed=many` 는 지운 할 일과 대화 방이 더 있는 상태, `?seed=nomodel` 은 AI CLI 를 설치만 하고 로그인하지 않은 상태, `?seed=nocli` 는 할 일도 연결도 AI CLI 도 없는 상태, `?seed=desktop` 은 거기에 Claude 데스크탑 앱만 깔린 상태, `?seed=views` 는 플러그인이 화면마다 보기를 더한 상태, `?seed=kakaotalk` · `?seed=teams` · `?seed=slack` · `?seed=figma` 는 그 서비스를 연결하고 보낼 글이 기다리는 상태, `?seed=agents` 는 Codex · Grok · Gemini CLI · Cursor 까지 깔린 상태 */
const SEED = typeof location === 'undefined' ? null : new URLSearchParams(location.search).get('seed')
export const DESKTOP_ONLY = SEED === 'desktop'
export const NO_CLI = SEED === 'nocli' || DESKTOP_ONLY
/** 할 일도 연결도 없는데, 연결하다 방금 실패한 것이 남아 있다 (할 일 화면의 안내) */
const GUIDE_FAILED = SEED === 'guidefail'
export const EMPTY = SEED === 'empty' || NO_CLI || GUIDE_FAILED
export const MANY = SEED === 'many'
/** 방금 실패한 로그인이 남아 있는 연결 화면 */
export const LOGIN_FAILED = SEED === 'loginfail' || GUIDE_FAILED
export const NO_MODEL = SEED === 'nomodel'
export const PLUGIN_VIEWS = SEED === 'views'
/** Daily Article 을 옛 버전으로 깔아 둔다. 첫 업데이트는 실패하고, 다시 하면 권한을 묻는다 */
export const PLUGIN_UPDATE = SEED === 'plugin-update'
export const ALL_AGENTS = SEED === 'agents'
export const KAKAOTALK = SEED === 'kakaotalk'
export const TEAMS = SEED === 'teams'
export const SLACK = SEED === 'slack'
export const FIGMA = SEED === 'figma'
/** `?seed=topics`: 주제로 묶은 일반 대화 · 맡긴 일 · 끊긴 답 · 대화가 만든 파일이 있는 상태 (topics.ts) */
export const TOPICS_SEED = SEED === 'topics'
/** `?seed=linked`: 일반 대화에서 할 일이 생겨 그 할 일에 붙은 대화가 있는 상태 */
export const LINKED = SEED === 'linked'
/** `?seed=waiting`: 예정 · 진행 중 · 끝난 할 일이 저마다 승인 · 결과 확인 · 질문을 기다리는 상태 */
export const WAITS = SEED === 'waiting'
/** `?seed=prs`: 끝난 Run 다섯이 PR 을 냈고 상태는 아직 읽지 않았다. 할 일을 열면(`runs.read_prs`) 머지됨 · Draft · 열림 · 닫힘이 붙는다 */
export const PRS = SEED === 'prs'
/** `?seed=side`: 할 일 하나에 Run 이 돌고, 일반 대화 하나는 답하는 중이고 하나는 답이 와 있는 상태 (side navigation 의 수 · 도는 표시) */
export const SIDE = SEED === 'side'
/** `?seed=names`: 할 일의 Run 들에 하는 일을 적은 짧은 이름이 붙은 상태 */
const NAMES = SEED === 'names'
/** `?seed=asks`: 질문이 여럿인 Run · 질문만 남긴 Run · 결과를 낸 뒤 오래 일한 Run 이 있는 상태 (asks.ts) */
export const ASKS = SEED === 'asks'

/** `?seed=plugin-tools`: AI 가 쇼핑몰 플러그인의 도구로 일하다 승인을 기다리는 대화 넷과 Run 하나 (plugin-tools.ts) */
export const PLUGIN_TOOLS = SEED === 'plugin-tools'

export const NOW = Date.now()
export const iso = (minAgo: number) => new Date(NOW - minAgo * 60000).toISOString()
export const day = (offsetDays: number) => {
  const d = new Date(NOW + offsetDays * 86400000)
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}

let seq = 100
export const newId = (prefix = '01JFX') => `${prefix}${(seq++).toString(36).toUpperCase().padStart(5, '0')}`

const ids = (o: Partial<Person['ids']>): Person['ids'] => ({ email: null, github: null, linear: null, slack: null, atlassian: null, notion: null, ...o })

export const PEOPLE: Pick<Person, 'handle' | 'name' | 'me' | 'group' | 'ids'>[] = [
  {
    handle: 'alex',
    name: 'Alex Morgan',
    me: true,
    group: 'Growth',
    ids: ids({ email: 'alex@acme.example', github: 'alexm', linear: 'alex@acme.example', slack: 'U04ALEX01', notion: '1f2e3d4c-5b6a-4789-8a0b-1c2d3e4f5a6b' }),
  },
  { handle: 'sam', name: 'Sam Carter', me: false, group: 'Growth', ids: ids({ email: 'sam@acme.example', slack: 'U04SAM002', atlassian: '712020:3f6c2a1e-9b4d-4e8a-b1c7-0d2e5f6a7b8c' }) },
  { handle: 'seoyeon', name: 'Sarah Brooks', me: false, group: 'Design', ids: ids({ email: 'sarah@acme.example' }) },
  { handle: 'minho', name: 'Mike Jensen', me: false, group: null, ids: ids({}) },
]

function task(
  id: string,
  title: string,
  status: TaskStatus,
  o: Partial<Item> & { person?: string; topic?: string; repo?: string; min?: number } = {},
): Item {
  const { person = 'alex', topic, repo, min = 60, ...rest } = o
  const project = repo?.startsWith('acme/') ? repo : null
  return {
    id,
    ref: `#${id}`,
    kind: 'task',
    title,
    body: null,
    status,
    priority: null,
    priority_level: 'medium',
    workspace: 'acme',
    project,
    due: null,
    tags: [],
    source: 'app',
    url: null,
    meta: { person, ...(person === 'alex' ? {} : { assignee: person }), topic: topic ?? null },
    created_at: iso(min + 600),
    updated_at: iso(min),
    done_at: status === 'done' ? iso(min) : null,
    ...rest,
  }
}

/** 할 일 (가변: 화면 동작이 바꾼다) */
export const TASKS: Item[] = [
  task('T1001', 'Automate ad billing report — clean up daily aggregation query', 'in_progress', {
    priority_level: 'high',
    due: day(1),
    source: 'linear',
    url: 'https://linear.app/acme/issue/ADS-412',
    tags: ['billing', 'ads'],
    topic: 'Ad billing',
    project: 'acme/ads-billing',
    body: 'Run the daily ad billing aggregation as a batch job and post the results to Slack #ads-report.\n\n- Cutoff: midnight UTC\n- Apply the duplicate-impression dedupe rule',
    min: 25,
  }),
  task('T1002', 'Campaign dashboard mockup — conversion rate card layout', 'in_progress', {
    topic: 'Dashboard',
    repo: 'acme/web',
    tags: ['design'],
    min: 80,
  }),
  task('T1003', 'Scope down Slack alert bot permissions (chat:write, users:read)', 'todo', {
    source: 'slack',
    url: 'https://acme.slack.com/archives/C01/p1700000',
    topic: 'Slack integration',
    due: day(0),
    priority_level: 'urgent',
    min: 140,
  }),
  task('T1004', 'Review extending impression log S3 retention from 90 to 180 days', 'todo', { topic: 'Data retention', min: 300 }),
  task('T1005', 'Draft onboarding checklist for new advertisers', 'todo', { person: 'seoyeon', topic: 'Onboarding', min: 420 }),
  task('T1006', 'Conversion pixel fires twice', 'in_review', {
    source: 'github',
    url: 'https://github.com/acme/web/pull/1882',
    repo: 'acme/web',
    topic: 'Conversion tracking',
    priority_level: 'high',
    meta: { person: 'alex', topic: 'Conversion tracking', finish_ask: true },
    min: 35,
  }),
  task('T1007', 'Weekly ad performance summary email template', 'in_review', { person: 'sam', topic: 'Reporting', min: 200 }),
  task('T1008', 'Measure Neo4j index rebuild time', 'backlog', { topic: 'Knowledge graph', min: 2000 }),
  task('T1009', 'Define alert thresholds for bid price outliers', 'backlog', { topic: 'Bidding', person: 'minho', min: 2600 }),
  task('T1010', 'Taxonomy of ad creative rejection reasons', 'backlog', { topic: 'Ad review', min: 3100 }),
  task('T1011', 'Clean up Linear labels (ads-*, infra-*)', 'done', { source: 'linear', min: 90, auto_closed: true }),
  task('T1012', 'Add index for billing query (impressions.day)', 'done', { repo: 'acme/ads-billing', topic: 'Ad billing', min: 400 }),
  task('T1013', 'Verify October ad spend invoices', 'done', { person: 'sam', min: 1500 }),
  task('T1014', 'Share agency API key rotation schedule', 'todo', {
    min: 700,
    meta: { person: 'sam', assignee: 'sam', topic: 'Security', origin: { kind: 'note', key: 'meetings/agency-call', title: 'Agency call' } },
  }),
  task('T1015', 'Reproduce retargeting segment size miscount', 'in_progress', { person: 'minho', topic: 'Segments', repo: 'acme/audience', min: 60 }),
  task('T1016', 'Ad billing report — add weekly rollup', 'backlog', { topic: 'Ad billing', repo: 'acme/ads-billing', min: 5000 }),
  ...(MANY ? [task('T1030', 'Old agency invoice format', 'canceled', { min: 60 * 24 * 2 })] : []),
]

export const WAITING: Item[] = [
  task('T1020', 'Waiting on partner billing data', 'todo', {
    source: 'slack',
    topic: 'Ad billing',
    meta: { person: 'alex', waiting_for: 'Reply from partner contact', topic: 'Ad billing' },
    min: 900,
  }),
  task('T1021', 'Waiting on review for PR 1882 (Mike Jensen)', 'in_review', { source: 'github', meta: { person: 'alex', waiting_for: 'Review from Mike Jensen' }, min: 120 }),
]

export const MEMOS: Item[] = [
  { ...task('M2001', 'Check whether 3 retries is enough when the billing batch fails', 'todo'), kind: 'memo', status: null },
  { ...task('M2002', 'Agenda for agency meeting next Tuesday: rate negotiation, reporting cadence', 'todo', { min: 300 }), kind: 'memo', status: null },
  { ...task('M2003', 'Confirm with finance that the midnight UTC cutoff is correct', 'todo', { min: 40 }), kind: 'memo', status: null, meta: { task_id: 'T1001', person: 'alex' } },
  { ...task('M2004', 'Conversion rate card: big number, small delta', 'todo', { min: 70 }), kind: 'memo', status: null, meta: { task_id: 'T1002', person: 'alex' } },
]

export const findTask = (ref: string): Item | undefined => {
  const id = ref.replace(/^#/, '')
  return [...TASKS, ...WAITING].find((t) => t.id === id)
}

/** 세션에 싣는 그 할 일의 제목 · 상태 */
export const taskOf = (id: string | null): Pick<Session, 'task_title' | 'task_status'> => {
  const i = id ? findTask(id) : undefined
  return { task_title: i?.title ?? null, task_status: i?.status ?? null }
}

/** 할 일 방은 할 일의 workspace, 자유 대화는 기본 workspace */
export const workspaceOf = (taskId: string | null | undefined): string => (taskId && findTask(taskId)?.workspace) || 'acme'

// 대화 · Run 씨앗 (chat · runs 묶음이 쓴다)

export const session = (id: string, kind: string, task_id: string | null, title: string, model: string, turns: number, minAgo: number): Session => ({
  id,
  kind,
  task_id,
  task_ref: task_id ? `#${task_id}` : null,
  ...taskOf(task_id),
  date: day(0),
  title,
  model,
  engine: model.startsWith('agy:') ? 'agy' : 'claude',
  started_at: iso(minAgo + 90),
  last_at: iso(minAgo),
  turns,
  cost_usd: Math.round(turns * 0.137 * 100) / 100,
  done_at: null,
  claude_session_id: `0f3c${id.slice(1)}-7a1e-4c2b-9d55-${id.toLowerCase()}a1b2c3`,
  cwd: kind === 'terminal' ? '/Users/alex/Projects/acme-web' : '/Users/alex/.tting/workspace',
  from_free: false,
  ...NO_TOKENS,
  ...TOKEN_SEEDS[id],
})

export const SESSIONS: Session[] = [
  session('S3001', 'app', 'T1001', 'Where are we on the billing report automation?', 'claude-opus-5-5', 1, 12),
  session('S3002', 'app', 'T1002', 'Which direction is the conversion rate card mockup going?', 'claude-sonnet-5-5', 3, 75),
  session('S3003', 'app', null, 'Billing SQL question', 'agy:gemini-4-neon-high', 2, 180),
  session('S3004', 'app', 'T1006', 'Figure out why the pixel fires twice', 'claude-opus-5-5', 4, 40),
  session('S3005', 'terminal', null, 'acme/web terminal session', 'claude-opus-5-5', 3, 300),
  { ...session('S3006', 'app', null, 'Neo4j index question', 'claude-sonnet-5-5', 2, 60 * 26), date: day(-1) },
  // 답이 왔고 아직 방을 열지 않았다 (chat-data.ts 의 UNSEEN)
  session('S3008', 'app', 'T1004', 'Is keeping impression logs for 180 days worth the cost?', 'claude-sonnet-5-5', 0, 8),
  session('S3101', 'run', 'T1001', 'Run A — aggregation query', 'claude-opus-5-5', 2, 3),
  session('S3102', 'run', 'T1001', 'Run B — Slack report', 'claude-sonnet-5-5', 5, 30),
  session('S3103', 'run', 'T1002', 'Run — dashboard mockup', 'claude-opus-5-5', 7, 70),
  ...(PRS ? ['A', 'B', 'C', 'D', 'E'].map((n, i) => session(`S340${i + 1}`, 'run', 'T1004', `Run ${n} — retention`, 'claude-opus-5-5', 3, 10)) : []),
  ...(SIDE ? [session('S3701', 'run', 'T1006', 'Run — pixel double fire', 'claude-opus-5-5', 3, 4)] : []),
  ...(LINKED ? [{ ...session('S3007', 'app', 'T1003', 'Fill in the loan plan PDF', 'claude-opus-5-5', 3, 20), from_free: true }] : []),
  ...(WAITS
    ? [
        session('S3301', 'app', 'T1003', 'Which scopes can go?', 'claude-opus-5-5', 2, 6),
        session('S3302', 'run', 'T1014', 'Run — rotation notice', 'claude-opus-5-5', 3, 15),
        session('S3303', 'run', 'T1005', 'Run — onboarding checklist', 'claude-opus-5-5', 3, 18),
        session('S3304', 'run', 'T1015', 'Run A — reproduce the miscount', 'claude-opus-5-5', 3, 22),
        session('S3305', 'run', 'T1015', 'Run B — segment size query', 'claude-sonnet-5-5', 3, 26),
        session('S3306', 'app', 'T1012', 'Is the impressions.day index in?', 'claude-sonnet-5-5', 2, 28),
      ]
    : []),
  // seed=many: 대화 탭 묶음(상태 · 날짜 · 주)을 보는 방
  ...(MANY
    ? [
        session('S3201', 'app', 'T1012', 'Is the impressions.day index in?', 'claude-sonnet-5-5', 2, 60 * 30),
        session('S3202', 'app', 'T1003', 'Which scopes does the bot need?', 'claude-sonnet-5-5', 2, 60 * 50),
        session('S3203', 'app', 'T1008', 'How long does the rebuild take?', 'claude-sonnet-5-5', 1, 60 * 24 * 3),
        session('S3204', 'app', 'T1030', 'Old invoice format', 'claude-sonnet-5-5', 1, 60 * 24 * 2),
        session('S3205', 'app', 'T1011', 'Which labels go?', 'claude-sonnet-5-5', 3, 60 * 24 * 10),
        session('S3206', 'app', 'T1015', 'Segment size is off by one day', 'claude-opus-5-5', 5, 60 * 24 * 12),
        session('S3207', 'app', 'T1016', 'Weekly rollup columns', 'claude-sonnet-5-5', 2, 60 * 24 * 30),
        session('S3208', 'app', 'T1013', 'Do the October invoices add up?', 'claude-sonnet-5-5', 2, 60 * 24 * 30),
      ]
    : []),
]

const run = (id: string, task_id: string, session_id: string, state: Run['state'], o: Partial<Run> = {}): Run => ({
  id,
  task_id,
  task_ref: `#${task_id}`,
  task_title: findTask(task_id)?.title ?? null,
  session_id,
  state,
  origin: 'app',
  note: null,
  model: 'claude-opus-5-5',
  role: 'developer',
  kind: 'code',
  plan: null,
  project: null,
  branch: null,
  pr_url: null,
  prs: [],
  draft_title: null,
  draft_body: null,
  preview: null,
  summary: null,
  questions: [],
  pending_result: false,
  merged_from: null,
  last_error: null,
  waiting_for: null,
  started_at: iso(120),
  updated_at: iso(3),
  finished_at: null,
  seen_at: null,
  ...o,
})

const prUrl = (n: number) => `https://github.com/acme/infra/pull/${n}`
function prRun(i: number, note: string, minAgo: number, prs: number[]): Run {
  return run(`R440${i}`, 'T1004', `S340${i}`, 'done', {
    note,
    summary: 'Opened the pull request.',
    pr_url: prUrl(prs[prs.length - 1]!),
    prs: prs.map((n) => ({ url: prUrl(n), state: null })),
    started_at: iso(200 - i),
    updated_at: iso(minAgo),
    finished_at: iso(minAgo),
    seen_at: iso(minAgo),
  })
}
/** GitHub 에 물으면 나오는 상태 (`runs.read_prs`). 53 은 볼 수 없는 저장소라 답이 없다 */
export const PR_STATES: Record<string, NonNullable<Run['prs']>[number]['state']> = {
  [prUrl(49)]: 'merged',
  [prUrl(272)]: 'merged',
  [prUrl(273)]: 'draft',
  [prUrl(51)]: 'open',
  [prUrl(52)]: 'closed',
}

/** 도는 Run 이면 중단으로 (지우기) */
export function stopRun(r: Run): void {
  if (!['queued', 'planning', 'working', 'waiting'].includes(r.state)) return
  Object.assign(r, { state: 'stopped', waiting_for: null, finished_at: iso(0) })
}

export const RUNS: Run[] = [
  run('R4001', 'T1001', 'S3101', 'working', {
    name: NAMES ? 'Daily billing query' : null,
    note: 'Write the daily ad billing aggregation query and register it as a batch job. Done when: 1 PR + a capture of the run output.',
    project: 'acme/ads-billing',
    branch: 'run/daily-settlement',
    plan: '1) Review existing query 2) Add dedupe CTE for impressions 3) Register batch job 4) Test',
    updated_at: iso(2),
  }),
  run('R4002', 'T1001', 'S3102', 'done', {
    name: NAMES ? 'Slack report format' : null,
    note: 'Design the message format for posting the aggregation results to Slack #ads-report daily at 09:00.',
    model: 'claude-sonnet-5-5',
    kind: 'reply',
    pending_result: true,
    summary: 'Drafted the Slack Block Kit message; still need to confirm the channel permission (chat:write).',
    draft_title: 'Billing report Slack message',
    draft_body: '*Yesterday\'s ad billing* — impressions 1,204,331 · clicks 18,220 · spend $4,812',
    questions: [
      {
        question: 'Should the report list only the top 5 advertisers, or all of them?',
        why: 'With more than 40 advertisers the message can hit Slack\'s 4,000-character limit and get truncated.',
        assumed: 'Top 5 in the message, the rest in a thread reply',
      },
    ],
    finished_at: iso(25),
    updated_at: iso(25),
  }),
  run('R4003', 'T1002', 'S3103', 'waiting', {
    role: 'designer',
    kind: 'doc',
    note: 'Build the campaign dashboard conversion rate card mockup in HTML. Add a data-anchor to each section.',
    preview: '/Users/alex/.tting/runs/R4003/preview.html',
    summary: 'Made **two versions** of the conversion rate card.\n\n- `A`: one large number with the change from last week\n- `B`: a small chart beside the number\n\nThe card is in `src/rate-card.tsx:18`. Leave comments and I\'ll apply them.',
    waiting_for: 'answer',
    updated_at: iso(65),
  }),
  run('R4004', 'T1006', 'S3004', 'failed', {
    note: 'Find and fix the cause of the duplicate pixel fire.',
    last_error: 'worktree conflict: branch run/pixel-dedupe already exists',
    project: 'acme/web',
    updated_at: iso(50),
    finished_at: iso(50),
  }),
  // 한 할 일의 끝난 Run 들: 머지된 것이 가장 최근에 바뀌었고, 아직 남은 것(Draft · 열림)은 더 오래됐다
  ...(PRS
    ? [
        prRun(1, 'Move the retention setting to Terraform', 5, [49]),
        prRun(2, 'Switch the lifecycle rule to 180 days', 30, [272, 273]),
        prRun(3, 'Add the cost alarm', 60, [51]),
        prRun(4, 'Try compressing old logs instead', 10, [52]),
        prRun(5, 'Document the retention policy', 8, [53]),
      ]
    : []),
  ...(SIDE ? [run('R4701', 'T1006', 'S3701', 'working', { note: 'Reproduce the double pixel fire and find which tag sends the second hit.', updated_at: iso(4) })] : []),
  ...(WAITS
    ? [
        run('R4301', 'T1014', 'S3302', 'waiting', { kind: 'reply', waiting_for: 'draft', draft_title: 'Rotation notice', draft_body: 'Keys rotate on the first Monday of each month.', updated_at: iso(15) }),
        run('R4302', 'T1005', 'S3303', 'waiting', { waiting_for: 'answer', questions: [{ question: 'Is the checklist for self-serve advertisers too?', why: 'The two groups need different steps.', assumed: 'Managed accounts only' }], updated_at: iso(18) }),
        // 한 할 일에 질문을 기다리는 Run 과 결과 확인을 기다리는 Run 이 함께 있다
        run('R4303', 'T1015', 'S3304', 'waiting', { waiting_for: 'answer', questions: [{ question: 'Which day should I compare?', why: 'The count differs by time zone.', assumed: 'UTC' }], updated_at: iso(22) }),
        run('R4304', 'T1015', 'S3305', 'done', { pending_result: true, summary: 'The query counts the last day twice.', updated_at: iso(26), finished_at: iso(26) }),
      ]
    : []),
]

if (EMPTY) for (const list of [TASKS, WAITING, MEMOS, SESSIONS, RUNS] as unknown[][]) list.length = 0

/** People 의 연결 날짜 축 (지난 2주 · 앞으로 2주) */
export const CONNECTIONS: Connection[] = [
  { date: day(-12), kind: 'contact', item_kind: 'message', title: 'Q1 budget thread', url: null, handles: ['alex', 'sam'] },
  { date: day(-9), kind: 'contact', item_kind: 'issue', title: 'PR 1882 — retargeting fix review', url: null, handles: ['minho', 'seoyeon'] },
  { date: day(-5), kind: 'done', item_kind: 'task', title: 'Agency API key rotation', url: null, ref: '#T1004', handles: ['sam'] },
  { date: day(-3), kind: 'contact', item_kind: 'issue', title: 'Retargeting segment size miscount', url: null, handles: ['minho'] },
  { date: day(-1), kind: 'contact', item_kind: 'doc', title: 'Weekly ad review notes', url: null, handles: ['sam', 'seoyeon'] },
  { date: day(0), kind: 'event', item_kind: 'event', title: 'Growth weekly sync', url: null, handles: ['alex', 'sam'] },
  { date: day(2), kind: 'due', item_kind: 'issue', title: 'Landing page copy for spring campaign', url: null, handles: ['seoyeon'] },
  { date: day(5), kind: 'event', item_kind: 'event', title: 'Q1 planning', url: null, handles: ['alex', 'minho', 'sam', 'seoyeon'] },
  { date: day(9), kind: 'due', item_kind: 'task', title: 'Weekly ad performance summary template', url: null, ref: '#T1002', handles: ['sam'] },
  { date: day(14), kind: 'event', item_kind: 'event', title: '1:1 with Mike', url: null, handles: ['alex', 'minho'] },
]
