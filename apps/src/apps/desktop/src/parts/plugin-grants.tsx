// 플러그인 권한: 처음 쓸 때 뜨는 승인 창, Settings 의 범위별 켜고 끄기.
import { AlertDialog, Badge, Segmented } from '@tting-task-manager/ui'
import * as React from 'react'
import type { PluginAsk, PluginGrant, PluginGrantState } from '../api-types'
import { tKey, useT } from '../i18n'
import { act, useLatest, useServerEvent } from '../shell/data'

export const scopeLabel = (scope: string) => tKey(`plugins.scope.${scope.replace(/[:.]/g, '_')}`)

/** 셸에 한 번 둔다. 서버가 `plugin_ask` 를 보내면 묻고, 답하면 기다리던 host.call 이 이어진다 */
export function PluginAskDialog() {
  const t = useT()
  const [queue, setQueue] = React.useState<PluginAsk[]>([])
  useServerEvent((e) => {
    if (e.kind !== 'plugin_ask') return
    setQueue((q) => (q.some((x) => x.id === e.data.id && x.scope === e.data.scope) ? q : [...q, e.data]))
  })
  const ask = queue[0]
  const answered = React.useRef<PluginAsk | null>(null)
  if (!ask) return null
  const answer = (state: PluginGrantState) => {
    if (answered.current === ask) return
    answered.current = ask
    void act('plugins.grant', { id: ask.id, scope: ask.scope, state })
    setQueue((q) => q.slice(1))
  }
  return (
    <AlertDialog
      open
      onOpenChange={(o) => !o && answer('deny')}
      title={t('plugins.ask.title', { name: ask.name, scope: scopeLabel(ask.scope) })}
      description={
        <span className="flex flex-col gap-2" data-plugin-ask={ask.scope}>
          <code className="font-mono text-meta">{ask.scope}</code>
          {ask.reason ? <span>{t('plugins.ask.reason', { reason: ask.reason })}</span> : null}
          <span>{t('plugins.ask.hint')}</span>
        </span>
      }
      confirmLabel={t('plugins.grant.allow')}
      cancelLabel={t('plugins.grant.deny')}
      onConfirm={() => answer('allow')}
    />
  )
}

/** 플러그인 화면의 플러그인 설정: 범위 · 동작 · 네트워크마다 허용 / 거절 (사람이 누르는 동작은 화면에서만 / 거절) */
export function PluginGrants({ id }: { id: string }) {
  const t = useT()
  const list = useLatest('plugins.permissions', { id }, { scopes: ['plugins'] })
  const items = list.data?.items ?? []
  if (!items.length) return null
  const set = async (g: PluginGrant, state: PluginGrantState) => {
    if ((await act('plugins.grant', { id, scope: g.scope, state })) !== undefined) list.reload()
  }
  return (
    <ul className="flex flex-col divide-y divide-line" data-plugin-grants={id}>
      {items.map((g) => (
        <li key={g.scope} className="flex items-center justify-between gap-4 py-2">
          <span className="flex min-w-0 flex-col">
            <span className="flex items-center gap-2 text-sub text-ink">
              {scopeLabel(g.scope)}
              {g.state === 'ask' ? <Badge tone="outline">{t('plugins.grant.ask_badge')}</Badge> : null}
            </span>
            <span className="truncate font-mono text-min text-ink2">{g.hosts?.length ? g.hosts.join(' · ') : g.scope}</span>
          </span>
          <Segmented<PluginGrantState>
            aria-label={scopeLabel(g.scope)}
            value={g.state}
            onChange={(v) => void set(g, v)}
            options={g.choices.map((c) => ({ value: c, label: t(`plugins.grant.${c}`) }))}
          />
        </li>
      ))}
    </ul>
  )
}
