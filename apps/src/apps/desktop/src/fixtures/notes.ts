// app.search · app.notes · app.timeline 고정 자료
import type { NotesResult, SearchHit, SearchSection, TimelineEntry } from '../api-types'
import { day, MEMOS, NOW, RUNS, SESSIONS, TASKS, WAITING } from './data'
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
    const verb = { done: '완료', run: 'Run 시작', chat: '대화', memo: '메모 추가', review: '리뷰 요청' }[kind]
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
      ? `${d.getFullYear()}년 ${d.getMonth() + 1}월 ${Math.ceil(d.getDate() / 7)}주차`
      : period === 'monthly'
        ? `${d.getFullYear()}년 ${d.getMonth() + 1}월`
        : `${d.getFullYear()}년 ${Math.floor(d.getMonth() / 3) + 1}분기`
  const done = TASKS.filter((t) => t.status === 'done').map((t) => t.title!)
  const doing = TASKS.filter((t) => t.status === 'in_progress' || t.status === 'in_review').map((t) => t.title!)
  const mult = period === 'weekly' ? 1 : period === 'monthly' ? 4 : 12
  const sections = [
    { heading: '끝낸 일', lines: done.concat(period === 'weekly' ? [] : ['9월 광고비 정산 마감', '대행사 계약 갱신 검토']) },
    { heading: '진행 중', lines: doing },
    {
      heading: '맡긴 일 (Run)',
      lines: [`Run ${7 * mult}건 · 완료 ${5 * mult}건 · 실패 ${mult}건`, 'PR 3건 머지 (ads-billing 2, web 1)', '디자인 시안 2종 코멘트 반영'],
    },
    { heading: '지식', lines: [`새 개념 ${12 * mult}개 확정 · 충돌 2건 해결`, '정산 기준(KST 자정)이 팀 규칙으로 승격됨'] },
    { heading: '다음 할 일', lines: ['주 단위 롤업 추가', 'Slack 봇 권한 정리', '입찰 이상치 알림 기준 확정'] },
  ]
  const slack_text = `*${label} 정리*\n` + sections.map((s) => `*${s.heading}*\n${s.lines.map((l) => `• ${l}`).join('\n')}`).join('\n\n')
  return { title: label, sections, slack_text }
}

export default {
  'app.search': ({ q, sections }) => {
    const want = (s: SearchSection) => !sections || sections.includes(s)
    const tasks: SearchHit[] = [...TASKS, ...WAITING]
      .filter((t) => has(t.title, q) || has(t.body, q))
      .map((t) => ({ ref: t.ref, title: t.title!, snippet: snip(has(t.body, q) ? t.body : t.title, q), route: { screen: 'rooms', task: t.ref } }))
    const runs: SearchHit[] = RUNS.filter((r) => has(r.note, q) || has(r.summary, q) || has(r.task_title, q)).map((r) => ({
      ref: r.id,
      title: r.task_title ?? r.id,
      snippet: snip(r.note ?? r.summary, q),
      route: { screen: 'rooms', task: `#${r.task_id}`, run: r.id },
    }))
    const chats: SearchHit[] = SESSIONS.filter((s) => s.kind !== 'run' && has(s.title, q)).map((s, i) => ({
      ref: s.id,
      title: s.title!,
      snippet: `${s.turns}턴 대화 · ${snip(s.title, q)}`,
      route: { screen: 'rooms', task: s.task_ref ?? undefined, session: s.id, seq: 2 + i },
    }))
    const days: SearchHit[] = []
    for (let o = 0; o > -14; o--) {
      for (const e of entriesFor(o)) if (has(e.title, q) && days.length < 6) days.push({ ref: day(o), title: day(o), snippet: e.title, route: { screen: 'notes', date: day(o) } })
    }
    const memos: SearchHit[] = MEMOS.filter((m) => has(m.title, q)).map((m) => ({ ref: m.ref, title: m.title!, snippet: snip(m.title, q), route: { screen: 'memo', ref: m.ref } }))
    return {
      sections: {
        knowledge: [], // 화면이 knowledge.search 로 따로 채운다
        tasks: want('tasks') ? tasks : [],
        runs: want('runs') ? runs : [],
        chats: want('chats') ? chats : [],
        days: want('days') ? days : [],
        memos: want('memos') ? memos : [],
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

