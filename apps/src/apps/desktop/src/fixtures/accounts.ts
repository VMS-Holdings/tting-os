// 고정 자료: 계정 연결. 연결은 브라우저 대신 바로 하나 더한다.
import { emitLocal } from '../api'
import type { AccountConnection, Cap, ConnectedAccount, ConnectionProvider, ConnectionSetup, MailAccount, ReceivedItem, SetupStep, TaskMcp } from '../api-types'
import { EMPTY } from './data'
import { FixtureError, type Handlers } from './types'

const changed = () => setTimeout(() => emitLocal({ kind: 'changed', data: { scope: 'accounts' } }), 0)

/** 끝점 하나: [소스, 전송, 할 일, 서버나 MCP 주소] */
type Endpoint = [source: string, transport: 'mcp' | 'imap' | 'smtp' | 'cal_dav' | 'ics' | 'rest', caps: Cap[], address: string | null]
interface Setup extends ConnectionSetup {
  endpoints: Endpoint[]
}

const step = (key: string, url: string | null = null): SetupStep => ({ text_key: `settings.connections.step.${key}`, url })
const setup = (auth: ConnectionSetup['auth'], endpoints: Endpoint[], steps: SetupStep[] = [], blocked: ConnectionSetup['blocked'] = []): Setup => ({
  id: auth,
  auth,
  asks_server: endpoints.some((e) => ['imap', 'cal_dav'].includes(e[1]) && e[3] === null),
  asks_send_server: endpoints.some((e) => e[1] === 'smtp' && e[3] === null),
  needs_my_app: auth === 'oauth' && steps.length > 0,
  tting_shared: false,
  caps: endpoints.flatMap((e) => e[2]),
  steps,
  endpoints,
  blocked,
})
const provider = (id: string, setups: Setup[]) => ({ id, name_key: `server.provider.${id}`, setups, my_app: null as ConnectionProvider['my_app'] })

const RW: Cap[] = ['read', 'write']
const CAL: Cap[] = ['cal_read', 'cal_write']
const icsUrl = (steps: SetupStep[] = []) =>
  setup('secret_url', [['ics', 'ics', ['cal_read'], null]], steps, [{ cap: 'cal_write', reason_key: 'settings.connections.blocked.ics_read_only' }])
const GRAPH = 'https://graph.microsoft.com/v1.0'
const simple = (id: string, url: string, apiKey: SetupStep | null, app: SetupStep[] = []) =>
  provider(id, [setup('oauth', [[id === 'atlassian' ? 'jira' : id, 'mcp', RW, url]], app), ...(apiKey ? [setup('api_key', [[id, 'rest', RW, null]], [apiKey])] : [])])

