// heading 의 「진행 중인 작업」: 내 답을 기다리는 것부터 급한 순으로 다섯 줄. 내 차례는 오늘 화면과 같은 것을 센다. 줄을 누르면 그 방이나 화면으로, 「자세히 보기」는 작업 현황으로 간다.
import { Button, Dot, IconButton, ListRow, Popover, PopoverContent, PopoverTrigger, Spinner, cn } from '@tting-task-manager/ui'
import { ArrowRight, Square } from 'lucide-react'
import * as React from 'react'
import type { LiveItem } from '../api-types'
import { hhmm, shortDate, useT } from '../i18n'
import { changesLive } from '../parts/live'
import { useOpenTurn } from '../parts/turn'
import { StateBadge, useOpenWork, WORK_SCOPES, workDetail, workTitle } from '../parts/work'
import { headRows } from '../screens/work/work-list'
import { act, useLatest, useServerEvent } from './data'
import { fromTarget, go } from './nav'

const POLL_MS = 30_000
const SHOWN = 5
const CHANGED: ReadonlySet<string> = new Set(WORK_SCOPES)

export function LiveWork() {
  const t = useT()
  const live = useLatest('app.live', {}, { pollMs: POLL_MS })
  useServerEvent((e) => {
    if (changesLive(e) || e.kind === 'market_run' || (e.kind === 'changed' && CHANGED.has(e.data.scope))) live.reload()
  })
  const [open, setOpen] = React.useState(false)
  const items = useOpenWork(live.data?.items)
  const turn = useOpenTurn(live.reload)
  const mine = items.filter((i) => i.group === 'mine').length
  const working = items.filter((i) => i.group === 'working').length
  const next = live.data?.next
  /** 작업 현황으로 간다: 초점을 이 단추로 되돌리지 않는다 (그 화면의 목록이 받는다) */
  const leaving = React.useRef(false)
  const to = (i: LiveItem) => {
    setOpen(false)
    if (i.turn) return turn.open(i.turn)
    const r = fromTarget(i.route)
    if (r) go(r)
  }
  return (
    <>
    <Popover open={open} onOpenChange={(o) => ((leaving.current = false), setOpen(o), o && live.reload())}>
      <PopoverTrigger asChild>
        <button
          type="button"
          data-tour="live-work"
          data-testid="live-work"
          aria-label={t('shell.live_title')}
          className={cn('no-drag flex h-7 shrink-0 cursor-default items-center gap-1.5 rounded-md px-2 text-meta tabular-nums text-ink2 hover:bg-hover hover:text-ink', open && 'bg-hover text-ink')}
        >
          {mine ? (
            <span data-testid="live-mine" className="inline-flex items-center gap-1.5 font-semibold text-ink">
              <Dot tone="accent" />
              {t('shell.live_mine', { n: mine })}
            </span>
          ) : working ? (
            <Spinner className="size-3 border-input border-t-warn" label={t('tasks.live_working')} />
          ) : null}
          {/* 좁으면 내 차례만 남긴다 */}
          <span className={mine ? 'max-narrow:hidden' : undefined}>{t('shell.live_count', { n: working })}</span>
        </button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-pane-xl p-0" data-testid="live-work-list" onCloseAutoFocus={(e) => leaving.current && e.preventDefault()}>
        <div className="px-3 pt-3 pb-1.5 text-sub font-semibold">{t('shell.live_title')}</div>
        {items.length ? (
          <div className="max-h-scroll overflow-y-auto px-1 pb-1">
            {headRows(items, SHOWN).map((i, k) => (
              <ListRow
                data-work={i.group}
                key={`${i.kind}:${i.run ?? i.turn?.subject ?? ''}:${i.at}:${k}`}
                leading={i.state === 'working' ? <Spinner className="size-3 border-input border-t-warn" label={t('tasks.live_working')} /> : <Dot tone="accent" />}
                title={workTitle(i)}
                subtitle={workDetail(i)}
                meta={<StateBadge state={i.state} />}
                actions={
                  i.kind === 'run' && i.state === 'working' && i.run ? (
                    <IconButton size="sm" label={t('shell.live_stop')} onClick={() => void act('runs.stop', { run: i.run! }).then(live.reload)}>
                      <Square />
                    </IconButton>
                  ) : undefined
                }
                onClick={() => to(i)}
              />
            ))}
          </div>
        ) : (
          <div className="px-3 pb-3 text-sub text-ink2">{live.error ?? t('shell.live_empty')}</div>
        )}
        <div className="border-t border-line p-1">
          <Button size="sm" variant="ghost" className="w-full justify-between" onClick={() => ((leaving.current = true), setOpen(false), go({ screen: 'work' }))} data-testid="live-work-details">
            {t('shell.live_details')}
            <ArrowRight />
          </Button>
        </div>
        <div className="flex items-center justify-between gap-2 border-t border-line py-1.5 pr-1.5 pl-3">
          <span className="min-w-0 truncate text-meta text-ink2">
            {next ? t('shell.live_next', { when: `${shortDate(next.at)} ${hhmm(next.at)}`, title: next.title }) : t('shell.live_next_none')}
          </span>
          <Button size="sm" variant="ghost" onClick={() => (setOpen(false), go({ screen: 'trigger', tab: 'scheduler' }))}>
            {t('shell.nav_trigger')}
          </Button>
        </div>
      </PopoverContent>
    </Popover>
    {turn.dialog}
    </>
  )
}
