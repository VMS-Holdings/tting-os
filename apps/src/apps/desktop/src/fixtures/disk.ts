// 고정 자료: Explorer 에 내준 폴더와 그 안의 파일 작업. 내준 폴더마다 같은 예시 파일로 시작한다.
import { emitLocal } from '../api'
import type { DiskEntry, DiskRoot } from '../api-types'
import { DEMO } from './demoWidgets'
import { FixtureError, type Handlers } from './types'

const DAY = 86_400_000
const at = (daysAgo: number) => Date.UTC(2026, 11, 21, 9) - daysAgo * DAY
const entry = (name: string, kind: DiskEntry['kind'], size: number, daysAgo: number): DiskEntry => ({ name, kind, size, modified_ms: at(daysAgo), hidden: name.startsWith('.') })
const dir = (name: string, daysAgo: number) => entry(name, 'dir', 0, daysAgo)
const file = (name: string, size: number, daysAgo: number) => entry(name, 'file', size, daysAgo)

type Tree = Record<string, DiskEntry[]>
const SEED: Tree = {
  '': [dir('.git', 0), dir('docs', 3), dir('src', 1), file('.env.example', 212, 30), file('README.md', 3480, 5), file('package.json', 1264, 2)],
  '.git': [],
  docs: [file('weekly-report.md', 9120, 3), file('billing-rules.pdf', 284_300, 12)],
  src: [dir('billing', 1), file('app.ts', 2210, 4), file('index.ts', 640, 9)],
  'src/billing': [file('report.ts', 4870, 1), file('rollup.sql', 1930, 1)],
}

const DESKTOP = '/Users/alex/.tting/desktop'
const roots: DiskRoot[] = [
  { path: DESKTOP, name: 'desktop', exists: true, builtin: true },
  { path: '/Users/alex/Projects/ads-billing', name: 'ads-billing', exists: true, builtin: false },
  { path: DEMO.organize.root, name: DEMO.organize.root.split('/').pop()!, exists: true, builtin: false },
]
const trees = new Map<string, Tree>([
  [DESKTOP, { '': [] }],
  [roots[1]!.path, structuredClone(SEED)],
  [DEMO.organize.root, { '': DEMO.organize.messy.map((name, i) => file(name, 180_000 + i * 73_100, i * 3 + 1)) }],
])
/** 고쳐 쓴 파일의 글. 없는 파일은 빈 글로 읽힌다 */
const texts = new Map<string, string>()
const textKey = (root: string, path: string) => `${root}\n${path}`
let seeded = false
function fileOf(root: string, path: string): DiskEntry {
  const [d, name] = split(path)
  const e = listOf(treeOf(root), d).find((x) => x.name === name)
  if (!e) throw new FixtureError('invalid', `No such item: ${path}`)
  if (e.kind !== 'file' || /\.(pdf|png|jpg)$/.test(name)) throw new FixtureError('invalid', `${name} is not a text file the app can open.`)
  return e
}
const changed = () => setTimeout(() => emitLocal({ kind: 'changed', data: { scope: 'disk' } }), 0)

const join = (d: string, name: string) => (d ? `${d}/${name}` : name)
const split = (path: string): [string, string] => {
  const i = path.lastIndexOf('/')
  return i < 0 ? ['', path] : [path.slice(0, i), path.slice(i + 1)]
}
const sorted = (list: DiskEntry[]) => [...list].sort((a, b) => Number(a.kind !== 'dir') - Number(b.kind !== 'dir') || a.name.toLowerCase().localeCompare(b.name.toLowerCase()))

function treeOf(root: string): Tree {
  const t = trees.get(root)
  if (!t) throw new FixtureError('forbidden', `The app has no access to this folder: ${root}`)
  return t
}
function listOf(t: Tree, d: string): DiskEntry[] {
  const list = t[d]
  if (!list || d.includes('..')) throw new FixtureError('invalid', `No such folder: ${d}`)
  return list
}
function free(list: DiskEntry[], name: string): string {
  const has = (n: string) => list.some((e) => e.name === n)
  if (!has(name)) return name
  const dot = name.lastIndexOf('.')
  const [stem, ext] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, '']
  for (let n = 2; ; n++) if (!has(`${stem} ${n}${ext}`)) return `${stem} ${n}${ext}`
}
/** 폴더 하나와 그 아래를 다른 자리 · 다른 나무로 옮겨 적는다 */
function carry(from: Tree, fromDir: string, to: Tree, toDir: string, move: boolean): void {
  for (const key of Object.keys(from).filter((k) => k === fromDir || k.startsWith(`${fromDir}/`))) {
    to[toDir + key.slice(fromDir.length)] = structuredClone(from[key]!)
    if (move) delete from[key]
  }
}

