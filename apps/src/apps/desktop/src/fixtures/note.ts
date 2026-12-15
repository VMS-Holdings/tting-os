// Note 페이지 트리 고정 자료 (vault 마다 따로, 메모리 안에서만 바뀐다)
import { emitLocal } from '../api'
import type { NoteActivity, NoteNode, NotePage, NoteTrashItem, SearchHit } from '../api-types'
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

/** 휴지통: 지운 페이지와 그 아래 페이지를 경로째 묶어 둔다 */
interface Trashed {
  item: NoteTrashItem
  pages: Map<string, Doc>
}
const TRASH: Record<string, Trashed[]> = {
  work: [
    {
      item: { id: '20261212093000-old-onboarding', title: 'Old onboarding flow', icon: null, path: 'roadmap/old-onboarding', deleted_at: at(60 * 52), pages: 2 },
      pages: new Map<string, Doc>([
        ['roadmap/old-onboarding', { title: 'Old onboarding flow', icon: null, body: 'Seven steps, two emails. Replaced by the Q1 plan.\n', updated: at(60 * 80), rev: 1, children: ['roadmap/old-onboarding/emails'] }],
        ['roadmap/old-onboarding/emails', { title: 'Welcome emails', icon: null, body: 'Day 0 and day 3 drafts.\n', updated: at(60 * 90), rev: 1, children: [] }],
      ]),
    },
    {
      item: { id: '20261210170000-standup-notes', title: 'Standup notes', icon: '🗒️', path: 'meetings/standup-notes', deleted_at: at(60 * 24 * 5), pages: 1 },
      pages: new Map<string, Doc>([['meetings/standup-notes', { title: 'Standup notes', icon: '🗒️', body: 'Short daily notes.\n', updated: at(60 * 24 * 6), rev: 1, children: [] }]]),
    },
  ],
}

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

function trashOf(vault: string | undefined): Trashed[] {
  TRASH[vault ?? 'work'] ??= []
  return TRASH[vault ?? 'work']!
}

function takeTrashed(vault: string | undefined, id: string): Trashed {
  const list = trashOf(vault)
  const i = list.findIndex((x) => x.item.id === id)
  if (i < 0) throw new FixtureError('not_found', `note page ${id}`)
  return list.splice(i, 1)[0]!
}

/** 모든 vault 의 페이지에서 제목 · 본문 · 상위 페이지 이름이 질의를 품은 것 */
export function searchPages(q: string): SearchHit[] {
  const needle = q.toLowerCase()
  const out: SearchHit[] = []
  for (const [vault, pages] of Object.entries(PAGES)) {
    for (const [path, d] of pages) {
      const trail = path
        .split('/')
        .slice(0, -1)
        .map((_, i, a) => pages.get(path.split('/').slice(0, i + 1).join('/'))?.title ?? a[i]!)
      const hay = `${d.title}\n${trail.join(' / ')}\n${d.body}`.toLowerCase()
      const i = hay.indexOf(needle)
      if (i < 0) continue
      const body = d.body.replace(/\s+/g, ' ').trim()
      const j = body.toLowerCase().indexOf(needle)
      out.push({
        ref: `${vault}/${path}`,
        title: d.title,
        snippet: j > 20 ? `…${body.slice(j - 20, j + 100)}` : body.slice(0, 120),
        route: { screen: 'note', vault, key: path },
        ...(trail.length ? { context: trail.join(' / ') } : {}),
      })
    }
  }
  return out
}

// 활동 기록: vault 마다 경로 → 새것부터. 휴지통 안은 `.trash/<id>`
const LOG: Record<string, Map<string, NoteActivity[]>> = {
  work: new Map<string, NoteActivity[]>([
    [
      'roadmap/q1-plan',
      [
        { action: 'save', actor: 'plugin:folders', origin: 'process', detail: { fields: ['body'] }, at: at(35) },
        { action: 'save', actor: 'agent', origin: null, detail: { fields: ['body', 'image'] }, at: at(180) },
        { action: 'move', actor: 'app', origin: null, detail: { from: 'q1-plan', to: 'roadmap/q1-plan' }, at: at(600) },
        { action: 'create', actor: 'plugin:folders', origin: 'screen', detail: { parent: null }, at: at(2000) },
      ],
    ],
  ]),
}
const logOf = (vault = 'work') => (LOG[vault] ??= new Map())
type Via = { _via?: { plugin?: string; origin?: 'screen' | 'process' } }
const SAVE_MERGE_MS = 10 * 60_000

function log(vault: string | undefined, path: string, action: NoteActivity['action'], args: unknown, detail: NoteActivity['detail'] = {}) {
  const v = (args as Via)._via
  const e: NoteActivity = { action, actor: v?.plugin ? `plugin:${v.plugin}` : 'app', origin: v?.plugin ? (v.origin ?? 'screen') : null, detail, at: new Date().toISOString() }
  const list = logOf(vault).get(path) ?? []
  const last = list[0]
  if (action === 'save' && last?.action === 'save' && last.actor === e.actor && last.origin === e.origin && Date.now() - Date.parse(last.at) < SAVE_MERGE_MS) {
    last.detail = { fields: [...new Set([...(last.detail.fields ?? []), ...(detail.fields ?? [])])] }
    last.at = e.at
  } else logOf(vault).set(path, [e, ...list])
}

