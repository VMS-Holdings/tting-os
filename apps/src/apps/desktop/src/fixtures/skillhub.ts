// 고정 자료: 설정의 스킬 (에이전트 여섯 · 디렉토리 여덟 · MCP 서버 일곱 · 보관함 셋 · 내 디렉토리 둘 · 사용 기록 30일 · 설치 상태). 저장 · 넣기 · 빼기 · 지우기 · 평가 · 다시 읽기 · 설치가 자료를 바꾼다.
import type { AgentProvider, HubCheck, HubCheckId, HubDay, HubDir, HubEvent, HubEventFilter, HubLibrarySkill, HubMcp, HubMcpCheck, HubMcpDetail, HubReview, HubScan, HubSetup, HubSetupAgent, HubSkill, HubSkillDetail, HubUsage, HubUsageGrid, InstallState, SkillHubProvider, SkillSource } from '../api-types'
import { getLang, hhmm } from '../i18n'
import { AGENTS } from '../parts/agents'
import { folderName, isKept, libraryKey, mcpTitle } from '../screens/skills/model'
import { ALL_AGENTS, day, EMPTY, iso, MANY, NOW } from './data'
import { SETTINGS } from './system'
import { FixtureError, type Handlers } from './types'
import { changed } from './changed'

const DAY_MIN = 1440
const ago = (days: number) => iso(days * DAY_MIN + 37)
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms))

const CHECK_IDS: HubCheckId[] = ['frontmatter', 'name_matches', 'description_length', 'description_when', 'body_present', 'body_size', 'links_resolve']

const DIRS = {
  claude: '~/.claude/skills',
  design: '~/.claude/plugins/cache/acme-marketplace/design/1.4.0/skills',
  engineering: '~/.claude/plugins/synced/acct-7f3a21/engineering/skills',
  project: '~/Workspace/acme-web/.claude/skills',
  shared: '~/.agents/skills',
  agyBuiltin: '~/.gemini/antigravity-cli/builtin/skills',
  agy: '~/.gemini/config/skills',
  codexBuiltin: '~/.codex/skills/.system',
  grok: '~/.grok/skills',
  gemini: '~/.gemini/skills',
  cursor: '~/.cursor/skills',
} as const

const PROVIDERS: SkillHubProvider[] = [
  { id: 'claude', installed: true, skills_dir: DIRS.claude, usage: 'logs', token_usage: true },
  { id: 'agy', installed: true, skills_dir: DIRS.agy, usage: 'logs', token_usage: false },
  { id: 'codex', installed: ALL_AGENTS, skills_dir: ALL_AGENTS ? DIRS.shared : null, usage: 'logs', token_usage: false },
  { id: 'grok', installed: ALL_AGENTS, skills_dir: ALL_AGENTS ? DIRS.grok : null, usage: 'logs', token_usage: false },
  { id: 'gemini', installed: ALL_AGENTS, skills_dir: ALL_AGENTS ? DIRS.gemini : null, usage: 'logs', token_usage: false },
  { id: 'cursor', installed: ALL_AGENTS, skills_dir: ALL_AGENTS ? DIRS.cursor : null, usage: 'none', token_usage: false },
]
const installed = (a: AgentProvider) => PROVIDERS.some((p) => p.id === a && p.installed)
const counts = (a: AgentProvider) => PROVIDERS.some((p) => p.id === a && p.token_usage)

/** [최근 30일, 누적, 마지막으로 쓴 지 며칠] */
type Calls = [d30: number, total: number, last: number | null]
const NEVER: Calls = [0, 0, null]

function usage(provider: AgentProvider, [d30, total, last]: Calls, tokens = 0): HubUsage {
  const spent = counts(provider) ? tokens : 0
  return { calls: total, calls_30d: d30, lifetime_calls: provider === 'claude' ? total + (total > 20 ? 3 : 0) : null, last_used: last === null ? null : ago(last), tokens: spent, cache_read: spent * 4 }
}

const FAILS = new Map<string, HubCheckId[]>()
const scoreOf = (fails: HubCheckId[]) => Math.round((100 * (CHECK_IDS.length - fails.length)) / CHECK_IDS.length)

interface Seed {
  description: string
  source?: SkillSource
  origin?: string | null
  calls?: Calls
  tokens?: number
  fails?: HubCheckId[]
  enabled?: boolean
  saved?: HubSkill['saved']
  removable?: boolean
  files?: number
  lines?: number
}

