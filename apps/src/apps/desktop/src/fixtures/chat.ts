// chat.* · agents.* 고정 자료
import { emitLocal } from '../api'
import type { AgentsOverview, CliInstall, Effort, RoomKind, Session, WorkArea } from '../api-types'
import { joinModel } from '../parts/models'
import { withDelegated } from '../screens/rooms/room-list'
import { APPROVALS, MESSAGES, push, simulateReply, toolMeta, UNSEEN, WRITTEN } from './chat-data'
import { cliOf, CLIS, signIn } from './clis'
import { day, EMPTY, iso, newId, NO_CLI, NO_MODEL, SESSIONS, taskOf, workspaceOf } from './data'
import { sendFiles } from './files'
import { NO_TOKENS } from './tokens'
import { FixtureError, type Handlers } from './types'
import { changed } from './changed'

const session = (id: string): Session => {
  const s = SESSIONS.find((x) => x.id === id)
  if (!s) throw new FixtureError('not_found', `session ${id}`)
  return s
}

const inKind = (s: Session, kind: RoomKind = 'app'): boolean => {
  if (kind === 'all') return true
  if (kind === 'task') return s.kind === 'app' && !!s.task_id
  if (kind === 'free') return s.kind === 'terminal' || (s.kind === 'app' && (!s.task_id || !!s.from_free))
  return s.kind === kind
}

const CLAUDE_MODELS = ['claude-opus-5-5', 'claude-sonnet-5-5', 'claude-haiku-5-5', 'claude-opus-5']
const AGY_MODELS = ['agy:gemini-4-neon-high', 'agy:gemini-4-neon-medium', 'agy:gemini-4-neon-low', 'agy:gemini-4-flash', 'agy:claude-opus-5-5-high']

const UPDATE_MS = 400
/** `?cli=apt`: Claude Code 를 apt 로 깔아 관리자 암호가 있어야 업데이트되는 상태 */
const BY_APT = typeof location !== 'undefined' && new URLSearchParams(location.search).get('cli') === 'apt'
const CLAUDE_INSTALL: CliInstall = BY_APT
  ? { via: 'apt', path: '/usr/bin/claude', command: 'sudo apt update && sudo apt install --only-upgrade claude-code', terminal: true }
  : { via: 'script', path: '/Users/alex/.local/bin/claude', command: 'claude update', terminal: false }
/** 서버가 알림에 적는 CLI 이름 */
const CLI_NAMES: Record<string, string> = { claude: 'Claude Code', agy: 'Antigravity', codex: 'Codex', grok: 'Grok' }

