import { describe, expect, it } from 'vitest'
import type { AgentProvider, HubLibrarySkill, HubMcp, HubSkill, HubUsage, HubUsageDay, SkillHubProvider } from '../../api-types'
import { ownsPath } from '../../parts/agents'
import {
  agentCounts,
  asksToRecord,
  attachedMcp,
  barLevel,
  chartSummary,
  checkDetail,
  eventFilter,
  filterKept,
  filterLines,
  filterMcp, filterRole,
  firstSlot,
  folderName,
  groupOwn,
  groupSkills,
  hasUsage,
  heatLevel,
  heatPeak,
  hubRoute,
  isFiltered,
  isKept,
  isUsageFiltered,
  keptSlot,
  leastUsed,
  libraryKey,
  libraryName,
  lineWith,
  mergeSkills,
  NO_FILTER,
  NO_USAGE_FILTER,
  pageGroups,
  providerMap,
  readsOf,
  reviewCounts,
  scopeLabel,
  scoreTone,
  serverKey,
  serverOf,
  shownAgents,
  slotCalls,
  slotId,
  sortLines,
  sourceLabel,
  shortDir,
  splitDir,
  stepSlot,
  tabOf,
  usageAgents,
  usageState,
  type Use,
} from './model'

const PROVIDERS: SkillHubProvider[] = [
  { id: 'claude', installed: true, skills_dir: '~/.claude/skills', usage: 'logs', token_usage: true },
  { id: 'agy', installed: true, skills_dir: '~/.gemini/config/skills', usage: 'logs', token_usage: false },
  { id: 'codex', installed: true, skills_dir: '~/.agents/skills', usage: 'logs', token_usage: false },
  { id: 'grok', installed: true, skills_dir: '~/.grok/skills', usage: 'none', token_usage: false },
]
const providers = providerMap(PROVIDERS)

const usage = (calls_30d = 0, calls = calls_30d, last_used: string | null = null, o: Partial<HubUsage> = {}): HubUsage => ({ calls, calls_30d, lifetime_calls: null, last_used, tokens: 0, cache_read: 0, ...o })

function skill(provider: AgentProvider, name: string, dir: string | null, o: Partial<HubSkill> = {}): HubSkill {
  return {
    key: `${provider}:${name}`,
    provider,
    id: name,
    name,
    description: '',
    source: dir ? 'user' : 'unknown',
    origin: null,
    path: dir ? `${dir}/${name}` : null,
    dir,
    enabled: true,
    files: 1,
    lines: 10,
    load_tokens: { description: 10, body: 100 },
    usage: usage(),
    score: 100,
    saved: null,
    removable: true,
    ...o,
  }
}

const use = (calls_30d: number, total: number, last_used: string | null = null): Use => ({ calls_30d, total, last_used })
const names = (lines: { skill: HubSkill }[]) => lines.map((l) => l.skill.name)

describe('안 쓴 순', () => {
  it('최근 30일 호출이 적은 것 → 누적이 적은 것 → 마지막 사용이 오래된 것', () => {
    const list = [use(3, 9, '2026-12-10T00:00:00Z'), use(0, 5, '2026-10-01T00:00:00Z'), use(0, 0), use(0, 5, '2026-08-01T00:00:00Z'), use(0, 2, '2026-11-30T00:00:00Z'), use(3, 4, '2026-12-15T00:00:00Z')]
    expect([...list].sort(leastUsed)).toEqual([list[2], list[4], list[3], list[1], list[5], list[0]])
  })
  it('쓴 적 없는 것이 마지막 사용이 있는 것보다 먼저다', () => {
    expect(leastUsed(use(0, 0), use(0, 0, '2020-01-01T00:00:00Z'))).toBeLessThan(0)
  })
  it('마지막 사용은 시간대가 달라도 때의 순서로 가른다', () => {
    expect(leastUsed(use(0, 1, '2026-12-10T23:00:00-05:00'), use(0, 1, '2026-12-11T01:00:00Z'))).toBeGreaterThan(0)
  })
  it('상태: 기록을 읽지 않음 · 쓴 적 없음 · 30일 동안 안 씀 · 쓰는 중', () => {
    expect([usageState(use(0, 0), false), usageState(use(0, 0), true), usageState(use(0, 4), true), usageState(use(1, 4), true)]).toEqual(['unread', 'never', 'stale', 'active'])
  })
})

