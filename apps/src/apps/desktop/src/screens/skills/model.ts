// 스킬 화면의 순수 계산: 같은 폴더 합치기 · 디렉토리 묶음 · 안 쓴 순 · 거르기 · 만듦새 등급 · 막대 높이 · 날짜 × 시간 표 (화면 · 시험이 같이 쓴다)
import type { AgentProvider, HubCheck, HubCheckId, HubDay, HubEventFilter, HubKind, HubLibrarySkill, HubMcp, HubSkill, HubUsage, HubUsageDay, HubUsageGrid, InstallState, McpScope, OwnSkill, RoleMember, RoleSetting, RoleSkill, SkillHubProvider, SkillSource } from '../../api-types'
import type { MsgKey } from '../../i18n'
import { AGENTS, inAgentOrder, isAgent, ownsPath } from '../../parts/agents'
import type { Route } from '../../shell/nav'

export type HubTab = 'skills' | 'usage'
export const TABS: readonly HubTab[] = ['skills', 'usage']
/** 탭은 `route.doc`, 연 스킬 · 서버는 `route.key` */
export const tabOf = (r: Pick<Route, 'doc'>): HubTab => (r.doc === 'usage' ? 'usage' : 'skills')
export const hubRoute = (tab: HubTab, key?: string): Route => ({ screen: 'settings', tab: 'skills', ...(tab === 'usage' ? { doc: tab } : {}), ...(key ? { key } : {}) })

const prefixed = (prefix: string) => ({
  key: (id: string): string => `${prefix}${id}`,
  of: (key: string): string | null => (key.startsWith(prefix) ? key.slice(prefix.length) : null),
})
const LIBRARY = prefixed('library:')
export const libraryKey = LIBRARY.key
export const libraryName = LIBRARY.of
/** 이름이 같은 스킬과 서버를 주소에서 가린다 */
const SERVER = prefixed('mcp:')
export const serverKey = SERVER.key
export const serverOf = SERVER.of
/** 역할이 고르는 스킬 */
const ROLE_SKILL = prefixed('role-skill:')
export const roleSkillKey = ROLE_SKILL.key
export const roleSkillOf = ROLE_SKILL.of
/** CLI 의 폴더가 아니라 보관함 · 내 디렉토리에 있는 스킬 */
export const isKept = (key: string): boolean => /^(library|dir):/.test(key)

/** CLI 에서 가져온 것의 두 목록 */
export type CliList = 'skills' | 'mcp'
export const CLI_LISTS: readonly CliList[] = ['skills', 'mcp']

/** 스킬 폴더의 이름. 보관함은 이 이름으로 스킬을 가린다 */
export const folderName = (path: string): string => path.replace(/\/+$/, '').split('/').pop() ?? path

export type ProviderMap = Record<AgentProvider, SkillHubProvider>

/** 서버가 빠뜨린 에이전트는 이 컴퓨터에 없는 것으로 본다 */
export function providerMap(list: SkillHubProvider[] | undefined): ProviderMap {
  const missing = (id: AgentProvider): SkillHubProvider => ({ id, installed: false, skills_dir: null, usage: 'none', token_usage: false })
  const out = Object.fromEntries(AGENTS.map((id) => [id, missing(id)])) as ProviderMap
  for (const p of list ?? []) out[p.id] = p
  return out
}

const ONLY_WHEN_HERE: ReadonlySet<AgentProvider> = new Set(['gemini', 'cursor'])
/** 거르개 칩 · 보관함 칸에 놓는 에이전트: Gemini CLI · Cursor 는 이 컴퓨터에 있을 때만 */
export const shownAgents = (providers: ProviderMap): AgentProvider[] => AGENTS.filter((a) => providers[a].installed || !ONLY_WHEN_HERE.has(a))

/** 사람이 켜야 사용 기록을 남기는 에이전트 */
const ASKS_TO_RECORD: ReadonlySet<AgentProvider> = new Set(['cursor'])
export const asksToRecord = (agents: AgentProvider[]): boolean => agents.some((a) => ASKS_TO_RECORD.has(a))

/** 누적 호출: 에이전트가 스스로 센 수와 기록에서 센 수 중 큰 쪽 */
export const totalCalls = (u: HubUsage): number => Math.max(u.calls, u.lifetime_calls ?? 0)

