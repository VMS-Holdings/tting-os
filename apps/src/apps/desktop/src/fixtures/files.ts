// files.* 고정 자료: 올린 파일을 메모리에 둔다.
import { emitLocal } from '../api'
import type { AttachedFile } from '../api-types'
import { SESSIONS } from './data'
import { FixtureError, type Handlers } from './types'

interface Kept extends AttachedFile {
  task: string | null
  session: string | null
  data: string
}

const FILES: Kept[] = []

const file = (id: string): Kept => {
  const f = FILES.find((x) => x.id === id)
  if (!f) throw new FixtureError('not_found', 'This file was deleted or can’t be found.')
  return f
}
const view = ({ id, name, mime, size }: Kept): AttachedFile => ({ id, name, mime, size })

/** 씨앗 · 시험: 붙은 파일 하나를 만들어 둔다 */
export function seedFile(f: AttachedFile & { task?: string | null; session?: string | null; data?: string }): AttachedFile {
  FILES.push({ task: null, session: null, data: '', ...f })
  return { id: f.id, name: f.name, mime: f.mime, size: f.size }
}

/** 메시지와 함께 보낸 파일을 대화와 그 할 일에 묶고 `meta.files` 모양으로 준다 */
export function sendFiles(session: string, ids: string[] | undefined) {
  const task = SESSIONS.find((s) => s.id === session)?.task_ref ?? null
  return (ids ?? []).map((id) => {
    const f = file(id)
    f.session = session
    f.task ??= task
    return { ...view(f), inline: /^image\/(png|jpeg|gif|webp)$/.test(f.mime) && f.size <= 3_750_000 }
  })
}

const changed = () => emitLocal({ kind: 'changed', data: { scope: 'files' } })

export default {
  'files.put': ({ id, name, mime, offset, data }) => {
    const bytes = Math.floor((data.length * 3) / 4) - (data.match(/=+$/)?.[0].length ?? 0)
    if (id) {
      const f = file(id)
      if (f.size !== offset) throw new FixtureError('conflict', 'offset')
      f.size += bytes
      f.data = ''
      return view(f)
    }
    const f: Kept = { id: `AF${FILES.length + 1}`, name: name ?? 'file', mime: mime || 'application/octet-stream', size: bytes, task: null, session: null, data }
    FILES.push(f)
    return view(f)
  },
  'files.attach': ({ task, files }) => {
    const items = files.map(file)
    for (const f of items) f.task = task
    changed()
    return { items: items.map(view) }
  },
  'files.list': ({ task, session }) => {
    const rooms = new Set(SESSIONS.filter((s) => (task && s.task_ref === task) || s.id === session).map((s) => s.id))
    return { items: FILES.filter((f) => (task && f.task === task) || (f.session && rooms.has(f.session))).map(view) }
  },
  'files.image': ({ id }) => {
    const f = file(id)
    if (!f.mime.startsWith('image/') || !f.data) throw new FixtureError('invalid', 'no picture')
    return { url: `data:${f.mime};base64,${f.data}` }
  },
  'files.path': ({ id }) => ({ path: `/Users/alex/.tting/data/files/${id}/${file(id).name}` }),
  'files.remove': ({ id }) => {
    FILES.splice(FILES.indexOf(file(id)), 1)
    changed()
    return { ok: true }
  },
} satisfies Handlers
