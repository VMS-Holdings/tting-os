// 고정 자료: settings · workspace · vault · outputs · doctor
import { emitLocal } from '../api'
import type { DoctorCheck, Notice, SettingsView, Vault, Workspace } from '../api-types'
import { EMPTY, iso, TASKS } from './data'
import { FixtureError, type Handlers } from './types'

const changed = (scope: string) => setTimeout(() => emitLocal({ kind: 'changed', data: { scope } }), 0)

const WORKSPACE_NAME = /^[\p{L}\p{N}][\p{L}\p{N} ._-]{0,63}$/u
export const WORKSPACES: Workspace[] = EMPTY
  ? [{ name: 'acme', projects: [] }]
  : [
      { name: 'acme', projects: [{ name: 'ads-billing' }, { name: 'web' }, { name: 'audience' }] },
      { name: 'side', projects: [] },
    ]

export const hasProject = (): boolean => WORKSPACES.some((w) => w.projects.length > 0)

const RAW = `# ~/.tting/config.yml
language: en
theme: system
workspaces:
  - name: acme
    projects:
      - name: web
`

/** Marketplace 상세가 읽는 「tting 에서 실행하기」 */
export const cloudRuns = () => SETTINGS.tting.cloud_runs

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
  providers: { anthropic: { mode: 'cli' } },
  plugins: { repo: 'VMS-Holdings/tting-os-plugin', channel: 'stable', auto_update: true },
  notifications: {
    approval: { app: true, os: true },
    question: { app: true, os: true },
    result: { app: true, os: true },
    mail: { app: true, os: false },
    account: { app: true, os: true },
    work: { app: true, os: false },
    system: { app: true, os: true },
    quiet: { enabled: false, from: '21:00', to: '08:00' },
  },
  shortcuts: { quick_chat: 'Alt+Space', quick_chat_default: 'Alt+Space' },
  knowledge: { skip_issues: ['atlas'] },
  secrets: [{ key: 'providers/anthropic/api_key', kind: 'api_key', set: true }],
  keyring_available: true,
  version: '0.1.0',
  platform: 'macos-arm64',
}

const VAULT_ROOT = '/Users/alex/.tting/vault'
const VAULTS: Vault[] = [
  { name: 'work', title: 'Work knowledge', default: true, path: `${VAULT_ROOT}/work` },
  { name: 'stock', title: 'Stock notes', default: false, path: `${VAULT_ROOT}/stock` },
  { name: 'personal', title: 'Personal notes', default: false, personal: true, path: `${VAULT_ROOT}/personal` },
]

const failDoctor = () => new URLSearchParams(location.search).get('doctor') === 'fail'

