// Note 페이지 트리 고정 자료 (vault 마다 따로, 메모리 안에서만 바뀐다)
import { emitLocal } from '../api'
import type { NoteNode, NotePage } from '../api-types'
import { FixtureError, type Handlers } from './types'

const changed = () => setTimeout(() => emitLocal({ kind: 'changed', data: { scope: 'note' } }), 0)

const CHART =
  'data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSI2NDAiIGhlaWdodD0iMjgwIiB2aWV3Qm94PSIwIDAgNjQwIDI4MCI+PHJlY3Qgd2lkdGg9IjY0MCIgaGVpZ2h0PSIyODAiIHJ4PSIxNiIgZmlsbD0iI2Y0ZjFlYyIvPjxnIGZpbGw9IiNkOTc3NGIiPjxyZWN0IHg9IjcwIiB5PSIxNTAiIHdpZHRoPSI3MCIgaGVpZ2h0PSI5MCIgcng9IjgiLz48cmVjdCB4PSIxOTAiIHk9IjExMCIgd2lkdGg9IjcwIiBoZWlnaHQ9IjEzMCIgcng9IjgiLz48cmVjdCB4PSIzMTAiIHk9IjgwIiB3aWR0aD0iNzAiIGhlaWdodD0iMTYwIiByeD0iOCIvPjxyZWN0IHg9IjQzMCIgeT0iNTAiIHdpZHRoPSI3MCIgaGVpZ2h0PSIxOTAiIHJ4PSI4Ii8+PC9nPjxnIGZvbnQtZmFtaWx5PSItYXBwbGUtc3lzdGVtLEhlbHZldGljYSxBcmlhbCIgZm9udC1zaXplPSIxOCIgZmlsbD0iIzViNTU1MCI+PHRleHQgeD0iODIiIHk9IjI2NiI+SmFuPC90ZXh0Pjx0ZXh0IHg9IjIwMCIgeT0iMjY2Ij5GZWI8L3RleHQ+PHRleHQgeD0iMzIwIiB5PSIyNjYiPk1hcjwvdGV4dD48dGV4dCB4PSI0NDIiIHk9IjI2NiI+QXByPC90ZXh0PjwvZz48dGV4dCB4PSI3MCIgeT0iNDAiIGZvbnQtZmFtaWx5PSItYXBwbGUtc3lzdGVtLEhlbHZldGljYSxBcmlhbCIgZm9udC1zaXplPSIyMCIgZm9udC13ZWlnaHQ9IjYwMCIgZmlsbD0iIzJiMjcyNCI+U2lnbnVwcyBwZXIgbW9udGg8L3RleHQ+PC9zdmc+'

interface Doc {
  title: string
  icon: string | null
  body: string
  updated: string
  rev: number
  children: string[]
}

const at = (min: number) => new Date(Date.now() - min * 60_000).toISOString()

const PAGES: Record<string, Map<string, Doc>> = {
  work: new Map<string, Doc>([
    ['roadmap', { title: 'Product roadmap', icon: '🗺️', body: 'What we ship this quarter and why.\n\n- [Q1 plan](./q1-plan/page.md)\n- [Pricing ideas](./pricing-ideas/page.md)\n', updated: at(240), rev: 1, children: ['roadmap/q1-plan', 'roadmap/pricing-ideas'] }],
    [
      'roadmap/q1-plan',
      {
        title: 'Q1 plan',
        icon: null,
        body: '## Goals\n\n1. Cut onboarding to under 5 minutes\n2. Ship billing retries\n3. Weekly report email\n\n## Signups\n\n![Signups per month](img-signups.png)\n\n> Numbers are from the billing dashboard, updated every Monday.\n',
        updated: at(35),
        rev: 1,
        children: [],
      },
    ],
    ['roadmap/pricing-ideas', { title: 'Pricing ideas', icon: null, body: '- Annual plan with two months free\n- Team seats from 3\n', updated: at(2900), rev: 1, children: [] }],
    ['meetings', { title: 'Meeting notes', icon: '📝', body: '', updated: at(60), rev: 1, children: ['meetings/weekly-sync', 'meetings/agency-call'] }],
    ['meetings/weekly-sync', { title: 'Weekly sync · Dec 8', icon: null, body: '**Decided**\n\n- Billing retry stays at 3\n- Alex owns the report email\n', updated: at(1500), rev: 1, children: [] }],
    ['meetings/agency-call', { title: 'Agency call', icon: null, body: 'Rate negotiation, reporting cadence.\n', updated: at(4300), rev: 1, children: [] }],
    ['reading-list', { title: 'Reading list', icon: '📚', body: '- Shape Up\n- The Mom Test\n', updated: at(9000), rev: 1, children: [] }],
  ]),
}
const ROOTS: Record<string, string[]> = { work: ['roadmap', 'meetings', 'reading-list'] }