function skill(provider: AgentProvider, id: string, dir: string | null, o: Seed): HubSkill {
  const name = id.split(':').pop() ?? id
  const path = dir ? `${dir}/${name}` : null
  const fails = o.fails ?? []
  if (path) FAILS.set(path, fails)
  const lines = o.lines ?? 60 + name.length * 7
  return {
    key: `${provider}:${id}`,
    provider,
    id,
    name,
    description: o.description,
    source: o.source ?? 'user',
    origin: o.origin ?? null,
    path,
    dir,
    enabled: o.enabled ?? true,
    files: path ? (o.files ?? 3) : 0,
    lines: path ? lines : 0,
    load_tokens: path ? { description: Math.round(o.description.length / 4), body: lines * 11 } : { description: 0, body: 0 },
    usage: usage(provider, o.calls ?? NEVER, o.tokens),
    score: path ? scoreOf(fails) : null,
    saved: o.saved ?? null,
    removable: o.removable ?? (o.source ?? 'user') === 'user',
  }
}

const design = { source: 'plugin', origin: 'design' } as const
const engineering = { source: 'synced', origin: 'engineering' } as const
const shared = { origin: '.agents' } as const
const builtin = { source: 'builtin' } as const

const SHARED: [id: string, description: string][] = [
  ['api-contract-check', 'Compare an API change against the published contract and list breaking fields. Use when a pull request touches request or response types.'],
  ['commit-message', 'Write a commit message from the staged diff.'],
]
const SHARED_CALLS: Record<AgentProvider, Calls[]> = { claude: [], agy: [[6, 15, 2], NEVER], codex: [[3, 5, 4], [11, 26, 0]], grok: [NEVER, NEVER], gemini: [NEVER, [2, 2, 1]], cursor: [NEVER, NEVER] }

const CLAUDE_USER: [id: string, seed: Seed][] = [
  ['release-notes', { description: 'Draft release notes from merged pull requests, grouped by area. Use when a release branch is cut or someone asks what changed.', calls: [42, 180, 0], tokens: 1_240_000, saved: 'same', files: 5, lines: 148 }],
  ['pr-review', { description: 'Review a pull request for correctness, naming and missing tests.', calls: [17, 64, 1], tokens: 612_000, saved: 'differs', fails: ['description_when'], files: 4, lines: 212 }],
  ['db-migration', { description: 'Plan a database migration with a rollback step. Use when a schema change is requested.', calls: [0, 9, 47], tokens: 88_000, fails: ['name_matches', 'links_resolve'] }],
  ['spreadsheet-cleanup', { description: 'Clean up sheets.', fails: ['description_length', 'description_when', 'body_size', 'links_resolve'], lines: 812, files: 9 }],
  ['changelog-draft', { description: 'Turn commit messages into a changelog entry.', fails: ['description_when', 'body_present', 'name_matches'], lines: 12, files: 1 }],
]

