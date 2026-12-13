// 고정 자료: 계정 연결 (05). 연결은 브라우저 대신 바로 계정을 하나 더한다.
import { emitLocal } from '../api'
import type { AccountsList, ConnectedAccount, ConnectionProvider } from '../api-types'
import { FixtureError, type Handlers } from './types'

/** tting 공용 연결 서버는 아직 없다 (서버와 같음) */
const SHARED_AVAILABLE = false
const changed = () => setTimeout(() => emitLocal({ kind: 'changed', data: { scope: 'accounts' } }), 0)

const provider = (id: string, mcp_url: string, source: string | null, tting_shared = false): ConnectionProvider => ({
  id,
  name_key: `server.provider.${id}`,
  mcp_url,
  source,
  tting_shared: tting_shared && SHARED_AVAILABLE,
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
  ...extra,
})

const PROVIDERS: ConnectionProvider[] = [
  provider('notion', 'https://mcp.notion.com/mcp', 'notion'),
  provider('linear', 'https://mcp.linear.app/mcp', 'linear'),
  provider('atlassian', 'https://mcp.atlassian.com/v1/mcp', 'jira'),
  provider('github', 'https://api.githubcopilot.com/mcp/', 'github'),
  provider('slack', 'https://mcp.slack.com/mcp', 'slack', true),
  provider('google', 'https://mcp.googleapis.com/mcp', null, true),
]
PROVIDERS[0]!.accounts.push(account(PROVIDERS[0]!, 'default_notion', 'Acme · alex@acme.test'))
PROVIDERS[1]!.accounts.push(account(PROVIDERS[1]!, 'default_linear', 'Acme · alex@acme.test', { status: 'needs_reauth', write: true }))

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
    if ((id === 'slack' || id === 'google') && !p.my_app) return { kind: 'manual', provider: id, options: ['my_app', 'api_key'] }
    const existing = p.accounts[0]
    if (existing) existing.status = 'connected'
    else p.accounts.push(account(p, `default_${p.source ?? p.id}`, 'alex@acme.test', { method: p.my_app ? 'my_app' : 'dcr' }))
    changed()
    return { kind: 'browser', url: `${p.mcp_url.replace(/\/mcp\/?$/, '')}/authorize`, method: p.my_app ? 'my_app' : 'dcr' }
  },
  'accounts.add_custom_mcp': ({ url }) => {
    if (!/^https:\/\//.test(url)) throw new FixtureError('invalid', `invalid MCP url: ${url}`)
    const host = new URL(url).hostname
    STATE.custom.accounts.push({ ...account(PROVIDERS[0]!, `mcp_${host.split('.')[0]}`, host), provider: 'custom', source: null, mcp_url: url })
    changed()
    return { kind: 'browser', url: `https://${host}/authorize`, method: 'dcr' }
  },
  'accounts.remove': ({ account: name }) => {
    find(name)
    for (const p of STATE.providers) p.accounts = p.accounts.filter((a) => a.name !== name)
    STATE.custom.accounts = STATE.custom.accounts.filter((a) => a.name !== name)
    changed()
    return { account: name, removed: true, revoked: true }
  },
  'accounts.set_write': ({ account: name, enabled }) => {
    const a = find(name)
    a.write = enabled
    changed()
    return enabled ? { kind: 'browser', url: `${a.mcp_url ?? ''}/authorize`, method: a.method ?? 'dcr' } : { account: name, write: false }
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