const store = (vault = 'work') => {
  PAGES[vault] ??= new Map()
  ROOTS[vault] ??= []
  return { pages: PAGES[vault]!, roots: ROOTS[vault]! }
}

function doc(vault: string | undefined, path: string): Doc {
  const d = store(vault).pages.get(path)
  if (!d) throw new FixtureError('not_found', `note page ${path}`)
  return d
}

const siblings = (vault: string | undefined, parent: string) => (parent ? doc(vault, parent).children : store(vault).roots)
const parentOf = (path: string) => (path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '')
const slug = (title: string) =>
  title
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, '-')
    .replace(/^-|-$/g, '') || 'page'

function node(vault: string | undefined, path: string): NoteNode {
  const d = doc(vault, path)
  return { path, title: d.title, icon: d.icon, children: d.children.map((c) => node(vault, c)) }
}

function page(vault: string | undefined, path: string): NotePage {
  const d = doc(vault, path)
  return { vault: vault ?? 'work', path, title: d.title, icon: d.icon, body: d.body, created: d.updated, updated: d.updated, revision: `r${d.rev}` }
}

function rename(vault: string | undefined, from: string, to: string) {
  const { pages } = store(vault)
  for (const [k, d] of [...pages]) {
    if (k !== from && !k.startsWith(`${from}/`)) continue
    pages.delete(k)
    d.children = d.children.map((c) => to + c.slice(from.length))
    pages.set(to + k.slice(from.length), d)
  }
}

export default {
  'note.tree': ({ vault }) => ({ vault: vault ?? 'work', items: store(vault).roots.map((p) => node(vault, p)) }),
  'note.get': ({ vault, path }) => page(vault, path),
  'note.create': ({ vault, parent, title, body }) => {
    const list = siblings(vault, parent ?? '')
    const base = (parent ? `${parent}/` : '') + slug(title)
    let path = base
    for (let n = 2; store(vault).pages.has(path); n++) path = `${base}-${n}`
    store(vault).pages.set(path, { title: title.trim() || 'page', icon: null, body: body ?? '', updated: new Date().toISOString(), rev: 1, children: [] })
    list.push(path)
    changed()
    return page(vault, path)
  },
  'note.save': ({ vault, path, title, icon, body, revision }) => {
    const d = doc(vault, path)
    if (revision && revision !== `r${d.rev}`) throw new FixtureError('conflict', `note page changed: ${path}`)
    if (title?.trim()) d.title = title.trim()
    if (icon !== undefined) d.icon = icon.trim() || null
    if (body !== undefined) d.body = body
    d.rev += 1
    d.updated = new Date().toISOString()
    changed()
    return { revision: `r${d.rev}`, updated: d.updated }
  },
  'note.move': ({ vault, path, parent = '', before }) => {
    if (parent === path || parent.startsWith(`${path}/`)) throw new FixtureError('invalid', `cannot move ${path} into itself`)
    const from = siblings(vault, parentOf(path))
    from.splice(from.indexOf(path), 1)
    let next = path
    if (parentOf(path) !== parent) {
      next = (parent ? `${parent}/` : '') + path.split('/').pop()
      rename(vault, path, next)
    }
    const to = siblings(vault, parent)
    const i = before ? to.indexOf(before) : -1
    to.splice(i >= 0 ? i : to.length, 0, next)
    changed()
    return { path: next }
  },
  'note.delete': ({ vault, path }) => {
    const list = siblings(vault, parentOf(path))
    list.splice(list.indexOf(path), 1)
    for (const k of [...store(vault).pages.keys()]) if (k === path || k.startsWith(`${path}/`)) store(vault).pages.delete(k)
    changed()
    return { ok: true }
  },
  'note.add_image': ({ mime }) => ({ src: `img-${Date.now().toString(36)}.${mime.split('/')[1] ?? 'png'}` }),
  'note.image': () => ({ url: CHART }),
} satisfies Handlers
