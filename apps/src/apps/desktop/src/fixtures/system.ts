// 고정 자료: settings · project 목록 · vault · outputs · doctor
import { emitLocal } from '../api'
import type { DoctorCheck, Notice, SettingsView, Vault } from '../api-types'
import { EMPTY, iso } from './data'
import { FixtureError, type Handlers } from './types'

const changed = (scope: string) => setTimeout(() => emitLocal({ kind: 'changed', data: { scope } }), 0)

/** 설정의 project 이름들 */
export const PROJECTS: { name: string }[] = EMPTY ? [] : [{ name: 'ads-billing' }, { name: 'web' }, { name: 'audience' }]

export const hasProject = (): boolean => PROJECTS.length > 0

const RAW = `# ~/.tting/config.yml
language: en
theme: system
projects:
  - name: web
`

/** Marketplace 상세가 읽는 「tting 에서 실행하기」 */
export const cloudRuns = () => SETTINGS.tting.cloud_runs

export const SETTINGS: SettingsView = {
  raw: RAW,
  revision: 'r-0007',
  paths: { home: '/Users/alex/.tting', config: '/Users/alex/.tting/config.yml', vault: '/Users/alex/.tting/vault', projects: '/Users/alex/.tting/project', logs: '/Users/alex/.tting/logs' },
  dev_home: false,
  language: 'en',
  language_configured: null,
  languages: ['en', 'ja', 'zh-Hans', 'ko', 'es', 'fr', 'pt-BR'],
  theme: 'system',
  tting: { api_url: 'https://api.tting.ai', mcp_url: 'https://mcp.tting.ai/mcp', cloud_runs: true },
  autostart: true,
  ports: { app: 7990, memory: 7991 },
  plugins: { repo: 'VMS-Holdings/tting-os-plugin', channel: 'stable', auto_update: true },
  notifications: {
    approval: { app: true, os: true, tting: false },
    question: { app: true, os: true, tting: false },
    result: { app: true, os: true, tting: true },
    mail: { app: true, os: false, tting: false },
    account: { app: true, os: true, tting: false },
    work: { app: true, os: false, tting: false },
    tting: { app: true, os: true, tting: false },
    system: { app: true, os: true, tting: false },
    quiet: { enabled: false, from: '21:00', to: '08:00' },
    tting_text: false,
  },
  shortcuts: { quick_chat: 'Alt+Space', quick_chat_default: 'Alt+Space' },
  assistant: { name: null, persona: null, look: null, hold: { show_ms: 3000, voice_ms: 3000 }, voice: { enabled: true } },
  knowledge: { skip_issues: ['atlas'] },
  skills: { dirs: EMPTY ? [] : ['/Users/sample/Workspace/team-skills', '/Users/sample/Workspace/old-skills'] },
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
  { id: 'tting:n1', kind: 'tting', key: 'server.notice.tting_message', vars: { title: 'Weekly Release Briefing', body: 'The workflow finished.' }, level: 'info', route: { url: 'https://app.tting.ai/notifications' }, at: iso(90), read: false },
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
    if (path === 'skills.dirs') SETTINGS.skills.dirs = value as string[]
    if (path === 'assistant.name') SETTINGS.assistant.name = String(value).trim() || null
    if (path === 'assistant.persona') SETTINGS.assistant.persona = String(value).trim() || null
    if (path === 'assistant.look') SETTINGS.assistant.look = String(value).trim() || null
    if (path === 'assistant.hold.show_ms') SETTINGS.assistant.hold.show_ms = Number(value)
    if (path === 'assistant.hold.voice_ms') SETTINGS.assistant.hold.voice_ms = Number(value)
    if (path === 'assistant.voice.enabled') SETTINGS.assistant.voice.enabled = value === true
    if (path === 'knowledge.skip_issues') SETTINGS.knowledge.skip_issues = value as string[]
    if (path === 'notifications.tting_text') SETTINGS.notifications.tting_text = Boolean(value)
    const [, kind, field] = path.split('.')
    if (head === 'notifications' && kind && field) (SETTINGS.notifications as unknown as Record<string, Record<string, unknown>>)[kind]![field] = value
    SETTINGS.revision = `r-${Date.now()}`
    changed('settings')
    return { revision: SETTINGS.revision }
  },
  'vault.list': () => ({ items: VAULTS }),
  'doctor.run': () => ({ checks: doctor() }),
} satisfies Handlers
