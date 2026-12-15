// 고정 자료: 플러그인 (레지스트리 registry-v5 모양 · hello 설치됨 · daily_article 미설치)
import { emitLocal } from '../api'
import type { PluginCatalog, PluginGrantState, PluginItem, PluginPermissions, PluginView } from '../api-types'
import { getLang, t, type MsgKey } from '../i18n'
import { ACTION_SCOPES, openMethods } from '../screens/plugins/model'
import WINDOW_MANIFEST from '../../../../plugins/window/plugin.json'
import { PLUGIN_VIEWS } from './data'
import { FixtureError, type Handlers } from './types'

const changed = () => setTimeout(() => emitLocal({ kind: 'changed', data: { scope: 'plugins' } }), 0)
const NONE: PluginPermissions = { network: [], filesystem: ['data'], run: [] }
const DAILY: PluginPermissions = { network: ['*'], filesystem: ['data', 'vault:write'], run: ['edge-tts', 'ffmpeg'] }
const PLATFORMS = ['linux-arm64', 'linux-x64', 'macos-arm64', 'macos-x64', 'windows-x64']

const WINDOW: PluginItem = {
  id: 'window',
  builtin: true,
  installed: true,
  enabled: true,
  active: true,
  name: 'Explorer',
  description: 'Today, tasks, notes, chats, graph, triggers and members.',
  category: 'productivity',
  publisher: 'tting official',
  version: '0.1.0',
  screens: WINDOW_MANIFEST.screens,
}

const WINDOW_SCOPES = WINDOW_MANIFEST.permissions.app
const WINDOW_METHODS = openMethods(WINDOW_SCOPES)
const WINDOW_VIEWS = (slot: string): PluginView[] =>
  WINDOW_MANIFEST.contributes.views
    .filter((v) => v.slot === slot)
    .map((v) => ({ key: `window.${v.id}`, plugin: 'window', id: v.id, builtin: true, label: t(v.label.replace(/^\$t:/, '') as MsgKey), icon: v.icon, order: v.order, replaces: null }))

const hello = (): PluginItem => ({
  id: 'hello',
  name: 'Hello',
  description: 'The smallest tting-os plugin: a greeting command, a screen and an MCP tool.',
  category: 'developer',
  publisher: 'tting official',
  version: '0.1.1',
  installed: true,
  dev: false,
  active: true,
  enabled: true,
  auto_update: true,
  latest: '0.1.1',
  error: null,
  delisted: null,
  needs_consent: null,
  menu: { section: 'tools', label: 'Hello' },
  slots: [],
  ui: 'ui/index.html',
  settings: [
    { key: 'greeting', type: 'text', label: 'Greeting', description: 'Leave empty to use the greeting of your language.', options: [], default: '', maxLength: 40 },
    { key: 'loud', type: 'toggle', label: 'Shout', description: 'Write the greeting in capital letters.', options: [], default: false },
  ],
  values: { greeting: '', loud: false },
  secrets: [],
  methods: ['greet'],
  skills: ['greet'],
  mcp: {
    name: 'hello',
    commands: {
      claude: 'claude mcp add --scope user tting-os-hello -- tting-os plugin-mcp hello',
      codex: 'codex mcp add tting-os-hello -- tting-os plugin-mcp hello',
      gemini: 'gemini mcp add --scope user tting-os-hello tting-os plugin-mcp hello',
      generic: '{"mcpServers":{"tting-os-hello":{"command":"tting-os","args":["plugin-mcp","hello"]}}}',
    },
  },
  permissions: NONE,
  requires: { plugins: [], mcp: [] },
  platforms: PLATFORMS,
})

const FOLDERS_PERMS: PluginPermissions = { network: [], filesystem: ['data'], run: [], app: ['tasks:read', 'tasks:write', 'app.finish', 'app.delete'] }
const folders = (): PluginItem => ({
  ...hello(),
  id: 'folders',
  name: 'Folders',
  description: 'Keep tasks in folders on a desktop, with folder kinds, emoji and an archive.',
  category: 'productivity',
  version: '0.1.2',
  latest: '0.1.2',
  enabled: false,
  active: false,
  superseded: true,
  menu: null,
  ui: null,
  settings: [],
  values: {},
  methods: ['tree'],
  skills: [],
  mcp: null,
  permissions: FOLDERS_PERMS,
})

const installed = new Map<string, PluginItem>([
  ['hello', hello()],
  ['folders', folders()],
])

/** 켜진 외부 플러그인의 보기. `folders` 는 Explorer 폴더 화면이 돼서 보기를 내지 않는다 */
const VIEWS: PluginView[] = []
/** `?seed=views`: Hello 가 화면마다 보기를 하나 더하고, 사람 화면은 원래 보기도 바꾸려 한다 */
const addedViews = (slot: string): PluginView[] => {
  if (!PLUGIN_VIEWS) return []
  const added = { key: `hello.${slot}`, plugin: 'hello', id: 'extra', builtin: false, label: 'Hello view', icon: null, order: 90, replaces: null }
  return slot === 'people.view' ? [added, { ...added, key: 'hello.swap', id: 'swap', label: 'Hello people', replaces: 'window.people' }] : [added]
}
const chosen: Record<string, string> = {}
const grants = new Map<string, PluginGrantState>()
const grantOf = (id: string, scope: string): PluginGrantState =>
  grants.get(`${id}/${scope}`) ?? (ACTION_SCOPES.includes(scope) ? 'screen' : scope.startsWith('memory:') ? 'ask' : 'allow')

