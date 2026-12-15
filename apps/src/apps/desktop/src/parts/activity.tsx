// 할 일 · Note 페이지 활동 기록: 무엇을 바꿨고 누가(앱 화면 · 에이전트 · 플러그인 화면 · 플러그인 백그라운드) 바꿨나
import { ListRow } from '@tting-os/ui'
import { Bot, Monitor, Puzzle } from 'lucide-react'
import type { ActivityBy, ItemActivity, NoteActivity } from '../api-types'
import { ago, type MsgKey, shortDate, useT } from '../i18n'
import { statusLabel } from './task'

const FIELDS: Record<string, MsgKey> = {
  title: 'chat.activity_field_title',
  body: 'chat.activity_field_body',
  priority_level: 'chat.activity_field_priority_level',
  project: 'chat.activity_field_project',
  priority: 'chat.activity_field_priority',
  due: 'chat.activity_field_due',
  tags: 'chat.activity_field_tags',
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

export function activityText(e: ItemActivity, t: ReturnType<typeof useT>): string {
  switch (e.action) {
    case 'update':
      return t('chat.activity_update', { fields: (e.detail.fields ?? []).map((f) => (FIELDS[f] ? t(FIELDS[f]) : f)).join(' · ') })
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
    default:
      return t(`note.activity_${e.action}`)
  }
}

/** `plugin:<id>` 이면 플러그인 id, 아니면 null */
export const pluginOf = (actor: string): string | null => (actor.startsWith('plugin:') ? actor.slice('plugin:'.length) : null)

/** 플러그인 이름: 서버가 붙인 `actor_name` → `pluginName` → id */
export function ActivityList<E extends ActivityBy>({
  items,
  text = (e, t) => activityText(e as unknown as ItemActivity, t),
  pluginName = (id) => id,
}: {
  items: E[]
  text?: (e: E, t: ReturnType<typeof useT>) => string
  pluginName?: (id: string) => string
}) {
  const t = useT()
  const who = (e: E) => {
    const id = pluginOf(e.actor)
    if (!id) return t(e.actor === 'agent' ? 'chat.activity_by_agent' : 'chat.activity_by_app')
    const name = e.actor_name || pluginName(id)
    return t(e.origin === 'process' ? 'chat.activity_by_plugin_process' : 'chat.activity_by_plugin_screen', { name })
  }
  return (
    <>
      {items.map((e, i) => {
        const icon = pluginOf(e.actor) ? <Puzzle /> : e.actor === 'agent' ? <Bot /> : <Monitor />
        return (
          <ListRow
            key={`${e.at}-${i}`}
            leading={<span className="text-ink2 [&_svg]:size-4">{icon}</span>}
            title={text(e, t)}
            subtitle={`${who(e)} · ${ago(e.at)}`}
            interactive={false}
          />
        )
      })}
    </>
  )
}