const PROVIDERS = [
  simple('notion', 'https://mcp.notion.com/mcp', step('notion_key', 'https://www.notion.so/profile/integrations')),
  simple('linear', 'https://mcp.linear.app/mcp', step('linear_key', 'https://linear.app/settings/account/security')),
  simple('atlassian', 'https://mcp.atlassian.com/v2/mcp', null),
  simple('github', 'https://api.githubcopilot.com/mcp/', step('github_key', 'https://github.com/settings/personal-access-tokens'), [step('github_app', 'https://github.com/settings/developers')]),
  simple('slack', 'https://mcp.slack.com/mcp', step('slack_key', 'https://api.slack.com/apps'), [step('slack_app', 'https://api.slack.com/apps')]),
  simple('trello', 'https://mcp.trello.com/v1', null),
  provider('figma', [setup('api_key', [['figma', 'rest', ['read'], null]], [step('figma_key', 'https://www.figma.com/settings')])]),
  provider(
    'google',
    [
      setup(
        'oauth',
        [
          ['gcal', 'mcp', CAL, 'https://calendarmcp.googleapis.com/mcp/v1'],
          ['gmail', 'mcp', ['mail_read', 'mail_send'], 'https://gmailmcp.googleapis.com/mcp/v1'],
        ],
        [step('google_apis', 'https://console.cloud.google.com/auth/overview/personal'), step('google_client')],
      ),
      setup('app_password', [['imap', 'imap', ['mail_read'], 'imap.gmail.com:993'], ['smtp', 'smtp', ['mail_send'], 'smtp.gmail.com:465']], [step('google_2sv'), step('google_app_password', 'https://myaccount.google.com/apppasswords')], [
        { cap: 'cal_read', reason_key: 'settings.connections.blocked.google_calendar' },
      ]),
      icsUrl([step('google_ics', 'https://calendar.google.com/calendar/u/0/r/settings')]),
    ],
  ),
  provider(
    'microsoft',
    [
      setup(
        'oauth',
        [
          ['outlook_calendar', 'rest', CAL, GRAPH],
          ['outlook', 'rest', ['mail_read', 'mail_send'], GRAPH],
        ],
        [step('microsoft_app', 'https://entra.microsoft.com'), step('microsoft_redirect'), step('microsoft_public')],
        [{ cap: 'mail_read', reason_key: 'settings.connections.blocked.microsoft_mail' }],
      ),
      icsUrl([step('microsoft_ics', 'https://outlook.live.com/calendar/0/options/calendar/SharedCalendars')]),
    ],
  ),
  provider('naver', [
    setup(
      'app_password',
      [
        ['imap', 'imap', ['mail_read'], 'imap.naver.com:993'],
        ['smtp', 'smtp', ['mail_send'], 'smtp.naver.com:465'],
        ['caldav', 'cal_dav', CAL, 'https://caldav.calendar.naver.com'],
      ],
      [step('naver_imap', 'https://mail.naver.com/'), step('naver_app_password', 'https://nid.naver.com/user2/help/myInfoV2?m=viewSecurity')],
    ),
  ]),
  provider('caldav', [setup('app_password', [['caldav', 'cal_dav', CAL, null]])]),
  provider('ics', [icsUrl()]),
  provider('imap', [setup('app_password', [['imap', 'imap', ['mail_read'], null], ['smtp', 'smtp', ['mail_send'], null]])]),
]

const accounts = (s: Setup, server: string | null = null): ConnectedAccount[] =>
  s.endpoints.map(([source, transport, caps, address]) => ({
    name: `default_${source}`,
    source,
    transport: { kind: transport },
    vault: 'default',
    server: transport === 'mcp' || transport === 'rest' ? null : (address ?? server),
    mcp_url: transport === 'mcp' ? address : null,
    caps,
    write: false,
  }))

const connection = (id: string, auth: ConnectionSetup['auth'], name: string, identity: string, extra: Partial<AccountConnection> = {}): AccountConnection => {
  const s = PROVIDERS.find((p) => p.id === id)!.setups.find((x) => x.auth === auth)!
  return {
    key: `${id}_${auth}`,
    name,
    note: null,
    provider: id,
    setup: s.id,
    method: auth === 'oauth' ? (s.needs_my_app ? 'my_app' : 'cimd') : auth,
    username: null,
    identity,
    status: 'connected',
    expires_at: auth === 'oauth' ? '2099-01-01T00:00:00Z' : null,
    accounts: accounts(s),
    ...extra,
  }
}

/** 같은 서비스의 두 번째 계정 */
const second = (c: AccountConnection): AccountConnection => ({ ...c, key: `${c.key}_2`, accounts: c.accounts.map((a) => ({ ...a, name: `${a.name}_2` })) })

const STATE = {
  connections: [
    connection('linear', 'oauth', 'Linear', 'Acme · alex@acme.test', { status: 'needs_reauth' }),
    connection('naver', 'app_password', 'Personal', 'alex · imap.naver.com', { username: 'alex', note: 'Family and private plans' }),
    connection('notion', 'oauth', 'Notion', 'Acme · alex@acme.test'),
    connection('ics', 'secret_url', 'Team schedule', 'calendar.acme.test'),
    second(connection('linear', 'oauth', 'Linear Beta Labs', 'Beta Labs · alex@beta.test')),
    second(connection('notion', 'oauth', 'Family wiki', 'Alex Home · alex@home.test')),
  ],
  redirect_uri: 'http://127.0.0.1:7990/oauth/callback',
}
STATE.connections[1]!.accounts[1]!.write = true
STATE.connections[1]!.accounts[2]!.write = true
if (EMPTY) STATE.connections.length = 0

