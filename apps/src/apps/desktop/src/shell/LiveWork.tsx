// heading 의 「진행 중인 작업」: 지금 돌고 있거나 내 답을 기다리는 것. 최근 5개와 더보기, 줄을 누르면 그 방이나 화면으로 간다.
import { Badge, Button, Dot, IconButton, ListRow, Popover, PopoverContent, PopoverTrigger, Spinner, cn } from '@tting-os/ui'
import { ChevronDown, ChevronUp, Square } from 'lucide-react'
import * as React from 'react'
import type { LiveItem } from '../api-types'
import { ago, hhmm, type MsgKey, shortDate, t as tt, useT } from '../i18n'
import { modelLabel } from '../parts/models'
import { sourceName } from '../parts/task'
import { act, useLatest, useServerEvent } from './data'
import { fromTarget, go } from './nav'

const POLL_MS = 30_000
const SHOWN = 5
const CHANGED: ReadonlySet<string> = new Set(['tasks', 'runs', 'jobs', 'market', 'chat'])
const CHAT_EVENTS: ReadonlySet<string> = new Set(['turn', 'approval', 'approval_answered', 'done', 'error', 'closed'])

const KIND: Record<LiveItem['kind'], MsgKey> = { run: 'shell.live_run', chat: 'shell.live_chat', collect: 'shell.live_collect', job: 'shell.live_job', market: 'shell.live_market' }
const WAITING: Record<Exclude<LiveItem['state'], 'working'>, MsgKey> = { approval: 'tasks.live_approval', question: 'tasks.live_question', result: 'tasks.live_result' }
const TAG: Record<LiveItem['state'], MsgKey> = { working: 'tasks.live_working', approval: 'shell.live_tag_approval', question: 'shell.live_tag_question', result: 'shell.live_tag_result' }

/** 도는 동안: `8분째` */
function running(iso: string): string {
  const m = Math.max(0, Math.round((Date.now() - new Date(iso).getTime()) / 60_000))
  return m < 60 ? tt('shell.live_for_minutes', { n: m }) : tt('shell.live_for_hours', { n: Math.round(m / 60) })
}

const detail = (i: LiveItem): string =>
  i.state === 'working' ? [tt(KIND[i.kind]), modelLabel(i.model), running(i.at)].filter(Boolean).join(' · ') : `${tt(WAITING[i.state])} · ${ago(i.at)}`

export function LiveWork() {
  const t = useT()
  const live = useLatest('app.live', {}, { pollMs: POLL_MS })
  useServerEvent((e) => {
    if (e.kind === 'run' || e.kind === 'market_run' || (e.kind === 'changed' && CHANGED.has(e.data.scope)) || (e.kind === 'chat' && CHAT_EVENTS.has(e.data.type))) live.reload()
  })
  const [open, setOpen] = React.useState(false)
  const [more, setMore] = React.useState(false)
  const items = live.data?.items ?? []
  const busy = items.some((i) => i.state === 'working')
  const next = live.data?.next
  const to = (i: LiveItem) => {
    const r = fromTarget(i.route)
    setOpen(false)
    if (r) go(r)
  }
  return (
    <Popover open={open} onOpenChange={(o) => (setOpen(o), o && live.reload())}>
      <PopoverTrigger asChild>
        <button
          type="button"
          data-tour="live-work"
          data-testid="live-work"
          aria-label={t('shell.live_title')}
          className={cn('no-drag flex h-7 shrink-0 cursor-default items-center gap-1.5 rounded-md px-2 text-meta tabular-nums text-ink2 hover:bg-hover hover:text-ink', open && 'bg-hover text-ink')}
        >
          {busy ? <Spinner className="size-3 border-input border-t-accent" label={t('tasks.live_working')} /> : null}
          {t('shell.live_count', { n: items.length })}
        </button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-pane-xl p-0" data-testid="live-work-list">
        <div className="px-3 pt-3 pb-1.5 text-sub font-semibold">{t('shell.live_title')}</div>
        {items.length ? (
          <div className="max-h-scroll overflow-y-auto px-1 pb-1">
            {(more ? items : items.slice(0, SHOWN)).map((i, k) => (
              <ListRow
                key={`${i.kind}:${i.run ?? ''}:${i.at}:${k}`}
                data-live={i.state}
                leading={i.state === 'working' ? <Spinner className="size-3 border-input border-t-accent" label={t('tasks.live_working')} /> : <Dot tone="accent" />}
                title={i.title ? (i.kind === 'collect' ? sourceName(i.title) : i.title) : t(KIND[i.kind])}
                subtitle={detail(i)}
                meta={<Badge tone={i.state === 'working' ? 'neutral' : 'accent'}>{t(TAG[i.state])}</Badge>}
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
            {items.length > SHOWN ? (
              <Button size="sm" variant="ghost" className="mt-0.5 w-full justify-start" onClick={() => setMore(!more)} data-testid="live-work-more">
                {more ? <ChevronUp /> : <ChevronDown />}
                {more ? t('shell.live_less') : t('shell.live_more', { n: items.length - SHOWN })}
              </Button>
            ) : null}
          </div>
        ) : (
          <div className="px-3 pb-3 text-sub text-ink2">{live.error ?? t('shell.live_empty')}</div>
        )}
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
  )
}
