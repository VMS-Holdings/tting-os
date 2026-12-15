// app.search · app.notes · app.timeline 고정 자료
import type { NotesResult, SearchHit, SearchSection, TimelineEntry } from '../api-types'
import { day, MEMOS, NOW, RUNS, SESSIONS, TASKS, WAITING, workspaceOf } from './data'
import { searchPages } from './note'
import type { Handlers } from './types'

const has = (s: string | null | undefined, q: string) => !!s && s.toLowerCase().includes(q.toLowerCase())
const snip = (s: string | null | undefined, q: string) => {
  if (!s) return ''
  const i = s.toLowerCase().indexOf(q.toLowerCase())
  const from = Math.max(0, i - 20)
  return (from > 0 ? '…' : '') + s.slice(from, from + 80).replace(/\n/g, ' ')
}

// 날짜별 기록 (Days · 타임라인 공용)
const KINDS = ['done', 'run', 'chat', 'memo', 'review'] as const
function entriesFor(offset: number): TimelineEntry[] {
  const base = new Date(NOW + offset * 86400000)
  const pool = [...TASKS, ...WAITING]
  const out: TimelineEntry[] = []
  const n = 3 + ((offset * -7) % 4 + 4) % 4
  for (let i = 0; i < n; i++) {
    const t = pool[(i * 5 + -offset * 3) % pool.length]!
    const at = new Date(base)
    at.setHours(9 + i * 2, (i * 17) % 60, 0, 0)
    const kind = KINDS[(i + -offset) % KINDS.length]!
    const verb = { done: 'Done', run: 'Run started', chat: 'Chat', memo: 'Memo added', review: 'Review requested' }[kind]
    out.push({
      at: at.toISOString(),
      kind,
      title: `${verb} — ${t.title}`,
      person: (t.meta.person as string) ?? 'alex',
      ref: t.ref,
    })
  }
  return out
}

function notes(period: 'weekly' | 'monthly' | 'quarterly', date?: string): NotesResult {
  const d = date ? new Date(`${date}T00:00:00`) : new Date(NOW)
  const label =
    period === 'weekly'
      ? `${d.toLocaleString('en-US', { month: 'long' })} ${d.getFullYear()}, week ${Math.ceil(d.getDate() / 7)}`
      : period === 'monthly'
        ? `${d.toLocaleString('en-US', { month: 'long' })} ${d.getFullYear()}`
        : `Q${Math.floor(d.getMonth() / 3) + 1} ${d.getFullYear()}`
  const done = TASKS.filter((t) => t.status === 'done').map((t) => t.title!)
  const doing = TASKS.filter((t) => t.status === 'in_progress' || t.status === 'in_review').map((t) => t.title!)
  const mult = period === 'weekly' ? 1 : period === 'monthly' ? 4 : 12
  const sections = [
    { heading: 'Done', lines: done.concat(period === 'weekly' ? [] : ['Closed September ad spend billing', 'Reviewed agency contract renewal']) },
    { heading: 'In progress', lines: doing },
    {
      heading: 'Delegated (Runs)',
      lines: [`${7 * mult} Runs · ${5 * mult} done · ${mult} failed`, 'Merged 3 PRs (ads-billing 2, web 1)', 'Applied comments to 2 design mockups'],
    },
    { heading: 'Knowledge', lines: [`${12 * mult} new concepts confirmed · 2 conflicts resolved`, 'Billing cutoff (midnight UTC) promoted to a team rule'] },
    { heading: 'Next up', lines: ['Add weekly rollup', 'Scope down Slack bot permissions', 'Finalize bid outlier alert thresholds'] },
  ]
  const slack_text = `*${label} summary*\n` + sections.map((s) => `*${s.heading}*\n${s.lines.map((l) => `• ${l}`).join('\n')}`).join('\n\n')
  return { title: label, sections, slack_text }
}

export default {
  'app.search': ({ q, sections, workspace }) => {
    const here = (taskId: string | null | undefined) => !workspace || workspaceOf(taskId) === workspace
    const want = (s: SearchSection) => !sections || sections.includes(s)
    const tasks: SearchHit[] = [...TASKS, ...WAITING]
      .filter((t) => here(t.id) && (has(t.title, q) || has(t.body, q)))
      .map((t) => ({ ref: t.ref, title: t.title!, snippet: snip(has(t.body, q) ? t.body : t.title, q), route: { screen: 'rooms', task: t.ref } }))
    const runs: SearchHit[] = RUNS.filter((r) => here(r.task_id) && (has(r.note, q) || has(r.summary, q) || has(r.task_title, q))).map((r) => ({
      ref: r.id,
      title: r.task_title ?? r.id,
      snippet: snip(r.note ?? r.summary, q),
      route: { screen: 'rooms', task: `#${r.task_id}`, run: r.id },
    }))
    const chats: SearchHit[] = SESSIONS.map((s) => ({ ...s, name: s.task_title ?? s.title })).filter((s) => s.kind !== 'run' && here(s.task_id) && has(s.name, q)).map((s, i) => ({
      ref: s.id,
      title: s.name!,
      snippet: `${s.turns}-turn chat · ${snip(s.name, q)}`,
      route: s.task_ref ? { screen: 'rooms', task: s.task_ref, session: s.id, seq: 2 + i } : { screen: 'chats', session: s.id, seq: 2 + i },
    }))
    const days: SearchHit[] = []
    for (let o = 0; o > -14; o--) {
      for (const e of entriesFor(o)) if (has(e.title, q) && days.length < 6) days.push({ ref: day(o), title: day(o), snippet: e.title, route: { screen: 'note', key: '@summary', date: day(o) } })
    }
    const memos: SearchHit[] = MEMOS.filter((m) => has(m.title, q)).map((m) => ({ ref: m.ref, title: m.title!, snippet: snip(m.title, q), route: typeof m.meta.task_id === 'string' ? { screen: 'rooms', task: `#${m.meta.task_id}` } : { screen: 'note', key: '@inbox', ref: m.ref } }))
    return {
      sections: {
        knowledge: [], // 화면이 knowledge.search 로 따로 채운다
        tasks: want('tasks') ? tasks : [],
        runs: want('runs') ? runs : [],
        chats: want('chats') ? chats : [],
        days: want('days') ? days : [],
        memos: want('memos') ? memos : [],
        pages: want('pages') ? searchPages(q) : [],
      },
    }
  },
  'app.notes': ({ period, date }) => notes(period, date),
  'app.timeline': ({ from, to, person }) => {
    const out: { date: string; entries: TimelineEntry[] }[] = []
    for (let o = 0; o > -60; o--) {
      const d = day(o)
      if (d < from || d > to) continue
      let entries = entriesFor(o)
      if (person) entries = entries.filter((e) => e.person === person)
      if (entries.length) out.push({ date: d, entries })
    }
    return { days: out }
  },
} satisfies Handlers

