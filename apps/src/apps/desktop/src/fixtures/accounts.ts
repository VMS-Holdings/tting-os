// 고정 자료: 계정 연결 (05). 연결은 브라우저 대신 바로 계정을 하나 더한다.
import { emitLocal } from '../api'
import type { AccountsList, ConnectedAccount, ConnectionProvider, ProviderLogin } from '../api-types'
import { FixtureError, type Handlers } from './types'

/** tting 공용 연결 서버는 아직 없다 (서버와 같음) */
const SHARED_AVAILABLE = false
const changed = () => setTimeout(() => emitLocal({ kind: 'changed', data: { scope: 'accounts' } }), 0)

const apiKey = (source: string): ProviderLogin[] => [{ kind: 'api_key', endpoints: [{ source, server: null }], custom_server: false, note_key: null }]
const password = (endpoints: [string, string | null][], note_key: string | null = null): ProviderLogin[] => [
  { kind: 'password', endpoints: endpoints.map(([source, server]) => ({ source, server })), custom_server: endpoints.every(([, s]) => s === null), note_key },
]

const provider = (id: string, mcp_url: string, source: string | null, tting_shared = false, logins: ProviderLogin[] = []): ConnectionProvider => ({
  id,
  name_key: `server.provider.${id}`,
  mcp_url,
  source,
  tting_shared: tting_shared && SHARED_AVAILABLE,
  oauth: mcp_url !== '',
  logins,
  my_app_note_key: null,
  my_app_url: null,
  my_app: null,
  accounts: [],
})

const account = (p: ConnectionProvider, name: string, identity: string, extra: Partial<ConnectedAccount> = {}): ConnectedAccount => ({
  name,
  provider: p.id,
  source: p.source,
  method: 'dcr',
  mcp_url: p.mcp_url,
  vault: 'default',
  identity,
  status: 'connected',
  write: false,
  expires_at: '2099-01-01T00:00:00Z',
  username: null,
  server: null,
  login: null,
  ...extra,
})

const PROVIDERS: ConnectionProvider[] = [
  provider('notion', 'https://mcp.notion.com/mcp', 'notion', false, apiKey('notion')),
  provider('linear', 'https://mcp.linear.app/mcp', 'linear', false, apiKey('linear')),
  provider('atlassian', 'https://mcp.atlassian.com/v1/mcp', 'jira'),
  provider('github', 'https://api.githubcopilot.com/mcp/', 'github', false, apiKey('github')),
  provider('slack', 'https://mcp.slack.com/mcp', 'slack', true, apiKey('slack')),
  {
    ...provider('google', 'https://calendarmcp.googleapis.com/mcp/v1', 'gcal', false, password([['imap', 'imap.gmail.com:993']], 'settings.connections.login_note.google')),
    my_app_note_key: 'settings.connections.my_app_note.google',
    my_app_url: 'https://console.cloud.google.com/auth/overview/personal?apis=ws,wsmcp&clientType=desktop&isAgent=true',
  },
  {
    ...provider('microsoft', '', 'outlook_calendar'),
    oauth: true,
    my_app_note_key: 'settings.connections.my_app_note.microsoft',
    my_app_url: 'https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade',
  },
  provider(
    'naver',
    '',
    'caldav',
    false,
    password(
      [
        ['imap', 'imap.naver.com:993'],
        ['caldav', 'https://caldav.calendar.naver.com'],
      ],
      'settings.connections.login_note.naver',
    ),
  ),
  provider('caldav', '', 'caldav', false, password([['caldav', null]])),
  provider('imap', '', 'imap', false, password([['imap', null]])),
]
PROVIDERS[0]!.accounts.push(account(PROVIDERS[0]!, 'default_notion', 'Acme · alex@acme.test'))
PROVIDERS[1]!.accounts.push(account(PROVIDERS[1]!, 'default_linear', 'Acme · alex@acme.test', { status: 'needs_reauth', write: true }))
PROVIDERS[3]!.accounts.push(account(PROVIDERS[3]!, 'default_github', 'alex', { method: 'api_key', mcp_url: null, expires_at: null }))

const STATE: AccountsList = {
  providers: PROVIDERS,
  custom: { name_key: 'server.provider.custom', accounts: [] },
  shared_oauth: true,
  redirect_uri: 'http://127.0.0.1:7990/oauth/callback',
}

const all = () => [...STATE.providers.flatMap((p) => p.accounts), ...STATE.custom.accounts]
const find = (name: string) => {
  const a = all().find((x) => x.name === name)
  if (!a) throw new FixtureError('not_found', `account ${name}`)
  return a
}