const TASK_SOURCES = ['linear', 'jira', 'github', 'trello', 'notion', 'figma', 'slack', 'imap', 'gmail', 'outlook']
const TASKS = new Map<string, Partial<TaskMcp>>([['default_imap', { enabled: true, open: 2, last: { at: new Date(Date.now() - 4 * 60_000).toISOString(), error: null } }]])
const taskRows = (): TaskMcp[] =>
  STATE.connections
    .flatMap((c) => c.accounts)
    .filter((a) => a.source && TASK_SOURCES.includes(a.source))
    .map((a) => ({
      account: a.name,
      enabled: false,
      needs_links: a.source === 'notion' || a.source === 'figma',
      links: [],
      workspace: null,
      judges: !['jira', 'trello', 'notion'].includes(a.source ?? ''),
      criteria: null,
      open: 0,
      last: null,
      ...TASKS.get(a.name),
      unsure: TASKS.get(a.name)?.enabled ? RECEIVED.filter((r) => r.account === a.name && r.verdict === 'unsure').length : 0,
    }))

const got = (id: string, from: string, title: string, text: string, mins: number, more: Partial<ReceivedItem>): ReceivedItem => ({
  id,
  account: 'default_imap',
  source: 'imap',
  title,
  text,
  owner: 'alex · imap.naver.com',
  from,
  url: null,
  origin: null,
  verdict: 'not_task',
  by: 'ai',
  reason: null,
  at: new Date(Date.now() - mins * 60_000).toISOString(),
  task: null,
  ...more,
})
const RECEIVED: ReceivedItem[] = EMPTY
  ? []
  : [
      got('IN1', 'Mina Park', 'Choose a date for the billing walkthrough', 'Hi,\n\nWe could do the billing walkthrough next week. Tuesday or Thursday both work on our side.\n\nMina', 50, { verdict: 'unsure', reason: 'It offers dates but does not ask for an answer' }),
      got('IN2', 'Leo Kim', 'Review the revised quote', 'Could you review the revised quote by Friday? I need your approval before I send it.', 180, { verdict: 'task', reason: 'Asks for a review by Friday' }),
      got('IN3', 'Dana Lee', 'Release 2.4 is out', 'Release 2.4 went out this morning. Nothing to do on your side.', 300, { reason: 'Says there is nothing to do' }),
    ]
/** 오늘의 「내 차례」에 올릴, 내가 정해야 하는 것 */
export const toConfirm = (): ReceivedItem[] => RECEIVED.filter((r) => r.verdict === 'unsure')

export const connections = (): AccountConnection[] => STATE.connections

/** 메일을 보낼 수 있는 계정 */
export const mailSenders = (): MailAccount[] =>
  STATE.connections.flatMap((c) =>
    c.accounts
      .filter((a) => a.caps.includes('mail_send'))
      .map((a) => ({ account: a.name, name: c.name, connection: c.key, from: { email: 'alex@naver.test', name: 'Alex' }, write: a.write })),
  )

const find = (key: string) => {
  const c = STATE.connections.find((x) => x.key === key)
  if (!c) throw new FixtureError('not_found', `connection ${key}`)
  return c
}
const fold = (s: string) => s.replace(/\s/g, '').toLowerCase()
const freeName = (want: string, except?: string) => {
  if (STATE.connections.some((c) => c.key !== except && fold(c.name) === fold(want))) throw new FixtureError('conflict', `connection name already used: ${want}`)
  return want.trim()
}
const unused = (base: string) => {
  for (let n = 1; ; n++) {
    const name = n === 1 ? base : `${base} ${n}`
    if (!STATE.connections.some((c) => fold(c.name) === fold(name))) return name
  }
}

