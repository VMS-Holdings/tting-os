// 고정 자료: 계정 연결. 연결은 브라우저 대신 바로 하나 더한다.
import type { AccountConnection, Cap, ConnectedAccount, ConnectionSetup, LocalApp, LoginFailure, MailAccount, PendingLogin, ReceivedItem, SetupStep, TaskMcp } from '../api-types'
import { tKey } from '../i18n'
import { EMPTY, FIGMA, KAKAOTALK, LOGIN_FAILED, SLACK, TEAMS } from './data'
import { statusOf } from './messenger'
import { FixtureError, type Handlers } from './types'
import { changed } from './changed'

/** 브라우저에서 코드를 넣고 돌아오기까지 */
const GH_LOGIN_MS = 1500
/** 브라우저에서 로그인하고 돌아오기까지 */
const BROWSER_LOGIN_MS = 3000
/** 브라우저에서 마치기를 기다리는 시간 (서버와 같다) */
const LOGIN_WAIT_MS = 15 * 60_000

/** 끝점 하나: [소스, 전송, 할 일, 서버나 MCP 주소] */
type Endpoint = [source: string, transport: 'mcp' | 'imap' | 'smtp' | 'cal_dav' | 'ics' | 'rest' | 'local_app', caps: Cap[], address: string | null]
interface Setup extends ConnectionSetup {
  endpoints: Endpoint[]
}

const TASK_SOURCES = ['linear', 'jira', 'github', 'trello', 'notion', 'figma', 'slack', 'kakaotalk', 'teams', 'imap', 'gmail', 'outlook']
const step = (key: string, url: string | null = null): SetupStep => ({ text_key: `settings.connections.step.${key}`, url })
const serverOf = (endpoints: Endpoint[], transport: Endpoint[1]) => endpoints.find((e) => e[1] === transport)?.[3] ?? null
const setup = (kind: ConnectionSetup['kind'], auth: ConnectionSetup['auth'], name: string, endpoints: Endpoint[], more: Partial<Setup> = {}): Setup => ({
  id: auth === 'browser' || auth === 'gh' ? 'oauth' : auth,
  kind,
  name_key: `server.provider.${name}`,
  auth,
  missing: null,
  server: serverOf(endpoints, 'imap'),
  send_server: serverOf(endpoints, 'smtp'),
  asks_server: endpoints.some((e) => ['imap', 'cal_dav'].includes(e[1]) && e[3] === null),
  asks_send_server: endpoints.some((e) => e[1] === 'smtp' && e[3] === null),
  domains: [],
  address_domain: null,
  caps: endpoints.flatMap((e) => e[2]),
  task_source: endpoints.map((e) => e[0]).find((s) => TASK_SOURCES.includes(s)) ?? null,
  new_app_url: null,
  steps: [],
  blocked: [],
  endpoints,
  ...more,
})
const provider = (id: string, setups: Setup[]) => {
  const domain = setups.find((s) => s.domains.length)?.domains[0] ?? null
  return { id, name_key: `server.provider.${id}`, setups: setups.map((s) => ({ ...s, address_domain: s.auth === 'app_password' ? domain : null })) }
}

const NAVER_SECURITY = 'https://nid.naver.com/user2/help/myInfoV2?m=viewSecurity'
const RW: Cap[] = ['read', 'write']
const CAL: Cap[] = ['cal_read', 'cal_write']
const tool = (id: string, url: string, auth: 'browser' | 'gh' = 'browser') => provider(id, [setup('tool', auth, id, [[id === 'atlassian' ? 'jira' : id, 'mcp', RW, url]])])
const mail = (name: string, domains: string[], imap: string | null, smtp: string | null, steps: SetupStep[] = []) =>
  setup('mail', 'app_password', name, [['imap', 'imap', ['mail_read'], imap], ['smtp', 'smtp', ['mail_send'], smtp]], { domains, steps })