export const AGENTS: AgentsOverview = {
  providers: [
    {
      id: 'claude',
      installed: true,
      primary: 'alex@acme.example',
      switchable: true,
      accounts: [
        { id: 'c-work', name: 'alex@acme.example', org: 'Acme', primary: true, usage_cached_at: null },
        { id: 'c-home', name: 'alex@example.org', org: null, primary: false, usage_cached_at: iso(180) },
      ],
      usage: [
        { label: '5-hour window', percent: 42, resets_at: iso(-130) },
        { label: 'Weekly', percent: 71, resets_at: iso(-60 * 24 * 3) },
        { label: 'Opus weekly', percent: 93, resets_at: iso(-60 * 24 * 3) },
      ],
      usage_at: iso(30),
      models: CLAUDE_MODELS,
      models_at: iso(12),
      cli: { version: '2.1.354', latest: '2.1.355', behind: true, updating: false, checked_at: iso(40), install: CLAUDE_INSTALL },
    },
    {
      id: 'agy',
      installed: true,
      primary: 'alex@acme.example',
      switchable: true,
      accounts: [{ id: 'a-work', name: 'alex@acme.example', primary: true, usage_cached_at: null }],
      usage: [
        { label: 'Gemini 4 Pro', percent: 18, resets_at: iso(-300) },
        { label: 'Gemini 4 Flash', percent: 5, resets_at: iso(-300) },
      ],
      usage_at: iso(1),
      models: AGY_MODELS,
      models_at: iso(12),
      cli: {
        version: '1.6.2',
        latest: '1.6.2',
        behind: false,
        updating: false,
        checked_at: iso(40),
        install: { via: 'homebrew', path: '/opt/homebrew/bin/agy', command: 'brew upgrade --cask antigravity-cli', terminal: false },
      },
    },
    {
      id: 'codex',
      installed: true,
      primary: 'alex@acme.example',
      switchable: false,
      keyring: true,
      accounts: [{ id: 'x-work', name: 'alex@acme.example', primary: true, usage_cached_at: iso(1440) }],
      usage: [{ label: 'Weekly', percent: 12, resets_at: null }],
      usage_at: iso(1),
      cli: {
        version: '0.178.0',
        latest: '0.179.0',
        behind: true,
        updating: false,
        checked_at: iso(40),
        install: { via: 'npm', path: '/opt/homebrew/bin/codex', command: 'npm install -g --prefix /opt/homebrew @openai/codex@latest', terminal: false },
      },
    },
    { id: 'grok', installed: false, primary: null, switchable: false, accounts: [], usage: [], cli: null },
  ],
  system_models: { conversation: 'claude-opus-5-5', run: 'claude-opus-5-5', judge: 'claude-sonnet-5-5', batch: 'agy:gemini-4-flash' },
  chat_models: [...CLAUDE_MODELS, ...AGY_MODELS],
  model_efforts: {
    'claude-opus-5-5': ['low', 'medium', 'high', 'xhigh', 'max'],
    'claude-sonnet-5-5': ['low', 'medium', 'high', 'xhigh', 'max'],
    'claude-haiku-5-5': ['low', 'medium', 'high'],
    'claude-opus-5': [],
  },
  areas: {
    chat: { model: 'claude-opus-5-5', effort: '' },
    task_chat: { model: 'claude-opus-5-5', effort: 'medium' },
    run: { model: 'claude-opus-5-5', effort: 'high' },
  },
}
/** 터미널에서 돌린 업데이트 명령이면 그 CLI 를 조금 뒤에 올리고 `done` 을 부른다 */
export function upgrade(line: string, done: () => void): boolean {
  const cli = AGENTS.providers.map((p) => p.cli).find((c) => c?.install?.terminal && c.install.command === line.trim())
  if (!cli) return false
  setTimeout(() => {
    Object.assign(cli, { version: cli.latest, behind: false })
    done()
  }, UPDATE_MS)
  return true
}

/** 할 일 대화방 모델 ('' = 일반 대화를 따름) */
let taskModel = ''
export const followsChat = (): boolean => !taskModel

export function setArea(area: WorkArea, { model, effort }: { model?: string; effort?: Effort }): void {
  const { areas, system_models: m } = AGENTS
  if (model !== undefined) {
    if (area === 'chat') m.conversation = model
    else if (area === 'run') m.run = model
    else taskModel = model
  }
  if (effort !== undefined) areas[area].effort = effort
  areas.chat.model = m.conversation
  areas.run.model = m.run || m.conversation
  areas.task_chat.model = taskModel || m.conversation
}

const REPLIES = [
  'Got it. A live Run is already working on the same topic, so it\'s better to **send a follow-up to that Run instead of starting a new one**.\n\n- Follow-up to send: "Leave the weekly rollup out of this PR and add a TODO for it"',
  'Here\'s the summary.\n\n1. Aggregation cutoff is midnight UTC\n2. Duplicate impressions are deduped per minute\n3. Results go to Slack #ads-report\n\nLet me know if you need anything else.',
]
let replyN = 0