export default {
  'accounts.catalog': () => ({ items: PROVIDERS, custom_name_key: 'server.provider.custom', shared_oauth: true, redirect_uri: STATE.redirect_uri }),
  'accounts.list': () => ({ items: STATE.connections }),
  'accounts.connect': ({ provider: id, setup: setupId, username, secret, server, connection: key, name, note }) => {
    const p = PROVIDERS.find((x) => x.id === id)
    const s = p?.setups.find((x) => x.id === setupId)
    if (!p || !s) throw new FixtureError('invalid', `unknown provider: ${id} ${setupId}`)
    if (s.needs_my_app && !p.my_app) return { kind: 'manual', provider: id, options: ['my_app', 'api_key'] }
    if (s.auth !== 'oauth' && !secret?.trim()) throw new FixtureError('invalid', 'secret required')
    const identity = username?.trim() || 'alex@acme.test'
    if (key) Object.assign(find(key), { status: 'connected' })
    else {
      const c = connection(id, s.auth, name ? freeName(name) : unused(id[0]!.toUpperCase() + id.slice(1)), identity, { username: username ?? null, note: note || null })
      c.key = `${c.key}_${STATE.connections.length}`
      c.accounts = accounts(s, server).map((a) => ({ ...a, name: `${a.name}_${STATE.connections.length}` }))
      STATE.connections.push(c)
    }
    changed()
    if (s.auth === 'oauth') return { kind: 'browser', url: 'https://example.com/authorize', method: p.my_app ? 'my_app' : 'cimd' }
    return { kind: 'saved', connection: key ?? STATE.connections.at(-1)!.key, accounts: [], identity }
  },
  'accounts.add_custom_mcp': ({ url, name, note }) => {
    if (!/^https:\/\//.test(url)) throw new FixtureError('invalid', `invalid MCP url: ${url}`)
    const host = new URL(url).hostname
    const base = connection('notion', 'oauth', name ? freeName(name) : unused(host), host, { key: `custom_${STATE.connections.length}`, provider: 'custom', note: note || null })
    base.accounts = [{ ...base.accounts[0]!, name: `mcp_${host.split('.')[0]}`, source: null, mcp_url: url }]
    STATE.connections.push(base)
    changed()
    return { kind: 'browser', url: `https://${host}/authorize`, method: 'dcr' }
  },
  'accounts.rename': ({ connection: key, name, note }) => {
    const c = find(key)
    c.name = freeName(name, key)
    if (note !== undefined) c.note = note.trim() || null
    changed()
    return { connection: key, name: c.name }
  },
  'accounts.remove': ({ connection: key }) => {
    const c = find(key)
    STATE.connections = STATE.connections.filter((x) => x.key !== key)
    changed()
    return { connection: key, revoked: c.setup === 'oauth', accounts: c.accounts.map((a) => a.name) }
  },
  'accounts.set_write': ({ account: name, enabled }) => {
    const a = STATE.connections.flatMap((c) => c.accounts).find((x) => x.name === name)
    if (!a) throw new FixtureError('not_found', `account ${name}`)
    a.write = enabled
    changed()
    return { account: name, write: enabled }
  },
  'accounts.set_my_app': ({ provider: id, client_id, secret }) => {
    const p = PROVIDERS.find((x) => x.id === id)
    if (!p) throw new FixtureError('invalid', `unknown provider: ${id}`)
    const secret_set = secret === undefined ? (p.my_app?.secret_set ?? false) : secret.trim() !== ''
    p.my_app = { client_id, secret_set }
    changed()
    return { provider: id, client_id, secret_set }
  },
  'task_mcp.list': () => ({ items: taskRows() }),
  'task_mcp.set': ({ account, ...patch }) => {
    const row = taskRows().find((r) => r.account === account)
    if (!row) throw new FixtureError('invalid', `${account}: not a task source`)
    const bad = patch.links?.find((l) => !/^https:\/\/[^/]*(notion|figma)\./.test(l))
    if (bad) throw new FixtureError('invalid', `unreadable link: ${bad}`)
    const next = { ...row, ...patch, criteria: patch.criteria ?? row.criteria }
    TASKS.set(account, { ...next, open: next.enabled ? 3 : 0, last: next.enabled ? { at: new Date().toISOString(), error: null } : null })
    changed()
    return { ok: true }
  },
  'task_mcp.sync': ({ account }) => {
    TASKS.set(account, { ...TASKS.get(account), last: { at: new Date().toISOString(), error: null } })
    changed()
    return { created: 0, changed: 0, comments: 0, unsure: 0 }
  },
  'task_mcp.received': (a) => ({ items: RECEIVED.filter((r) => ('id' in a ? r.id === a.id : r.account === a.account)) }),
  'task_mcp.decide': ({ id, task }) => {
    const r = RECEIVED.find((x) => x.id === id)
    if (!r) throw new FixtureError('not_found', `received item ${id}`)
    Object.assign(r, { verdict: task ? 'task' : 'not_task', by: 'me', reason: null })
    changed()
    return r
  },
} satisfies Handlers