describe('같은 폴더 합치기', () => {
  const shared = '~/.agents/skills'
  const rows = [
    skill('grok', 'lint', shared, { usage: usage(0, 0), enabled: false }),
    skill('codex', 'lint', shared, { usage: usage(2, 7, '2026-12-01T00:00:00Z', { tokens: 999 }) }),
    skill('agy', 'lint', shared, { usage: usage(1, 3, '2026-12-09T00:00:00Z'), enabled: false }),
    skill('claude', 'notes', '~/.claude/skills', { usage: usage(4, 10, '2026-12-12T00:00:00Z', { lifetime_calls: 25, tokens: 5000 }), saved: 'same' }),
    skill('grok', 'notes', '~/.claude/skills', { origin: '.claude', removable: false, usage: usage(1, 1, '2026-12-14T00:00:00Z') }),
    skill('claude', 'old', null, { usage: usage(0, 6) }),
    skill('agy', 'old', null),
  ]
  const lines = mergeSkills(rows, providers)
  const line = (name: string, agent?: AgentProvider) => lines.find((l) => l.skill.name === name && (!agent || l.skill.provider === agent))!

  it('같은 path 는 한 줄이고, 폴더가 없는 것은 합치지 않는다', () => {
    expect(lines.map((l) => [l.skill.name, l.agents])).toEqual([
      ['lint', ['agy', 'codex', 'grok']],
      ['notes', ['claude', 'grok']],
      ['old', ['claude']],
      ['old', ['agy']],
    ])
  })
  it('사용 빈도는 더하고 마지막 사용은 가장 늦은 것이다', () => {
    expect(line('lint').use).toEqual({ calls_30d: 3, total: 10, last_used: '2026-12-09T00:00:00Z' })
    expect(line('notes').use).toEqual({ calls_30d: 5, total: 26, last_used: '2026-12-14T00:00:00Z' })
  })
  it('쓴 토큰은 토큰을 세는 에이전트의 것만 더하고, 하나도 없으면 null 이다', () => {
    expect(line('notes').tokens).toBe(5000)
    expect(line('lint').tokens).toBeNull()
  })
  it('하나라도 켜져 있으면 켜진 것이고, 기록을 읽는 에이전트가 하나라도 있으면 읽는 것이다', () => {
    expect(line('lint').enabled).toBe(true)
    expect(line('lint').reads).toBe(true)
    expect(mergeSkills([skill('grok', 'solo', '~/.grok/skills')], providers)[0]).toMatchObject({ enabled: true, reads: false })
    expect(mergeSkills([skill('agy', 'off', shared, { enabled: false })], providers)[0]!.enabled).toBe(false)
  })
  it('상세는 그 폴더의 주인 에이전트로 열고, 주인이 없는 공용 폴더는 첫 에이전트로 연다', () => {
    expect(line('notes').key).toBe('claude:notes')
    expect(line('notes').skill.saved).toBe('same')
    expect(line('lint').key).toBe('agy:lint')
    expect(line('lint').rows.map((r) => r.provider)).toEqual(['agy', 'codex', 'grok'])
  })
  it('합친 줄은 어느 에이전트의 key 로도 찾는다', () => {
    expect(lineWith(lines, 'grok:notes')).toBe(line('notes'))
    expect(lineWith(lines, 'codex:lint')).toBe(line('lint'))
    expect(lineWith(lines, 'claude:none')).toBeUndefined()
  })
})