const SKILLS: HubSkill[] = EMPTY
  ? []
  : [
      ...CLAUDE_USER.map(([id, seed]) => skill('claude', id, DIRS.claude, seed)),
      skill('claude', 'design:research-synthesis', DIRS.design, { ...design, description: 'Synthesize interview notes into themes, insights and next steps. Use when you have transcripts, survey answers or support tickets to distill.', calls: [8, 31, 3], tokens: 240_000, files: 6 }),
      skill('claude', 'design:ux-copy', DIRS.design, { ...design, description: 'Write or review interface text such as labels, empty states and error messages.', calls: [1, 4, 20], tokens: 21_000, fails: ['description_when'] }),
      skill('claude', 'design:design-handoff', DIRS.design, { ...design, description: 'Write developer handoff notes from a design. Use when a design is ready to build.' }),
      skill('claude', 'engineering:code-review', DIRS.engineering, { ...engineering, description: 'Review code changes for security, performance and correctness. Use when a diff or a pull request needs a second look.', calls: [23, 77, 0], tokens: 930_000, files: 4 }),
      skill('claude', 'engineering:incident-response', DIRS.engineering, { ...engineering, description: 'Run an incident: triage, status updates and a timeline.', calls: [0, 2, 95], tokens: 14_000, enabled: false, fails: ['description_when'] }),
      skill('claude', 'engineering:tech-debt', DIRS.engineering, { ...engineering, description: 'List and rank technical debt in a codebase. Use when planning a cleanup sprint.' }),
      skill('claude', 'deploy-checklist', DIRS.project, { source: 'project', origin: 'acme-web', description: 'Walk through the acme-web deploy checklist before a production release. Use when someone asks to ship.', calls: [5, 12, 6], tokens: 54_000, fails: ['body_size', 'links_resolve'], lines: 640 }),
      skill('claude', 'legacy-report', null, { source: 'unknown', description: '', calls: [0, 6, 120], tokens: 33_000 }),
      ...AGENTS.filter((a) => a !== 'claude' && installed(a)).flatMap((a) => SHARED.map(([id, description], i) => skill(a, id, DIRS.shared, { ...shared, description, calls: SHARED_CALLS[a][i], fails: i ? ['description_when', 'description_length'] : [] }))),
      skill('agy', 'code-search', DIRS.agyBuiltin, { ...builtin, description: 'Search the codebase by meaning and by symbol. Use when you need to find where something is implemented.', calls: [31, 120, 0] }),
      skill('agy', 'browser-agent', DIRS.agyBuiltin, { ...builtin, description: 'Drive a browser to check a page or fill a form. Use when a change has to be verified in the running app.', calls: [0, 3, 60] }),
      skill('agy', 'image-gen', DIRS.agyBuiltin, { ...builtin, description: 'Generate or edit an image from a prompt. Use when a mockup or an asset is needed.' }),
      skill('agy', 'release-notes', DIRS.agy, { description: 'Draft release notes from merged pull requests, grouped by area. Use when a release branch is cut or someone asks what changed.', calls: [2, 2, 9], saved: 'same', files: 5, lines: 148 }),
      ...(ALL_AGENTS
        ? [
            ...CLAUDE_USER.map(([id, seed]) => skill('grok', id, DIRS.claude, { ...seed, origin: '.claude', removable: false, calls: id === 'pr-review' ? [4, 4, 8] : NEVER, tokens: 0 })),
            skill('codex', 'skill-creator', DIRS.codexBuiltin, { ...builtin, description: 'Create a new skill from a description. Use when you want to package a repeated task.' }),
            skill('grok', 'web-digest', DIRS.grok, { description: 'Summarize what changed on a set of pages since the last visit. Use when asked for news on a topic.', calls: [0, 7, 33] }),
            skill('gemini', 'sql-explain', DIRS.gemini, { description: 'Explain a slow SQL query and suggest an index. Use when a query plan needs a second look.', calls: [4, 4, 1] }),
            skill('cursor', 'component-scaffold', DIRS.cursor, { description: 'Create a component with its test and story. Use when a new screen part is needed.' }),
          ]
        : []),
      ...(MANY ? Array.from({ length: 330 }, (_, i) => skill('claude', `bulk:task-${String(i + 1).padStart(3, '0')}`, `~/.claude/plugins/cache/acme-marketplace/bulk-${(i % 6) + 1}/2.0.0/skills`, { source: 'plugin', origin: `bulk-${(i % 6) + 1}`, description: `Sample skill ${i + 1} for a long list.`, calls: i % 3 ? [i % 9, 9 + (i % 40), i % 25] : NEVER, tokens: i % 3 ? (i % 9) * 12_000 : 0 })) : []),
    ]

function server(provider: AgentProvider, name: string, o: Partial<HubMcp> & { calls?: Calls; tokens?: number }): HubMcp {
  const { calls = NEVER, tokens, ...rest } = o
  const tools = rest.tools ?? []
  return { key: `${provider}:${name}`, provider, name, display: null, transport: 'stdio', target: null, scope: 'user', origin: null, enabled: true, needs_login: false, status: null, issue: null, can_login: false, checking: false, login: null, result_tokens: tools.reduce((n, t) => n + t.calls * 1150, 0), ...rest, tools: tools.slice(0, 5), usage: usage(provider, calls, tokens) }
}
const tools = (...list: [name: string, calls: number][]) => list.map(([name, calls]) => ({ name, calls }))

const MCP_TOOLS: Record<string, { name: string; calls: number }[]> = {
  'claude:claude_ai_Linear': tools(['list_issues', 148], ['get_issue', 121], ['save_issue', 64], ['list_comments', 41], ['save_comment', 22], ['list_projects', 9], ['get_team', 7]),
  'claude:github': tools(['search_code', 70], ['get_pull_request', 44], ['list_commits', 21], ['create_issue', 15]),
  'claude:db-readonly': tools(['query', 6], ['list_tables', 2]),
  'claude:sentry': tools(['search_issues', 13], ['get_issue_details', 6]),
  'agy:playwright': tools(['browser_navigate', 14], ['browser_snapshot', 11], ['browser_click', 5]),
}

const MCP: HubMcp[] = EMPTY
  ? []
  : [
      server('claude', 'claude_ai_Linear', { display: 'claude.ai Linear', transport: 'http', target: 'mcp.linear.app', scope: 'connector', status: 'connected', can_login: true, calls: [96, 412, 0], tokens: 2_100_000, tools: MCP_TOOLS['claude:claude_ai_Linear'] }),
      server('claude', 'github', { target: 'github-mcp-server', status: 'failed', issue: 'Connection closed: github-mcp-server exited with code 1', calls: [34, 150, 0], tokens: 700_000, tools: MCP_TOOLS['claude:github'] }),
      server('claude', 'db-readonly', { target: 'npx', scope: 'project', origin: 'acme-web', enabled: false, calls: [0, 8, 41], tokens: 61_000, tools: MCP_TOOLS['claude:db-readonly'] }),
      server('claude', 'plugin_design_figma', { display: 'Figma', transport: 'http', target: 'mcp.figma.com', scope: 'plugin', origin: 'design', status: 'unused' }),
      server('claude', 'plugin_design_slack', { display: 'Slack', transport: 'http', target: 'mcp.slack.com', scope: 'plugin', origin: 'design', needs_login: true, status: 'needs_login', can_login: true }),
      server('claude', 'sentry', { transport: 'unknown', scope: 'unknown', calls: [2, 19, 12], tokens: 95_000, tools: MCP_TOOLS['claude:sentry'] }),
      server('agy', 'playwright', { target: 'npx', calls: [12, 30, 1], tools: MCP_TOOLS['agy:playwright'] }),
      server('agy', 'notion', { transport: 'http', target: 'mcp.notion.com' }),
      ...(ALL_AGENTS ? [server('cursor', 'storybook', { transport: 'http', target: 'localhost:6006' })] : []),
    ]

