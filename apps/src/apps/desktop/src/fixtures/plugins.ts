// 고정 자료: 플러그인 (레지스트리 registry-v5 모양 · hello 설치됨 · daily_article 미설치)
import type { PluginAbout, PluginCatalog, PluginGrantState, PluginItem, PluginPermissions, PluginView } from '../api-types'
import { getLang, t, type MsgKey } from '../i18n'
import { ACTION_SCOPES, openMethods } from '../screens/plugins/model'
import WINDOW_MANIFEST from '../../../../plugins/window/plugin.json'
import { PLUGIN_VIEWS } from './data'
import { FixtureError, type Handlers } from './types'
import { changed } from './changed'

const NONE: PluginPermissions = { network: [], filesystem: ['data'], run: [] }
const DAILY: PluginPermissions = { network: ['*'], filesystem: ['data', 'vault:write'], run: ['edge-tts', 'ffmpeg'] }
const PLATFORMS = ['linux-arm64', 'linux-x64', 'macos-arm64', 'macos-x64', 'windows-x64']

const WINDOW_SCOPES = WINDOW_MANIFEST.permissions.app
const WINDOW_METHODS = openMethods(WINDOW_SCOPES)
const WINDOW_VIEWS = (slot: string): PluginView[] =>
  WINDOW_MANIFEST.contributes.views
    .filter((v) => v.slot === slot)
    .map((v) => ({ key: `window.${v.id}`, plugin: 'window', id: v.id, builtin: true, label: t(v.label.replace(/^\$t:/, '') as MsgKey), icon: v.icon, order: v.order, replaces: null }))

const hello = (): PluginItem => ({
  id: 'hello',
  name: 'Hello',
  description: 'The smallest tting-task-manager plugin: a greeting command, a screen and an MCP tool.',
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
      claude: 'claude mcp add --scope user tting-task-manager-hello -- tting-task-manager plugin-mcp hello',
      codex: 'codex mcp add tting-task-manager-hello -- tting-task-manager plugin-mcp hello',
      gemini: 'gemini mcp add --scope user tting-task-manager-hello tting-task-manager plugin-mcp hello',
      generic: '{"mcpServers":{"tting-task-manager-hello":{"command":"tting-task-manager","args":["plugin-mcp","hello"]}}}',
    },
  },
  permissions: NONE,
  requires: { plugins: [], mcp: [] },
  platforms: PLATFORMS,
})

const installed = new Map<string, PluginItem>([['hello', hello()]])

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
      about: true,
      size: 3653749,
      available: true,
      platforms: PLATFORMS,
      installed: null,
    },
    {
      id: 'hello',
      name: 'Hello',
      description: 'The smallest tting-task-manager plugin: a greeting command, a screen and an MCP tool.',
      category: 'developer',
      publisher: 'tting official',
      channel: 'stable',
      latest: '0.1.1',
      about: true,
      size: 211423,
      available: true,
      platforms: PLATFORMS,
      installed: '0.1.1',
    },
  ],
  delisted: [],
  registry: { repo: 'VMS-Holdings/tting-task-manager-plugin', serial: 5, generated_at: '2026-12-13T18:38:27Z', fetched_at: '2026-12-14T00:00:00Z', platform: 'macos-arm64', stale: null },
}

