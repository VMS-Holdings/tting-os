// app.find 고정 자료: 다른 묶음의 목록에서 이름으로 찾는다 (서버 app-server/src/find.rs 와 같은 칸)
import type { FoundHit } from '../api-types'
import app from './app'
import folders from './folders'
import jobs from './jobs'
import mail from './mail'
import trigger from './trigger'
import type { Handlers } from './types'

const has = (q: string, ...fields: (string | null | undefined)[]) => {
  const all = fields.join(' ').toLowerCase()
  return q.toLowerCase().split(/\s+/).every((w) => all.includes(w))
}

export default {
  'app.find': ({ q, workspace, limit = 8 }) => {
    const tree = folders['folders.tree']({ workspace })
    const live = tree.folders.filter((f) => !f.archived_at)
    const auto = (id: string, kind: FoundHit['kind'], title: string, snippet: string): FoundHit => ({ ref: id, title, snippet, kind, route: { screen: 'trigger', tab: kind === 'watch' ? 'watch' : 'scheduler', ref: id } })
    const sections = {
      folders: live
        .filter((f) => has(q, f.name))
        .map((f): FoundHit => ({
          ref: f.id,
          title: f.name,
          snippet: '',
          kind: f.kind === 'project' ? 'project' : 'folder',
          context: live.find((p) => p.id === f.parent_id)?.name,
          route: { screen: 'explorer', key: f.id },
        })),
      people: app['app.people']()
        .people.filter((p) => has(q, p.name, p.handle, p.group, p.ids.email, p.ids.github))
        .map((p): FoundHit => ({ ref: p.handle, title: p.name, snippet: [`@${p.handle}`, p.group].filter(Boolean).join(' · '), route: { screen: 'people', key: p.handle } })),
      mails: mail['mail.received']({})
        .items.filter((m) => has(q, m.title, m.meta.from?.name, m.meta.from?.email))
        .map((m): FoundHit => ({
          ref: m.id,
          title: m.title ?? '',
          snippet: [m.meta.from?.name, m.meta.from?.email].filter(Boolean).join(' · '),
          at: m.created_at ?? undefined,
          route: { screen: 'mail', tab: 'received', key: m.id },
        })),
      automations: [
        ...trigger['watch.list']({}).items.map((w) => auto(w.id, 'watch', w.task?.title ?? w.task_id, w.refs.map((r) => r.url).join(' · '))),
        ...trigger['schedules.list']().items.map((s) => auto(s.id, 'schedule', s.title, s.note ?? '')),
        ...jobs['jobs.list']().items.map((j) => auto(j.id, 'job', j.title, j.prompt)),
      ].filter((h) => has(q, h.title, h.snippet)),
    }
    return { sections: Object.fromEntries(Object.entries(sections).map(([k, v]) => [k, v.slice(0, limit)])) as typeof sections }
  },
} satisfies Handlers