function createRoom({ task, model, title, topic }: { task?: string; model?: string; title?: string; topic?: string }): Session {
  const id = newId('S')
  const tid = task ? task.replace(/^#/, '') : null
  const s: Session = {
    id,
    kind: 'app',
    task_id: tid,
    task_ref: tid ? `#${tid}` : null,
    ...taskOf(tid),
    date: day(0),
    title: title ?? null,
    model: model ?? 'claude-opus-5-5',
    engine: model?.startsWith('agy:') ? 'agy' : 'claude',
    started_at: new Date().toISOString(),
    last_at: new Date().toISOString(),
    turns: 0,
    cost_usd: 0,
    done_at: null,
    topic_id: topic ?? null,
    ...NO_TOKENS,
  }
  SESSIONS.unshift(s)
  MESSAGES[id] = []
  return s
}

export default {
  'chat.rooms': ({ date, task, workspace, kind }) => {
    let items = SESSIONS.filter((s) => inKind(s, kind) && !s.done_at)
    if (task) items = items.filter((s) => s.task_ref === task || `#${s.task_id}` === task)
    else if (workspace) items = items.filter((s) => workspaceOf(s.task_id) === workspace)
    if (date) items = items.filter((s) => s.date === date)
    return { items: items.map((s) => ({ ...s, ...taskOf(s.task_id) })).sort((a, b) => b.last_at.localeCompare(a.last_at)) }
  },
  'chat.find_files': ({ session: id, paths }) => ({
    items: paths.flatMap(({ seq, path }) => {
      const file = WRITTEN[id]?.[path]
      return file ? [{ seq, path, file }] : []
    }),
  }),
  'chat.room': ({ session: id }) => ({ ...session(id), ...taskOf(session(id).task_id), approvals: APPROVALS.get(id) ?? [], unread: UNSEEN.has(id) }),
  'chat.create': createRoom,
  'chat.error_help': ({ text, failures }) => ({
    session: createRoom({}),
    text,
    failures,
    log: [
      {
        file: 'tting-task-manager-app-server.log',
        lines: [
          '2026-12-24T10:00:00.120Z  INFO collect started source=linear',
          '2026-12-24T10:00:01.480Z  WARN token refresh failed account=[email] why=unavailable: error sending request',
          '2026-12-24T10:00:01.502Z  INFO collect finished source=linear items=0',
        ],
      },
    ],
  }),
  'chat.messages': ({ session: id, before_seq, limit = 200 }) => {
    let items = MESSAGES[id] ?? []
    if (before_seq) items = items.filter((m) => m.seq < before_seq)
    return { items: items.slice(-limit) }
  },
  'chat.send': ({ session: id, text, files }) => {
    const sent = sendFiles(id, files)
    if (text) session(id).title ??= text.split('\n')[0]!.slice(0, 40)
    push(id, 'user', text, sent.length ? { files: sent } : {})
    simulateReply(id, REPLIES[replyN++ % REPLIES.length]!)
    return { ok: true }
  },
  'chat.stop': () => ({ ok: true }),
  'chat.approve': ({ session: id, request_id, allow }) => {
    const left = APPROVALS.get(id) ?? []
    if (!left.some((a) => a.request_id === request_id)) throw new FixtureError('not_found', `approval request ${request_id}`)
    APPROVALS.set(id, left.filter((a) => a.request_id !== request_id))
    emitLocal({ kind: 'chat', data: { type: 'approval_answered', sessionId: id, requestId: request_id } })
    if (allow) simulateReply(id, 'Thanks for approving. I started a new Run — you can follow its progress in the Run list on the right.')
    return { ok: true }
  },
  'chat.set_model': ({ session: id, model }) => {
    const s = session(id)
    const eng = model.startsWith('agy:') ? 'agy' : 'claude'
    if (s.turns > 0 && eng !== s.engine) throw new FixtureError('conflict', 'Once a conversation has started, you can only switch to a model on the same engine')
    s.model = model
    s.engine = eng
    return { ok: true }
  },
  'chat.set_done': ({ session: id, done }) => {
    session(id).done_at = done ? new Date().toISOString() : null
    return { ok: true }
  },
  'chat.seen': ({ session: id }) => {
    session(id)
    if (UNSEEN.delete(id)) changed('chat')
    return { ok: true }
  },
  'chat.delete': ({ session: id }) => {
    const gone = new Set(withDelegated(SESSIONS, id))
    for (const s of SESSIONS.filter((x) => gone.has(x.id))) SESSIONS.splice(SESSIONS.indexOf(s), 1)
    changed('chat')
    return { ok: true }
  },
  'chat.trace': ({ tool_id }) => {
    const m = Object.values(MESSAGES)
      .flat()
      .find((x) => toolMeta(x).id === tool_id)
    const name = String((m && toolMeta(m).name) ?? '')
    const summary = (m?.text ?? '').slice(name.length + 2)
    const rest = { tool: name, truncated: false, is_error: false }
    if (name === 'Edit' || name === 'Write')
      return {
        kind: 'changes',
        ...rest,
        secret_masked: false,
        file: summary.split(' ')[0] ?? null,
        diff: [
          '@@ -12,7 +12,18 @@',
          ' WITH base AS (',
          '-  SELECT advertiser_id, day, count',
          '+  SELECT DISTINCT ON (advertiser_id, user_key, creative_id, date_trunc(\'minute\', at))',
          '+    advertiser_id, day, count',
          '   FROM impressions',
          '-  WHERE day = $1',
          '+  WHERE day = $1 -- midnight UTC cutoff',
          ' )',
        ],
      }
    if (name === 'Bash')
      return {
        kind: 'command',
        ...rest,
        command: summary || 'cargo test',
        description: null,
        output: ['running 12 tests', '............', 'test result: ok. 12 passed; 0 failed; 0 ignored'],
      }
    return { kind: 'mcp', ...rest, server: 'tting-task-manager', input: { ref: '#T1001' }, result: ['{"title":"Automate ad billing report","live_runs":2}'] }
  },
  'agents.overview': () => {
    if (NO_MODEL || NO_CLI)
      return {
        ...AGENTS,
        providers: AGENTS.providers.map((p) => {
          const c = cliOf(p.id)
          const known = c?.signed_in ? { primary: p.primary, accounts: p.accounts } : { primary: null, accounts: [] }
          return { ...p, ...known, installed: c?.installed ?? p.installed, usage: null }
        }),
      }
    return EMPTY ? { ...AGENTS, providers: AGENTS.providers.map((p) => ({ ...p, usage: null })) } : AGENTS
  },
  'agents.today': () => ({ date: day(0), providers: { claude: { cost_usd: 3.1, chats: 7, runs: 4 }, agy: { cost_usd: 1.1, chats: 2, runs: 1 } } }),
  'agents.set_system_model': ({ role, model, effort }) => {
    if (role === 'conversation' || role === 'run') setArea(role === 'run' ? 'run' : 'chat', { model, effort })
    else AGENTS.system_models[role] = joinModel({ model, effort: effort ?? '' })
    return { ok: true }
  },
  'agents.switch': ({ provider, account }) => {
    const p = AGENTS.providers.find((x) => x.id === provider)
    const to = p?.accounts.find((a) => a.id === account)
    if (!p || !to) throw new FixtureError('not_found', `${provider}/${account}`)
    p.accounts = p.accounts.map((a) => ({ ...a, primary: a.id === account }))
    p.primary = to.name
    return { ok: true }
  },
  'agents.clis': () => ({ items: CLIS }),
  'agents.login': ({ provider }) => {
    if (signIn(provider)) return { ok: true }
    const p = AGENTS.providers.find((x) => x.id === provider)
    if (p) p.login_since = new Date().toISOString()
    return { ok: true }
  },
  'agents.cancel_login': ({ provider }) => {
    const c = cliOf(provider)
    if (c) c.waiting = false
    const p = AGENTS.providers.find((x) => x.id === provider)
    if (p) p.login_since = null
    return { ok: true }
  },
  'agents.remove_account': ({ provider, account }) => {
    const p = AGENTS.providers.find((x) => x.id === provider)
    if (p) p.accounts = p.accounts.filter((a) => a.id !== account)
    return AGENTS
  },
  'agents.refresh_usage': ({ provider }) => {
    const read = AGENTS.providers.filter((p) => p.installed && p.usage?.length && (!provider || p.id === provider))
    const at = new Date().toISOString()
    for (const p of read) p.usage_at = at
    return { refreshed: Object.fromEntries(read.map((p) => [p.id, { account: p.primary ?? 'current', usage: p.usage ?? [], usage_at: at }])), providers: AGENTS.providers }
  },
  'agents.refresh_models': ({ provider }) => {
    for (const p of AGENTS.providers) if (p.models && (!provider || p.id === provider)) p.models_at = new Date().toISOString()
    return { errors: {}, overview: AGENTS }
  },
  'agents.check_cli_updates': ({ provider }) => {
    for (const p of AGENTS.providers) if (p.cli && (!provider || p.id === provider)) p.cli.checked_at = new Date().toISOString()
    changed('agents')
    return { providers: AGENTS.providers }
  },
  // 잠깐 뒤에 끝난다. Codex 는 업데이트 명령이 실패한 것처럼 그대로 남는다
  'agents.update_cli': ({ provider }) => {
    const cli = AGENTS.providers.find((p) => p.id === provider)?.cli
    if (!cli) throw new FixtureError('invalid', `${provider} is not installed`)
    if (cli.updating) return { ok: true }
    cli.updating = true
    setTimeout(() => {
      const done = provider !== 'codex'
      Object.assign(cli, { updating: false, ...(done ? { version: cli.latest, behind: false } : {}) })
      const name = CLI_NAMES[provider] ?? provider
      const vars: Record<string, string> = done ? { cli: name, version: cli.version ?? '' } : { cli: name, reason: 'npm error code ETIMEDOUT' }
      const data = { key: `server.notice.agent_cli_${done ? 'updated' : 'update_failed'}`, vars, level: done ? ('ok' as const) : ('error' as const) }
      emitLocal({ kind: 'notice', data })
      changed('agents')
    }, UPDATE_MS)
    changed('agents')
    return { ok: true }
  },
} satisfies Handlers