function doctor(): DoctorCheck[] {
  const checks: DoctorCheck[] = [
    { group: 'Install', name: 'App version', ok: true, detail: 'tting-os 0.1.0 (latest)' },
    { group: 'Install', name: 'Config file', ok: true, detail: 'Read ~/.tting/config.yml' },
    { group: 'DB', name: 'app.sqlite', ok: true, detail: 'schema v1 · quick_check ok' },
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

const NOTICES: Notice[] = [
  { id: 'N1', kind: 'approval', key: 'server.notice.approval_run', vars: {}, level: 'info', route: { screen: 'rooms', task: '#T1001' }, at: iso(2), read: false },
  { id: 'N2', kind: 'result', key: 'server.notice.run_result', vars: { title: 'Automate ad billing report' }, level: 'info', route: { screen: 'rooms', task: '#T1001', run: 'R4002' }, at: iso(25), read: false },
  { id: 'N3', kind: 'mail', key: 'server.notice.mail_draft_ready', vars: { subject: 'Re: Quote for the Q1 rollout' }, level: 'info', route: { screen: 'mail' }, at: iso(60), read: false },
  { id: 'N4', kind: 'work', key: 'server.notice.job_done', vars: { title: 'Morning summary' }, level: 'ok', route: { screen: 'trigger', tab: 'scheduler' }, at: iso(180), read: true },
]

if (EMPTY) NOTICES.length = 0

export default {
  'notices.list': ({ limit = 30 }) => ({ items: NOTICES.slice(0, limit), unread: NOTICES.filter((n) => !n.read).length }),
  'notices.read': ({ id }) => {
    const hit = NOTICES.filter((n) => !n.read && (!id || n.id === id))
    hit.forEach((n) => (n.read = true))
    if (hit.length) changed('notices')
    return { read: hit.length }
  },
  'workspaces.list': () => ({ items: WORKSPACES }),
  'workspaces.info': () => ({
    items: WORKSPACES.map((w) => {
      const tasks = TASKS.filter((t) => t.workspace === w.name).length
      const chats = w.name === WORKSPACES[0]!.name ? 2 : 0
      return { name: w.name, path: `${SETTINGS.paths.workspace}/${w.name}`, projects: w.projects.length, tasks, chats, live_runs: 0, empty: WORKSPACES.length > 1 && !tasks && !chats && !w.projects.length }
    }),
    default: WORKSPACES[0]!.name,
  }),
  'workspaces.create': ({ name }) => {
    if (!WORKSPACE_NAME.test(name)) throw new FixtureError('invalid', `Use letters, digits, spaces, - _ . for the name: ${name}`)
    if (WORKSPACES.some((w) => w.name === name)) throw new FixtureError('conflict', `A workspace named ${name} already exists.`)
    WORKSPACES.push({ name, projects: [] })
    changed('settings')
    return { name }
  },
  'workspaces.rename': ({ name, to }) => {
    const w = WORKSPACES.find((x) => x.name === name)
    if (!w) throw new FixtureError('not_found', `There is no workspace named ${name}.`)
    if (WORKSPACES.some((x) => x.name === to)) throw new FixtureError('conflict', `A workspace named ${to} already exists.`)
    let tasks = 0
    for (const t of TASKS) {
      if (t.workspace !== name) continue
      tasks++
      t.workspace = to
      if (t.project?.startsWith(`${name}/`)) t.project = `${to}/${t.project.slice(name.length + 1)}`
    }
    w.name = to
    for (const s of ['settings', 'tasks', 'projects', 'folders']) changed(s)
    return { name: to, tasks }
  },
  'workspaces.delete': ({ name }) => {
    const i = WORKSPACES.findIndex((w) => w.name === name)
    if (i < 0) throw new FixtureError('not_found', `There is no workspace named ${name}.`)
    if (WORKSPACES.length === 1 || WORKSPACES[i]!.projects.length || TASKS.some((t) => t.workspace === name)) throw new FixtureError('conflict', `Workspace ${name} cannot be deleted.`)
    WORKSPACES.splice(i, 1)
    changed('settings')
    return { ok: true }
  },
  'settings.get': () => {
    const q = new URLSearchParams(location.search).get('lang')
    return { ...SETTINGS, language: q ?? SETTINGS.language }
  },
  'settings.set': ({ path, value, revision }) => {
    if (revision !== SETTINGS.revision) throw new FixtureError('conflict', 'revision')
    const [head, key] = path.split('.')
    if (head === 'tting' && key) (SETTINGS.tting as Record<string, unknown>)[key] = value
    if (head === 'plugins' && key && SETTINGS.plugins) (SETTINGS.plugins as Record<string, unknown>)[key] = value
    if (path === 'shortcuts.quick_chat') SETTINGS.shortcuts.quick_chat = String(value)
    if (path === 'knowledge.skip_issues') SETTINGS.knowledge.skip_issues = value as string[]
    const [, kind, field] = path.split('.')
    if (head === 'notifications' && kind && field) (SETTINGS.notifications as unknown as Record<string, Record<string, unknown>>)[kind]![field] = value
    SETTINGS.revision = `r-${Date.now()}`
    changed('settings')
    return { revision: SETTINGS.revision }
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
