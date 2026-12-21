// 할 일 · Note 페이지 활동 기록: 무엇을 바꿨고 누가(앱 화면 · 에이전트 · 플러그인 화면 · 플러그인 백그라운드 · Task MCP 원본) 바꿨나
import { ListRow } from '@tting-task-manager/ui'
import { Bot, Cable, Monitor, MonitorSmartphone, Puzzle } from 'lucide-react'
import type { ActivityBy, ItemActivity, NoteActivity } from '../api-types'
import { ago, type MsgKey, shortDate, useT } from '../i18n'
import { findPerson, usePeople, type Who } from './people'
import { statusLabel } from './task'

const FIELDS: Record<string, MsgKey> = {
  title: 'chat.activity_field_title',
  body: 'chat.activity_field_body',
  priority_level: 'chat.activity_field_priority_level',
  project: 'chat.activity_field_project',
  priority: 'chat.activity_field_priority',
  due: 'chat.activity_field_due',
  tags: 'chat.activity_field_tags',
  assignee: 'chat.activity_field_assignee',
}

const NOTE_FIELDS: Record<string, MsgKey> = {
  title: 'note.activity_field_title',
  icon: 'note.activity_field_icon',
  body: 'note.activity_field_body',
  image: 'note.activity_field_image',
}

const REPORTED: Record<string, MsgKey> = {
  progress: 'chat.activity_report_progress',
  blocked: 'chat.activity_report_blocked',
  done: 'chat.activity_report_done',
}

const DECIDED: Record<string, MsgKey> = {
  today: 'tasks.decided_today',
  tomorrow: 'tasks.decided_tomorrow',
  ignore: 'tasks.decided_ignore',
}

/** 담당자 · 기한 · 프로젝트는 무엇으로 바뀌었는지까지 적는다 */
function changeTexts(e: ItemActivity, t: ReturnType<typeof useT>, people: Who[]): string[] {
  const c = e.detail.changes ?? {}
  const out: string[] = []
  if (c.assignee) {
    const p = findPerson(people, c.assignee.to)
    out.push(c.assignee.to ? t('chat.activity_assignee', { name: p ? (p.me ? t('tasks.assignee_me') : p.name) : c.assignee.to }) : t('chat.activity_assignee_cleared'))
  }
  if (c.due) out.push(c.due.to ? t('chat.activity_due', { date: shortDate(c.due.to) }) : t('chat.activity_due_cleared'))
  if (c.project) out.push(c.project.to ? t('chat.activity_project', { name: c.project.to }) : t('chat.activity_project_cleared'))
  return out
}

export function activityText(e: ItemActivity, t: ReturnType<typeof useT>, people: Who[] = []): string {
  switch (e.action) {
    case 'update': {
      const changed = changeTexts(e, t, people)
      const rest = (e.detail.fields ?? []).filter((f) => !(f in (e.detail.changes ?? {})))
      const names = { fields: rest.map((f) => (FIELDS[f] ? t(FIELDS[f]) : f)).join(' · ') }
      if (e.detail.tidy) return t('chat.activity_tidy', names)
      if (!changed.length || rest.length) changed.push(t('chat.activity_update', names))
      return changed.join(' · ')
    }
    case 'move':
      return t('chat.activity_move', { from: statusLabel(e.detail.from), to: statusLabel(e.detail.to) })
    case 'decide': {
      const k = DECIDED[e.detail.action ?? '']
      return k ? t(k) : t('chat.activity_decided_date', { date: shortDate(e.detail.until ?? '') })
    }
    case 'report':
      return t(REPORTED[e.detail.kind ?? ''] ?? 'chat.activity_report_progress')
    case 'memo':
      return t('chat.activity_memo', { title: e.detail.title ?? e.detail.memo ?? '' })
    case 'mail':
      return t('chat.activity_mail', { title: e.detail.title ?? '' })
    case 'create': {
      const o = e.detail.origin
      return o ? t(`chat.activity_create_${o.kind}`, { title: o.title ?? '' }) : t('chat.activity_create')
    }
    default:
      return t(`chat.activity_${e.action}`)
  }
}

export function noteActivityText(e: NoteActivity, t: ReturnType<typeof useT>): string {
  switch (e.action) {
    case 'save':
      return t('note.activity_save', { fields: (e.detail.fields ?? []).map((f) => (NOTE_FIELDS[f] ? t(NOTE_FIELDS[f]) : f)).join(' · ') })
    case 'move':
      return e.detail.from === e.detail.to ? t('note.activity_reorder') : t('note.activity_move', { from: e.detail.from ?? '' })
    case 'task':
      return t('note.activity_task', { title: e.detail.title ?? e.detail.ref ?? '' })
    default:
      return t(`note.activity_${e.action}`)
  }
}

/** `plugin:<id>` 이면 플러그인 id, 아니면 null */
export const pluginOf = (actor: string): string | null => (actor.startsWith('plugin:') ? actor.slice('plugin:'.length) : null)

const fromConnection = (actor: string) => actor.startsWith('connection:')

/** 폰 · 웹의 tting 에서 리모트로 한 일 */
const REMOTE = 'remote'

/** 플러그인 이름: 서버가 붙인 `actor_name` → `pluginName` → id */
export function ActivityList<E extends ActivityBy>({
  items,
  text = (e, t, people) => activityText(e as unknown as ItemActivity, t, people),
  pluginName = (id) => id,
}: {
  items: E[]
  text?: (e: E, t: ReturnType<typeof useT>, people: Who[]) => string
  pluginName?: (id: string) => string
}) {
  const t = useT()
  const people = usePeople()
  const who = (e: E) => {
    if (fromConnection(e.actor)) return t('chat.activity_by_connection', { name: e.actor_name || e.actor.slice('connection:'.length) })
    const id = pluginOf(e.actor)
    if (e.actor === REMOTE) return t('chat.activity_by_remote')
    if (!id) return t(e.actor === 'agent' ? 'chat.activity_by_agent' : 'chat.activity_by_app')
    const name = e.actor_name || pluginName(id)
    return t(e.origin === 'process' ? 'chat.activity_by_plugin_process' : 'chat.activity_by_plugin_screen', { name })
  }
  return (
    <>
      {items.map((e, i) => {
        const icon = pluginOf(e.actor) ? <Puzzle /> : fromConnection(e.actor) ? <Cable /> : e.actor === 'agent' ? <Bot /> : e.actor === REMOTE ? <MonitorSmartphone /> : <Monitor />
        return (
          <ListRow
            key={`${e.at}-${i}`}
            leading={<span className="text-ink2 [&_svg]:size-4">{icon}</span>}
            title={text(e, t, people)}
            subtitle={`${who(e)} · ${ago(e.at)}`}
            interactive={false}
          />
        )
      })}
    </>
  )
}