describe('디렉토리 묶음', () => {
  const A = '~/.claude/skills'
  const B = '~/.claude/plugins/cache/acme/design/1.0.0/skills'
  const C = '~/.agents/skills'
  const D = '~/.gemini/config/skills'
  const rows = [
    skill('claude', 'busy', A, { usage: usage(40, 90, '2026-12-16T00:00:00Z', { tokens: 9000 }), score: 86 }),
    skill('claude', 'stale', A, { usage: usage(0, 5, '2026-09-01T00:00:00Z', { tokens: 100 }), score: 43 }),
    skill('claude', 'never', A, { score: 71 }),
    skill('claude', 'unused', A, { score: 100 }),
    skill('claude', 'design:b', B, { name: 'b', source: 'plugin', origin: 'design', usage: usage(2, 2, '2026-12-02T00:00:00Z', { tokens: 50_000 }) }),
    skill('claude', 'design:a', B, { name: 'a', source: 'plugin', origin: 'design' }),
    skill('agy', 'idle', C, { origin: '.agents' }),
    skill('codex', 'idle', C, { origin: '.agents' }),
    skill('agy', 'twice', D, { usage: usage(2, 2, '2026-12-10T00:00:00Z') }),
    skill('claude', 'gone', null, { usage: usage(0, 3, '2026-06-01T00:00:00Z') }),
  ]
  const lines = mergeSkills(rows, providers)
  const dirs = (sort: Parameters<typeof groupSkills>[1]) => groupSkills(lines, sort).map((g) => g.dir)

  it('묶음은 맨 앞 줄로 견준다: 두 번 쓴 스킬 하나뿐인 묶음은 안 쓴 스킬이 든 묶음보다 뒤다', () => {
    expect(dirs('least')).toEqual([A, C, B, D, null])
    expect(groupSkills(lines, 'least')[0]!.lines[0]!.use.total).toBe(0)
  })
  it('맨 앞 줄이 같으면 쓴 적 없는 줄이 많은 묶음이 먼저고, 그것도 같으면 경로 순서다', () => {
    const [first, second, third] = groupSkills(lines, 'least')
    expect([first!.unused, second!.unused, third!.unused]).toEqual([2, 1, 1])
    expect([second!.dir, third!.dir]).toEqual([C, B])
  })
  it('기록에만 있는 묶음은 늘 맨 끝이다', () => {
    for (const sort of ['least', 'most', 'tokens', 'score', 'name'] as const) expect(dirs(sort).at(-1), sort).toBeNull()
  })
  it('묶음 안도 안 쓴 순이고, 같으면 이름순이다', () => {
    const [user, , design] = groupSkills(lines, 'least')
    expect(names(user!.lines)).toEqual(['never', 'unused', 'stale', 'busy'])
    expect(names(design!.lines)).toEqual(['a', 'b'])
  })
  it('다른 정렬에서도 묶음은 남고, 그 정렬의 맨 앞 줄로 선다', () => {
    expect(dirs('most')).toEqual([A, D, B, C, null])
    expect(dirs('tokens')).toEqual([B, A, C, D, null])
    expect(dirs('score')).toEqual([A, C, B, D, null])
    expect(dirs('name')).toEqual([B, A, C, D, null])
    expect(names(groupSkills(lines, 'score')[0]!.lines)).toEqual(['stale', 'never', 'busy', 'unused'])
    expect(names(groupSkills(lines, 'tokens')[1]!.lines)).toEqual(['busy', 'stale', 'never', 'unused'])
  })
  it('묶음 머리: 읽는 에이전트 · 출처 · 안 쓴 것 수', () => {
    const [user, sharedGroup, design, , records] = groupSkills(lines, 'least')
    expect(sharedGroup).toMatchObject({ agents: ['agy', 'codex'], label: { key: 'skillhub.source_shared' }, unused: 1 })
    expect(design).toMatchObject({ agents: ['claude'], label: { key: 'skillhub.source_plugin_named', name: 'design' }, unused: 1 })
    expect(user).toMatchObject({ label: { key: 'skillhub.source_user' }, unused: 2 })
    expect(records).toMatchObject({ dir: null, label: null, unused: 0 })
  })
  it('살펴볼 것: 쓴 적 없는 줄과 30일 동안 안 쓴 줄을 센다 (기록을 읽지 않는 에이전트뿐인 줄은 빼고)', () => {
    expect(reviewCounts(lines)).toEqual({ never: 4, stale: 2 })
    expect(reviewCounts(filterLines(lines, { ...NO_FILTER, provider: 'agy' }))).toEqual({ never: 1, stale: 0 })
    expect(reviewCounts(mergeSkills([skill('grok', 'x', '~/.grok/skills')], providers))).toEqual({ never: 0, stale: 0 })
  })
  it('거른 뒤 빈 묶음은 없어진다', () => {
    const only = (f: Partial<typeof NO_FILTER>) => groupSkills(filterLines(lines, { ...NO_FILTER, ...f }), 'least')
    expect(only({ provider: 'codex' }).map((g) => g.dir)).toEqual([C])
    expect(only({ unused: true }).map((g) => [g.dir, names(g.lines)])).toEqual([[A, ['never', 'unused']], [C, ['idle']], [B, ['a']]])
    expect(only({ q: 'DESIGN' }).map((g) => g.dir)).toEqual([B])
    expect(only({ q: 'plugins/cache' }).map((g) => g.dir)).toEqual([B])
  })
  it('쓴 적 없는 것만: 기록을 읽지 않는 에이전트뿐인 줄은 빼고 본다', () => {
    const grokOnly = mergeSkills([skill('grok', 'x', '~/.grok/skills')], providers)
    expect(filterLines(grokOnly, { ...NO_FILTER, unused: true })).toEqual([])
  })
  it('줄 정렬은 원래 배열을 바꾸지 않는다', () => {
    const before = names(lines)
    sortLines(lines, 'name')
    expect(names(lines)).toEqual(before)
  })
  it('100줄씩: 접은 묶음은 줄을 쓰지 않고, 넘친 묶음은 잘라 남은 수를 센다', () => {
    const groups = groupSkills(lines, 'least')
    const page = (limit: number, collapsed: string[] = []) => {
      const p = pageGroups(groups, new Set(collapsed), limit)
      return [p.shown.map((s) => s.lines.length), p.left]
    }
    expect(page(100)).toEqual([[4, 1, 2, 1, 1], 0])
    expect(page(6)).toEqual([[4, 1, 1], 3])
    expect(page(6, [A])).toEqual([[0, 1, 2, 1, 1], 0])
    expect(page(3, [C])).toEqual([[3, 0], 5])
    expect(page(100, [''])).toEqual([[4, 1, 2, 1, 0], 0])
  })
  it('긴 경로는 끝의 두 마디를 남기고 앞부분을 줄인다', () => {
    expect(splitDir(A)).toEqual(['', A])
    expect(splitDir(B)).toEqual(['~/.claude/plugins/cache/acme/design/', '1.0.0/skills'])
    expect(splitDir(B).join('')).toBe(B)
  })
  it('경로의 UUID 마디는 앞 여덟 글자만 남긴다', () => {
    const id = 'e1e824fd-7559-4f76-a2a7-7a6049d9c59f'
    expect(shortDir(`~/.claude/plugins/synced/${id}_${id}/${id}/skills`)).toBe('~/.claude/plugins/synced/e1e824fd…_e1e824fd…/e1e824fd…/skills')
    expect(shortDir(A)).toBe(A)
  })
})