/** 사용 빈도를 말할 수 있는가: 기록을 남기는 중이거나, 껐어도 전에 남긴 것이 있다 */
export const readsOf = (row: { provider: AgentProvider; usage: HubUsage }, providers: ProviderMap): boolean => providers[row.provider].usage !== 'none' || totalCalls(row.usage) > 0

export interface Use {
  calls_30d: number
  total: number
  last_used: string | null
}
export const useOf = (u: HubUsage): Use => ({ calls_30d: u.calls_30d, total: totalCalls(u), last_used: u.last_used })
const NO_USE: Use = { calls_30d: 0, total: 0, last_used: null }
const at = (iso: string | null): number => (iso ? new Date(iso).getTime() || 0 : 0)
const addUse = (a: Use, b: Use): Use => ({ calls_30d: a.calls_30d + b.calls_30d, total: a.total + b.total, last_used: at(b.last_used) > at(a.last_used) ? b.last_used : a.last_used })
const sumUse = (list: Use[]): Use => list.reduce(addUse, NO_USE)

/** 안 쓴 순: 최근 30일 호출이 적은 것 → 누적이 적은 것 → 마지막 사용이 오래된 것(쓴 적 없는 것이 먼저) */
export const leastUsed = (a: Use, b: Use): number => a.calls_30d - b.calls_30d || a.total - b.total || at(a.last_used) - at(b.last_used)

export type UseState = 'unread' | 'never' | 'stale' | 'active'
/** 쓴 적 없음 · 30일 동안 안 씀 · 쓰는 중. 기록을 읽지 않는 에이전트뿐이면 알 수 없다 */
export const usageState = (use: Use, reads: boolean): UseState => (!reads ? 'unread' : use.total === 0 ? 'never' : use.calls_30d === 0 ? 'stale' : 'active')

/** 같은 폴더(`path`)를 여러 에이전트가 읽으면 한 줄로 합친다 */
export interface SkillLine {
  /** 상세를 여는 key: 그 폴더의 주인 에이전트의 줄 */
  key: string
  skill: HubSkill
  rows: HubSkill[]
  agents: AgentProvider[]
  use: Use
  /** 쓴 토큰의 합. 토큰을 세는 에이전트가 하나도 없으면 null */
  tokens: number | null
  reads: boolean
  enabled: boolean
}

function lineOf(rows: HubSkill[], providers: ProviderMap): SkillLine {
  const sorted = [...rows].sort((a, b) => AGENTS.indexOf(a.provider) - AGENTS.indexOf(b.provider))
  const skill = sorted.find((r) => r.path && ownsPath(r.provider, r.path)) ?? sorted[0]!
  const counted = sorted.filter((r) => providers[r.provider].token_usage)
  return {
    key: skill.key,
    skill,
    rows: sorted,
    agents: inAgentOrder(sorted.map((r) => r.provider)),
    use: sumUse(sorted.map((r) => useOf(r.usage))),
    tokens: counted.length ? counted.reduce((n, r) => n + r.usage.tokens, 0) : null,
    reads: sorted.some((r) => readsOf(r, providers)),
    enabled: sorted.some((r) => r.enabled),
  }
}

export function mergeSkills(skills: HubSkill[], providers: ProviderMap): SkillLine[] {
  const byFolder = new Map<string, HubSkill[]>()
  for (const s of skills) {
    const id = s.path ?? `\0${s.key}`
    byFolder.set(id, [...(byFolder.get(id) ?? []), s])
  }
  return [...byFolder.values()].map((rows) => lineOf(rows, providers))
}

/** 열어 본 key 가 든 줄 (합친 줄의 어느 에이전트 key 로 열어도 같은 줄이다) */
export const lineWith = (lines: SkillLine[], key: string): SkillLine | undefined => lines.find((l) => l.rows.some((r) => r.key === key))

export const isUnusedLine = (l: Pick<SkillLine, 'use' | 'reads'>): boolean => usageState(l.use, l.reads) === 'never'

/** 살펴볼 것의 수: 쓴 적 없는 것 · 30일 동안 안 쓴 것 */
export function reviewCounts(items: { use: Use; reads: boolean }[]): { never: number; stale: number } {
  const count = (state: UseState) => items.filter((i) => usageState(i.use, i.reads) === state).length
  return { never: count('never'), stale: count('stale') }
}