const absent = (a: AgentProvider): InstallState => (installed(a) ? 'absent' : 'unavailable')
const installs = (o: Partial<Record<AgentProvider, InstallState>>) => Object.fromEntries(AGENTS.map((a) => [a, installed(a) ? (o[a] ?? 'absent') : 'unavailable'])) as Record<AgentProvider, InstallState>

const LIBRARY: HubLibrarySkill[] = EMPTY
  ? []
  : [
      { key: 'library:release-notes', name: 'release-notes', description: 'Draft release notes from merged pull requests, grouped by area. Use when a release branch is cut or someone asks what changed.', saved_at: ago(12), origin: { provider: 'claude', id: 'release-notes' }, files: 5, load_tokens: { description: 31, body: 1628 }, score: 100, installs: installs({ claude: 'installed', agy: 'installed' }) },
      { key: 'library:pr-review', name: 'pr-review', description: 'Review a pull request for correctness, naming and missing tests.', saved_at: ago(30), origin: { provider: 'claude', id: 'pr-review' }, files: 4, load_tokens: { description: 16, body: 2100 }, score: 86, installs: installs({ claude: 'differs' }) },
      { key: 'library:weekly-report', name: 'weekly-report', description: 'Write a weekly status report from finished tasks and open risks. Use on Fridays or when a status update is asked for.', saved_at: ago(75), origin: null, files: 2, load_tokens: { description: 29, body: 940 }, score: 100, installs: installs({}) },
    ]

/** 사용자가 더한 디렉토리의 스킬. 여기에 없는 경로는 컴퓨터에 없는 디렉토리로 본다 */
const DIR_SKILLS: Record<string, HubLibrarySkill[]> = Object.fromEntries(
  [
    ['/Users/sample/Workspace/team-skills', ['incident-summary', 'Summarize an incident from the timeline and chat. Use after an incident is closed.'], ['api-docs', 'Write API reference pages from route handlers. Use when an endpoint is added or changed.']],
    ['/Users/sample/Workspace/more-skills'],
  ].map(([dir, ...skills]) => [
    dir as string,
    (skills as string[][]).map(([name, description]): HubLibrarySkill => ({ key: `dir:${dir as string}/${name!}`, name: name!, description: description!, saved_at: ago(4), origin: null, files: 2, load_tokens: { description: 22, body: 880 }, score: 100, installs: installs(name === 'api-docs' ? { claude: 'installed' } : {}) })),
  ]),
)
const dirs = (): HubDir[] => SETTINGS.skills.dirs.map((path) => ({ path, shown: path.replace('/Users/sample', '~'), found: path in DIR_SKILLS, skills: DIR_SKILLS[path] ?? [] }))

const scan: HubScan = { running: EMPTY, scanned_at: EMPTY ? null : iso(6), files: EMPTY ? 0 : 1284 }

/** 명령으로 서버 상태를 볼 수 있는 CLI 는 Claude 뿐이다 */
const MCP_CHECKS: HubMcpCheck[] = [{ provider: 'claude', running: false, checked_at: EMPTY ? null : iso(3), error: null }]
const mcpRow = (key: string) => {
  const m = MCP.find((x) => x.key === key)
  if (!m) throw new FixtureError('not_found', `mcp ${key}`)
  return m
}
const settle = (m: HubMcp, status: HubMcp['status']) => Object.assign(m, { status, needs_login: status === 'needs_login', issue: null, checking: false, login: null })

