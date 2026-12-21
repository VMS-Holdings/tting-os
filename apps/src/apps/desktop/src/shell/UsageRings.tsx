// heading 의 AI 사용량: 제공자마다 고리 하나. 커서를 올리거나 키보드 포커스를 주면 그 제공자의 펼침 칸이 열리고, 다른 아이콘 단추처럼 이름표(툴팁)도 뜬다.
import { Button, Tooltip, UsageBar, UsageRing, cn } from '@tting-task-manager/ui'
import * as React from 'react'
import { call } from '../api'
import type { AgentsToday } from '../api-types'
import { dayTime, useT } from '../i18n'
import { providerName, USAGE_STALE_MS, type UsedProvider, usageLabel, usageStale, withUsage } from '../parts/providers'
import { useLatest, useServerEvent } from './data'
import { go } from './nav'

const REFRESH_MS = 60_000
const CLOSE_MS = 120
const RUN_ENDED: ReadonlySet<string> = new Set(['done', 'failed', 'stopped'])

export function UsageRings() {
  const agents = useLatest('agents.overview', {}, { scopes: ['agents'], pollMs: REFRESH_MS })
  const today = useLatest('agents.today', {}, { pollMs: REFRESH_MS })
  useServerEvent((e) => {
    if (e.kind !== 'run' || !RUN_ENDED.has(e.data.state)) return
    agents.reload()
    today.reload()
  })
  const list = withUsage(agents.data?.providers)
  if (!list.length) return null
  return (
    <div data-tour="usage" data-testid="usage-rings" className="flex shrink-0 items-center">
      {list.map((p) => (
        <Ring key={p.id} p={p} spend={today.data?.providers[p.id]} onRead={agents.reload} />
      ))}
    </div>
  )
}

function Ring({ p, spend, onRead }: { p: UsedProvider; spend: AgentsToday['providers'][string] | undefined; onRead: () => void }) {
  const t = useT()
  const [open, setOpen] = React.useState(false)
  const closing = React.useRef<ReturnType<typeof setTimeout>>(undefined)
  const asked = React.useRef(0)
  const show = () => {
    clearTimeout(closing.current)
    setOpen(true)
    // 펼칠 때 읽은 지 2분이 넘었으면 새로 읽게 한다. 읽지 못해도 알리지 않고, 같은 제공자는 2분에 한 번만 묻는다
    if (!usageStale(p.usage_at) || Date.now() - asked.current < USAGE_STALE_MS) return
    asked.current = Date.now()
    call('agents.refresh_usage', { provider: p.id }).then(onRead, () => {})
  }
  // 고리에서 펼침 칸으로 넘어가는 사이에는 닫지 않는다
  const hideSoon = () => {
    clearTimeout(closing.current)
    closing.current = setTimeout(() => setOpen(false), CLOSE_MS)
  }
  React.useEffect(() => () => clearTimeout(closing.current), [])
  const name = providerName(p.id)
  const top = Math.round(Math.max(...p.usage.map((u) => u.percent)))
  const label = t('shell.usage_of', { name, percent: top })
  return (
    <div
      className="no-drag relative flex h-heading items-center"
      data-usage={p.id}
      onPointerEnter={show}
      onPointerLeave={hideSoon}
      onFocus={show}
      onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && setOpen(false)}
      onKeyDown={(e) => e.key === 'Escape' && setOpen(false)}
    >
      {/* 이름표는 고리 왼쪽에 띄운다(아래에는 펼침 칸이 열린다). 왼쪽 단추를 가리지 않게 고리를 벗어나면 바로 닫는다 */}
      <Tooltip content={label} side="left" disableHoverableContent>
        <button
          type="button"
          aria-label={label}
          aria-expanded={open}
          className={cn('flex h-8 cursor-default items-center rounded-md px-1 hover:bg-hover', open && 'bg-hover')}
        >
          <UsageRing provider={p.id} name={name} limits={p.usage.map((u) => u.percent)} />
        </button>
      </Tooltip>
      {open ? (
        <div role="group" aria-label={name} data-testid="usage-popover" className="absolute top-full right-0 z-50 w-scroll rounded-lg border border-line bg-panel text-ink shadow-pop">
          <div className="flex items-baseline gap-2 px-3 pt-3 pb-1">
            <span className="text-sub font-semibold">{name}</span>
            {p.primary ? <span className="min-w-0 truncate text-meta text-ink2">{t('shell.usage_account', { name: p.primary })}</span> : null}
          </div>
          <div className="flex flex-col gap-2.5 px-3 pt-1 pb-3">
            {p.usage.map((u) => {
              const when = u.resets_at ? dayTime(u.resets_at) : u.resets
              return <UsageBar key={u.label} label={usageLabel(u.label)} percent={u.percent} detail={when ? t('settings.resets_at', { when }) : undefined} />
            })}
          </div>
          <div className="flex items-center justify-between gap-2 border-t border-line py-1.5 pr-1.5 pl-3">
            <div className="flex min-w-0 flex-col tabular-nums text-ink2">
              <span className="truncate text-meta">{t('shell.usage_today', { cost: (spend?.cost_usd ?? 0).toFixed(2), chats: spend?.chats ?? 0, runs: spend?.runs ?? 0 })}</span>
              {p.usage_at ? (
                <span data-testid="usage-as-of" className="truncate text-min">
                  {t('shell.usage_as_of', { when: dayTime(p.usage_at) })}
                </span>
              ) : null}
            </div>
            <Button size="sm" variant="ghost" onClick={() => (setOpen(false), go({ screen: 'settings', tab: 'models' }))}>
              {t('shell.usage_models')}
            </Button>
          </div>
        </div>
      ) : null}
    </div>
  )
}
