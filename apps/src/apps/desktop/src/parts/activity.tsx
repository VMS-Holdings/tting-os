// 할 일 활동 기록: 무엇을 바꿨고 누가(앱 화면 · 에이전트 · 플러그인 화면 · 플러그인 백그라운드) 바꿨나
import { ListRow } from '@tting-os/ui'
import { Bot, Monitor, Puzzle } from 'lucide-react'
import type { ItemActivity } from '../api-types'
import { ago, type MsgKey, shortDate, useT } from '../i18n'
import { useLatest } from '../shell/data'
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
    default:
      return t(`chat.activity_${e.action}`)
  }
}

/** `plugin:<id>` 이면 플러그인 id, 아니면 null */
export const pluginOf = (actor: string): string | null => (actor.startsWith('plugin:') ? actor.slice('plugin:'.length) : null)

export function ActivityList({ items }: { items: ItemActivity[] }) {
  const t = useT()
  const plugins = useLatest('plugins.list', {}, { scopes: ['plugins'] }).data?.items ?? []
  const who = (e: ItemActivity) => {
    const id = pluginOf(e.actor)
    if (!id) return t(e.actor === 'agent' ? 'chat.activity_by_agent' : 'chat.activity_by_app')
    const name = plugins.find((p) => p.id === id)?.name ?? id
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
            title={activityText(e, t)}
            subtitle={`${who(e)} · ${ago(e.at)}`}
            interactive={false}
          />
        )
      })}
    </>
  )
}