const CHECK_UNITS: Partial<Record<HubCheckId, 'chars' | 'lines'>> = { description_length: 'chars', body_present: 'chars', body_size: 'lines' }

/** 서버는 단위 없는 값만 준다: 글자 수 · 줄 수는 화면이 그 언어의 단위를 붙이고, 이름 · 경로는 그대로 적는다 */
export function checkDetail(c: Pick<HubCheck, 'id' | 'detail'>): { unit: 'chars' | 'lines'; n: number } | { text: string } | null {
  if (c.detail === null || c.detail === '') return null
  const unit = CHECK_UNITS[c.id]
  const n = Number(c.detail)
  return unit && Number.isFinite(n) ? { unit, n } : { text: c.detail }
}

export type ScoreTone = 'good' | 'warn' | 'bad'
export const scoreTone = (score: number): ScoreTone => (score >= 80 ? 'good' : score >= 50 ? 'warn' : 'bad')

export type SkillSort = 'least' | 'most' | 'tokens' | 'score' | 'name'
export const SKILL_SORTS: readonly SkillSort[] = ['least', 'most', 'tokens', 'score', 'name']

export interface HubFilter {
  q: string
  provider: AgentProvider | null
  unused: boolean
  sort: SkillSort
}
export const NO_FILTER: HubFilter = { q: '', provider: null, unused: false, sort: 'least' }
export const isFiltered = (f: HubFilter): boolean => !!f.q.trim() || f.provider !== null || f.unused

const has = (q: string, ...texts: (string | null | undefined)[]): boolean => {
  const needle = q.trim().toLowerCase()
  return !needle || texts.some((t) => t?.toLowerCase().includes(needle))
}
const byName = (a: string, b: string): number => a.localeCompare(b, undefined, { sensitivity: 'base' })
const NO_SCORE = 101

/** 줄을 세우는 값. 묶음은 그 정렬에서 맨 앞에 오는 줄의 값으로 선다 */
interface Ranked {
  use: Use
  tokens: number | null
  score: number | null
  name: string
}
const RANK: Record<SkillSort, (a: Ranked, b: Ranked) => number> = {
  least: (a, b) => leastUsed(a.use, b.use),
  most: (a, b) => leastUsed(b.use, a.use),
  tokens: (a, b) => (b.tokens ?? -1) - (a.tokens ?? -1),
  score: (a, b) => (a.score ?? NO_SCORE) - (b.score ?? NO_SCORE),
  name: (a, b) => byName(a.name, b.name),
}

const rankOfLine = (l: SkillLine): Ranked => ({ use: l.use, tokens: l.tokens, score: l.skill.score, name: l.skill.name })

export function sortLines(lines: SkillLine[], sort: SkillSort): SkillLine[] {
  return [...lines].sort((a, b) => RANK[sort](rankOfLine(a), rankOfLine(b)) || byName(a.skill.name, b.skill.name) || byName(a.key, b.key))
}

export function filterLines(lines: SkillLine[], f: HubFilter): SkillLine[] {
  return lines.filter(
    (l) => (!f.provider || l.agents.includes(f.provider)) && (!f.unused || isUnusedLine(l)) && has(f.q, l.skill.name, l.skill.id, l.skill.description, l.skill.origin, l.skill.dir),
  )
}

/** 디렉토리 하나의 스킬들. 기록에만 있는 것(`dir` 없음)은 마지막 묶음이다 */
export interface SkillGroup {
  dir: string | null
  lines: SkillLine[]
  agents: AgentProvider[]
  label: PlaceLabel | null
  unused: number
}

function groupOf(dir: string | null, lines: SkillLine[], sort: SkillSort): SkillGroup {
  const sorted = sortLines(lines, sort)
  const first = sorted[0]?.skill
  return {
    dir,
    lines: sorted,
    agents: inAgentOrder(sorted.flatMap((l) => l.agents)),
    label: dir && first ? sourceLabel(first.source, first.origin) : null,
    unused: sorted.filter(isUnusedLine).length,
  }
}

