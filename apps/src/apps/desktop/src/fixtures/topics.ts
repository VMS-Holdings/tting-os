// 일반 대화의 주제 · 맡긴 일 · 끊긴 답 · 대화가 만든 파일. 씨앗은 `?seed=topics` 에만 있다.
import type { ChatFile, Topic } from '../api-types'
import { APPROVALS, ANSWERING, MESSAGES, push, toolMeta, UNSEEN } from './chat-data'
import { day, iso, newId, session, SESSIONS, TOPICS_SEED } from './data'
import { changed } from './changed'
import { kindOf, SPEC_PDF } from './previews'
import { FixtureError, type Handlers } from './types'

const TOPICS: Topic[] = []

interface Made {
  id: string
  session: string
  path: string
  created: boolean
  seq: number | null
  size: number
  minAgo: number
  text?: string
  changed?: [number, number][]
  data?: string
}
const FILES: Made[] = []

const DIR = '/Users/alex/.tting/workspace/acme'
const DEDUPE_PY = `"""Collapse duplicate impressions to one row per minute."""
import argparse
import psycopg

KEY = ("advertiser_id", "user_key", "creative_id", "minute")


def dedupe(conn, day):
    """Daily impression totals with duplicates removed."""
    cols = ", ".join(KEY)
    sql = f"""
        SELECT DISTINCT ON ({cols}) *
        FROM impressions
        WHERE day = %s
          AND user_key IS NOT NULL
        ORDER BY {cols}, seen_at
    """
    with conn.cursor() as cur:
        cur.execute(sql, (day,))
        rows = cur.fetchall()
    return len(rows), rows
`
const REPORT_MD = `# Impression dedupe report

## Result

Dropping duplicates cuts last week's impression total by **3.8%**, from 41.20 M to 39.63 M rows.

## Rule

- One row per \`(advertiser_id, user_key, creative_id, minute)\`.
- The earliest \`seen_at\` in the minute wins.
`
const REPORT_HTML = `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Impression dedupe report</title></head><body><h1>Impression dedupe report</h1><p id="n">39.63 M rows</p><script>document.getElementById('n').textContent='39.63 M rows, 3.8% less'</script></body></html>`

const step = (sid: string, id: string, name: string, summary: string, minAgo: number, input: Record<string, unknown> = {}, done = true) =>
  push(sid, 'tool', `${name}: ${summary}`, { tool: { id, name, input, parent: null, isError: false, done } }, minAgo)