function rekey(vault: string | undefined, from: string, to: string) {
  const m = logOf(vault)
  for (const [k, list] of [...m]) {
    if (k !== from && !k.startsWith(`${from}/`)) continue
    m.delete(k)
    m.set(to + k.slice(from.length), list)
  }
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
  'note.activity': ({ vault, path }) => ({ vault: vault ?? 'work', path, items: logOf(vault).get(path) ?? [] }),
  'note.create': (args) => {
    const { vault, parent, title, body } = args
    const list = siblings(vault, parent ?? '')
    const base = (parent ? `${parent}/` : '') + slug(title)
    let path = base
    for (let n = 2; store(vault).pages.has(path); n++) path = `${base}-${n}`
    store(vault).pages.set(path, { title: title.trim() || 'page', icon: null, body: body ?? '', updated: new Date().toISOString(), rev: 1, children: [] })
    list.push(path)
    log(vault, path, 'create', args, { parent: parent ?? null })
    changed()
    return page(vault, path)
  },
  'note.save': (args) => {
    const { vault, path, title, icon, body, revision } = args
    const d = doc(vault, path)
    if (revision && revision !== `r${d.rev}`) throw new FixtureError('conflict', `note page changed: ${path}`)
    if (title?.trim()) d.title = title.trim()
    if (icon !== undefined) d.icon = icon.trim() || null
    if (body !== undefined) d.body = body
    d.rev += 1
    d.updated = new Date().toISOString()
    const fields = (['title', 'icon', 'body'] as const).filter((k) => args[k] !== undefined)
    log(vault, path, 'save', args, { fields })
    changed()
    return { revision: `r${d.rev}`, updated: d.updated }
  },
  'note.move': (args) => {
    const { vault, path, parent = '', before } = args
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
    rekey(vault, path, next)
    log(vault, next, 'move', args, { from: path, to: next })
    changed()
    return { path: next }
  },
  'note.delete': (args) => {
    const { vault, path } = args
    const list = siblings(vault, parentOf(path))
    list.splice(list.indexOf(path), 1)
    const pages = new Map<string, Doc>()
    for (const [k, d] of [...store(vault).pages]) {
      if (k !== path && !k.startsWith(`${path}/`)) continue
      pages.set(k, d)
      store(vault).pages.delete(k)
    }
    const d = pages.get(path)!
    const id = `${new Date().toISOString().replace(/\D/g, '').slice(0, 14)}-${path.split('/').pop()}`
    trashOf(vault).unshift({ item: { id, title: d.title, icon: d.icon, path, deleted_at: new Date().toISOString(), pages: pages.size }, pages })
    rekey(vault, path, `.trash/${id}`)
    log(vault, `.trash/${id}`, 'delete', args, { path })
    changed()
    return { ok: true }
  },
  'note.trash': ({ vault }) => ({ vault: vault ?? 'work', items: trashOf(vault).map((x) => x.item) }),
  'note.restore': (args) => {
    const { vault, id } = args
    const { item, pages } = takeTrashed(vault, id)
    const from = item.path ?? id
    const wanted = parentOf(from)
    const parent = wanted && store(vault).pages.has(wanted) ? wanted : ''
    const base = (parent ? `${parent}/` : '') + from.split('/').pop()
    let to = base
    for (let n = 2; store(vault).pages.has(to); n++) to = `${base}-${n}`
    for (const [k, d] of pages) {
      d.children = d.children.map((c) => to + c.slice(from.length))
      store(vault).pages.set(to + k.slice(from.length), d)
    }
    siblings(vault, parent).push(to)
    rekey(vault, `.trash/${id}`, to)
    log(vault, to, 'restore', args, { to_top: !parent && !!wanted })
    changed()
    return { path: to, to_top: !parent && !!wanted }
  },
  'note.purge': (args) => {
    const { vault, id } = args
    takeTrashed(vault, id)
    log(vault, `.trash/${id}`, 'purge', args)
    changed()
    return { ok: true }
  },
  'note.empty_trash': (args) => {
    const { vault } = args
    const gone = trashOf(vault).splice(0)
    for (const x of gone) log(vault, `.trash/${x.item.id}`, 'purge', args)
    const removed = gone.length
    changed()
    return { removed }
  },
  'note.add_image': (args) => {
    log(args.vault, args.path, 'save', args, { fields: ['image'] })
    return { src: `img-${Date.now().toString(36)}.${args.mime.split('/')[1] ?? 'png'}` }
  },
  'note.image': () => ({ url: CHART }),
} satisfies Handlers