/** 묶음끼리는 맨 앞 줄로 견준다(그래서 탭의 첫 줄이 늘 그 정렬의 첫 줄이다). 같으면 쓴 적 없는 줄이 많은 묶음, 그다음 경로 순서 */
export function groupSkills(lines: SkillLine[], sort: SkillSort): SkillGroup[] {
  const byDir = new Map<string | null, SkillLine[]>()
  for (const l of lines) byDir.set(l.skill.dir, [...(byDir.get(l.skill.dir) ?? []), l])
  const head = (g: SkillGroup) => rankOfLine(g.lines[0]!)
  return [...byDir.entries()]
    .map(([dir, list]) => groupOf(dir, list, sort))
    .sort((a, b) => Number(a.dir === null) - Number(b.dir === null) || RANK[sort](head(a), head(b)) || b.unused - a.unused || byName(a.dir ?? '', b.dir ?? ''))
}

const UUID = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g

/** 계정 동기화 폴더의 UUID 마디는 앞 여덟 글자만 보인다. 온전한 경로는 title 과 상세에 있다 */
export const shortDir = (dir: string): string => dir.replace(UUID, (id) => `${id.slice(0, 8)}…`)

export function splitDir(dir: string): [head: string, tail: string] {
  const parts = dir.split('/')
  if (parts.length <= 3) return ['', dir]
  return [`${parts.slice(0, -2).join('/')}/`, parts.slice(-2).join('/')]
}

export const PAGE = 100

/** 접지 않은 묶음을 위에서부터 `limit` 줄까지만 그린다. `left` 는 남은 줄 수 */
export function pageGroups(groups: SkillGroup[], collapsed: ReadonlySet<string>, limit: number): { shown: { group: SkillGroup; lines: SkillLine[] }[]; left: number } {
  let room = limit
  let left = 0
  const shown: { group: SkillGroup; lines: SkillLine[] }[] = []
  for (const group of groups) {
    if (collapsed.has(groupId(group))) {
      shown.push({ group, lines: [] })
      continue
    }
    if (room <= 0) {
      left += group.lines.length
      continue
    }
    const lines = group.lines.slice(0, room)
    room -= lines.length
    left += group.lines.length - lines.length
    shown.push({ group, lines })
  }
  return { shown, left }
}

export const groupId = (g: Pick<SkillGroup, 'dir'>): string => g.dir ?? ''

export const mcpTitle = (m: Pick<HubMcp, 'display' | 'name'>): string => m.display || m.name
/** 켜 두었고 CLI 가 불러오는 서버 */
export const loaded = (m: Pick<HubMcp, 'enabled' | 'status'>): boolean => m.enabled && m.status !== 'unused'

/** 그 에이전트에 지금 연결된 서버. 플러그인이 서버를 둘 넘게 넣으면 플러그인별로 묶는다. 기록에만 남은 서버는 뺀다 */
export function attachedMcp(mcp: HubMcp[], agent: AgentProvider): { own: HubMcp[]; plugins: { name: string; items: HubMcp[] }[]; total: number } {
  const all = mcp
    .filter((m) => m.provider === agent && m.scope !== 'unknown')
    .sort((a, b) => Number(loaded(b)) - Number(loaded(a)) || Number(a.needs_login) - Number(b.needs_login) || byName(mcpTitle(a), mcpTitle(b)))
  const byPlugin = new Map<string, HubMcp[]>()
  for (const m of all) if (m.scope === 'plugin' && m.origin) byPlugin.set(m.origin, [...(byPlugin.get(m.origin) ?? []), m])
  const plugins = [...byPlugin].filter(([, items]) => items.length > 1).map(([name, items]) => ({ name, items }))
  const grouped = new Set(plugins.flatMap((p) => p.items))
  return { own: all.filter((m) => !grouped.has(m)), plugins: plugins.sort((a, b) => byName(a.name, b.name)), total: all.length }
}

export function filterMcp(mcp: HubMcp[], f: HubFilter): HubMcp[] {
  return mcp
    .filter((m) => (!f.provider || m.provider === f.provider) && has(f.q, m.display, m.name, m.target, m.origin, ...m.tools.map((t) => t.name)))
    .sort((a, b) => leastUsed(useOf(a.usage), useOf(b.usage)) || byName(mcpTitle(a), mcpTitle(b)) || byName(a.key, b.key))
}

/** 그 에이전트의 스킬 폴더에 들어 있는가 (내용이 달라도 들어 있는 것이다) */
export const isInstalled = (s: InstallState): boolean => s === 'installed' || s === 'differs'