const CATALOG: PluginCatalog = {
  items: [
    {
      id: 'daily_article',
      name: 'Daily Article',
      description: 'Turns new posts from the blogs you follow into a short read and a one-minute vertical video in your language.',
      category: 'productivity',
      publisher: 'tting official',
      channel: 'stable',
      latest: '0.1.1',
      size: 3653749,
      available: true,
      platforms: PLATFORMS,
      installed: null,
    },
    {
      id: 'hello',
      name: 'Hello',
      description: 'The smallest tting-os plugin: a greeting command, a screen and an MCP tool.',
      category: 'developer',
      publisher: 'tting official',
      channel: 'stable',
      latest: '0.1.1',
      size: 211423,
      available: true,
      platforms: PLATFORMS,
      installed: '0.1.1',
    },
  ],
  delisted: [],
  registry: { repo: 'VMS-Holdings/tting-os-plugin', serial: 5, generated_at: '2026-12-13T18:38:27Z', fetched_at: '2026-12-14T00:00:00Z', platform: 'macos-arm64', stale: null },
}

const consentOf = (id: string) => `consent-${id}`

export default {
  'plugins.list': () => ({ items: [WINDOW, ...installed.values()], dev: false }),
  'plugins.catalog': () => ({
    ...CATALOG,
    items: CATALOG.items.map((i) => ({ ...i, installed: installed.get(i.id)?.version ?? null })),
  }),
  'plugins.install': ({ id, consent }) => {
    const c = CATALOG.items.find((i) => i.id === id)
    if (!c) throw new FixtureError('not_found', `plugin ${id} is not in the registry`)
    const permissions = id === 'daily_article' ? DAILY : NONE
    if (consent !== consentOf(id))
      return { status: 'consent_required', id, version: c.latest ?? '', name: c.name, permissions, requires: { plugins: [], mcp: [] }, consent: consentOf(id) }
    installed.set(id, { ...hello(), id, name: c.name, description: c.description, category: c.category, version: c.latest, menu: { section: 'tools', label: c.name }, permissions, skills: [], mcp: null, settings: [], values: {} })
    changed()
    return { status: 'installed', id, version: c.latest }
  },
  'plugins.update': ({ id }) => ({ status: 'current', id, version: installed.get(id)?.version ?? null }),
  'plugins.toggle': ({ id, enabled }) => {
    const p = installed.get(id)
    if (p) installed.set(id, { ...p, enabled })
    changed()
    return { ok: true }
  },
  'plugins.auto_update': ({ id, on }) => {
    const p = installed.get(id)
    if (p) installed.set(id, { ...p, auto_update: on })
    changed()
    return { ok: true }
  },
  'plugins.remove': ({ id }) => {
    installed.delete(id)
    changed()
    return { ok: true }
  },
  'plugins.configure': ({ id, key, value }) => {
    const p = installed.get(id)
    if (!p) throw new FixtureError('not_found', id)
    const values = { ...p.values, [key]: value }
    installed.set(id, { ...p, values })
    changed()
    return { id, values, revision: 'r-0008' }
  },
  'plugins.set_secret': () => ({ ok: true }),
  'plugins.delete_secret': () => ({ ok: true }),
  'plugins.mcp_command': ({ id, client }) => ({ command: installed.get(id)?.mcp?.commands[client] ?? '' }),
  'plugins.call': ({ method, args }) => (method === 'greet' ? { text: `Hello, ${(args as { name?: string })?.name ?? 'everyone'}!` } : null),
  'plugins.frame': ({ id, view }) => {
    if (id === 'window')
      return { id, name: WINDOW.name, view: view ?? null, scopes: WINDOW_SCOPES, entry: 'index.html', version: WINDOW.version ?? '', dev: false, lang: new URLSearchParams(location.search).get('lang') ?? getLang(), dir: 'ltr', locale_messages: {}, builtin: true, files: false }
    const p = installed.get(id)
    if (!p) throw new FixtureError('not_found', `plugin ${id} is not running`)
    return { id, name: p.name, view: view ?? null, scopes: p.permissions?.app ?? [], entry: 'index.html', version: p.version ?? '', dev: false, lang: 'en', dir: 'ltr', locale_messages: {} }
  },
  'plugins.views': ({ slot }) => ({
    items: [...WINDOW_VIEWS(slot), ...(slot === 'tasks.view' ? VIEWS.filter((v) => installed.has(v.plugin)) : []), ...addedViews(slot)],
    chosen: { ...chosen },
  }),
  'plugins.choose_view': ({ view, use }) => {
    if (use) chosen[view] = use
    else delete chosen[view]
    changed()
    return { ok: true }
  },
  'plugins.permissions': ({ id }) => {
    const p = installed.get(id)
    if (!p) throw new FixtureError('not_found', `plugin ${id} is not installed`)
    return {
      items: (p.permissions?.app ?? []).map((scope) => ({
        scope,
        action: ACTION_SCOPES.includes(scope),
        state: grantOf(id, scope),
        choices: ACTION_SCOPES.includes(scope) ? (['screen', 'deny'] as const) : (['allow', 'deny'] as const),
        reason: null,
      })),
    }
  },
  'plugins.grant': ({ id, scope, state }) => {
    if (state) grants.set(`${id}/${scope}`, state)
    else grants.delete(`${id}/${scope}`)
    changed()
    return { ok: true }
  },
  'plugins.host_call': async ({ id, method, args }) => {
    if (id !== 'window' || !WINDOW_METHODS.has(method)) throw new FixtureError('forbidden', `plugin ${id}: ${method} is not available in fixture mode`)
    const { fixtureTransport } = await import('./index')
    const env = await fixtureTransport.call(method, args)
    if (!env.ok) throw new FixtureError(env.error.code, env.error.message)
    return env.value
  },
} satisfies Handlers