if (TOPICS_SEED) {
  TOPICS.push(
    { id: 'TP1', workspace: null, title: 'Ad DB cleanup', layout: null },
    { id: 'TP2', workspace: null, title: 'Pricing revamp', layout: null },
    { id: 'TP3', workspace: null, title: 'acme web', layout: null },
  )
  const put = (id: string, more: Partial<(typeof SESSIONS)[number]>) => Object.assign(SESSIONS.find((s) => s.id === id)!, more)
  put('S3003', { topic_id: 'TP1' })
  put('S3006', { topic_id: 'TP1', interrupted_at: iso(9), date: day(0) })
  put('S3005', { topic_id: 'TP3' })
  const child = { topic_id: 'TP1', parent_session_id: 'S3003' }
  SESSIONS.push(
    { ...session('S3010', 'app', null, 'Index candidates', 'claude-sonnet-5-5', 0, 12), ...child, role: 'Research' },
    { ...session('S3011', 'app', null, 'Query cost', 'claude-sonnet-5-5', 0, 11), ...child, role: 'Analysis' },
    { ...session('S3015', 'app', null, 'Index size', 'claude-haiku-5-5', 0, 11), topic_id: 'TP1', parent_session_id: 'S3010', role: 'Research' },
    { ...session('S3012', 'app', null, 'Plan names', 'claude-opus-5-5', 0, 50), topic_id: 'TP2' },
    { ...session('S3013', 'app', null, 'Refund rules by plan', 'claude-sonnet-5-5', 0, 70), topic_id: 'TP2' },
    session('S3014', 'app', null, 'Refund policy wording', 'claude-sonnet-5-5', 0, 90),
  )

  push('S3003', 'user', 'Measure what that query costs and look for index candidates. Split the work.', {}, 30)
  step('S3003', 'dg1', 'mcp__tting-task-manager__delegate', 'Index candidates', 29, { title: 'Index candidates', message: '…', role: 'Research' })
  step('S3003', 'dg2', 'mcp__tting-task-manager__delegate', 'Query cost', 29, { title: 'Query cost', message: '…', role: 'Analysis' })
  push('S3003', 'assistant', 'I split it into two jobs. I will put the answers together when both are done.', {}, 28)
  push('S3003', 'user', 'Turn the dedupe query into a script, and write up a short report', {}, 20)
  const files: [string, string, Partial<Made>][] = [
    ['CF1', 'dedupe.py', { text: DEDUPE_PY, changed: [[15, 16]] }],
    ['CF2', 'report.md', { text: REPORT_MD }],
    ['CF3', 'report.html', { text: REPORT_HTML }],
    ['CF4', 'report.pdf', { data: `data:application/pdf;base64,${SPEC_PDF}` }],
  ]
  files.forEach(([id, name, more], i) => {
    const m = step('S3003', id, 'Write', `${DIR}/${name}`, 18 - i, { file_path: `${DIR}/${name}` })
    FILES.push({ id, session: 'S3003', path: `${DIR}/${name}`, created: true, seq: m.seq, size: more.text?.length ?? 3_273, minAgo: 18 - i, ...more })
  })
  push('S3003', 'assistant', 'Done. The script is `dedupe.py`, and the report is in `report.md` with HTML and PDF copies.', {}, 14)
  push('S3003', 'assistant', `The PDF to send is ${DIR}/report.pdf. The web copy is acme/report.html.`, {}, 13)

  push('S3010', 'user', 'List index candidates for the impressions table', { auto: 'delegate' }, 29)
  const note = step('S3010', 'ic1', 'Write', `${DIR}/index-candidates.md`, 13, { file_path: `${DIR}/index-candidates.md` })
  FILES.push({ id: 'CF5', session: 'S3010', path: `${DIR}/index-candidates.md`, created: true, seq: note.seq, size: 420, minAgo: 13, text: '# Index candidates\n\n1. `(day, advertiser_id)`\n2. `(advertiser_id, user_key, creative_id)`\n' })
  push('S3010', 'assistant', 'Two candidates. Details are in `index-candidates.md`.', {}, 12)
  UNSEEN.add('S3010')

  step('S3010', 'dg3', 'mcp__tting-task-manager__delegate', 'Index size', 12, { title: 'Index size', message: '…', role: 'Research' })
  push('S3015', 'user', 'How large would the two indexes be?', { auto: 'delegate' }, 12)
  push('S3015', 'assistant', 'About 1.9 GB and 2.4 GB.', {}, 11)

  push('S3011', 'user', 'Measure the cost of the DISTINCT ON query on last week’s impressions', { auto: 'delegate' }, 29)
  step('S3011', 'qc1', 'Bash', 'EXPLAIN ANALYZE on a 7-day sample', 11, {}, false)
  ANSWERING.add('S3011')

  push('S3006', 'user', 'And if I only rebuild the vector index?', {}, 10)
  push('S3006', 'assistant', 'About 40 seconds for 1,284 nodes and', { interrupted: true }, 9)

  push('S3012', 'user', 'Send the three plan names to the design channel', {}, 52)
  APPROVALS.set('S3012', [{ request_id: 'ap-9', tool: 'queue_output', input: { kind: 'slack_dm', to: '#design', text: 'Starter · Team · Scale' }, description: 'Send the plan names to #design.' }])
  push('S3013', 'user', 'What are the refund rules by plan?', {}, 72)
  push('S3013', 'assistant', 'Monthly plans refund within 7 days. Yearly plans refund the unused months.', {}, 70)
  push('S3014', 'user', 'Make the refund policy easier to read', {}, 92)
  push('S3014', 'assistant', 'Here is a shorter version in three sentences.', {}, 90)
}

