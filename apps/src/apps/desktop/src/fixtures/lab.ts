// 고정 자료: 프롬프트/스킬 테스트. 「기획」 역할에는 끝난 테스트가, Run 영역에는 중간에 실패한 테스트가 있다. 실행하면 답이 차례로 채워진다.
import type { LabAnswer, LabBench, LabCandidate, LabCase, LabCell, LabSubject } from '../api-types'
import { getLang, type MsgKey, t } from '../i18n'
import { TURNS, turnScores } from '../screens/lab/model'
import { BUILTIN_ROLES } from '../parts/roles'
import { iso } from './data'
import { FixtureError, type Handlers } from './types'
import { changed } from './changed'

const ko = () => getLang() === 'ko'
const JUDGE = 'claude-sonnet-5-5'
const OPUS = 'claude-opus-5-5'
const HAIKU = 'claude-haiku-5-5'
const NEON = 'agy:gemini-4-neon-high'
const NOW = 'now'

/** 앱에 문제가 들어 있는 영역 · 역할 */
const SAMPLED = ['chat', 'task_chat', 'run', 'developer', 'designer', 'planner']
const sampleCases = (name: string): LabCase[] =>
  [1, 2, 3].map((n) => {
    const text = (part: string) => t(`lab.case.${name}_${n}.${part}` as MsgKey)
    return { id: `sample-${n}`, title: text('title'), input: text('input'), expect: text('expect') }
  })

/** 지금 쓰는 글 */
const prompts: Record<string, string> = {
  'role:planner': '[Role: planner]\n1. Gather sources: app · memory · Linear · Notion · Slack · GitHub · code.\n2. Write a draft.\n3. Attach evidence (source link or `file:line`) to each claim.',
}
const promptOf = (id: string) => (prompts[id] ??= `Instructions of ${id}.`)

type Stored = Omit<LabCandidate, 'current'>
interface Saved {
  subject: Pick<LabSubject, 'id' | 'kind' | 'name' | 'path'>
  target: number
  models: string[]
  candidates: Stored[]
  cases: LabCase[]
  run_at: string | null
  running: LabBench['running']
}
const answers = new Map<string, LabAnswer>()
const keyOf = (id: string, text: string, model: string, c: LabCase, turn: number) => JSON.stringify([id, text, model, c.input, c.expect, turn])

const OUTPUT = () =>
  ko()
    ? '| 정할 것 | 선택지 | 근거 |\n| --- | --- | --- |\n| 비회원 주문 | 허용 · 막기 | 1,000명 중 610명이 로그인 화면에서 나감 (분석 대시보드) |\n| 상담 안내 | 바로 답변 · 도움말 | 상담 32건 중 11건 |\n\n확인하지 못함: 비회원 주문을 허용했을 때의 이탈률'
    : '| To decide | Options | Evidence |\n| --- | --- | --- |\n| Guest checkout | allow · block | 610 of 1,000 left at sign-in (analytics dashboard) |\n| Support reply | direct · help page | 11 of 32 tickets |\n\nNot verified: the drop-off rate once guest checkout is allowed'
const REASON = (score: number) =>
  ko()
    ? score >= 90 ? '두 근거와 출처가 모두 있고, 자료에 없는 수치는 확인하지 못했다고 적었어요.' : score >= 80 ? '근거는 있지만 하나에 출처가 없어요.' : '근거의 출처가 없고 추측 표현이 있어요.'
    : score >= 90 ? 'Both pieces of evidence have sources, and the number not in the material is marked as not verified.' : score >= 80 ? 'The evidence is there, but one item has no source.' : 'The evidence has no source, and there are guessing words.'

const BASE: Record<string, number> = { [`${NOW} ${OPUS}`]: 84, [`${NOW} ${HAIKU}`]: 72, [`${NOW} ${NEON}`]: 76, [`b ${OPUS}`]: 90, [`b ${HAIKU}`]: 80, [`b ${NEON}`]: 81, [`c ${OPUS}`]: 97, [`c ${HAIKU}`]: 86, [`c ${NEON}`]: 84 }
const SWING = [[-3, 2, 4, -2], [1, -5, 3, 2], [4, -1, -3, 1]]
const LIMIT = 'model error: usage limit reached'