const address = (name: string, steps: SetupStep[]) =>
  setup('calendar', 'secret_url', name, [['ics', 'ics', ['cal_read'], null]], { steps, blocked: [{ cap: 'cal_write', reason_key: 'settings.connections.blocked.ics_read_only' }] })

const PROVIDERS = [
  tool('notion', 'https://mcp.notion.com/mcp'),
  tool('linear', 'https://mcp.linear.app/mcp'),
  tool('atlassian', 'https://mcp.atlassian.com/v2/mcp'),
  tool('trello', 'https://mcp.trello.com/v1'),
  tool('github', 'https://api.githubcopilot.com/mcp/', 'gh'),
  provider('slack', [setup('messenger', 'own_app', 'slack', [['slack', 'rest', RW, null]], { new_app_url: 'https://api.slack.com/apps?new_app=1' })]),
  provider('figma', [setup('tool', 'personal_token', 'figma', [['figma', 'rest', RW, null]])]),
  provider('microsoft', []),
  provider('google', [
    mail('gmail', ['gmail.com'], 'imap.gmail.com:993', 'smtp.gmail.com:465', [step('two_step', 'https://myaccount.google.com/signinoptions/two-step-verification'), step('app_password', 'https://myaccount.google.com/apppasswords')]),
    address('google_calendar', [step('google_ics_open', 'https://calendar.google.com/calendar/u/0/r/settings'), step('google_ics')]),
  ]),
  provider('naver', [
    mail('naver_email', ['naver.com'], 'imap.naver.com:993', 'smtp.naver.com:465', [step('imap_on', 'https://mail.naver.com/'), step('two_step'), step('naver_app_password', NAVER_SECURITY)]),
    setup('calendar', 'app_password', 'naver_calendar', [['caldav', 'cal_dav', CAL, 'https://caldav.calendar.naver.com']], { id: 'calendar', steps: [step('two_step'), step('naver_app_password', NAVER_SECURITY)] }),
  ]),
  provider('icloud', [mail('icloud', ['icloud.com', 'me.com'], 'imap.mail.me.com:993', 'smtp.mail.me.com:587', [step('app_password', 'https://account.apple.com')])]),
  ...[
    ['yahoo', 'yahoo.com', 'imap.mail.yahoo.com:993', 'smtp.mail.yahoo.com:465'],
    ['daum', 'daum.net', 'imap.daum.net:993', 'smtp.daum.net:465'],
    ['kakao', 'kakao.com', 'imap.kakao.com:993', 'smtp.kakao.com:465'],
    ['fastmail', 'fastmail.com', 'imap.fastmail.com:993', 'smtp.fastmail.com:465'],
  ].map(([id, domain, imap, smtp]) => provider(id!, [mail(id!, [domain!], imap!, smtp!)])),
  provider('imap', [mail('imap', [], null, null)]),
  provider('caldav', [setup('calendar', 'app_password', 'caldav', [['caldav', 'cal_dav', CAL, null]])]),
  provider('ics', [address('ics', [step('microsoft_ics', 'https://outlook.live.com/calendar/0/options/calendar/SharedCalendars')])]),
  provider('kakaotalk', [setup('messenger', 'local_app', 'kakaotalk', [['kakaotalk', 'local_app', RW, null]])]),
  provider('teams', [setup('messenger', 'local_app', 'teams', [['teams', 'local_app', RW, null]])]),
  ...['line', 'whatsapp', 'apple_messages'].map((id) => provider(id, [setup('messenger', 'local_app', id, [[id, 'local_app', ['read'], null]])])),
]

const WRITES: readonly Cap[] = ['write', 'mail_send', 'cal_write']

const accounts = (s: Setup, server: string | null = null): ConnectedAccount[] =>
  s.endpoints.map(([source, transport, caps, address]) => ({
    name: `default_${source}`,
    source,
    transport: { kind: transport },
    vault: 'default',
    server: transport === 'mcp' ? null : (address ?? server),
    mcp_url: transport === 'mcp' ? address : null,
    caps,
    write: false,
    open_rooms: false,
  }))