const REVIEW_TEXT: Record<'en' | 'ko', Pick<HubReview, 'summary' | 'strengths' | 'improvements'>> = {
  en: {
    summary: 'Clear steps and a concrete output format. The description should say when to use it, and one linked file is missing.',
    strengths: ['Each step names the command to run and what to check afterwards.', 'The output format is shown with a short example.', 'Long reference material is kept in separate files.'],
    improvements: ['Start the description with when to use the skill.', 'The body points to `references/template.md`, which is not in the folder.', 'Say what to do when there are no merged pull requests.'],
  },
  ko: {
    summary: '단계가 분명하고 결과 형식이 구체적이에요. 설명에 언제 쓰는지를 적고, 빠진 연결 파일 하나를 넣으면 좋아요.',
    strengths: ['단계마다 실행할 명령과 그 뒤에 확인할 것을 적었어요.', '결과 형식을 짧은 예시로 보여 줘요.', '긴 참고 자료는 딸린 파일로 나눠 두었어요.'],
    improvements: ['설명을 언제 쓰는 스킬인지로 시작해 주세요.', '본문이 가리키는 `references/template.md` 가 폴더에 없어요.', '머지된 PR 이 없을 때 무엇을 할지 적어 주세요.'],
  },
}
const reviewText = () => REVIEW_TEXT[getLang() === 'ko' ? 'ko' : 'en']
const JUDGE = 'claude-sonnet-5-5'

/** 글은 읽을 때의 화면 언어로 붙인다 */
const REVIEWS = new Map<string, Omit<HubReview, keyof typeof REVIEW_TEXT.en>>(
  EMPTY
    ? []
    : [
        ['claude:release-notes', { at: ago(5), model: JUDGE, current: true, score: 91 }],
        ['claude:pr-review', { at: ago(21), model: JUDGE, current: false, score: 68 }],
      ],
)
const reviewOf = (key: string): HubReview | null => {
  const r = REVIEWS.get(key)
  return r ? { ...r, ...reviewText() } : null
}

const find = (key: string): HubSkill => {
  const s = SKILLS.find((x) => x.key === key)
  if (!s) throw new FixtureError('not_found', `skill ${key}`)
  return s
}
const saved = (key: string): HubLibrarySkill => {
  const l = [...LIBRARY, ...dirs().flatMap((d) => d.skills)].find((x) => x.key === key)
  if (!l) throw new FixtureError('not_found', key)
  return l
}
const inAgent = (name: string, agent: AgentProvider) => SKILLS.find((s) => s.provider === agent && s.removable && s.path && folderName(s.path) === name)

function hash(text: string): number {
  let h = 7
  for (const c of text) h = (h * 31 + c.charCodeAt(0)) >>> 0
  return h
}

/** 최근 30일에 나눠 놓는다: 마지막으로 쓴 날에 한 번, 나머지는 그 앞 날들에 */
function days(key: string, u: HubUsage): HubDay[] {
  const out = Array.from({ length: 30 }, (_, i) => ({ day: day(i - 29), calls: 0, tokens: 0 }))
  if (!u.calls_30d || !u.last_used) return out
  const last = 29 - Math.min(29, Math.floor((Date.now() - new Date(u.last_used).getTime()) / (DAY_MIN * 60_000)))
  const each = u.calls ? Math.round(u.tokens / u.calls) : 0
  let h = hash(key)
  for (let i = 0; i < u.calls_30d; i++) {
    h = (h * 1664525 + 1013904223) >>> 0
    const d = out[i === 0 ? last : (h >>> 8) % (last + 1)]!
    d.calls += 1
    d.tokens += each
  }
  return out
}

/** 이웃한 씨앗이 같은 시각 · 같은 도구로 뭉치지 않게 섞는다 */
const stir = (h: number) => Math.imul(h ^ (h >>> 15), 2654435761) >>> 4
const WORK_HOURS = [9, 10, 10, 11, 11, 13, 14, 14, 15, 15, 15, 16, 16, 17, 18, 20, 21, 22]
const dayOf = (at: string) => day(Math.round((new Date(at).setHours(0, 0, 0, 0) - new Date(NOW).setHours(0, 0, 0, 0)) / (DAY_MIN * 60_000)))

/** 그날의 일하는 시간 어디쯤. 오늘이면 아직 오지 않은 때가 나오지 않게 지금까지로 줄인다 */
function moment(onDay: string, seed: number): string {
  const midnight = new Date(`${onDay}T00:00:00`).getTime()
  const at = midnight + (WORK_HOURS[seed % WORK_HOURS.length]! * 60 + ((seed >>> 8) % 60)) * 60_000
  return new Date(at <= NOW ? at : midnight + ((at - midnight) * (NOW - midnight)) / (DAY_MIN * 60_000)).toISOString()
}

type Used = Omit<HubEvent, 'id' | 'time'>
/** 30일 막대와 수가 맞게, 날마다의 호출을 하나씩 적는다 */
const usesOf = (key: string, u: HubUsage, one: (seed: number) => Omit<Used, 'at'>): Used[] =>
  days(key, u).flatMap((d) => Array.from({ length: d.calls }, (_, i) => stir(hash(`${key}${d.day}${i}`))).map((seed) => ({ ...one(seed), at: moment(d.day, seed) })))

