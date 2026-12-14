// 고정 자료: settings · workspace · vault · outputs · doctor
import { emitLocal } from '../api'
import type { DoctorCheck, KgSettings, SettingsView, Vault, Workspace } from '../api-types'
import { iso } from './data'
import { FixtureError, type Handlers } from './types'

const changed = (scope: string) => setTimeout(() => emitLocal({ kind: 'changed', data: { scope } }), 0)

const WORKSPACES: Workspace[] = [
  { name: 'acme', projects: [{ name: 'web' }, { name: 'audience' }] },
  { name: 'side', projects: [] },
]

const RAW = `# ~/.tting/config.yml
language: en
theme: system
workspaces:
  - name: acme
    projects:
      - name: web
`

const SETTINGS: SettingsView = {
  raw: RAW,
  revision: 'r-0007',
  paths: { home: '/Users/alex/.tting', config: '/Users/alex/.tting/config.yml', vault: '/Users/alex/.tting/vault', workspace: '/Users/alex/.tting/workspace', logs: '/Users/alex/.tting/logs' },
  dev_home: false,
  language: 'en',
  language_configured: null,
  languages: ['en', 'ja', 'zh-Hans', 'ko', 'es', 'fr', 'pt-BR'],
  theme: 'system',
  tting: { api_url: 'https://api.tting.ai', mcp_url: 'https://mcp.tting.ai/mcp', cloud_runs: true },
  autostart: true,
  ports: { app: 7990, memory: 7991 },
  db: { mode: 'embedded', port: 55432, external: { host: '', port: 5432, user: '', database_prefix: 'tting_os' } },
  providers: { anthropic: { mode: 'cli' } },
  plugins: { repo: 'VMS-Holdings/tting-os-plugin', channel: 'stable', auto_update: true },
  secrets: [{ key: 'providers/anthropic/api_key', kind: 'api_key', set: true }],
  keyring_available: true,
  version: '0.1.0',
  platform: 'macos',
}

const VAULT_ROOT = '/Users/alex/.tting/vault'
const VAULTS: Vault[] = [
  { name: 'work', title: 'Work knowledge', default: true, path: `${VAULT_ROOT}/work` },
  { name: 'stock', title: 'Stock notes', default: false, path: `${VAULT_ROOT}/stock` },
  { name: 'personal', title: 'Personal notes', default: false, personal: true, path: `${VAULT_ROOT}/personal` },
]

const KG: KgSettings = {
  backend: 'postgres',
  neo4j: { uri: 'bolt://127.0.0.1:7689', user: 'neo4j', database: 'neo4j', connected: false },
  indexed_at: iso(240),
}

const failDoctor = () => new URLSearchParams(location.search).get('doctor') === 'fail'

function doctor(): DoctorCheck[] {
  const checks: DoctorCheck[] = [
    { group: 'Install', name: 'App version', ok: true, detail: 'tting-os 0.1.0 (latest)' },
    { group: 'Install', name: 'Config file', ok: true, detail: 'Read ~/.tting/config.yml' },
    { group: 'DB', name: 'Postgres', ok: true, detail: 'Connected to 127.0.0.1:55432 · migrations up to date' },
    { group: 'Servers', name: 'App server', ok: true, detail: ':7990 healthy' },
    { group: 'Servers', name: 'Memory server', ok: true, detail: ':7991 healthy' },
    { group: 'Collection', name: 'Slack auth', ok: true, detail: 'acme workspace' },
    { group: 'Collection', name: 'Linear auth', ok: true, detail: 'acme team' },
    { group: 'Vault', name: 'work sync', ok: true, detail: '3 minutes ago' },
    { group: 'Queue', name: 'Knowledge queue', ok: true, detail: '4 candidates · no backlog' },
  ]
  if (failDoctor()) {
    checks[5] = { group: 'Collection', name: 'Slack auth', ok: false, detail: 'Token has expired', fix: 'tting-os doctor --fix slack' }
  }
  return checks
}

export default {
  'workspaces.list': () => ({ items: WORKSPACES }),
  'settings.get': () => {
    const q = new URLSearchParams(location.search).get('lang')
    return { ...SETTINGS, language: q ?? SETTINGS.language }
  },
  'settings.set': ({ path, value, revision }) => {
    if (revision !== SETTINGS.revision) throw new FixtureError('conflict', 'revision')
    const [head, key] = path.split('.')
    if (head === 'tting' && key) (SETTINGS.tting as Record<string, unknown>)[key] = value
    SETTINGS.revision = `r-${Date.now()}`
    changed('settings')
    return { revision: SETTINGS.revision }
  },
  'settings.kg': () => KG,
  'settings.set_kg': ({ backend, neo4j }) => {
    KG.backend = backend
    if (neo4j) KG.neo4j = { ...KG.neo4j, uri: neo4j.uri, user: neo4j.user, connected: false }
    changed('settings')
    return null
  },
  'settings.test_neo4j': () => {
    if (KG.neo4j) KG.neo4j.connected = true
    return { ok: true, detail: 'Neo4j 5.26 · 1,284 nodes · 3,902 relationships' }
  },
  'settings.sync_neo4j': () => {
    KG.indexed_at = new Date().toISOString()
    return null
  },
  'vault.list': () => ({ items: VAULTS }),
  'vault.save': ({ name, title }) => {
    const v = VAULTS.find((x) => x.name === name)
    if (v) v.title = title ?? v.title
    else VAULTS.push({ name, title: title ?? name, default: false, path: `${VAULT_ROOT}/${name}` })
    changed('vaults')
    return null
  },
  'vault.delete': ({ name }) => {
    const i = VAULTS.findIndex((v) => v.name === name)
    if (i >= 0 && VAULTS[i]!.default) throw new FixtureError('invalid', 'The default vault can\'t be deleted')
    if (i >= 0) VAULTS.splice(i, 1)
    changed('vaults')
    return null
  },
  'vault.set_default': ({ name }) => {
    VAULTS.forEach((v) => (v.default = v.name === name))
    changed('vaults')
    return null
  },
  'vault.check': () => null,
  'doctor.run': () => ({ checks: doctor() }),
} satisfies Handlers
