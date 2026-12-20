// 고정 자료: project 목록 · 만들기 · 이름 바꾸기 · 지우기와 Run 이 일할 곳.
import { emitLocal } from '../api'
import type { ProjectInfo, WorkPlace } from '../api-types'
import { RUNS, TASKS } from './data'
import { retargetFolders } from './folders'
import { WORKSPACES } from './system'
import { FixtureError, type Handlers } from './types'

const ROOT = '/Users/alex/.tting/workspace'
const READY_MS = 600
const NAME = /^[\p{L}\p{N}][\p{L}\p{N} ._-]{0,63}$/u
const changed = (scope: string) => setTimeout(() => emitLocal({ kind: 'changed', data: { scope } }), 0)

type Extra = Pick<ProjectInfo, 'kind' | 'state' | 'error' | 'git'> & { link?: string }
/** 예시 project 는 모두 받은 git 저장소다. 화면에서 만든 것만 여기에 상태를 둔다 */
const made = new Map<string, Extra>()

function info(ws: string, name: string): ProjectInfo {
  const ref = `${ws}/${name}`
  const x = made.get(ref) ?? { kind: 'git', state: 'ready', error: null, git: { url: `https://github.com/${ws}/${name}.git`, branch: 'main' } }
  const path = `${ROOT}/${ws}/project/${name}`
  const { link, ...rest } = x
  if (link) return { name, ref, ...rest, path, work_dir: link, linked: true }
  return { name, ref, ...rest, path, work_dir: `${path}/${x.kind === 'git' ? 'git' : 'files'}` }
}

function find(project: string) {
  const [ws = '', name = ''] = project.split('/')
  const w = WORKSPACES.find((x) => x.name === ws)
  const i = w?.projects.findIndex((p) => p.name === name) ?? -1
  if (!w || i < 0) throw new FixtureError('not_found', `Project ${project} is not in your workspaces.`)
  return { w, i, ws, name }
}

const checkName = (name: string) => {
  if (!NAME.test(name) || /[ .]$/.test(name)) throw new FixtureError('invalid', `Use letters, digits, spaces, - _ . for the name: ${name}`)
}

export default {
  'projects.list': () => ({ items: WORKSPACES.map((w) => ({ name: w.name, projects: w.projects.map((p) => info(w.name, p.name)) })), default: WORKSPACES[0]!.name }),
  'projects.create': ({ workspace, name, source, url, branch, path }) => {
    const w = WORKSPACES.find((x) => x.name === (workspace ?? WORKSPACES[0]!.name)) ?? WORKSPACES[0]!
    checkName(name)
    if (w.projects.some((p) => p.name === name)) throw new FixtureError('conflict', `A project named ${name} is already in this workspace.`)
    const ref = `${w.name}/${name}`
    const git = source === 'git' ? { url: url ?? '', branch: branch ?? null } : source === 'folder' && path?.endsWith('.git') ? { url: path } : null
    const waits = source !== 'empty' && source !== 'link'
    made.set(ref, { kind: git ? 'git' : 'files', state: waits ? 'preparing' : 'ready', error: null, git, ...(source === 'link' && path ? { link: path } : {}) })
    w.projects.push({ name })
    if (waits)
      setTimeout(() => {
        const x = made.get(ref)
        const failed = (url ?? path ?? '').includes('missing')
        if (x) made.set(ref, { ...x, state: failed ? 'failed' : 'ready', error: failed ? 'git clone failed: repository not found' : null })
        changed('projects')
      }, READY_MS)
    changed('projects')
    return { ref, name, workspace: w.name, state: waits ? 'preparing' : 'ready' }
  },
  'projects.rename': ({ project, name }) => {
    const { w, i, ws } = find(project)
    checkName(name)
    if (w.projects.some((p) => p.name === name)) throw new FixtureError('conflict', `A project named ${name} is already in this workspace.`)
    const next = `${ws}/${name}`
    w.projects[i] = { name }
    const x = made.get(project)
    if (x) (made.delete(project), made.set(next, x))
    for (const t of TASKS) if (t.project === project) t.project = next
    for (const r of RUNS) if (r.project === project) r.project = next
    retargetFolders(project, next)
    for (const s of ['projects', 'tasks', 'folders']) changed(s)
    return { ref: next, name }
  },
  'projects.delete': ({ project }) => {
    const { w, i, ws, name } = find(project)
    w.projects.splice(i, 1)
    made.delete(project)
    let tasks = 0
    for (const t of TASKS) if (t.project === project) (tasks++, (t.project = null))
    for (const s of ['projects', 'tasks', 'folders']) changed(s)
    return { ok: true, tasks, trash: `${ROOT}/${ws}/.trash/20261215T120000-${name}` }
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
    const [ws = '', name = ''] = (t.project ?? '').split('/')
    const p = WORKSPACES.find((w) => w.name === ws)?.projects.some((x) => x.name === name) ? info(ws, name) : null
    if (!p) return { project: null, kind: 'home', path: ROOT, branch: null, state: 'ready', error: null }
    const r = run ? RUNS.find((x) => x.id === run) : undefined
    if (r && p.kind === 'git') return { project: p.ref, kind: 'git', path: `${p.work_dir}/runs/${r.id.toLowerCase()}`, branch: r.branch ?? `run/${r.id.toLowerCase()}`, state: 'ready', error: null }
    return { project: p.ref, kind: p.kind, path: p.work_dir, branch: p.kind === 'git' ? (p.git?.branch ?? 'main') : null, state: p.state, error: p.error }
  },
} satisfies Handlers
