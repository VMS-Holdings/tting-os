// 고정 자료: 플러그인 (레지스트리 registry-v5 모양 · hello 설치됨 · daily_article 미설치)
import { emitLocal } from '../api'
import type { PluginCatalog, PluginItem, PluginPermissions } from '../api-types'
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
  name: 'Window',
  description: 'Today, tasks, notes, chats, graph, triggers and members.',
  category: 'productivity',
  publisher: 'tting official',
  version: '0.1.0',
  screens: ['today', 'tasks', 'notes', 'rooms', 'graph', 'trigger', 'members'],
}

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

const installed = new Map<string, PluginItem>([['hello', hello()]])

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
  'plugins.frame': ({ id }) => {
    const p = installed.get(id)
    if (!p) throw new FixtureError('not_found', `plugin ${id} is not running`)
    return { id, name: p.name, entry: 'index.html', version: p.version ?? '', dev: false, lang: 'en', dir: 'ltr', locale_messages: {} }
  },
} satisfies Handlers
