// 고정 자료: project 목록 · 만들기 · 이름 바꾸기 · 지우기와 Run 이 일할 곳.
import { emitLocal } from '../api'
import type { ProjectInfo, WorkPlace } from '../api-types'
import { RUNS, TASKS } from './data'
import { retargetFolders } from './folders'
import { PROJECTS } from './system'
import { FixtureError, type Handlers } from './types'

const ROOT = '/Users/alex/.tting/project'
const READY_MS = 600
const NAME = /^[\p{L}\p{N}][\p{L}\p{N} ._-]{0,63}$/u
const changed = (scope: string) => setTimeout(() => emitLocal({ kind: 'changed', data: { scope } }), 0)

type Extra = Pick<ProjectInfo, 'kind' | 'state' | 'error' | 'git'>
/** 예시 project 는 모두 받은 git 저장소다. 화면에서 만든 것만 여기에 상태를 둔다 */
const made = new Map<string, Extra>()

function info(name: string): ProjectInfo {
  const x = made.get(name) ?? { kind: 'git', state: 'ready', error: null, git: { url: `https://github.com/acme/${name}.git`, branch: 'main' } }
  const path = `${ROOT}/${name}`
  return { name, ...x, path, work_dir: `${path}/${x.kind === 'git' ? 'git' : 'files'}` }
}

function find(project: string) {
  const i = PROJECTS.findIndex((p) => p.name === project)
  if (i < 0) throw new FixtureError('not_found', `Project ${project} is not in your projects.`)
  return i
}

const checkName = (name: string) => {
  if (!NAME.test(name) || /[ .]$/.test(name)) throw new FixtureError('invalid', `Use letters, digits, spaces, - _ . for the name: ${name}`)
  if (PROJECTS.some((p) => p.name === name)) throw new FixtureError('conflict', `A project named ${name} already exists.`)
}

export default {
  'projects.list': () => ({ items: PROJECTS.map((p) => info(p.name)) }),
  'projects.create': ({ name, source, url, branch, path }) => {
    checkName(name)
    const git = source === 'git' ? { url: url ?? '', branch: branch ?? null } : source === 'folder' && path?.endsWith('.git') ? { url: path } : null
    const waits = source !== 'empty'
    made.set(name, { kind: git ? 'git' : 'files', state: waits ? 'preparing' : 'ready', error: null, git })
    PROJECTS.push({ name })
    if (waits)
      setTimeout(() => {
        const x = made.get(name)
        const failed = (url ?? path ?? '').includes('missing')
        if (x) made.set(name, { ...x, state: failed ? 'failed' : 'ready', error: failed ? 'git clone failed: repository not found' : null })
        changed('projects')
      }, READY_MS)
    changed('projects')
    return { name, state: waits ? 'preparing' : 'ready' }
  },
  'projects.rename': ({ project, name }) => {
    const i = find(project)
    checkName(name)
    PROJECTS[i] = { name }
    const x = made.get(project)
    if (x) (made.delete(project), made.set(name, x))
    for (const t of TASKS) if (t.project === project) t.project = name
    for (const r of RUNS) if (r.project === project) r.project = name
    retargetFolders(project, name)
    for (const s of ['projects', 'tasks', 'folders']) changed(s)
    return { name }
  },
  'projects.delete': ({ project }) => {
    const i = find(project)
    PROJECTS.splice(i, 1)
    made.delete(project)
    let tasks = 0
    for (const t of TASKS) if (t.project === project) (tasks++, (t.project = null))
    for (const s of ['projects', 'tasks', 'folders']) changed(s)
    return { ok: true, tasks, trash: `${ROOT}/.trash/20261215T120000-${project}` }
  },
  'projects.sync': ({ project }) => {
    const x = project ? made.get(project) : undefined
    if (project && x) made.set(project, { ...x, state: 'ready', error: null })
    changed('projects')
    return { items: project ? [{ project, git: 'cloned' }] : [] }
  },
  'runs.place': ({ task, run }): WorkPlace => {
    const t = TASKS.find((x) => x.ref === task || x.id === task)
    if (!t) throw new FixtureError('not_found', `task ${task}`)
    const p = t.project && PROJECTS.some((x) => x.name === t.project) ? info(t.project) : null
    if (!p) return { project: null, kind: 'home', path: ROOT, branch: null, state: 'ready', error: null }
    const r = run ? RUNS.find((x) => x.id === run) : undefined
    if (r && p.kind === 'git') return { project: p.name, kind: 'git', path: `${p.work_dir}/runs/${r.id.toLowerCase()}`, branch: r.branch ?? `run/${r.id.toLowerCase()}`, state: 'ready', error: null }
    return { project: p.name, kind: p.kind, path: p.work_dir, branch: p.kind === 'git' ? (p.git?.branch ?? 'main') : null, state: p.state, error: p.error }
  },
} satisfies Handlers