function toolFor(list: { name: string; calls: number }[], seed: number): string | null {
  let left = seed % Math.max(1, list.reduce((n, t) => n + t.calls, 0))
  return (list.find((t) => (left -= t.calls) < 0) ?? list[0])?.name ?? null
}

/** 앱이 기록을 읽지 못해 스스로 알려 온 AI */
const OTHER_AI: Used[] = [1, 1, 2].map((d, i) => ({ agent: 'acme-bot', kind: 'mcp', name: 'linear', tool: i ? 'get_issue' : 'list_issues', key: null, at: moment(day(-d), hash(`acme${i}`)) }))
const BURST: Used[] = MANY ? Array.from({ length: 230 }, (_, i) => ({ agent: 'claude', kind: 'mcp', name: 'github', tool: 'search_code', key: 'claude:github', at: new Date(new Date(`${day(-1)}T14:00:00`).getTime() + i * 15_000).toISOString() })) : []

const EVENTS: HubEvent[] = EMPTY
  ? []
  : [
      ...SKILLS.flatMap((s) => usesOf(s.key, s.usage, () => ({ agent: s.provider, kind: 'skill', name: s.name, tool: null, key: s.key }))),
      ...MCP.flatMap((m) => usesOf(m.key, m.usage, (seed) => ({ agent: m.provider, kind: 'mcp', name: mcpTitle(m), tool: toolFor(MCP_TOOLS[m.key] ?? m.tools, seed), key: m.key }))),
      ...OTHER_AI,
      ...BURST,
    ]
      .sort((a, b) => a.at.localeCompare(b.at))
      .map((e, i) => ({ ...e, id: i + 1, time: hhmm(e.at) }))

function eventsFor({ agent, kind, q, keys }: HubEventFilter): HubEvent[] {
  const needle = q?.toLowerCase()
  return EVENTS.filter((e) => (!agent || e.agent === agent) && (!kind || e.kind === kind) && (!keys || (e.key !== null && keys.includes(e.key))) && (!needle || `${e.name} ${e.tool ?? ''}`.toLowerCase().includes(needle)))
}

function usageGrid({ days: span, agent, ...f }: HubEventFilter & { days: number }): HubUsageGrid {
  const grid = Array.from({ length: span }, (_, i) => ({ day: day(-i), calls: 0, hours: Array.from({ length: 24 }, () => 0) }))
  const inSpan = eventsFor(f).filter((e) => grid.some((d) => d.day === dayOf(e.at)))
  const shown = inSpan.filter((e) => !agent || e.agent === agent)
  for (const e of shown) {
    const d = grid.find((x) => x.day === dayOf(e.at))!
    d.calls += 1
    d.hours[new Date(e.at).getHours()]! += 1
  }
  const skills = shown.filter((e) => e.kind === 'skill').length
  const agents = [...new Set(inSpan.map((e) => e.agent))].map((a) => ({ agent: a, calls: inSpan.filter((e) => e.agent === a).length })).sort((a, b) => b.calls - a.calls)
  return { days: grid, calls: shown.length, skills, mcp: shown.length - skills, agents, first_day: EVENTS[0] ? dayOf(EVENTS[0].at) : null }
}

const setupOf = (agent: AgentProvider, o: Partial<HubSetupAgent> = {}): HubSetupAgent => {
  const p = PROVIDERS.find((x) => x.id === agent)!
  return { agent, installed: p.installed, usage: p.usage, needs_hook: agent === 'cursor', mcp: 'absent', skill: p.installed ? 'absent' : 'unavailable', ...o }
}
const SETUP: HubSetup = {
  mcp_name: 'tting-task-manager-connect',
  mcp_url: 'http://127.0.0.1:7990/mcp/connect',
  skill_name: 'tting-task-manager',
  agents: [setupOf('claude'), setupOf('agy', { mcp: 'installed', skill: 'differs' }), setupOf('codex'), setupOf('grok'), setupOf('gemini', { mcp: 'unavailable' }), setupOf('cursor')],
}

const split = (u: HubUsage) => ({ input: Math.round(u.tokens * 0.18), output: Math.round(u.tokens * 0.12), cache_write: Math.round(u.tokens * 0.7), cache_read: u.cache_read })

const CHECK_DETAIL: Record<HubCheckId, (s: HubSkill, ok: boolean) => string | null> = {
  frontmatter: () => null,
  name_matches: (s, ok) => (ok ? s.name : s.name.replace(/-/g, '_')),
  description_length: (s) => String(s.description.length),
  description_when: () => null,
  body_present: (s) => String(s.lines * 38),
  body_size: (s) => String(s.lines),
  links_resolve: (_, ok) => (ok ? null : 'references/template.md'),
}

