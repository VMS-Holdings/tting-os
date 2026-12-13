// 고정 자료: settings · workspace · vault · outputs · doctor
import { emitLocal, type SettingsView } from '../api'
import type { DoctorCheck, KgSettings, Output, Vault, Workspace } from '../api-types'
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
  autostart: true,
  ports: { app: 7990, memory: 7991 },
  db: { mode: 'embedded', port: 55432, external: { host: '', port: 5432, user: '', database_prefix: 'tting_os' } },
  providers: { anthropic: { mode: 'cli' } },
  secrets: [{ key: 'providers/anthropic/api_key', kind: 'api_key', set: true }],
  keyring_available: true,
  version: '0.1.0',
  platform: 'macos',
}

const VAULTS: Vault[] = [
  { name: 'work', title: 'window 지식', default: true, retention_days: null, storage: { provider: 's3', bucket: 'example-bucket', region: 'ap-northeast-2', auth: { method: 'aws-cli', profile: 'default' } }, status: { ok: true, at: iso(3) } },
  { name: 'stock', title: '주식 기록', default: false, retention_days: 365, storage: { provider: 's3', bucket: 'example-bucket', region: 'ap-northeast-2' }, status: { ok: true, at: iso(60) } },
  { name: 'personal', title: '개인 메모', default: false, retention_days: 90, storage: null, personal: true, status: { ok: null, at: null } },
]

const KG: KgSettings = {
  backend: 'postgres',
  neo4j: { uri: 'bolt://127.0.0.1:7689', user: 'neo4j', database: 'neo4j', connected: false },
  indexed_at: iso(240),
}

const OUTPUTS: Output[] = [
  { id: 'O6001', target: 'slack', kind: 'slack_dm', task_id: 'T1011', state: 'sent', last_error: null, created_at: iso(88), sent_at: iso(87), summary: '용진님께 DM — Linear 라벨 정리 끝' },
  { id: 'O6002', target: 'linear', kind: 'linear_comment', task_id: 'T1006', state: 'queued', last_error: null, created_at: iso(5), sent_at: null, summary: 'ADS-398 코멘트 — 픽셀 중복 원인 정리' },
  { id: 'O6003', target: 'linear', kind: 'linear_state', task_id: 'T1006', state: 'held', last_error: null, created_at: iso(5), sent_at: null, summary: 'ADS-398 상태 → Done (Done 확인 대기)' },
  { id: 'O6004', target: 'slack', kind: 'slack_dm', task_id: 'T1012', state: 'failed', last_error: 'channel_not_found', created_at: iso(400), sent_at: null, summary: '#ads-report 알림' },
]

const failDoctor = () => typeof location !== 'undefined' && new URLSearchParams(location.search).get('doctor') === 'fail'

function doctor(): DoctorCheck[] {
  const checks: DoctorCheck[] = [
    { group: '설치', name: '앱 버전', ok: true, detail: 'tting-os 0.1.0 (최신)' },
    { group: '설치', name: '설정 파일', ok: true, detail: '~/.tting/config.yml 읽음' },
    { group: 'DB', name: 'Postgres', ok: true, detail: '127.0.0.1:55432 연결됨 · 마이그레이션 최신' },
    { group: '서버', name: '앱 서버', ok: true, detail: ':7990 정상' },
    { group: '서버', name: '메모리 서버', ok: true, detail: ':7991 정상' },
    { group: '수집', name: 'Slack 인증', ok: true, detail: 'acme 워크스페이스' },
    { group: '수집', name: 'Linear 인증', ok: true, detail: 'acme 팀' },
    { group: 'Vault', name: 'work 동기화', ok: true, detail: '3분 전' },
    { group: '대기열', name: '지식 대기열', ok: true, detail: '후보 4건 · 정체 없음' },
  ]
  if (failDoctor()) {
    checks[5] = { group: '수집', name: 'Slack 인증', ok: false, detail: '토큰이 만료됐어요', fix: 'tting-os doctor --fix slack' }
  }
  return checks
}

export default {
  'workspaces.list': () => ({ items: WORKSPACES }),
  'settings.get': () => {
    const q = typeof location !== 'undefined' ? new URLSearchParams(location.search).get('lang') : null
    return { ...SETTINGS, language: q ?? SETTINGS.language }
  },
  'settings.set': ({ revision }) => {
    if (revision !== SETTINGS.revision) throw new FixtureError('conflict', 'revision')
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
    return { ok: true, detail: 'Neo4j 5.26 · 노드 1,284 · 관계 3,902' }
  },
  'settings.sync_neo4j': () => {
    KG.indexed_at = new Date().toISOString()
    return null
  },
  'vault.list': () => ({ items: VAULTS }),
  'vault.save': ({ name, title, retention_days, storage }) => {
    const v = VAULTS.find((x) => x.name === name)
    if (v) Object.assign(v, { title: title ?? v.title, retention_days: retention_days ?? null, storage: storage === undefined ? v.storage : storage })
    else VAULTS.push({ name, title: title ?? name, default: false, retention_days: retention_days ?? null, storage: storage ?? null, status: { ok: null, at: null } })
    changed('vaults')
    return null
  },
  'vault.delete': ({ name }) => {
    const i = VAULTS.findIndex((v) => v.name === name)
    if (i >= 0 && VAULTS[i]!.default) throw new FixtureError('invalid', '기본 vault 는 지울 수 없어요')
    if (i >= 0) VAULTS.splice(i, 1)
    changed('vaults')
    return null
  },
  'vault.set_default': ({ name }) => {
    VAULTS.forEach((v) => (v.default = v.name === name))
    changed('vaults')
    return null
  },
  'vault.sync': ({ name }) => {
    const v = VAULTS.find((x) => x.name === name)
    if (v) v.status = { ok: true, at: new Date().toISOString(), action: 'sync' }
    return null
  },
  'vault.check': () => null,
  'outputs.list': ({ state }) => ({ items: state ? OUTPUTS.filter((o) => o.state === state) : OUTPUTS }),
  'outputs.cancel': ({ id }) => {
    const o = OUTPUTS.find((x) => x.id === id)
    if (o) o.state = 'canceled'
    return null
  },
  'doctor.run': () => ({ checks: doctor() }),
} satisfies Handlers