const CLIENT_ID = '1234567890123.9876543210987'
const connection = (id: string, auth: ConnectionSetup['auth'], name: string, identity: string, extra: Partial<AccountConnection> = {}): AccountConnection => {
  const s = PROVIDERS.find((p) => p.id === id)!.setups.find((x) => x.auth === auth)!
  return {
    key: `${id}_${auth}`,
    name,
    note: null,
    provider: id,
    setup: s.id,
    method: auth === 'browser' ? 'cimd' : auth === 'own_app' ? 'my_app' : auth,
    client_id: auth === 'own_app' ? CLIENT_ID : null,
    username: null,
    identity,
    status: 'connected',
    expires_at: auth === 'browser' ? '2099-01-01T00:00:00Z' : null,
    accounts: accounts(s),
    ...extra,
  }
}

const waiting = (provider: string, connection: string | null = null): PendingLogin => ({
  id: `login_${connection ?? provider}`,
  provider,
  connection,
  started_at: new Date().toISOString(),
  expires_at: new Date(Date.now() + LOGIN_WAIT_MS).toISOString(),
})
/** 브라우저에서 마치기를 기다리는 로그인. Trello 는 브라우저를 닫아 둔 채 남은 것이고, tting 로그인(market)도 여기에 둔다 */
const LOGINS: PendingLogin[] = EMPTY ? [] : [waiting('trello')]
export const logins = (): PendingLogin[] => LOGINS
/** 방금 실패한 로그인 (`?seed=loginfail`): 새 계정을 더하다 실패한 Notion, 다시 잇다 실패한 Linear */
const FAILURES: LoginFailure[] = LOGIN_FAILED
  ? [
      { provider: 'notion', connection: null, reason: 'Could not tell who signed in to Notion.', at: new Date().toISOString() },
      { provider: 'linear', connection: 'linear_browser', reason: 'Sign-in was not finished in the browser, so the app stopped waiting.', at: new Date().toISOString() },
    ].filter((f) => !EMPTY || f.connection === null)
  : []
/** 같은 대상에서 다시 시작하거나 연결되면 지난 실패는 없다 */
const forgetFailure = (provider: string, connection: string | null) => {
  const at = FAILURES.findIndex((f) => f.provider === provider && f.connection === connection)
  if (at >= 0) FAILURES.splice(at, 1)
}
const login = (id: string) => LOGINS.findIndex((l) => l.id === id)

/** 브라우저 로그인을 시작한다. 같은 대상에서 앞서 기다리던 것은 지우고, 그사이 취소하지 않았으면 조금 뒤 `done` 으로 마친다 */
export function startLogin(provider: string, connection: string | null, done: () => void): void {
  const started = waiting(provider, connection)
  forgetFailure(provider, connection)
  LOGINS.splice(0, LOGINS.length, ...LOGINS.filter((l) => l.id !== started.id), started)
  setTimeout(() => {
    const at = LOGINS.indexOf(started)
    if (at < 0) return
    LOGINS.splice(at, 1)
    done()
  }, BROWSER_LOGIN_MS)
}

/** 같은 서비스의 두 번째 계정 */
const second = (c: AccountConnection): AccountConnection => ({ ...c, key: `${c.key}_2`, accounts: c.accounts.map((a) => ({ ...a, name: `${a.name}_2` })) })