function checks(s: HubSkill): HubCheck[] {
  if (!s.path) return []
  const fails = FAILS.get(s.path) ?? []
  return CHECK_IDS.map((id) => ({ id, ok: !fails.includes(id), detail: CHECK_DETAIL[id](s, !fails.includes(id)) }))
}

const FILES = ['SKILL.md', 'references/format.md', 'references/examples.md', 'scripts/collect.py', 'scripts/render.py', 'assets/template.md', 'references/glossary.md', 'scripts/check.sh', 'assets/sample.csv']
const fileList = (s: HubSkill) => FILES.slice(0, s.files).map((path, i) => ({ path, bytes: i ? 480 + ((hash(s.key + path) % 90) * 97) : s.lines * 46 }))

const text = (s: HubSkill) =>
  `---\nname: ${s.name}\ndescription: ${s.description}\n---\n\n# ${s.name}\n\n## Steps\n\n1. Read the request and find the range to work on.\n2. Collect what changed with \`scripts/collect.py\`.\n3. Group the result by area and drop anything internal.\n4. Write the output in the format of \`references/format.md\`.\n\n## Output\n\nA short title, then one bullet per change. Link every bullet to its source.\n\n## Notes\n\n- Ask before guessing when the range is unclear.\n- Keep the wording plain; no marketing language.\n`

function detail(s: HubSkill, reviewKey: string): HubSkillDetail {
  return { skill: s, checks: checks(s), file_list: fileList(s), text: s.path ? text(s) : null, days: days(s.key, s.usage), tokens: split(s.usage), review: reviewOf(reviewKey) }
}

/** 보관함 · 내 디렉토리의 스킬을 `skillhub.skill` 이 주는 모양으로 */
function libraryDetail(l: HubLibrarySkill): HubSkillDetail {
  const from = l.origin && SKILLS.find((s) => s.key === `${l.origin!.provider}:${l.origin!.id}`)
  const s = skill(l.origin?.provider ?? 'claude', l.name, l.key.startsWith('dir:') ? l.key.slice('dir:'.length, -l.name.length - 1) : '~/.tting/skill-library', { description: l.description, files: l.files, lines: Math.round(l.load_tokens.body / 11), fails: from?.path ? FAILS.get(from.path) : [], saved: 'same', removable: false })
  return detail({ ...s, key: l.key, score: l.score }, l.key)
}

/** 보관함의 내용이 바뀌면 그 이름의 에이전트 스킬은 모두 「다름」이 된다 (방금 저장한 것만 같다) */
function resync(name: string, same?: HubSkill) {
  const l = LIBRARY.find((x) => x.name === name)
  for (const s of SKILLS) {
    if (!s.path || folderName(s.path) !== name) continue
    s.saved = !l ? null : s.path === same?.path || (!same && s.saved === 'same') ? 'same' : 'differs'
    if (l && s.removable && installed(s.provider)) l.installs[s.provider] = s.saved === 'same' ? 'installed' : 'differs'
  }
}