function fill(s: Saved, c: Stored, model: string, no: number, turn: number, failed = false): void {
  const score = Math.min(100, (BASE[`${c.id} ${model}`] ?? 83) + SWING[no % 3]![turn]!)
  answers.set(keyOf(s.subject.id, c.text, model, s.cases[no]!, turn), failed ? { score: null, reason: '', output: '', error: LIMIT } : { score, reason: REASON(score), output: OUTPUT(), error: null })
}

let all: Saved[] = []
let lang = ''
/** 문제는 화면 언어로 만든다. 언어를 바꾸면 처음 자료로 돌아간다 */
function benches(): Saved[] {
  if (lang === getLang()) return all
  lang = getLang()
  answers.clear()
  const of = (kind: LabSubject['kind'], name: string, path: string | null, key = name): Saved => ({
    subject: { id: `${kind}:${key}`, kind, name, path },
    target: 90,
    models: [OPUS],
    candidates: [],
    cases: SAMPLED.includes(name) ? sampleCases(name) : [],
    run_at: null,
    running: null,
  })
  all = [
    of('area', 'chat', 'app-sessions/app-mcp-instructions'),
    of('area', 'task_chat', 'app-sessions/task-chat-room-rules'),
    of('area', 'run', 'delegated-runs/run-rules'),
    ...BUILTIN_ROLES.map((name) => of('role', name, `roles/role-${name}`)),
    of('skill', 'day-digest', 'enrich/day-digest', 'enrich/day-digest'),
    of('skill', 'knowledge-rerank', 'knowledge/knowledge-rerank', 'knowledge/knowledge-rerank'),
    of('mine', 'weekly-report', '~/work/skills', 'dir:/home/me/work/skills/weekly-report'),
  ]
  const planner = find('role:planner')
  const now = promptOf('role:planner')
  Object.assign(planner, {
    models: [OPUS, HAIKU, NEON],
    candidates: [
      { id: 'b', name: ko() ? '근거를 먼저' : 'Evidence first', text: `${now}\n- Open every source before you write.\n- Mark numbers you did not check as not verified.` },
      { id: 'c', name: ko() ? '한 쪽으로 짧게' : 'One page', text: '[Role: planner] Write one page. Start with what has to be decided, then the evidence in a table with its source.' },
    ],
    run_at: iso(60 * 26),
  })
  for (const c of candidates(planner)) for (const m of planner.models) planner.cases.forEach((_, no) => SWING[0]!.forEach((_, turn) => fill(planner, c, m, no, turn)))
  const run = find('area:run')
  run.run_at = iso(60 * 3)
  candidates(run).forEach((c) => SWING[0]!.forEach((_, turn) => (fill(run, c, OPUS, 0, turn), fill(run, c, OPUS, 1, turn, true))))
  return all
}

function find(id: string): Saved {
  const b = all.find((x) => x.subject.id === id)
  if (!b) throw new FixtureError('not_found', id)
  return b
}
const open = (id: string): Saved => (benches(), find(id))

/** 저장한 후보에 지금 쓰는 글이 없으면 맨 앞에 보인다 */
function candidates(s: Saved): LabCandidate[] {
  const now = promptOf(s.subject.id)
  const own = s.candidates.map((c) => ({ ...c, current: c.text.trim() === now.trim() }))
  return own.some((c) => c.current) ? own : [{ id: NOW, name: '', text: now, current: true }, ...own]
}

type Shot = { c: LabCandidate; model: string; no: number; turn: number; key: string }
const shots = (s: Saved): Shot[] =>
  candidates(s).flatMap((c) => s.models.flatMap((model) => s.cases.flatMap((k, no) => Array.from({ length: TURNS }, (_, turn) => ({ c, model, no, turn, key: keyOf(s.subject.id, c.text, model, k, turn) })))))