const STATE = {
  connections: [
    connection('linear', 'browser', 'Linear', 'Acme · alex@acme.test', { status: 'needs_reauth' }),
    connection('naver', 'app_password', 'Personal', 'alex · imap.naver.com', { username: 'alex', note: 'Family and private plans' }),
    second(connection('naver', 'app_password', 'Shop', 'shop · imap.naver.com', { username: 'shop' })),
    connection('notion', 'browser', 'Notion', 'Acme · alex@acme.test'),
    connection('ics', 'secret_url', 'Team schedule', 'calendar.acme.test'),
    second(connection('linear', 'browser', 'Linear Beta Labs', 'Beta Labs · alex@beta.test')),
    second(connection('notion', 'browser', 'Family wiki', 'Alex Home · alex@home.test')),
  ],
}
STATE.connections[1]!.accounts[1]!.write = true
if (EMPTY) STATE.connections.length = 0
const ME = 'Alex Morgan'
const LOCAL_IDENTITY: Record<string, string> = { teams: 'alex@acme.test', apple_messages: 'alex@acme.test', line: 'LINE', whatsapp: 'WhatsApp' }
if (KAKAOTALK) {
  const c = connection('kakaotalk', 'local_app', ME, ME)
  c.accounts[0]!.write = true
  STATE.connections.unshift(c)
}
if (TEAMS) {
  const c = connection('teams', 'local_app', ME, 'alex@acme.test')
  c.accounts[0]!.write = true
  STATE.connections.unshift(c)
}
if (SLACK) {
  const c = connection('slack', 'own_app', 'Slack', 'Acme · alex@acme.test')
  c.accounts[0]!.write = true
  STATE.connections.unshift(c)
}
if (FIGMA) {
  const c = connection('figma', 'personal_token', 'Figma', 'Alex Morgan · alex@acme.test')
  c.accounts[0]!.write = true
  STATE.connections.unshift(c)
}
/** 이 컴퓨터 앱의 상태는 저장하지 않고 그때그때 앱에서 읽는다 */
const listed = () => STATE.connections.map((c) => (c.method === 'local_app' ? { ...c, status: statusOf(c.provider as LocalApp).state } : c))

const TASKS = new Map<string, Partial<TaskMcp>>([['default_imap', { enabled: true, open: 2, last: { at: new Date(Date.now() - 4 * 60_000).toISOString(), error: null } }]])
const taskRows = (): TaskMcp[] =>
  STATE.connections
    .flatMap((c) => c.accounts)
    .filter((a) => a.source && TASK_SOURCES.includes(a.source))
    .map((a) => ({
      account: a.name,
      enabled: false,
      links: [],
      workspace: null,
      judges: !['jira', 'trello'].includes(a.source ?? ''),
      criteria: null,
      open: 0,
      last: null,
      ...TASKS.get(a.name),
      files: a.source === 'figma' && TASKS.get(a.name)?.last ? (STATE.connections.some((c) => ['slack', 'linear'].includes(c.provider)) ? 4 : 0) : null,
      unsure: TASKS.get(a.name)?.enabled ? RECEIVED.filter((r) => r.account === a.name && r.verdict === 'unsure').length : 0,
    }))

