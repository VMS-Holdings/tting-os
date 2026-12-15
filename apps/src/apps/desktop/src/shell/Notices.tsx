// heading 의 알림(종): 안 읽은 수, 펼치면 최근 알림. 누르면 그 화면으로 가고 읽음이 된다.
import { Button, Dot, ListRow, Popover, PopoverContent, PopoverTrigger, cn } from '@tting-os/ui'
import { Bell } from 'lucide-react'
import * as React from 'react'
import type { Notice } from '../api-types'
import { ago, tKey, useT } from '../i18n'
import { act, useLatest } from './data'
import { fromTarget, go } from './nav'

const LIMIT = 30
const MANY = 99

/** 알림 하나를 읽음으로. 실패해도 화면은 그대로 간다 */
export const readNotice = (id: string | undefined) => (id ? act('notices.read', { id }) : Promise.resolve(undefined))

export function Notices() {
  const t = useT()
  const q = useLatest('notices.list', { limit: LIMIT }, { scopes: ['notices'] })
  const [open, setOpen] = React.useState(false)
  const unread = q.data?.unread ?? 0
  const items = q.data?.items ?? []
  const pick = (n: Notice) => {
    const to = fromTarget(n.route)
    setOpen(false)
    if (!n.read) void readNotice(n.id)
    if (to) go(to)
  }
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          data-tour="notices"
          data-testid="notices"
          aria-label={unread ? t('shell.notices_unread', { n: unread }) : t('shell.notices')}
          className={cn('no-drag relative flex size-7 shrink-0 cursor-default items-center justify-center rounded-md text-ink2 hover:bg-hover hover:text-ink [&_svg]:size-4', open && 'bg-hover text-ink')}
        >
          <Bell />
          {unread ? (
            <span data-testid="notices-unread" className="absolute -top-0.5 -right-1 inline-flex h-4 min-w-4 items-center justify-center rounded-full bg-accent px-1 text-min font-semibold tabular-nums text-on-accent">
              {unread > MANY ? `${MANY}+` : unread}
            </span>
          ) : null}
        </button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-pane-xl p-0" data-testid="notices-list">
        <div className="px-3 pt-3 pb-1.5 text-sub font-semibold">{t('shell.notices')}</div>
        {items.length ? (
          <div className="max-h-scroll overflow-y-auto px-1 pb-1">
            {items.map((n) => (
              <ListRow
                key={n.id}
                data-notice={n.kind}
                data-read={n.read}
                leading={<Dot tone={n.read ? 'idle' : n.level === 'error' ? 'danger' : n.level === 'warn' ? 'warn' : 'accent'} label={n.read ? undefined : t('shell.notices_unread_one')} />}
                title={<span className={cn(n.read && 'text-ink2')}>{tKey(n.key, n.vars)}</span>}
                subtitle={`${t(`settings.notifications.${n.kind}`)} · ${ago(n.at)}`}
                onClick={() => pick(n)}
              />
            ))}
          </div>
        ) : (
          <div className="px-3 pb-3 text-sub text-ink2">{q.error ?? t('shell.notices_empty')}</div>
        )}
        <div className="flex items-center justify-between gap-2 border-t border-line px-1.5 py-1.5">
          <Button size="sm" variant="ghost" disabled={!unread} onClick={() => void act('notices.read', {})} data-testid="notices-read-all">
            {t('shell.notices_read_all')}
          </Button>
          <Button size="sm" variant="ghost" onClick={() => (setOpen(false), go({ screen: 'settings', tab: 'notifications' }))}>
            {t('shell.notices_settings')}
          </Button>
        </div>
      </PopoverContent>
    </Popover>
  )
}