export default {
  'skillhub.overview': () => ({ providers: PROVIDERS, skills: SKILLS, mcp: MCP, library: LIBRARY, dirs: dirs(), scan, mcp_checks: MCP_CHECKS }),
  'skillhub.skill': ({ key }) => (isKept(key) ? libraryDetail(saved(key)) : detail(find(key), key)),
  'skillhub.mcp': ({ key }): HubMcpDetail => {
    const m = MCP.find((x) => x.key === key)
    if (!m) throw new FixtureError('not_found', `mcp ${key}`)
    const all = MCP_TOOLS[key] ?? m.tools
    return { mcp: m, tools: all.map((t, i) => ({ ...t, last_used: m.usage.last_used ? ago(i * 2 + Math.round((Date.now() - new Date(m.usage.last_used).getTime()) / (DAY_MIN * 60_000))) : null })), days: days(key, m.usage), tokens: split(m.usage) }
  },
  'skillhub.rescan': () => {
    scan.running = true
    setTimeout(() => {
      const at = new Date().toISOString()
      Object.assign(scan, { running: false, scanned_at: at, files: scan.files + 3 })
      if (!EMPTY) EVENTS.push({ id: EVENTS.length + 1, at, time: hhmm(at), agent: 'claude', kind: 'mcp', name: 'github', tool: 'search_code', key: 'claude:github' })
      changed('skillhub')
    }, 1500)
    return scan
  },
  'skillhub.usage': usageGrid,
  'skillhub.events': ({ day: onDay, hour, limit = 100, ...f }) => {
    const all = eventsFor(f)
      .filter((e) => dayOf(e.at) === onDay && (hour === undefined || new Date(e.at).getHours() === hour))
      .reverse()
    return { items: all.slice(0, limit), more: all.length > limit }
  },
  'skillhub.setup': () => SETUP,
  'skillhub.setup_set': async ({ agent, part, on }) => {
    await wait(300)
    const a = SETUP.agents.find((x) => x.agent === agent)!
    // 실패했을 때의 화면을 볼 수 있게 Grok 의 MCP 는 늘 실패한다
    if (part === 'mcp' && agent === 'grok') throw new FixtureError('invalid', 'grok: config.toml is read-only')
    if (part === 'mcp') a.mcp = on ? 'installed' : 'absent'
    if (part === 'skill') a.skill = on ? 'installed' : 'absent'
    if (part === 'hook') a.usage = PROVIDERS.find((p) => p.id === agent)!.usage = on ? 'hook' : 'none'
    changed('skillhub')
    return SETUP
  },
  'skillhub.save': ({ key, replace }) => {
    const s = find(key)
    if (!s.path) throw new FixtureError('invalid', `${key} has no folder`)
    const name = folderName(s.path)
    const had = LIBRARY.find((x) => x.name === name)
    if (had && s.saved !== 'same' && !replace) throw new FixtureError('conflict', `${name} is already in the library`)
    const next: HubLibrarySkill = { key: libraryKey(name), name, description: s.description, saved_at: new Date().toISOString(), origin: { provider: s.provider, id: s.id }, files: s.files, load_tokens: s.load_tokens, score: s.score, installs: had?.installs ?? installs({}) }
    if (had) Object.assign(had, next)
    else LIBRARY.push(next)
    resync(name, s)
    changed('skillhub')
    return had ?? next
  },
  'skillhub.install': ({ key, provider, replace }) => {
    const l = saved(key)
    const { name } = l
    const dir = PROVIDERS.find((p) => p.id === provider && p.installed)?.skills_dir
    if (!dir) throw new FixtureError('unavailable', `${provider} is not installed`)
    const there = inAgent(name, provider)
    if (there && there.saved !== 'same' && !replace) throw new FixtureError('conflict', `${provider} has a different ${name}`)
    if (there) there.saved = 'same'
    else SKILLS.push(skill(provider, name, dir, { description: l.description, files: l.files, saved: 'same', origin: dir === DIRS.shared ? '.agents' : null }))
    l.installs[provider] = 'installed'
    changed('skillhub')
    return l
  },
  'skillhub.uninstall': ({ key, provider }) => {
    const l = saved(key)
    const there = inAgent(l.name, provider)
    if (there) SKILLS.splice(SKILLS.indexOf(there), 1)
    l.installs[provider] = absent(provider)
    changed('skillhub')
    return l
  },
  'skillhub.delete': ({ name }) => {
    LIBRARY.splice(LIBRARY.indexOf(saved(libraryKey(name))), 1)
    resync(name)
    changed('skillhub')
    return {}
  },
  'skillhub.reveal': () => ({}),
  // 다시 붙어 보면 서버는 붙고, 로그인은 2초 뒤에 끝난다
  'skillhub.mcp_check': ({ provider, key, force = true }) => {
    const check = MCP_CHECKS.find((c) => c.provider === provider)
    if (!check) throw new FixtureError('invalid', `${provider} has no command to check MCP servers`)
    const fresh = check.checked_at && Date.now() - new Date(check.checked_at).getTime() < 10 * 60_000
    if (key) {
      const m = mcpRow(key)
      m.checking = true
      setTimeout(() => {
        settle(m, m.needs_login ? 'needs_login' : 'connected')
        changed('skillhub')
      }, 800)
    } else if (!check.running && (force || !fresh)) {
      check.running = true
      for (const m of MCP.filter((x) => x.provider === provider)) m.checking = true
      setTimeout(() => {
        Object.assign(check, { running: false, checked_at: new Date().toISOString() })
        for (const m of MCP.filter((x) => x.provider === provider)) m.checking = false
        changed('skillhub')
      }, 1200)
    }
    changed('skillhub')
    return check
  },
  'skillhub.mcp_login': ({ key }) => {
    const m = mcpRow(key)
    if (!m.can_login) throw new FixtureError('invalid', `${key} does not take a sign-in`)
    m.login = { url: null }
    setTimeout(() => {
      if (m.login) m.login = { url: 'https://auth.example.com/authorize' }
      changed('skillhub')
    }, 400)
    setTimeout(() => {
      if (m.login) settle(m, 'connected')
      changed('skillhub')
    }, 2000)
    changed('skillhub')
    return {}
  },
  'skillhub.mcp_login_cancel': ({ key }) => {
    mcpRow(key).login = null
    changed('skillhub')
    return {}
  },
  'skillhub.review': async ({ key }) => {
    if (!isKept(key)) find(key)
    await wait(1400)
    REVIEWS.set(key, { at: new Date().toISOString(), model: JUDGE, current: true, score: 78 + (hash(key) % 17) })
    changed('skillhub')
    return reviewOf(key)!
  },
} satisfies Handlers