export default {
  'accounts.list': () => STATE,
  'accounts.connect': ({ provider: id }) => {
    const p = STATE.providers.find((x) => x.id === id)
    if (!p) throw new FixtureError('invalid', `unknown provider: ${id}`)
    if ((id === 'slack' || id === 'google' || id === 'microsoft') && !p.my_app) return { kind: 'manual', provider: id, options: ['my_app', 'api_key'] }
    const existing = p.accounts[0]
    if (existing) existing.status = 'connected'
    else if (id === 'google' || id === 'microsoft') {
      const [cal, mail, mailUrl] = id === 'google' ? ['gcal', 'gmail', 'https://gmailmcp.googleapis.com/mcp/v1'] : ['outlook_calendar', 'outlook', '']
      const extra = { method: 'my_app' as const, login: `default_${cal}` }
      p.accounts.push(account(p, `default_${cal}`, 'alex@acme.test', extra), { ...account(p, `default_${mail}`, 'alex@acme.test', extra), source: mail, mcp_url: mailUrl })
    } else p.accounts.push(account(p, `default_${p.source ?? p.id}`, 'alex@acme.test', { method: p.my_app ? 'my_app' : 'dcr' }))
    changed()
    const authorize = p.mcp_url ? `${p.mcp_url.replace(/\/mcp\/?$/, '')}/authorize` : 'https://login.microsoftonline.com/common/oauth2/v2.0/authorize'
    return { kind: 'browser', url: authorize, method: p.my_app ? 'my_app' : 'dcr' }
  },
  'accounts.add_custom_mcp': ({ url }) => {
    if (!/^https:\/\//.test(url)) throw new FixtureError('invalid', `invalid MCP url: ${url}`)
    const host = new URL(url).hostname
    STATE.custom.accounts.push({ ...account(PROVIDERS[0]!, `mcp_${host.split('.')[0]}`, host), provider: 'custom', source: null, mcp_url: url })
    changed()
    return { kind: 'browser', url: `https://${host}/authorize`, method: 'dcr' }
  },
  'accounts.remove': ({ account: name }) => {
    const a = find(name)
    const names = a.login ? all().filter((x) => x.login === a.login).map((x) => x.name) : [name]
    for (const p of STATE.providers) p.accounts = p.accounts.filter((x) => !names.includes(x.name))
    STATE.custom.accounts = STATE.custom.accounts.filter((x) => !names.includes(x.name))
    changed()
    return { account: name, removed: true, revoked: a.method !== 'api_key' && a.method !== 'password', accounts: names }
  },
  'accounts.set_write': ({ account: name, enabled }) => {
    const a = find(name)
    a.write = enabled
    changed()
    if (a.method === 'api_key' || a.method === 'password' || !enabled) return { account: name, write: enabled }
    return { kind: 'browser', url: `${a.mcp_url ?? ''}/authorize`, method: a.method ?? 'dcr' }
  },
  'accounts.set_login': ({ provider: id, kind, username, secret, server, account: existing }) => {
    const p = STATE.providers.find((x) => x.id === id)
    const login = p?.logins.find((l) => l.kind === kind)
    if (!p || !login) throw new FixtureError('invalid', `${id}: ${kind} not supported`)
    if (!secret.trim()) throw new FixtureError('invalid', 'secret required')
    if (kind === 'password' && !username?.trim() && !existing) throw new FixtureError('invalid', 'username required')
    const identity = username?.trim() || 'alex'
    const names: string[] = []
    for (const ep of login.endpoints) {
      const name = existing ? (all().find((x) => x.name === existing && x.source === ep.source)?.name ?? existing) : `default_${ep.source}`
      const found = p.accounts.find((x) => x.name === name)
      const fields = { method: kind, mcp_url: null, expires_at: null, username: username?.trim() || null, server: server?.trim() || ep.server, status: 'connected' as const }
      if (found) Object.assign(found, fields)
      else p.accounts.push(account(p, name, identity, { ...fields, source: ep.source, login: login.endpoints.length > 1 ? `default_${login.endpoints[0]!.source}` : null }))
      names.push(name)
    }
    changed()
    return { accounts: names, identity }
  },
  'accounts.set_my_app': ({ provider: id, client_id, secret }) => {
    const p = STATE.providers.find((x) => x.id === id)
    if (!p) throw new FixtureError('invalid', `unknown provider: ${id}`)
    const secret_set = secret === undefined ? (p.my_app?.secret_set ?? false) : secret.trim() !== ''
    p.my_app = { client_id, secret_set }
    changed()
    return { provider: id, client_id, secret_set }
  },
} satisfies Handlers