describe('MCP · 보관함 · 그 밖', () => {
  const mcp = (provider: AgentProvider, name: string, u: HubUsage, o: Partial<HubMcp> = {}): HubMcp => ({ key: `${provider}:${name}`, provider, name, display: null, transport: 'stdio', target: null, scope: 'user', origin: null, enabled: true, needs_login: false, status: null, issue: null, can_login: false, checking: false, login: null, usage: u, result_tokens: 0, tools: [], ...o })
  const servers = [
    mcp('claude', 'linear', usage(90, 400, '2026-12-16T00:00:00Z'), { display: 'claude.ai Linear', tools: [{ name: 'get_issue', calls: 9 }] }),
    mcp('agy', 'notion', usage()),
    mcp('claude', 'db', usage(0, 8, '2026-11-01T00:00:00Z'), { target: 'npx' }),
    mcp('claude', 'figma', usage(), { display: 'Figma' }),
  ]
  it('MCP 는 묶지 않고 안 쓴 순이다', () => {
    expect(filterMcp(servers, NO_FILTER).map((m) => m.name)).toEqual(['figma', 'notion', 'db', 'linear'])
    expect(filterMcp(servers, { ...NO_FILTER, provider: 'agy' }).map((m) => m.name)).toEqual(['notion'])
    expect(filterMcp(servers, { ...NO_FILTER, q: 'get_iss' }).map((m) => m.name)).toEqual(['linear'])
    expect(filterMcp(servers, { ...NO_FILTER, q: 'NPX' }).map((m) => m.name)).toEqual(['db'])
  })
  it('연결된 서버: 기록에만 있는 것을 빼고, 서버가 둘 넘는 플러그인만 묶는다', () => {
    const plugin = (origin: string, name: string, o: Partial<HubMcp> = {}) => mcp('claude', name, usage(), { scope: 'plugin', origin, ...o })
    const out = attachedMcp([...servers, mcp('claude', 'gone', usage(), { scope: 'unknown' }), plugin('sales', 'crm', { needs_login: true }), plugin('sales', 'mail'), plugin('tting', 'tting'), mcp('claude', 'a-off', usage(), { enabled: false })], 'claude')
    expect(out.own.map((m) => m.name)).toEqual(['linear', 'db', 'figma', 'tting', 'a-off'])
    expect(out.plugins.map((p) => [p.name, p.items.map((m) => m.name)])).toEqual([['sales', ['mail', 'crm']]])
    expect(out.total).toBe(7)
  })
  const lib = (name: string, saved_at: string, installs: Partial<HubLibrarySkill['installs']>): HubLibrarySkill => ({ key: `library:${name}`, name, description: '', saved_at, origin: null, files: 1, load_tokens: { description: 1, body: 1 }, score: null, installs: { claude: 'absent', agy: 'absent', codex: 'unavailable', grok: 'unavailable', gemini: 'unavailable', cursor: 'unavailable', ...installs } })
  const library = [lib('a', '2026-10-01T00:00:00Z', { claude: 'installed' }), lib('b', '2026-12-01T00:00:00Z', { claude: 'differs', agy: 'installed' }), lib('c', '2026-11-01T00:00:00Z', {})]
  it('보관함 · 내 디렉토리는 새로 저장한 것부터, 찾으면 맞는 것만', () => {
    expect(filterKept(library, '').map((l) => l.name)).toEqual(['b', 'c', 'a'])
    expect(filterKept(library, ' C ').map((l) => l.name)).toEqual(['c'])
    expect(library.map((l) => isKept(l.key)).concat(isKept('dir:/srv/skills/x'), isKept('claude:library'))).toEqual([true, true, true, true, false])
  })
  it('앱 지침은 정한 순서로 묶고, 모르는 묶음은 뒤에, 맞는 것이 없는 묶음과 역할 지침은 뺀다', () => {
    const own = (id: string, description = '') => ({ id, group: id.split('/')[0]!, name: id.split('/')[1]!, description, edited: false, custom: false, tokens: 1 })
    const items = [own('new-group/x'), own('batch/prompt-job'), own('app-sessions/rules', 'Chat rules'), own('roles/role-planner'), own('roles/role-designer')]
    expect(groupOwn(items, '').map((g) => [g.group, g.items.length])).toEqual([['app-sessions', 1], ['batch', 1], ['new-group', 1]])
    expect(groupOwn(items, 'chat').map((g) => g.group)).toEqual(['app-sessions'])
  })
  it('역할을 찾으면 스킬을 다 보이고, 스킬을 찾으면 그것만, 맞는 것이 없으면 역할째 뺀다', () => {
    const members = ['pr-workflow', 'qa-report'].map((name) => ({ name, on: true, default: true }))
    const found = (q: string) => filterRole(q, ['developer', '개발'], members, (n) => (n === 'qa-report' ? '실제 화면에서 돌려 봐요' : ''))?.map((m) => m.name)
    expect(found('')).toEqual(['pr-workflow', 'qa-report'])
    expect(found('개발')).toEqual(['pr-workflow', 'qa-report'])
    expect(found('실제 화면')).toEqual(['qa-report'])
    expect(found('없는 말')).toBeUndefined()
  })
  it('거르개 칩의 숫자는 목록마다 센다', () => {
    const lines = mergeSkills([skill('agy', 's', '~/.agents/skills'), skill('codex', 's', '~/.agents/skills'), skill('claude', 't', '~/.claude/skills')], providers)
    expect(agentCounts('skills', lines, servers)).toEqual({ claude: 1, agy: 1, codex: 1, grok: 0, gemini: 0, cursor: 0 })
    expect(agentCounts('mcp', lines, servers)).toEqual({ claude: 3, agy: 1, codex: 0, grok: 0, gemini: 0, cursor: 0 })
  })
  it('사용 기록이 하나도 없으면 처음 읽는 것이다', () => {
    expect(hasUsage({ skills: [skill('claude', 'a', '~/.claude/skills')], mcp: [servers[1]!] })).toBe(false)
    expect(hasUsage({ skills: [], mcp: servers })).toBe(true)
    expect(hasUsage({ skills: [skill('claude', 'a', '~/.claude/skills', { usage: usage(0, 0, null, { lifetime_calls: 2 }) })], mcp: [] })).toBe(true)
  })
  it('규칙 검사의 값: 글자 수 · 줄 수는 단위를 붙일 수로, 이름 · 경로는 글 그대로', () => {
    expect(checkDetail({ id: 'description_length', detail: '126' })).toEqual({ unit: 'chars', n: 126 })
    expect(checkDetail({ id: 'body_present', detail: '4810' })).toEqual({ unit: 'chars', n: 4810 })
    expect(checkDetail({ id: 'body_size', detail: '812' })).toEqual({ unit: 'lines', n: 812 })
    expect(checkDetail({ id: 'name_matches', detail: 'pr_review' })).toEqual({ text: 'pr_review' })
    expect(checkDetail({ id: 'name_matches', detail: '2048' })).toEqual({ text: '2048' })
    expect(checkDetail({ id: 'links_resolve', detail: 'references/template.md' })).toEqual({ text: 'references/template.md' })
    expect(checkDetail({ id: 'body_size', detail: 'many' })).toEqual({ text: 'many' })
    expect(checkDetail({ id: 'frontmatter', detail: null })).toBeNull()
    expect(checkDetail({ id: 'description_when', detail: '' })).toBeNull()
  })
  it('MCP 의 살펴볼 것도 같은 기준으로 센다', () => {
    expect(reviewCounts(servers.map((m) => ({ use: { calls_30d: m.usage.calls_30d, total: m.usage.calls, last_used: m.usage.last_used }, reads: true })))).toEqual({ never: 2, stale: 1 })
  })
  it('만듦새 등급: 80 이상 좋음 · 50~79 보통 · 그 아래 낮음', () => {
    expect([100, 80, 79, 50, 49, 0].map(scoreTone)).toEqual(['good', 'good', 'warn', 'warn', 'bad', 'bad'])
  })
  it('출처 이름', () => {
    expect(sourceLabel('user', null)).toEqual({ key: 'skillhub.source_user' })
    expect(sourceLabel('user', '.agents')).toEqual({ key: 'skillhub.source_shared' })
    expect(sourceLabel('user', '.claude')).toEqual({ key: 'skillhub.source_claude_compat' })
    expect(sourceLabel('plugin', 'design')).toEqual({ key: 'skillhub.source_plugin_named', name: 'design' })
    expect(sourceLabel('synced', 'engineering')).toEqual({ key: 'skillhub.source_synced_named', name: 'engineering' })
    expect(sourceLabel('synced', null)).toEqual({ key: 'skillhub.source_synced' })
    expect(sourceLabel('builtin', null)).toEqual({ key: 'skillhub.source_builtin' })
    expect(sourceLabel('unknown', null)).toEqual({ key: 'skillhub.source_unknown' })
    expect(scopeLabel('connector', null)).toEqual({ key: 'skillhub.scope_connector' })
    expect(scopeLabel('project', 'acme-web')).toEqual({ key: 'skillhub.source_project_named', name: 'acme-web' })
    expect(scopeLabel('unknown', null)).toEqual({ key: 'skillhub.source_unknown' })
  })
  it('탭과 연 것은 주소에 담는다', () => {
    expect([undefined, 'usage', 'setup', 'nope'].map((doc) => tabOf({ doc }))).toEqual(['skills', 'usage', 'skills', 'skills'])
    expect(hubRoute('skills')).toEqual({ screen: 'settings', tab: 'skills' })
    expect(hubRoute('usage', serverKey('claude:github'))).toEqual({ screen: 'settings', tab: 'skills', doc: 'usage', key: 'mcp:claude:github' })
    expect([serverOf('mcp:claude:github'), serverOf('claude:github')]).toEqual(['claude:github', null])
    expect(libraryName(libraryKey('pr-review'))).toBe('pr-review')
    expect(libraryName('claude:pr-review')).toBeNull()
    expect(folderName('~/.claude/skills/pr-review/')).toBe('pr-review')
  })
  it('서버가 빠뜨린 에이전트는 없는 것으로 본다', () => {
    const map = providerMap([PROVIDERS[0]!])
    expect(map.claude.installed).toBe(true)
    expect(map.grok).toEqual({ id: 'grok', installed: false, skills_dir: null, usage: 'none', token_usage: false })
  })
  it('거르는 중인가', () => {
    expect(isFiltered(NO_FILTER)).toBe(false)
    expect(isFiltered({ ...NO_FILTER, sort: 'name' })).toBe(false)
    expect([isFiltered({ ...NO_FILTER, q: ' a ' }), isFiltered({ ...NO_FILTER, provider: 'agy' }), isFiltered({ ...NO_FILTER, unused: true })]).toEqual([true, true, true])
  })
  it('막대 높이: 쓴 날은 한 단계 이상, 가장 많은 날이 끝까지', () => {
    expect([barLevel(0, 40), barLevel(1, 400), barLevel(20, 40), barLevel(40, 40), barLevel(3, 0)]).toEqual([0, 1, 6, 12, 0])
    const days = [{ day: '2026-12-14', calls: 2, tokens: 0 }, { day: '2026-12-15', calls: 7, tokens: 0 }, { day: '2026-12-16', calls: 0, tokens: 0 }]
    expect(chartSummary(days)).toEqual({ total: 9, peak: days[1] })
    expect(chartSummary([days[2]!])).toEqual({ total: 0, peak: null })
  })
})