/** 보관함 · 내 디렉토리: 새로 저장한 것부터 */
export function filterKept(skills: HubLibrarySkill[], q: string): HubLibrarySkill[] {
  return skills.filter((l) => has(q, l.name, l.description, l.origin?.id)).sort((a, b) => at(b.saved_at) - at(a.saved_at) || byName(a.name, b.name))
}

/** 앱 지침의 묶음 순서. 모르는 묶음은 뒤에 온다 */
export const OWN_GROUPS = ['app-sessions', 'delegated-runs', 'batch', 'enrich', 'knowledge', 'skillhub', 'lab', 'agents'] as const
export type OwnGroup = (typeof OWN_GROUPS)[number]
export const isOwnGroup = (s: string): s is OwnGroup => OWN_GROUPS.some((g) => g === s)

/** 역할 지침은 역할 층에서 고친다 */
const ROLES = 'roles'

export function groupOwn(items: OwnSkill[], q: string): { group: string; items: OwnSkill[] }[] {
  const kept = items.filter((s) => s.group !== ROLES && has(q, s.name, s.description, s.group))
  const names = [...new Set([...OWN_GROUPS, ...kept.map((s) => s.group)])]
  return names.map((group) => ({ group, items: kept.filter((s) => s.group === group) })).filter((g) => g.items.length > 0)
}

export function agentCounts(list: CliList, lines: SkillLine[], mcp: HubMcp[]): Record<AgentProvider, number> {
  const hit = (a: AgentProvider) => (list === 'skills' ? lines.filter((l) => l.agents.includes(a)).length : mcp.filter((m) => m.provider === a).length)
  return Object.fromEntries(AGENTS.map((a) => [a, hit(a)])) as Record<AgentProvider, number>
}

/** 사용 기록이 하나라도 있는가 (없고 읽는 중이면 처음 읽는 것이다) */
export const hasUsage = (o: { skills: HubSkill[]; mcp: HubMcp[] }): boolean => [...o.skills, ...o.mcp].some((r) => totalCalls(r.usage) > 0)

/** 이 역할에 넣을 수 있는 스킬: 아직 들어 있지 않은 것 */
export const skillsToAdd = (skills: RoleSkill[], role: RoleSetting): RoleSkill[] => skills.filter((s) => !role.skills.some((m) => m.name === s.name))

/** 찾는 말이 역할에 맞으면 스킬을 다 보이고, 스킬에 맞으면 그 스킬만 보인다 */
export function filterRole(q: string, about: string[], members: RoleMember[], skillText: (name: string) => string): RoleMember[] | null {
  if (!q.trim() || has(q, ...about)) return members
  const hit = members.filter((m) => has(q, m.name, skillText(m.name)))
  return hit.length ? hit : null
}

export type PlaceLabel = { key: MsgKey; name?: string }

/** 직접 넣은 스킬의 `origin`: `.agents` 는 Claude 를 뺀 에이전트가 함께 읽는 폴더, `.claude` 는 Grok 이 읽는 Claude 의 스킬 */
const USER_ORIGINS: Record<string, MsgKey> = { '.agents': 'skillhub.source_shared', '.claude': 'skillhub.source_claude_compat' }

export function sourceLabel(source: SkillSource, origin: string | null): PlaceLabel {
  if (source === 'user') return { key: (origin && USER_ORIGINS[origin]) || 'skillhub.source_user' }
  if ((source === 'plugin' || source === 'project' || source === 'synced') && origin) return { key: `skillhub.source_${source}_named`, name: origin }
  return { key: `skillhub.source_${source}` }
}

export function scopeLabel(scope: McpScope, origin: string | null): PlaceLabel {
  if (scope === 'plugin' || scope === 'project') return sourceLabel(scope, origin)
  return { key: scope === 'unknown' ? 'skillhub.source_unknown' : `skillhub.scope_${scope}` }
}

/** 막대 높이 단계 (0 = 없음). 쓴 날은 아무리 적어도 한 단계는 보인다 */
export const BAR_STEPS = 12
export const barLevel = (value: number, max: number): number => (value <= 0 || max <= 0 ? 0 : Math.max(1, Math.round((value / max) * BAR_STEPS)))

export function chartSummary(days: HubDay[]): { total: number; peak: HubDay | null } {
  let peak: HubDay | null = null
  let total = 0
  for (const d of days) {
    total += d.calls
    if (d.calls > (peak?.calls ?? 0)) peak = d
  }
  return { total, peak }
}