/** 소개 그림 자리: 이름과 밝기를 적은 그림 */
export const samplePicture = (label: string, hue: number): string =>
  `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 600"><rect width="960" height="600" fill="hsl(${hue} 45% 62%)"/><text x="480" y="320" font-family="sans-serif" font-size="56" fill="white" text-anchor="middle">${label}</text></svg>`)}`

const ABOUT: Record<string, PluginAbout> = {
  hello: {
    icon: 'hand',
    screens: [{ image: 'greet', title: 'Greeting', body: 'Type a name and it says hello.' }],
    good: [],
    steps: [{ image: 'step-greet', title: 'Type a name', body: 'Press Greet to see the greeting.' }],
    flow: null,
  },
  daily_article: {
    icon: 'newspaper',
    screens: [
      { image: 'list', title: 'List', body: 'New posts pile up as short videos.' },
      { image: 'read', title: 'Read', body: 'A summary and a short read.' },
      { image: 'video', title: 'Video', body: 'The key points as scenes.' },
    ],
    good: [
      { image: 'good-read', title: 'Read it in your language', body: 'Posts in other languages too.' },
      { image: 'good-video', title: 'Or watch it', body: 'About a minute each.' },
      { image: 'good-auto', title: 'Every morning', body: 'It checks the blogs for you.' },
    ],
    steps: [
      { image: 'step-add', title: 'Add a blog', body: 'Paste its address.' },
      { image: 'step-list', title: 'Pick a post', body: 'New ones arrive every morning.' },
      { image: 'step-save', title: 'Keep what matters', body: 'Save it to your vault.' },
    ],
    flow: {
      from: [{ title: 'Blog address', body: 'With an RSS feed' }],
      work: [{ title: 'Checks for new posts' }, { title: 'Rewrites them in short', ai: true }, { title: 'Makes a video' }],
      to: [{ title: 'Short read' }, { title: 'One-minute video', body: 'MP4' }],
    },
  },
}

const consentOf = (id: string) => `consent-${id}`

export default {
  'plugins.list': () => ({ items: [...installed.values()], dev: false }),
  'plugins.catalog': () => ({
    ...CATALOG,
    items: CATALOG.items.map((i) => ({ ...i, installed: installed.get(i.id)?.version ?? null })),
  }),
  'plugins.about': ({ id }) => ABOUT[id] ?? null,
  'plugins.about_image': ({ id, name }) => ({ url: samplePicture(`${id} · ${name}`, name.endsWith('dark') ? 260 : 20) }),
  'plugins.install': ({ id, consent }) => {
    const c = CATALOG.items.find((i) => i.id === id)
    if (!c) throw new FixtureError('not_found', `plugin ${id} is not in the registry`)
    const permissions = id === 'daily_article' ? DAILY : NONE
    if (consent !== consentOf(id))
      return { status: 'consent_required', id, version: c.latest ?? '', name: c.name, permissions, requires: { plugins: [], mcp: [] }, consent: consentOf(id) }
    installed.set(id, { ...hello(), id, name: c.name, description: c.description, category: c.category, version: c.latest, menu: { section: 'tools', label: c.name }, permissions, skills: [], mcp: null, settings: [], values: {} })
    changed('plugins')
    return { status: 'installed', id, version: c.latest }
  },
  'plugins.update': ({ id }) => ({ status: 'current', id, version: installed.get(id)?.version ?? null }),
  'plugins.toggle': ({ id, enabled }) => {
    const p = installed.get(id)
    if (p) installed.set(id, { ...p, enabled })
    changed('plugins')
    return { ok: true }
  },
  'plugins.auto_update': ({ id, on }) => {
    const p = installed.get(id)
    if (p) installed.set(id, { ...p, auto_update: on })
    changed('plugins')
    return { ok: true }
  },
  'plugins.remove': ({ id }) => {
    installed.delete(id)
    changed('plugins')
    return { ok: true }
  },
  'plugins.configure': ({ id, key, value }) => {
    const p = installed.get(id)
    if (!p) throw new FixtureError('not_found', id)
    const values = { ...p.values, [key]: value }
    installed.set(id, { ...p, values })
    changed('plugins')
    return { id, values, revision: 'r-0008' }
  },
  'plugins.set_secret': () => ({ ok: true }),
  'plugins.delete_secret': () => ({ ok: true }),
  'plugins.call': ({ method, args }) => (method === 'greet' ? { text: `Hello, ${(args as { name?: string })?.name ?? 'everyone'}!` } : null),
  'plugins.frame': ({ id, view }) => {
    if (id === 'window')
      return { id, name: 'Explorer', view: view ?? null, scopes: WINDOW_SCOPES, entry: 'index.html', version: '0.1.0', dev: false, lang: new URLSearchParams(location.search).get('lang') ?? getLang(), dir: 'ltr', locale_messages: {}, builtin: true, files: false }
    const p = installed.get(id)
    if (!p) throw new FixtureError('not_found', `plugin ${id} is not running`)
    return { id, name: p.name, view: view ?? null, scopes: p.permissions?.app ?? [], entry: 'index.html', version: p.version ?? '', dev: false, lang: 'en', dir: 'ltr', locale_messages: {} }
  },
  'plugins.views': ({ slot }) => ({
    items: [...WINDOW_VIEWS(slot), ...addedViews(slot)],
    chosen: { ...chosen },
  }),
  'plugins.choose_view': ({ view, use }) => {
    if (use) chosen[view] = use
    else delete chosen[view]
    changed('plugins')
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
    changed('plugins')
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
