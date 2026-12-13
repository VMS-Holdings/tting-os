// 고정 자료: app.* (search/notes/timeline 제외) + knowledge 중복 검사 · 대기 지식
import { emitLocal } from '../api'
import type { BoardColumn, DuplicateCheck, Item, JudgedDuplicate, KnowledgeCandidate, KnowledgeConflict, TaskStatus } from '../api-types'
import { BOARD_COLUMNS } from '../api-types'
import { day, findTask, iso, MEMOS, newId, PEOPLE, RUNS, TASKS, WAITING } from './data'
import { FixtureError, type Handlers } from './types'

const changed = (scope: string) => setTimeout(() => emitLocal({ kind: 'changed', data: { scope } }), 0)

// 되돌리기용 직전 상태
const snapshots = new Map<string, { item: Item; where: 'tasks' | 'memos'; index: number }>()
const decisions = new Map<string, { action: 'tomorrow' | 'date' | 'today' | 'ignore'; until: string | null }>()

function locate(ref: string): { list: Item[]; where: 'tasks' | 'memos'; index: number } {
  const id = ref.replace(/^#/, '')
  let index = TASKS.findIndex((t) => t.id === id)
  if (index >= 0) return { list: TASKS, where: 'tasks', index }
  index = MEMOS.findIndex((t) => t.id === id)
  if (index >= 0) return { list: MEMOS, where: 'memos', index }
  index = WAITING.findIndex((t) => t.id === id)
  if (index >= 0) return { list: WAITING, where: 'tasks', index }
  throw new FixtureError('not_found', `할 일 ${ref} 없음`)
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

const CANDIDATES: KnowledgeCandidate[] = [
  {
    id: 'K5001',
    type: 'policy',
    title: '광고 정산 집계 기준 시각은 KST 자정',
    body: '정산 배치는 KST 00:00 기준으로 전날 노출을 집계한다. UTC 기준 집계는 9시간 어긋난다.',
    topic: '광고 정산',
    person: 'sam',
    tier: 'short',
    status: 'candidate',
    sources: [{ title: 'Slack #ads-billing 스레드', url: 'https://acme.slack.com/archives/C02/p1701' }],
    created_at: iso(90),
  },
  {
    id: 'K5002',
    type: 'system',
    title: 'ads-billing 배치는 Airflow ads_daily DAG 에서 실행',
    body: '매일 01:30 KST 에 ads_daily DAG 가 정산 쿼리를 실행한다.',
    topic: '광고 정산',
    person: null,
    tier: 'short',
    status: 'candidate',
    sources: [{ title: 'acme/ads-billing README', url: 'https://github.com/acme/ads-billing' }],
    created_at: iso(240),
  },
]

const CONFLICTS: KnowledgeConflict[] = [
  {
    id: 'C6001',
    fact_key: 'logs.impressions.retention',
    title: '노출 로그 보관 기간',
    a: { value: '90일', source: 'Notion 데이터 보관 정책', at: day(-120) },
    b: { value: '180일', source: 'Slack #infra (이서연)', at: day(-3) },
  },
  {
    id: 'C6002',
    fact_key: 'report.weekly.day',
    title: '주간 성과 메일 발송 요일',
    a: { value: '월요일 오전', source: 'Linear ADS-388', at: day(-40) },
    b: { value: '금요일 오후', source: 'Gmail 대행사 회신', at: day(-1) },
  },
  {
    id: 'C6003',
    fact_key: 'billing.currency',
    title: '정산 통화 단위',
    a: { value: 'KRW', source: '재무팀 문서', at: day(-200) },
    b: { value: 'USD 병기', source: 'Slack #ads-global', at: day(-5) },
  },
]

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
      reason: score >= 0.82 ? '제목이 거의 같음' : '주제 · 핵심 낱말이 겹침',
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
      '*오늘 할 일*',
      ...doing.map((t) => `• ${t.title} (진행 중)`),
      ...todo.slice(0, 3).map((t) => `• ${t.title}`),
      '*막힌 것*',
      '• 파트너사 정산 데이터 회신 대기',
    ].join('\n')
  return ['*오늘 한 일*', ...done.map((t) => `• ${t.title}`), ...doing.map((t) => `• ${t.title} — 계속 진행`), '*내일*', ...todo.slice(0, 2).map((t) => `• ${t.title}`)].join('\n')
}