describe('에이전트 여섯', () => {
  it('Gemini CLI · Cursor 는 이 컴퓨터에 있을 때만 보이고, 나머지 넷은 늘 보인다', () => {
    expect(shownAgents(providerMap([]))).toEqual(['claude', 'agy', 'codex', 'grok'])
    expect(shownAgents(providerMap([{ id: 'cursor', installed: true, skills_dir: null, usage: 'none', token_usage: false }]))).toEqual(['claude', 'agy', 'codex', 'grok', 'cursor'])
  })
  it('`~/.gemini/skills` 는 Gemini CLI 의 폴더고, `~/.gemini` 의 나머지는 Antigravity 의 폴더다', () => {
    const owners = (path: string) => (['claude', 'agy', 'codex', 'grok', 'gemini', 'cursor'] as const).filter((a) => ownsPath(a, path))
    expect(owners('~/.gemini/skills/sql-explain')).toEqual(['gemini'])
    expect(owners('~/.gemini/config/skills/release-notes')).toEqual(['agy'])
    expect(owners('~/.cursor/skills/scaffold')).toEqual(['cursor'])
    expect(owners('~/.agents/skills/lint')).toEqual([])
  })
  it('두 에이전트가 읽는 `~/.gemini/skills` 의 줄은 Gemini CLI 로 열고, Gemini CLI 가 없으면 Antigravity 로 연다', () => {
    const dir = '~/.gemini/skills'
    expect(mergeSkills([skill('agy', 'x', dir), skill('gemini', 'x', dir)], providers)[0]!.key).toBe('gemini:x')
    expect(mergeSkills([skill('agy', 'x', dir)], providers)[0]!.key).toBe('agy:x')
  })
  it('기록을 껐어도 전에 남긴 것이 있으면 사용 빈도를 보인다', () => {
    const off = providerMap([{ id: 'cursor', installed: true, skills_dir: '~/.cursor/skills', usage: 'none', token_usage: false }])
    expect(readsOf({ provider: 'cursor', usage: usage() }, off)).toBe(false)
    expect(readsOf({ provider: 'cursor', usage: usage(0, 3) }, off)).toBe(true)
    expect(readsOf({ provider: 'cursor', usage: usage() }, providerMap([{ ...off.cursor, usage: 'hook' }]))).toBe(true)
  })
  it('켜야 기록이 남는 에이전트는 Cursor 다', () => {
    expect([asksToRecord(['cursor']), asksToRecord(['claude', 'grok'])]).toEqual([true, false])
  })
})