const topic = (id: string): Topic => {
  const t = TOPICS.find((x) => x.id === id)
  if (!t) throw new FixtureError('not_found', `topic ${id}`)
  return t
}
const room = (id: string) => {
  const s = SESSIONS.find((x) => x.id === id)
  if (!s) throw new FixtureError('not_found', `session ${id}`)
  return s
}
const made = (id: string): Made => {
  const f = FILES.find((x) => x.id === id)
  if (!f) throw new FixtureError('not_found', `file ${id}`)
  return f
}
const writing = (f: Made) => ANSWERING.has(f.session) && (MESSAGES[f.session] ?? []).some((m) => toolMeta(m).done === false && m.text?.endsWith(f.path))
const view = (f: Made): ChatFile => ({
  id: f.id,
  session_id: f.session,
  path: f.path,
  name: f.path.split('/').pop() ?? f.path,
  kind: kindOf(f.path),
  created: f.created,
  seq: f.seq,
  writing: writing(f),
  size: f.size,
  mtime: iso(f.minAgo),
  exists: true,
  created_at: iso(f.minAgo),
})

export const madeBy = (session: string | null): string | null => FILES.filter((f) => f.session === session).at(-1)?.path.split('/').pop() ?? null

export default {
  'chat.topics': () => ({ items: TOPICS }),
  'chat.save_topic': ({ id, title, workspace }) => {
    const name = title.trim()
    if (!name) throw new FixtureError('invalid', 'a topic needs a title')
    const t = id ? topic(id) : { id: newId('TP'), workspace: workspace ?? null, title: name, layout: null }
    t.title = name
    if (!id) TOPICS.push(t)
    changed('chat')
    return t
  },
  'chat.delete_topic': ({ id }) => {
    TOPICS.splice(TOPICS.indexOf(topic(id)), 1)
    for (const s of SESSIONS) if (s.topic_id === id) s.topic_id = null
    changed('chat')
    return { ok: true }
  },
  'chat.set_topic': ({ session: id, topic: to }) => {
    if (to) topic(to)
    const under = (x: string): string[] => [x, ...SESSIONS.filter((s) => s.parent_session_id === x).flatMap((s) => under(s.id))]
    const all = under(room(id).id)
    for (const s of SESSIONS) if (all.includes(s.id)) s.topic_id = to
    changed('chat')
    return { ok: true }
  },
  'chat.set_layout': ({ id, layout }) => {
    topic(id).layout = layout
    return { ok: true }
  },
  'chat.resume': ({ session: id }) => {
    const s = room(id)
    s.interrupted_at = null
    push(id, 'user', '…', { auto: 'resume' })
    push(id, 'assistant', 'About 40 seconds for 1,284 nodes and 3,902 relationships. Only the vector index takes 6 seconds.')
    changed('chat')
    return { ok: true }
  },
  'chat.leave_interrupted': ({ session: id }) => {
    room(id).interrupted_at = null
    changed('chat')
    return { ok: true }
  },
  'chat.files': ({ session: id }) => ({ items: FILES.filter((f) => f.session === id).map(view) }),
  'chat.file': ({ id }) => {
    const f = made(id)
    const v = view(f)
    if (v.kind === 'html') return { file: v, text: f.text, html: f.text?.replace(/<script[\s\S]*?<\/script>/g, '') }
    return { file: v, ...(f.text === undefined ? {} : { text: f.text }), ...(v.kind === 'code' ? { changed: f.changed ?? [] } : {}) }
  },
  'chat.file_data': ({ id }) => ({ url: made(id).data ?? '' }),
  'chat.file_path': ({ id }) => ({ path: made(id).path }),
} satisfies Handlers
