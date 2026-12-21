// 고정 자료: app.* (search/notes/timeline 제외) + knowledge 중복 검사 · 대기 지식
import type { AgendaItem, DuplicateCheck, Item, ItemActivity, JudgedDuplicate, KnowledgeCandidate, KnowledgeConflict, Run, Session, TaskDraft, TaskOrigin, TaskStatus } from '../api-types'
import { connections } from './accounts'
import { CLIS } from './clis'
import { CONNECTIONS, day, EMPTY, findTask, iso, MANY, MEMOS, newId, PEOPLE, RUNS, SESSIONS, stopRun, TASKS, WAITING } from './data'
import { hasProject } from './system'
import { receivedMail } from './mail'
import { noteMadeTask, notePageOfTask, noteTaskRefs, noteTitle } from './note'
import { FixtureError, type Handlers } from './types'
import { changed } from './changed'


// 되돌리기용 직전 상태
const snapshots = new Map<string, { item: Item; where: 'tasks' | 'memos'; index: number }>()
// 할 일과 함께 지운 대화 · Run, 일반 대화로 남긴 대화
const gone = new Map<string, { runs: Run[]; rooms: Session[]; left: Session[] }>()
const activity = new Map<string, ItemActivity[]>()
type Via = { _via?: { plugin?: string; origin?: 'screen' | 'process' } }
function log(ref: string, action: ItemActivity['action'], args: unknown, detail: ItemActivity['detail'] = {}) {
  const v = (args as Via)._via
  const e: ItemActivity = { action, actor: v?.plugin ? `plugin:${v.plugin}` : 'app', actor_name: v?.plugin === 'folders' ? 'Folders' : null, origin: v?.plugin ? (v.origin ?? 'screen') : null, detail, at: iso(0) }
  const id = ref.replace(/^#/, '')
  activity.set(id, [e, ...(activity.get(id) ?? [])])
}
/** 첫 할 일은 플러그인 출처가 보이게 이력을 깔아 둔다 */
function seeded(item: Item): ItemActivity[] {
  const base: ItemActivity[] = [{ action: 'create', actor: 'app', origin: null, detail: {}, at: item.created_at ?? iso(4320) }]
  if (item.id !== TASKS[0]?.id) return base
  return [
    { action: 'memo', actor: 'plugin:folders', actor_name: 'Folders', origin: 'process', detail: { memo: '#M900', title: 'Ask design about the empty state' }, at: iso(1) },
    { action: 'report', actor: 'agent', origin: null, detail: { kind: 'progress' }, at: iso(8) },
    { action: 'move', actor: 'plugin:folders', actor_name: 'Folders', origin: 'screen', detail: { from: 'todo', to: 'in_progress' }, at: iso(3) },
    { action: 'update', actor: 'plugin:folders', actor_name: 'Folders', origin: 'process', detail: { fields: ['tags'] }, at: iso(12) },
    { action: 'update', actor: 'agent', origin: null, detail: { fields: ['body', 'due'] }, at: iso(60) },
    ...base,
  ]
}
// 새 할 일의 정리 흉내. 주소에 `?tidy=ok` · `?tidy=fail`(첫 번만 실패)이 있을 때만 한다
const TIDY = typeof location === 'undefined' ? null : new URLSearchParams(location.search).get('tidy')
const TIDY_MS = 1500
const typed = new Map<string, { title: string | null; body: string | null; text: string }>()
function tidyLater(id: string, ok: boolean) {
  setTimeout(() => {
    const index = TASKS.findIndex((t) => t.id === id)
    const cur = TASKS[index]
    const from = typed.get(id)
    if (!cur || !from) return
    const { tidy: _tidy, ...meta } = cur.meta
    if (!ok) TASKS[index] = { ...cur, meta: { ...meta, tidy: { state: 'failed', error: 'Not logged in' } } }
    else {
      const title = cur.title === from.title
      const body = (cur.body ?? '') === (from.body ?? '')
      TASKS[index] = { ...cur, meta, ...(title ? { title: 'Tidied title' } : {}), ...(body ? { body: `## Goal\n\nWhat this is for.\n\n## What I wrote\n\n${from.text}` } : {}) }
      log(cur.ref, 'update', {}, { tidy: true, fields: [...(title ? ['title'] : []), ...(body ? ['body'] : [])] })
    }
    changed('tasks')
  }, TIDY_MS)
}
/** 만든 할 일을 기다리게 한다 */
function tidyNew(item: Item, text?: string): Item {
  if (!TIDY) return item
  typed.set(item.id, { title: item.title, body: item.body, text: text ?? item.body ?? item.title ?? '' })
  tidyLater(item.id, TIDY !== 'fail')
  return { ...item, meta: { ...item.meta, tidy: { state: 'waiting', error: null } } }
}

const decisions = new Map<string, { action: 'tomorrow' | 'date' | 'today' | 'ignore'; until: string | null }>()

function locate(ref: string): { list: Item[]; where: 'tasks' | 'memos'; index: number } {
  const id = ref.replace(/^#/, '')
  let index = TASKS.findIndex((t) => t.id === id)
  if (index >= 0) return { list: TASKS, where: 'tasks', index }
  index = MEMOS.findIndex((t) => t.id === id)
  if (index >= 0) return { list: MEMOS, where: 'memos', index }
  index = WAITING.findIndex((t) => t.id === id)
  if (index >= 0) return { list: WAITING, where: 'tasks', index }
  throw new FixtureError('not_found', `task ${ref} not found`)
}

function snapshot(ref: string) {
  const { list, where, index } = locate(ref)
  snapshots.set(ref.replace(/^#/, ''), { item: structuredClone(list[index]!), where, index })
}

const hidden = (t: Item) => {
  const d = decisions.get(t.id)
  return d && (d.action === 'ignore' || d.action === 'tomorrow' || d.action === 'date')
}

// 지식 대기열

export const CANDIDATES: KnowledgeCandidate[] = [
  {
    id: 'K5001',
    type: 'policy',
    title: 'Ad billing aggregation cutoff is midnight UTC',
    body: 'The billing batch aggregates the previous day\'s impressions as of 00:00 UTC. Using local time shifts the window and double-counts the boundary hour.',
    topic: 'Ad billing',
    person: 'sam',
    tier: 'short',
    status: 'candidate',
    sources: [{ title: 'Slack #ads-billing thread', url: 'https://acme.slack.com/archives/C02/p1701' }],
    created_at: iso(90),
  },
  {
    id: 'K5002',
    type: 'system',
    title: 'The ads-billing batch runs in the Airflow ads_daily DAG',
    body: 'The ads_daily DAG runs the billing query every day at 01:30 UTC.',
    topic: 'Ad billing',
    person: null,
    tier: 'short',
    status: 'candidate',
    sources: [{ title: 'acme/ads-billing README', url: 'https://github.com/acme/ads-billing' }],
    created_at: iso(240),
  },
]

if (MANY)
  for (let n = CANDIDATES.length + 1; n <= 100; n++)
    CANDIDATES.push({ ...CANDIDATES[n % 2]!, id: `K5${String(n).padStart(3, '0')}`, title: `Collected fact ${n} about the ads billing pipeline`, created_at: iso(240 + n * 30) })
if (EMPTY) CANDIDATES.length = 0

/** 7일 넘게 기다린 후보 — 오래된 것부터. Check 칸의 「모두 보관」 */
const STALE: KnowledgeCandidate[] = MANY
  ? [1, 2, 3].map((n) => ({ ...CANDIDATES[n % 2]!, id: `K4${String(n).padStart(3, '0')}`, title: `Fact ${n} still unconfirmed after a week`, created_at: iso(60 * 24 * (11 - n)) }))
  : []

export const CONFLICTS: KnowledgeConflict[] = [
  {
    id: 'C6001',
    fact_key: 'logs.impressions.retention',
    title: 'Impression log retention period',
    a: { value: '90 days', source: 'Notion data retention policy', at: day(-120) },
    b: { value: '180 days', source: 'Slack #infra (Sarah Brooks)', at: day(-3) },
  },
  {
    id: 'C6002',
    fact_key: 'report.weekly.day',
    title: 'Weekly performance email send day',
    a: { value: 'Monday morning', source: 'Linear ADS-388', at: day(-40) },
    b: { value: 'Friday afternoon', source: 'Slack #agency-shared reply', at: day(-1) },
  },
  {
    id: 'C6003',
    fact_key: 'billing.currency',
    title: 'Billing currency',
    a: { value: 'KRW', source: 'Finance team doc', at: day(-200) },
    b: { value: 'KRW with USD alongside', source: 'Slack #ads-global', at: day(-5) },
  },
]

if (EMPTY) CONFLICTS.length = 0

// 중복 검사 (간단한 어휘 겹침)

const words = (s: string) =>
  s
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s]/gu, ' ')
    .split(/\s+/)
    .filter((w) => w.length >= 2)

function similarity(a: string, b: string): number {
  const A = new Set(words(a))
  const B = new Set(words(b))
  if (!A.size || !B.size) return 0
  let hit = 0
  for (const w of A) if ([...B].some((x) => x.includes(w) || w.includes(x))) hit++
  return hit / Math.max(A.size, Math.min(B.size, A.size + 2))
}

function checkDuplicate(title: string): DuplicateCheck {
  const scored = [...TASKS, ...WAITING]
    .map((t) => ({ t, score: Math.min(1, similarity(title, t.title ?? '') * 1.15) }))
    .filter((x) => x.score >= 0.42)
    .sort((a, b) => b.score - a.score)
    .slice(0, 3)
  const top = scored[0]
  let verdict: DuplicateCheck['verdict'] = 'new'
  if (top) {
    const done = top.t.status === 'done'
    if (top.score >= 0.82) verdict = done ? 'follow_up' : 'duplicate'
    else if (top.score >= 0.55) verdict = done ? 'follow_up' : 'ambiguous'
    else verdict = 'subtask'
  }
  return {
    verdict,
    needsLlmJudge: !!top && top.score < 0.82 && top.score >= 0.55,
    matches: scored.map(({ t, score }) => ({
      id: t.id,
      ref: t.ref,
      title: t.title ?? '',
      status: t.status ?? 'todo',
      score: Math.round(score * 100) / 100,
      channels: (score > 0.6 ? { lexical: Math.round(score * 100) / 100, semantic: 0.7 } : { lexical: Math.round(score * 100) / 100 }) as Record<string, number>,
      ccmPenalty: 0,
      reason: score >= 0.82 ? 'Titles are nearly identical' : 'Topic and key terms overlap',
    })),
  }
}

// 스크럼

function scrumText(kind: 'morning' | 'evening'): string {
  const doing = TASKS.filter((t) => t.status === 'in_progress' && t.meta.person === 'alex')
  const todo = TASKS.filter((t) => t.status === 'todo' && t.meta.person === 'alex')
  const done = TASKS.filter((t) => t.status === 'done' && t.meta.person === 'alex')
  if (kind === 'morning')
    return [
      '*Today*',
      ...doing.map((t) => `• ${t.title} (in progress)`),
      ...todo.slice(0, 3).map((t) => `• ${t.title}`),
      '*Blockers*',
      '• Waiting on partner billing data',
    ].join('\n')
  return ['*Done today*', ...done.map((t) => `• ${t.title}`), ...doing.map((t) => `• ${t.title} — still in progress`), '*Tomorrow*', ...todo.slice(0, 2).map((t) => `• ${t.title}`)].join('\n')
}

/** 손으로 고친 스크럼: `<handle>:<kind>` → 글 */
const SAVED_SCRUM = new Map<string, string>()
const savedScrum = (handle: string, kind: 'morning' | 'evening') => SAVED_SCRUM.get(`${handle}:${kind}`)

const inWorkspace = (t: Item, ws: string | undefined) => !ws || t.workspace === ws

/** 노트는 지금 경로로 고치고, 페이지가 없어졌으면 gone (서버와 같다) */
function originOf(item: Item): TaskOrigin | null {
  const o = item.meta.origin as TaskOrigin | undefined
  if (!o) return null
  if (o.kind !== 'note') return o
  const path = notePageOfTask(item.ref)
  return path ? { ...o, key: path } : { ...o, gone: true }
}

/** 명부에 있는 사람만 담당으로 둔다 (서버와 같다) */
function person(raw: string): string {
  const h = raw.trim().replace(/^@/, '')
  if (!PEOPLE.some((p) => p.handle === h)) throw new FixtureError('invalid', `unknown person: ${h}`)
  return h
}

const isRequest = (t: Item) => (t.status === 'todo' || t.status === 'backlog') && t.source !== 'app' && !decisions.has(t.id)

/** 밖에서 들어와 아직 정하지 않은 할 일 (할 일 화면의 「요청」과 오늘 화면 「내 차례」가 같이 쓴다) */
export const requestsIn = (workspace: string | undefined): Item[] => TASKS.filter((t) => inWorkspace(t, workspace) && isRequest(t))

const TODO_SHOWN = 7
const URGENCY = ['urgent', 'high', 'medium', 'low', 'none']

/** 서버 `todo_list`: 오늘 하기로 한 것, 기한이 오늘이거나 지난 것, 진행 중, 그다음 우선순위 순 */
function todo(workspace: string | undefined): { items: Item[]; total: number } {
  const group = (t: Item) => (t.due && t.due <= day(0) ? 0 : t.status === 'in_progress' ? 1 : 2)
  const key = (t: Item) => [decisions.get(t.id)?.action === 'today' ? 0 : 1, group(t), URGENCY.indexOf(t.priority_level ?? 'none'), t.due ?? '9']
  const list = TASKS.filter((t) => t.meta.person === 'alex' && !hidden(t) && inWorkspace(t, workspace) && (t.status === 'todo' || t.status === 'in_progress')).sort((a, b) => {
    const [ka, kb] = [key(a), key(b)]
    const at = ka.findIndex((v, i) => v !== kb[i])
    return at < 0 ? 0 : ka[at]! < kb[at]! ? -1 : 1
  })
  return { items: list.slice(0, TODO_SHOWN), total: list.length }
}

const at = (hour: number, minute = 0) => {
  const d = new Date()
  d.setHours(hour, minute, 0, 0)
  return d.toISOString()
}
const event = (title: string, start: string, end: string, o: Partial<AgendaItem> = {}): AgendaItem => ({ title, start, end, all_day: false, location: null, calendar: 'Team schedule', url: null, people: [], more_people: 0, ...o })
const AGENDA: AgendaItem[] = EMPTY
  ? []
  : [
      event('Team scrum', at(10, 30), at(10, 45)),
      event('Q1 planning', at(14), at(15), { people: ['Sarah Brooks', 'Mike Jensen'], location: 'Room 3F' }),
      event('Billing deploy check', at(17), at(17, 30)),
    ]

let setupClosed = false

const handlers = {
  'app.today': ({ workspace }) => ({
    todo: todo(workspace),
    waiting: WAITING.filter((t) => inWorkspace(t, workspace)),
    scrum: { morning: savedScrum('alex', 'morning') ?? (EMPTY ? null : scrumText('morning')), evening: savedScrum('alex', 'evening') ?? null },
  }),

  'app.agenda': () => ({ day: day(0), items: AGENDA, connected: connections().some((c) => c.accounts.some((a) => a.caps.includes('cal_read'))), memory: true }),

  'app.setup': () => {
    const ready = CLIS.find((c) => c.signed_in)
    const steps = { connect: connections().length > 0, model: !!ready, task: TASKS.length > 0, folder: hasProject() }
    return { show: EMPTY && !setupClosed && !Object.values(steps).every(Boolean), steps, model: ready ? { provider: ready.id, account: ready.account } : null, installed: CLIS.filter((c) => c.installed).map((c) => c.id) }
  },

  'app.setup_close': () => {
    setupClosed = true
    return { ok: true }
  },

  'app.tasks': ({ workspace, status, topic, q, limit, requests }) => {
    if (requests) return { items: requestsIn(workspace) }
    let items = TASKS.filter((t) => inWorkspace(t, workspace)).filter((t) => !status || status === 'all' || (status === 'open' ? t.status !== 'done' : t.status === status))
    if (topic) items = items.filter((t) => t.meta.topic === topic)
    if (q) items = items.filter((t) => (t.title ?? '').includes(q) || (t.body ?? '').includes(q))
    return { items: limit ? items.slice(0, limit) : items }
  },

  // 다시 읽어도 남아야 화면이 배치를 되찾는지 볼 수 있다
  'app.layout': ({ ref }) => ({ layout: JSON.parse(sessionStorage.getItem(`layout:${ref}`) ?? 'null') as unknown }),
  'app.set_layout': ({ ref, layout }) => {
    sessionStorage.setItem(`layout:${ref}`, JSON.stringify(layout))
    return { ok: true }
  },
  'app.item': ({ ref }) => {
    const item = findTask(ref) ?? MEMOS.find((m) => m.ref === ref)
    if (!item) throw new FixtureError('not_found', `task ${ref} not found`)
    const runs = RUNS.filter((r) => r.task_id === item.id)
    const d = decisions.get(item.id)
    return {
      item,
      refs: item.url ? [{ kind: item.source, url: item.url, title: item.title }] : [],
      comments: MEMOS.filter((m) => m.meta.task_id === item.id),
      live_runs: runs.filter((r) => ['queued', 'planning', 'working', 'waiting'].includes(r.state)),
      runs,
      watch: null,
      merged_from: [],
      decision: d ? { ...d, effective: true } : null,
      activity: [...(activity.get(item.id) ?? []), ...seeded(item)],
      origin: originOf(item),
    }
  },

  'app.to_task': (args) => {
    const { from, tasks, workspace } = args
    let origin: TaskOrigin
    let body: string | null = null
    let url: string | null = null
    if (from.kind === 'memo') {
      const memo = MEMOS.find((m) => m.ref === from.ref && !m.meta.task_id)
      if (!memo) throw new FixtureError('invalid', `${from.ref} is not an inbox memo`)
      origin = { kind: 'memo', title: memo.title }
      body = memo.body
    } else if (from.kind === 'mail') {
      const m = receivedMail(from.id)
      const sender = m.meta.from ? (m.meta.from.name ? `${m.meta.from.name} <${m.meta.from.email}>` : m.meta.from.email) : null
      url = m.url ?? null
      origin = { kind: 'mail', key: m.id, title: m.title, from: sender, url }
      body = m.body
    } else origin = { kind: 'note', key: from.path, title: noteTitle(from.path) }
    const drafts = tasks?.length ? tasks : [{ title: origin.title ?? '' } as TaskDraft]
    if (drafts.some((d) => !d.title.trim())) throw new FixtureError('invalid', 'title is empty')
    const made = drafts.map((d): Item => {
      const who = d.assignee ? person(d.assignee) : null
      const id = newId('T')
      const item: Item = {
        id,
        ref: `#${id}`,
        kind: 'task',
        title: d.title.trim(),
        body: d.body ?? body,
        status: 'todo',
        priority: null,
        priority_level: 'none',
        workspace: workspace ?? 'acme',
        project: d.project ?? null,
        due: d.due ?? null,
        tags: [],
        source: 'app',
        url,
        meta: { person: who ?? 'alex', ...(who ? { assignee: who } : {}), origin },
        created_at: iso(0),
        updated_at: iso(0),
        done_at: null,
      }
      log(item.ref, 'create', args, { origin: { kind: origin.kind, title: origin.title } })
      return tidyNew(item)
    })
    TASKS.unshift(...made)
    if (from.kind === 'memo') MEMOS.splice(MEMOS.findIndex((m) => m.ref === from.ref), 1)
    if (from.kind === 'note') for (const i of made) noteMadeTask(from.path, i.ref, i.title ?? '', args)
    changed('tasks')
    changed('memos')
    return { items: made }
  },

  'app.made_from': ({ kind, key }) => {
    if (kind === 'note') {
      const refs = noteTaskRefs(key)
      return { items: refs.flatMap((r) => TASKS.filter((t) => t.ref === r)) }
    }
    return { items: TASKS.filter((t) => { const o = t.meta.origin as TaskOrigin | undefined; return o?.kind === 'mail' && o.key === key }) }
  },

  'app.capture': (args) => {
    const { kind, title, body, status, priority_level, due, context_ref, workspace, project, assignee } = args
    const who = assignee ? person(assignee) : null
    const id = newId(kind === 'task' ? 'T' : 'M')
    const item: Item = {
      id,
      ref: `#${id}`,
      kind: kind === 'task' ? 'task' : 'memo',
      title,
      body: body ?? null,
      status: kind === 'task' ? ((status as TaskStatus) ?? 'todo') : null,
      priority: null,
      priority_level: priority_level ?? 'none',
      workspace: workspace ?? 'acme',
      project: project ?? null,
      due: due ?? null,
      tags: [],
      source: 'app',
      url: null,
      meta: { person: who ?? 'alex', ...(who ? { assignee: who } : {}), ...(context_ref ? { task_id: context_ref.replace(/^#/, '') } : {}) },
      created_at: iso(0),
      updated_at: iso(0),
      done_at: null,
    }
    if (kind === 'task') {
      const made = tidyNew(item, args.text)
      TASKS.unshift(made)
      changed('tasks')
      return made
    }
    MEMOS.unshift(item)
    if (context_ref) log(context_ref, 'memo', args, { memo: item.ref, title })
    changed('memos')
    return item
  },

  'app.tidy': ({ ref }) => {
    const { list, index } = locate(ref)
    const next = { ...list[index]!, meta: { ...list[index]!.meta, tidy: { state: 'waiting', error: null } } }
    list[index] = next
    tidyLater(next.id, true)
    changed('tasks')
    return next
  },

  'app.update': (args) => {
    const { ref, ...patch } = args
    const who = patch.assignee ? person(patch.assignee) : null
    snapshot(ref)
    const { list, index, where } = locate(ref)
    const cur = list[index]!
    const next: Item = { ...cur, updated_at: iso(0) }
    if (patch.title !== undefined) next.title = patch.title
    if (patch.body !== undefined) next.body = patch.body
    if (patch.priority_level !== undefined) next.priority_level = patch.priority_level || null
    if (patch.project !== undefined) next.project = patch.project || null
    if (patch.due !== undefined) next.due = patch.due || null
    if (patch.tags !== undefined) next.tags = patch.tags
    if (patch.assignee !== undefined) {
      const { assignee: _old, ...meta } = cur.meta
      next.meta = { ...meta, person: who ?? 'alex', ...(who ? { assignee: who } : {}) }
    }
    const pairs = { assignee: [cur.meta.assignee ?? null, next.meta.assignee ?? null], due: [cur.due, next.due], project: [cur.project, next.project] } as Record<string, [string | null, string | null]>
    const changes = Object.fromEntries(Object.entries(pairs).filter(([, [a, b]]) => a !== b).map(([k, [from, to]]) => [k, { from, to }]))
    log(ref, 'update', args, { fields: Object.keys(patch).filter((k) => k !== '_via'), ...(Object.keys(changes).length ? { changes } : {}) })
    list[index] = next
    changed(where)
    return next
  },

  'app.move': (args) => {
    const { ref, status } = args
    snapshot(ref)
    const { list, index } = locate(ref)
    const cur = list[index]!
    log(ref, 'move', args, { from: cur.status ?? 'todo', to: status })
    const next: Item = { ...cur, status, auto_closed: undefined, done_at: status === 'done' ? iso(0) : null, updated_at: iso(0) }
    list[index] = next
    changed('tasks')
    return next
  },

  'app.decide': (args) => {
    const { ref, action, until } = args
    snapshot(ref)
    log(ref, 'decide', args, { action, until: until ?? null })
    const id = ref.replace(/^#/, '')
    if (action === 'today') decisions.delete(id)
    else decisions.set(id, { action, until: until ?? (action === 'tomorrow' ? day(1) : null) })
    changed('tasks')
    return { ok: true }
  },

  'app.undo': (args) => {
    const { ref } = args
    log(ref, 'undo', args)
    const id = ref.replace(/^#/, '')
    const s = snapshots.get(id)
    const with_ = gone.get(id)
    if (with_) {
      gone.delete(id)
      RUNS.push(...with_.runs)
      SESSIONS.push(...with_.rooms)
      for (const s of with_.left) Object.assign(s, { task_id: id, task_ref: ref })
      changed('runs')
      changed('chat')
    }
    decisions.delete(id)
    if (s) {
      const list = s.where === 'tasks' ? TASKS : MEMOS
      const i = list.findIndex((t) => t.id === id)
      if (i >= 0) list[i] = s.item
      else list.splice(Math.min(s.index, list.length), 0, s.item)
      snapshots.delete(id)
    }
    changed('tasks')
    changed('memos')
    return { ok: true }
  },

  'app.delete': (args) => {
    const { ref } = args
    log(ref, 'delete', args)
    snapshot(ref)
    const { list, index, where } = locate(ref)
    list.splice(index, 1)
    if (where === 'tasks') {
      const id = ref.replace(/^#/, '')
      const take = <T>(from: T[], hit: (x: T) => boolean) => from.filter(hit).map((x) => from.splice(from.indexOf(x), 1)[0]!)
      const runs = take(RUNS, (r) => r.task_id === id)
      const rooms = take(SESSIONS, (s) => s.task_id === id && !s.from_free)
      const left = SESSIONS.filter((s) => s.task_id === id)
      runs.forEach(stopRun)
      for (const s of left) Object.assign(s, { task_id: null, task_ref: null })
      gone.set(id, { runs, rooms, left })
      changed('runs')
      changed('chat')
    }
    changed(where)
    return { ok: true }
  },

  'app.finish': (args) => {
    const { ref } = args
    log(ref, 'finish', args)
    snapshot(ref)
    const { list, index } = locate(ref)
    list[index] = { ...list[index]!, status: 'done', done_at: iso(0), meta: { ...list[index]!.meta, finish_ask: false } }
    changed('tasks')
    return { ok: true }
  },

  'app.memos': () => ({
    inbox: MEMOS.filter((m) => !m.meta.task_id),
    with_context: MEMOS.filter((m) => !!m.meta.task_id),
  }),

  'app.people': () => ({
    groups: [...new Set(PEOPLE.flatMap((p) => (p.group ? [p.group] : [])))].sort(),
    people: PEOPLE.map((p) => ({
      ...p,
      open: TASKS.filter((t) => t.meta.person === p.handle && t.status !== 'done' && t.status !== 'canceled'),
      scrum_saved: SAVED_SCRUM.has(`${p.handle}:morning`),
      scrum:
        savedScrum(p.handle, 'morning') ??
        (p.handle === 'alex'
          ? scrumText('morning')
          : p.handle === 'sam'
            ? '*Today*\n• Review weekly ad performance summary email template\n• Share agency API key rotation schedule'
            : p.handle === 'minho'
              ? '*Today*\n• Reproduce retargeting segment size miscount\n• Review PR 1882'
              : null),
    })),
  }),

  'app.person_group': ({ handle, group }) => {
    const p = PEOPLE.find((x) => x.handle === handle)
    if (!p) throw new FixtureError('not_found', `person ${handle}`)
    p.group = group?.trim() || null
    changed('people')
    return { ok: true }
  },

  'app.person_id': ({ handle, field, value }) => {
    const p = PEOPLE.find((x) => x.handle === handle)
    if (!p) throw new FixtureError('not_found', `person ${handle}`)
    p.ids[field] = value?.trim() || null
    changed('people')
    return { ok: true }
  },

  'app.connections': ({ from, to }) => ({
    items: CONNECTIONS.filter((c) => c.date >= from && c.date <= to),
    memory: true,
  }),

  'app.scrum': ({ kind }) => ({ text: scrumText(kind) }),

  'app.scrum_save': ({ handle, kind, text }) => {
    const h = (handle ?? 'alex').replace(/^@/, '')
    if (kind !== 'morning' && kind !== 'evening') throw new FixtureError('invalid', `unknown scrum: ${String(kind)}`)
    const saved = !!text.trim()
    if (saved) SAVED_SCRUM.set(`${h}:${kind}`, text)
    else SAVED_SCRUM.delete(`${h}:${kind}`)
    return { ok: true as const, saved, handle: h, kind }
  },

  'app.merge': ({ keep, merge }) => {
    const keepItem = findTask(keep)
    if (!keepItem) throw new FixtureError('not_found', `task ${keep} not found`)
    const merged: string[] = []
    for (const r of merge) {
      const i = TASKS.findIndex((t) => t.ref === r || t.id === r.replace(/^#/, ''))
      if (i < 0 || TASKS[i]!.ref === keepItem.ref) continue
      const m = TASKS[i]!
      keepItem.body = [keepItem.body, `— merged from ${m.title}`].filter(Boolean).join('\n')
      for (const run of RUNS) if (run.task_id === m.id) Object.assign(run, { task_id: keepItem.id, merged_from: m.title })
      TASKS.splice(i, 1)
      merged.push(m.ref)
    }
    changed('tasks')
    return { keep: keepItem.ref, merged }
  },

  'knowledge.check_duplicate': ({ title }) => checkDuplicate(title),

  'knowledge.judge_duplicate': ({ title }) => judgeDuplicate(title),

  'knowledge.pending': () => ({ candidates: CANDIDATES, conflicts: CONFLICTS, stale: { count: STALE.length, candidates: STALE } }),

  'knowledge.review': ({ id }) => {
    for (const list of [CANDIDATES, STALE]) {
      const i = list.findIndex((c) => c.id === id)
      if (i >= 0) list.splice(i, 1)
    }
    changed('knowledge')
    return { ok: true }
  },

  'knowledge.resolve': ({ id }) => {
    const i = CONFLICTS.findIndex((c) => c.id === id)
    if (i >= 0) CONFLICTS.splice(i, 1)
    changed('knowledge')
    return { ok: true }
  },

  'knowledge.archive_stale': () => {
    const archived = STALE.splice(0).length
    changed('knowledge')
    return { archived }
  },
} satisfies Handlers

/** 모호 구간 판정 토너먼트 흉내 (knowledge.judge_duplicate) */
function judgeDuplicate(title: string): JudgedDuplicate {
  const base = checkDuplicate(title)
  const judged = base.needsLlmJudge && base.matches.length > 0
  const champion = judged ? (base.matches[0] ?? null) : null
  const verdict: DuplicateCheck['verdict'] = !judged ? base.verdict : champion!.score >= 0.7 ? 'duplicate' : 'subtask'
  return {
    verdict,
    base_verdict: base.verdict,
    judged,
    champion,
    relation: judged ? verdict : null,
    confidence: judged ? 0.72 : null,
    reason: judged ? 'Looks like the same target and goal (fixture)' : null,
    matches: base.matches,
    error: null,
  }
}

export default handlers