function view(s: Saved): LabBench {
  const list = shots(s)
  const missing = list.filter((x) => (answers.get(x.key)?.score ?? null) === null)
  const cells: LabCell[] = candidates(s).flatMap((c) =>
    s.models.flatMap((model) => {
      const mine = list.filter((x) => x.c.id === c.id && x.model === model)
      const runs = mine.filter((x) => answers.has(x.key)).map((x) => ({ case: s.cases[x.no]!.id, turn: x.turn, score: answers.get(x.key)!.score }))
      const done = runs.length === mine.length && runs.every((r) => r.score !== null)
      return runs.length ? [{ candidate: c.id, model, score: done ? Math.round(runs.reduce((n, r) => n + r.score!, 0) / runs.length) : null, runs }] : []
    }),
  )
  const spread = (c: LabCell) => Math.max(...turnScores(c)) - Math.min(...turnScores(c))
  const best = cells.filter((c) => c.score !== null).sort((a, z) => Math.abs(a.score! - s.target) - Math.abs(z.score! - s.target) || spread(a) - spread(z))[0]
  const nameOf = (id: string) => candidates(s).find((c) => c.id === id)!
  return {
    ...s.subject,
    target: s.target,
    current: cells.find((c) => nameOf(c.candidate).current && c.model === OPUS)?.score ?? null,
    best: best ? { candidate: best.candidate, name: nameOf(best.candidate).name, model: best.model, score: best.score! } : null,
    run_at: cells.length ? s.run_at : null,
    judge: JUDGE,
    effort: s.subject.id === 'area:run' || s.subject.id === 'role:planner' ? 'high' : '',
    models: s.models,
    candidates: candidates(s),
    cases: s.cases,
    cells,
    total: list.length,
    missing: missing.length,
    running: s.running,
    error: list.some((x) => answers.get(x.key)?.error) ? LIMIT : null,
  }
}

const timers = new Map<string, ReturnType<typeof setInterval>>()
function stop(s: Saved): void {
  clearInterval(timers.get(s.subject.id))
  s.running = null
}

export default {
  'lab.list': () => ({
    items: benches().map((s) => {
      const { id, kind, name, path, target, current, best, run_at } = view(s)
      return { id, kind, name, path, target, current, best, run_at }
    }),
  }),
  'lab.get': ({ id }) => view(open(id)),
  'lab.save': ({ id, target, models, candidates: next, cases }) => {
    const s = open(id)
    if (next?.some((c) => s.subject.kind !== 'mine' && /^## /m.test(c.text))) throw new FixtureError('invalid', 'a line starting with `## ` would split this prompt; use `### `')
    Object.assign(s, { target: target ?? s.target, models: models ?? s.models, cases: cases ?? s.cases })
    if (next) s.candidates = next.filter((c) => c.id !== NOW).map(({ id: cid, name, text }) => ({ id: cid, name, text }))
    changed('lab')
    return view(s)
  },
  'lab.run': ({ id }) => {
    const s = open(id)
    const list = shots(s)
    const left = list.filter((x) => (answers.get(x.key)?.score ?? null) === null)
    const todo = left.length ? left : list
    if (!left.length) for (const x of list) answers.delete(x.key)
    s.running = { done: 0, total: todo.length }
    s.run_at = new Date().toISOString()
    clearInterval(timers.get(id))
    timers.set(
      id,
      setInterval(() => {
        const next = todo.splice(0, 4)
        for (const x of next) fill(s, x.c, x.model, x.no, x.turn)
        if (s.running) s.running.done += next.length
        if (!todo.length) stop(s)
        changed('lab')
      }, 250),
    )
    return view(s)
  },
  'lab.stop': ({ id }) => {
    const s = open(id)
    stop(s)
    return view(s)
  },
  'lab.apply': ({ id, candidate }) => {
    const s = open(id)
    const list = candidates(s)
    const picked = list.find((c) => c.id === candidate)
    if (!picked) throw new FixtureError('not_found', candidate)
    s.candidates = list.map((c) => ({ id: c.id === NOW ? `was-${list.length}` : c.id, name: c.name || t('lab.was', { day: '2026-12-13' }), text: c.text }))
    prompts[id] = picked.text
    changed('lab')
    return view(s)
  },
  'lab.answer': ({ id, candidate, model, case: c, turn }) => {
    const s = open(id)
    const x = shots(s).find((v) => v.c.id === candidate && v.model === model && s.cases[v.no]!.id === c && v.turn === turn)
    const a = x && answers.get(x.key)
    if (!a) throw new FixtureError('not_found', 'this answer')
    return a
  },
} satisfies Handlers