describe('날짜 × 시간 표', () => {
  const row = (day: string, at: Record<number, number> = {}): HubUsageDay => {
    const hours = Array.from({ length: 24 }, (_, h) => at[h] ?? 0)
    return { day, calls: hours.reduce((a, b) => a + b, 0), hours }
  }
  const days = [row('2026-12-17'), row('2026-12-16', { 9: 4, 15: 18 }), row('2026-12-15', { 0: 1 })]
  const slot = (day: string, hour: number | null = null) => ({ day, hour })

  it('처음에는 기록이 있는 가장 새 날이, 하나도 없으면 오늘이 골라진다', () => {
    expect(firstSlot([row('2026-12-18', { 3: 1 }), ...days])).toEqual(slot('2026-12-18'))
    expect(firstSlot(days)).toEqual(slot('2026-12-16'))
    expect(firstSlot([days[0]!])).toEqual(slot('2026-12-17'))
    expect(firstSlot([])).toBeNull()
  })
  it('고른 때는 표에 그 날이 있는 동안 그대로다', () => {
    expect(keptSlot(days, slot('2026-12-15', 3))).toEqual(slot('2026-12-15', 3))
    expect(keptSlot(days.slice(0, 2), slot('2026-12-15', 3))).toBeNull()
    expect(keptSlot(days, null)).toBeNull()
  })
  it('고른 때의 호출 수: 한 시간이거나 그날 전체', () => {
    expect([slotCalls(days, slot('2026-12-16', 15)), slotCalls(days, slot('2026-12-16')), slotCalls(days, slot('2026-12-01'))]).toEqual([18, 22, 0])
  })
  it('화살표로 옮긴다: 날짜 칸은 0시의 왼쪽이고, 끝에서는 멈춘다', () => {
    expect(stepSlot(days, slot('2026-12-16', 15), 'ArrowUp')).toEqual(slot('2026-12-17', 15))
    expect(stepSlot(days, slot('2026-12-16', 15), 'ArrowDown')).toEqual(slot('2026-12-15', 15))
    expect(stepSlot(days, slot('2026-12-16'), 'ArrowDown')).toEqual(slot('2026-12-15'))
    expect(stepSlot(days, slot('2026-12-16', 0), 'ArrowLeft')).toEqual(slot('2026-12-16'))
    expect(stepSlot(days, slot('2026-12-16'), 'ArrowRight')).toEqual(slot('2026-12-16', 0))
    expect(stepSlot(days, slot('2026-12-16', 7), 'Home')).toEqual(slot('2026-12-16'))
    expect(stepSlot(days, slot('2026-12-16', 7), 'End')).toEqual(slot('2026-12-16', 23))
    for (const [from, key] of [[slot('2026-12-17', 4), 'ArrowUp'], [slot('2026-12-15', 4), 'ArrowDown'], [slot('2026-12-16'), 'ArrowLeft'], [slot('2026-12-16', 23), 'ArrowRight'], [slot('2026-12-16', 4), 'a']] as const) expect(stepSlot(days, from, key), key).toBeNull()
  })
  it('진하기: 한 번이라도 쓰면 한 단계 이상, 가장 많은 시간이 끝 단계. 적게 쓴 표의 한 번은 첫 단계다', () => {
    expect(heatPeak(days)).toBe(18)
    expect(heatPeak([])).toBe(0)
    expect([0, 1, 4, 25, 60, 100].map((n) => heatLevel(n, 100))).toEqual([0, 1, 1, 2, 4, 4])
    expect([1, 2, 4, 5, 6].map((n) => heatLevel(n, 6))).toEqual([1, 2, 2, 3, 3])
  })
  it('칸의 이름은 시험과 화면이 같이 쓴다', () => {
    expect([slotId(slot('2026-12-16')), slotId(slot('2026-12-16', 9))]).toEqual(['2026-12-16', '2026-12-16T9'])
  })
  it('거르개는 고른 것만 서버로 보내고, 기간은 거르기로 치지 않는다', () => {
    expect(eventFilter(NO_USAGE_FILTER)).toEqual({})
    expect(eventFilter({ q: ' lin ', agent: 'acme-bot', kind: 'mcp', days: 30 })).toEqual({ q: 'lin', agent: 'acme-bot', kind: 'mcp' })
    expect([isUsageFiltered(NO_USAGE_FILTER), isUsageFiltered({ ...NO_USAGE_FILTER, days: 30 }), isUsageFiltered({ ...NO_USAGE_FILTER, kind: 'skill' })]).toEqual([false, false, true])
  })
  it('에이전트 칩은 늘 같은 순서고, 모르는 AI 는 뒤에, 고른 에이전트는 0 이어도 남는다', () => {
    const counted = [{ agent: 'acme-bot', calls: 9 }, { agent: 'agy', calls: 7 }, { agent: 'claude', calls: 2 }]
    expect(usageAgents(counted, null).map((a) => a.agent)).toEqual(['claude', 'agy', 'acme-bot'])
    expect(usageAgents(counted, 'grok')).toContainEqual({ agent: 'grok', calls: 0 })
    expect(usageAgents([], 'acme-bot')).toEqual([{ agent: 'acme-bot', calls: 0 }])
  })
})