export const USAGE_PERIODS = [7, 30] as const
export type UsagePeriod = (typeof USAGE_PERIODS)[number]

export interface UsageFilter {
  q: string
  /** 앱이 모르는 AI 의 이름일 수도 있다 */
  agent: string | null
  kind: HubKind | null
  days: UsagePeriod
}
export const NO_USAGE_FILTER: UsageFilter = { q: '', agent: null, kind: null, days: 7 }
export const isUsageFiltered = (f: UsageFilter): boolean => !!f.q.trim() || f.agent !== null || f.kind !== null

export const eventFilter = (f: UsageFilter): HubEventFilter => ({ ...(f.q.trim() ? { q: f.q.trim() } : {}), ...(f.agent === null ? {} : { agent: f.agent }), ...(f.kind === null ? {} : { kind: f.kind }) })

/** 표에서 고른 때. `hour` 가 null 이면 그날 전체 */
export interface Slot {
  day: string
  hour: number | null
}
export const slotId = (s: Slot): string => (s.hour === null ? s.day : `${s.day}T${s.hour}`)

export function slotCalls(days: HubUsageDay[], s: Slot): number {
  const d = days.find((x) => x.day === s.day)
  return !d ? 0 : s.hour === null ? d.calls : (d.hours[s.hour] ?? 0)
}

/** 처음 고른 때: 기록이 있는 가장 새 날, 하나도 없으면 오늘 */
export function firstSlot(days: HubUsageDay[]): Slot | null {
  const d = days.find((x) => x.calls > 0) ?? days[0]
  return d ? { day: d.day, hour: null } : null
}

/** 고른 날이 표에 남아 있으면 그대로 (기간을 줄이면 빠질 수 있다) */
export const keptSlot = (days: HubUsageDay[], s: Slot | null): Slot | null => (s && days.some((d) => d.day === s.day) ? s : null)

const LAST_HOUR = 23

/** 표에서 키로 옮겨 갈 때. 날짜 칸은 0시의 왼쪽이다 */
export function stepSlot(days: HubUsageDay[], from: Slot, key: string): Slot | null {
  const row = days.findIndex((d) => d.day === from.day)
  const at = (r: number, hour: number | null): Slot | null => (days[r] ? { day: days[r].day, hour } : null)
  switch (key) {
    case 'ArrowUp':
      return at(row - 1, from.hour)
    case 'ArrowDown':
      return at(row + 1, from.hour)
    case 'ArrowLeft':
      return from.hour === null ? null : at(row, from.hour === 0 ? null : from.hour - 1)
    case 'ArrowRight':
      return from.hour === LAST_HOUR ? null : at(row, from.hour === null ? 0 : from.hour + 1)
    case 'Home':
      return at(row, null)
    case 'End':
      return at(row, LAST_HOUR)
    default:
      return null
  }
}

const HEAT_STEPS = 4
/** 적게 쓴 표에서 한 번 쓴 칸이 끝 단계로 보이지 않게, 가장 많은 시간을 적어도 이만큼으로 본다 */
const HEAT_PEAK_MIN = 16
/** 칸의 진하기 (0 = 없음). 한 시간에 몰린 날이 있어도 나머지가 한 단계로 뭉치지 않게 제곱근으로 나눈다 */
export const heatLevel = (calls: number, peak: number): number => (calls <= 0 ? 0 : Math.min(HEAT_STEPS, Math.ceil(Math.sqrt(calls / Math.max(peak, HEAT_PEAK_MIN)) * HEAT_STEPS)))
export const heatPeak = (days: HubUsageDay[]): number => Math.max(0, ...days.flatMap((d) => d.hours))

/** 사용 기록의 에이전트 칩: 아는 에이전트는 늘 같은 자리에, 다른 AI 는 그 뒤에. 고른 에이전트는 0 이 되어도 남는다 */
export function usageAgents(counted: HubUsageGrid['agents'], picked: string | null): HubUsageGrid['agents'] {
  const list = picked !== null && !counted.some((c) => c.agent === picked) ? [...counted, { agent: picked, calls: 0 }] : counted
  const known = AGENTS.flatMap((a) => list.filter((c) => c.agent === a))
  return [...known, ...list.filter((c) => !isAgent(c.agent))]
}