/** 손으로 고친 스크럼: `<handle>:<kind>` → 글 */
const SAVED_SCRUM = new Map<string, string>()
const savedScrum = (handle: string, kind: 'morning' | 'evening') => SAVED_SCRUM.get(`${handle}:${kind}`)

const inWorkspace = (t: Item, ws: string | undefined) => !ws || t.workspace === ws

const handlers = {
  'app.today': ({ workspace }) => {
    const board = Object.fromEntries(BOARD_COLUMNS.map((c) => [c, [] as Item[]])) as Record<BoardColumn, Item[]>
    for (const t of TASKS) {
      if (t.meta.person !== 'alex' || hidden(t) || !inWorkspace(t, workspace)) continue
      const s = t.status as BoardColumn
      if (board[s] && board[s].length < 20) board[s].push(t)
    }
    return {
      summary: {
        requests: TASKS.filter((t) => t.status === 'todo' && t.source !== 'app' && !hidden(t)).length,
        check: CANDIDATES.length + Math.min(2, CONFLICTS.length),
        waiting: WAITING.length,
      },
      board,
      waiting: WAITING.filter((t) => inWorkspace(t, workspace)),
      scrum: { morning: savedScrum('alex', 'morning') ?? scrumText('morning'), evening: savedScrum('alex', 'evening') ?? null },
    }
  },

  'app.tasks': ({ workspace, status, topic, q, limit }) => {
    let items = TASKS.filter((t) => inWorkspace(t, workspace)).filter((t) => !status || status === 'all' || (status === 'open' ? t.status !== 'done' : t.status === status))
    if (topic) items = items.filter((t) => t.meta.topic === topic)
    if (q) items = items.filter((t) => (t.title ?? '').includes(q) || (t.body ?? '').includes(q))
    return { items: limit ? items.slice(0, limit) : items }
  },

  'app.item': ({ ref }) => {
    const item = findTask(ref) ?? MEMOS.find((m) => m.ref === ref)
    if (!item) throw new FixtureError('not_found', `할 일 ${ref} 없음`)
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
    }
  },

  'app.capture': ({ kind, title, body, status, priority_level, due, context_ref, workspace, project }) => {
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
      meta: { person: 'alex', ...(context_ref ? { task_id: context_ref.replace(/^#/, '') } : {}) },
      created_at: iso(0),
      updated_at: iso(0),
      done_at: null,
    }
    if (kind === 'task') TASKS.unshift(item)
    else MEMOS.unshift(item)
    changed(kind === 'task' ? 'tasks' : 'memos')
    return item
  },

  'app.update': ({ ref, ...patch }) => {
    snapshot(ref)
    const { list, index, where } = locate(ref)
    const cur = list[index]!
    const next: Item = { ...cur, updated_at: iso(0) }
    if (patch.title !== undefined) next.title = patch.title
    if (patch.body !== undefined) next.body = patch.body
    if (patch.priority_level !== undefined) next.priority_level = patch.priority_level || null
    if (patch.project !== undefined) next.project = patch.project || null
    if (patch.due !== undefined) next.due = patch.due
    if (patch.tags !== undefined) next.tags = patch.tags
    list[index] = next
    changed(where)
    return next
  },

  'app.move': ({ ref, status }) => {
    snapshot(ref)
    const { list, index } = locate(ref)
    const cur = list[index]!
    const next: Item = { ...cur, status, auto_closed: undefined, done_at: status === 'done' ? iso(0) : null, updated_at: iso(0) }
    list[index] = next
    changed('tasks')
    return next
  },

  'app.decide': ({ ref, action, until }) => {
    snapshot(ref)
    const id = ref.replace(/^#/, '')
    if (action === 'today') decisions.delete(id)
    else decisions.set(id, { action, until: until ?? (action === 'tomorrow' ? day(1) : null) })
    changed('tasks')
    return { ok: true }
  },

  'app.undo': ({ ref }) => {
    const id = ref.replace(/^#/, '')
    const s = snapshots.get(id)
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

  'app.delete': ({ ref }) => {
    snapshot(ref)
    const { list, index, where } = locate(ref)
    list.splice(index, 1)
    changed(where)
    return { ok: true }
  },

  'app.finish': ({ ref }) => {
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

  'app.members': () => ({
    people: PEOPLE.map((p) => ({
      ...p,
      open: TASKS.filter((t) => t.meta.person === p.handle && t.status !== 'done' && t.status !== 'canceled'),
      scrum_saved: SAVED_SCRUM.has(`${p.handle}:morning`),
      scrum:
        savedScrum(p.handle, 'morning') ??
        (p.handle === 'alex'
          ? scrumText('morning')
          : p.handle === 'sam'
            ? '*오늘 할 일*\n• 주간 광고 성과 요약 메일 템플릿 검토\n• 대행사 API 키 교체 일정 공유'
            : p.handle === 'minho'
              ? '*오늘 할 일*\n• 리타겟팅 세그먼트 크기 계산 오류 재현\n• PR 1882 리뷰'
              : null),
    })),
  }),

  'app.scrum': ({ kind }) => ({ text: scrumText(kind) }),

  'app.scrum_save': ({ handle, kind, text }) => {
    const h = (handle ?? 'alex').replace(/^@/, '')
    if (kind !== 'morning' && kind !== 'evening') throw new FixtureError('invalid', `모르는 scrum: ${String(kind)}`)
    const saved = !!text.trim()
    if (saved) SAVED_SCRUM.set(`${h}:${kind}`, text)
    else SAVED_SCRUM.delete(`${h}:${kind}`)
    return { ok: true as const, saved, handle: h, kind }
  },

  'app.merge': ({ keep, merge }) => {
    const keepItem = findTask(keep)
    if (!keepItem) throw new FixtureError('not_found', `할 일 ${keep} 없음`)
    const merged: string[] = []
    for (const r of merge) {
      const i = TASKS.findIndex((t) => t.ref === r || t.id === r.replace(/^#/, ''))
      if (i < 0 || TASKS[i]!.ref === keepItem.ref) continue
      const m = TASKS[i]!
      keepItem.body = [keepItem.body, `— ${m.title} 에서 합침`].filter(Boolean).join('\n')
      for (const run of RUNS) if (run.task_id === m.id) Object.assign(run, { task_id: keepItem.id, merged_from: m.title })
      TASKS.splice(i, 1)
      merged.push(m.ref)
    }
    changed('tasks')
    return { keep: keepItem.ref, merged }
  },

  'knowledge.check_duplicate': ({ title }) => checkDuplicate(title),

  'knowledge.judge_duplicate': ({ title }) => judgeDuplicate(title),

  'knowledge.pending': () => ({ candidates: CANDIDATES, conflicts: CONFLICTS }),

  'knowledge.review': ({ id }) => {
    const i = CANDIDATES.findIndex((c) => c.id === id)
    if (i >= 0) CANDIDATES.splice(i, 1)
    changed('knowledge')
    return { ok: true }
  },

  'knowledge.resolve': ({ id }) => {
    const i = CONFLICTS.findIndex((c) => c.id === id)
    if (i >= 0) CONFLICTS.splice(i, 1)
    changed('knowledge')
    return { ok: true }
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
    reason: judged ? '대상과 목표가 같아 보여요 (고정 자료)' : null,
    matches: base.matches,
    error: null,
  }
}

export default handlers