const got = (id: string, from: string, title: string, text: string, mins: number, more: Partial<ReceivedItem>): ReceivedItem => ({
  id,
  account: 'default_imap',
  source: 'imap',
  title,
  text,
  event: null,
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
const NOTION = { account: 'default_notion', source: 'notion', owner: 'Acme · alex@acme.test', url: 'https://app.notion.com/p/3809afa079ae80e18231f255763d2742' }
const RECEIVED: ReceivedItem[] = EMPTY
  ? []
  : [
      got('IN1', 'Mina Park', 'Choose a date for the billing walkthrough', 'Hi,\n\nWe could do the billing walkthrough next week. Tuesday or Thursday both work on our side.\n\nMina', 50, { verdict: 'unsure', reason: 'It offers dates but does not ask for an answer' }),
      got('IN2', 'Leo Kim', 'Review the revised quote', 'Could you review the revised quote by Friday? I need your approval before I send it.', 180, { verdict: 'task', reason: 'Asks for a review by Friday' }),
      got('IN4', 'Notion Team', 'Mina Park commented in Q1 launch plan', '@Alex Morgan Which date should we announce?', 200, { verdict: 'task', reason: 'Asks you which date to announce' }),
      got('IN5', 'Notion Team', 'Mina Park and 2 others made updates in Acme', 'Q1 launch plan\nMina Park edited this page\n\nWeekly ad review notes\nSam edited this page', 260, { by: 'digest' }),
      got('NN1', 'Mina Park', 'Q1 launch plan', 'Which date should we announce?\n\n> Announcement', 20, { ...NOTION, event: 'commented', verdict: 'task', reason: 'Asks you which date to announce' }),
      got('NN2', 'Leo Kim', 'Weekly sync 12/21', 'Attendees (Leo Kim, Mina Park, Alex Morgan)', 90, { ...NOTION, event: 'assigned', reason: 'A list of attendees' }),
      got('NN3', 'Mina Park, Leo Kim', 'Pricing policy', '+ Yearly plans are billed up front\n+ Refunds within 14 days\n- Refunds within 7 days', 150, { ...NOTION, event: 'edited', by: 'digest' }),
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
  'accounts.catalog': () => ({ items: PROVIDERS, custom_name_key: 'server.provider.custom' }),
  'accounts.list': () => ({ items: listed(), logins: LOGINS.filter((l) => l.provider !== 'tting'), failures: FAILURES }),
  'accounts.login_url': ({ id }) => {
    const l = LOGINS[login(id)]
    if (!l) throw new FixtureError('invalid', 'unknown or expired state')
    return { url: `https://example.com/authorize?service=${l.provider}` }
  },
  'accounts.login_cancel': ({ id }) => {
    const at = login(id)
    if (at >= 0) LOGINS.splice(at, 1)
    changed('accounts')
    return { canceled: at >= 0 }
  },
  'accounts.connect': ({ provider: id, setup: setupId, username, secret, server, client_id, connection: key, name, note, task = true, write = true }) => {
    const p = PROVIDERS.find((x) => x.id === id)
    const s = p?.setups.find((x) => x.id === setupId)
    if (!p || !s) throw new FixtureError('invalid', `unknown provider: ${id} ${setupId}`)
    const browser = s.auth === 'browser' || s.auth === 'gh' || s.auth === 'own_app'
    const local = s.auth === 'local_app'
    if (s.auth === 'own_app' && !key && !client_id) throw new FixtureError('invalid', 'not a Slack client id')
    if (local && statusOf(id as LocalApp).state !== 'connected') throw new FixtureError('unavailable', `${id} is not ready`)
    if (!browser && !local && !secret?.trim()) throw new FixtureError('invalid', 'secret required')
    const identity = local ? (LOCAL_IDENTITY[id] ?? ME) : username?.trim() || 'alex@acme.test'
    const same = browser ? undefined : STATE.connections.find((c) => c.provider === id && c.setup === s.id && c.identity === identity)
    if (key && same && same.key !== key) throw new FixtureError('conflict', `${identity} is already connected as ${same.name}`)
    if (key && (s.auth === 'browser' || s.auth === 'own_app')) {
      // 다시 잇는 로그인은 브라우저에서 마칠 때까지 그 줄이 기다린다
      const c = find(key)
      startLogin(id, key, () => {
        c.status = 'connected'
        changed('accounts')
      })
      changed('accounts')
      return { kind: 'browser', url: 'https://example.com/authorize', method: 'cimd' }
    }
    forgetFailure(id, key ?? null)
    if (key || same) Object.assign(find(key ?? same!.key), { status: 'connected' })
    else {
      const c = connection(id, s.auth, name ? freeName(name) : unused(local ? ME : tKey(s.name_key)), identity, { username: username ?? null, note: note || null })
      c.key = `${c.key}_${STATE.connections.length}`
      c.setup = s.id
      if (client_id) c.client_id = client_id
      c.accounts = accounts(s, server).map((a) => ({ ...a, name: `${a.name}_${STATE.connections.length}`, write: write && a.caps.some((x) => WRITES.includes(x)) }))
      for (const a of c.accounts) if (task && a.source === s.task_source) TASKS.set(a.name, { enabled: true })
      STATE.connections.push(c)
    }
    if (s.auth === 'gh') {
      changed('accounts', GH_LOGIN_MS)
      return { kind: 'device', user_code: 'WDJB-MJH7', verification_uri: 'https://github.com/login/device', method: 'gh' }
    }
    changed('accounts')
    if (browser) return { kind: 'browser', url: 'https://example.com/authorize', method: 'cimd' }
    return { kind: 'saved', connection: key ?? same?.key ?? STATE.connections.at(-1)!.key, accounts: [], identity, renewed: !key && !!same }
  },
  'accounts.add_custom_mcp': ({ url, name, note, write = true }) => {
    if (!/^https:\/\//.test(url)) throw new FixtureError('invalid', `invalid MCP url: ${url}`)
    const host = new URL(url).hostname
    const base = connection('notion', 'browser', name ? freeName(name) : unused(host), host, { key: `custom_${STATE.connections.length}`, provider: 'custom', note: note || null })
    base.accounts = [{ ...base.accounts[0]!, name: `mcp_${host.split('.')[0]}`, source: null, mcp_url: url, write }]
    STATE.connections.push(base)
    changed('accounts')
    return { kind: 'browser', url: `https://${host}/authorize`, method: 'dcr' }
  },
  'accounts.rename': ({ connection: key, name, note }) => {
    const c = find(key)
    c.name = freeName(name, key)
    if (note !== undefined) c.note = note.trim() || null
    changed('accounts')
    return { connection: key, name: c.name }
  },
  'accounts.remove': ({ connection: key }) => {
    const c = find(key)
    STATE.connections = STATE.connections.filter((x) => x.key !== key)
    changed('accounts')
    return { connection: key, revoked: c.setup === 'oauth', accounts: c.accounts.map((a) => a.name) }
  },
  'accounts.set_write': ({ account: name, enabled }) => {
    const a = STATE.connections.flatMap((c) => c.accounts).find((x) => x.name === name)
    if (!a) throw new FixtureError('not_found', `account ${name}`)
    a.write = enabled
    changed('accounts')
    return { account: name, write: enabled }
  },
  'kakaotalk.set_open_rooms': ({ account: name, enabled }) => {
    const a = STATE.connections.flatMap((c) => c.accounts).find((x) => x.name === name)
    if (!a) throw new FixtureError('not_found', `account ${name}`)
    a.open_rooms = enabled
    changed('accounts')
    return { account: name, open_rooms: enabled }
  },
  'task_mcp.list': () => ({ items: taskRows() }),
  'task_mcp.set': ({ account, ...patch }) => {
    const row = taskRows().find((r) => r.account === account)
    if (!row) throw new FixtureError('invalid', `${account}: not a task source`)
    const bad = patch.links?.find((l) => !/^https:\/\/[^/]*(notion|figma)\./.test(l))
    if (bad) throw new FixtureError('invalid', `unreadable link: ${bad}`)
    const next = { ...row, ...patch, criteria: patch.criteria ?? row.criteria }
    TASKS.set(account, { ...next, open: next.enabled ? 3 : 0, last: next.enabled ? { at: new Date().toISOString(), error: null } : null })
    changed('accounts')
    return { ok: true }
  },
  'task_mcp.sync': ({ account }) => {
    TASKS.set(account, { ...TASKS.get(account), last: { at: new Date().toISOString(), error: null } })
    changed('accounts')
    return { created: 0, changed: 0, comments: 0, unsure: 0 }
  },
  'task_mcp.received': (a) => ({ items: RECEIVED.filter((r) => ('id' in a ? r.id === a.id : r.account === a.account)) }),
  'task_mcp.decide': ({ id, task }) => {
    const r = RECEIVED.find((x) => x.id === id)
    if (!r) throw new FixtureError('not_found', `received item ${id}`)
    Object.assign(r, { verdict: task ? 'task' : 'not_task', by: 'me', reason: null })
    changed('accounts')
    return r
  },
} satisfies Handlers