export default {
  'disk.roots': () => ({ items: roots }),
  'disk.grant': ({ path }) => {
    const clean = path.replace(/\/+$/, '')
    const known = roots.find((r) => r.path === clean)
    if (known) return known
    let root: DiskRoot
    {
      root = { path: clean, name: clean.split('/').pop() || clean, exists: true, builtin: false }
      roots.push(root)
      trees.set(clean, structuredClone(SEED))
      changed()
    }
    return root
  },
  'disk.revoke': ({ path }) => {
    const i = roots.findIndex((r) => r.path === path && !r.builtin)
    if (i >= 0) {
      roots.splice(i, 1)
      trees.delete(path)
      changed()
    }
    return { ok: true }
  },
  'disk.list': ({ root, dir: d = '' }) => ({ root, dir: d, path: d ? `${root}/${d}` : root, items: sorted(listOf(treeOf(root), d)), more: false }),
  'disk.path': ({ root, path }) => (treeOf(root), { path: path ? `${root}/${path}` : root }),
  'disk.seed': ({ files }) => {
    if (seeded) return { seeded: false }
    seeded = true
    const list = listOf(treeOf(DESKTOP), '')
    for (const f of files) {
      if (list.some((e) => e.name === f.name)) continue
      list.push(entry(f.name, 'file', f.text.length, 0))
      texts.set(textKey(DESKTOP, f.name), f.text)
    }
    changed()
    return { seeded: true }
  },
  'disk.read': ({ root, path }) => {
    const e = fileOf(root, path)
    return { text: texts.get(textKey(root, path)) ?? '', modified_ms: e.modified_ms, size: e.size }
  },
  'disk.write': ({ root, path, text, expect_ms }) => {
    const e = fileOf(root, path)
    if (expect_ms !== undefined && expect_ms !== e.modified_ms) throw new FixtureError('conflict', `${e.name} changed on disk after you opened it.`)
    texts.set(textKey(root, path), text)
    e.size = text.length
    e.modified_ms = Math.max(Date.now(), e.modified_ms + 1)
    changed()
    return { modified_ms: e.modified_ms, size: e.size }
  },
  'disk.create': ({ root, dir: d = '', name, kind }) => {
    const t = treeOf(root)
    const list = listOf(t, d)
    if (list.some((e) => e.name === name)) throw new FixtureError('conflict', `Something named ${name} is already there.`)
    list.push(entry(name, kind, 0, 0))
    if (kind === 'dir') t[join(d, name)] = []
    changed()
    return { name }
  },
  'disk.rename': ({ root, path, name }) => {
    const t = treeOf(root)
    const [d, old] = split(path)
    const list = listOf(t, d)
    const e = list.find((x) => x.name === old)
    if (!e) throw new FixtureError('invalid', `No such item: ${path}`)
    if (name !== old && list.some((x) => x.name === name)) throw new FixtureError('conflict', `Something named ${name} is already there.`)
    if (e.kind === 'dir') carry(t, path, t, join(d, name), true)
    e.name = name
    e.hidden = name.startsWith('.')
    changed()
    return { name }
  },
  'disk.transfer': ({ root, paths, to_root, to_dir = '', copy = false }) => {
    const from = treeOf(root)
    const to = treeOf(to_root ?? root)
    const dest = listOf(to, to_dir)
    for (const path of paths) {
      const [d, name] = split(path)
      const src = listOf(from, d)
      const e = src.find((x) => x.name === name)
      if (!e) throw new FixtureError('invalid', `No such item: ${path}`)
      if (from === to && (to_dir === path || to_dir.startsWith(`${path}/`))) throw new FixtureError('invalid', `${name} cannot be moved or copied into itself.`)
      if (!copy && from === to && d === to_dir) continue
      if (!copy && dest.some((x) => x.name === name)) throw new FixtureError('conflict', `Something named ${name} is already there.`)
      const as = copy ? free(dest, name) : name
      if (e.kind === 'dir') carry(from, path, to, join(to_dir, as), !copy)
      dest.push({ ...e, name: as })
      if (!copy) src.splice(src.indexOf(e), 1)
    }
    changed()
    return { ok: true, count: paths.length }
  },
  'disk.trash': ({ root, paths }) => {
    const t = treeOf(root)
    for (const path of paths) {
      const [d, name] = split(path)
      const list = listOf(t, d)
      const i = list.findIndex((x) => x.name === name)
      if (i < 0) continue
      for (const key of Object.keys(t).filter((k) => k === path || k.startsWith(`${path}/`))) delete t[key]
      list.splice(i, 1)
    }
    changed()
    return { ok: true, count: paths.length }
  },
} satisfies Handlers
