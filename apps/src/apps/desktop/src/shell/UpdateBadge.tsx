// heading 의 업데이트 표시(알림 옆): 새 버전을 받는 중 · 다시 시작하면 적용 · 받지 못함. 새 버전이 없으면 그리지 않는다.
import { Button, Dot, Popover, PopoverContent, PopoverTrigger, Progress, Spinner, cn } from '@tting-task-manager/ui'
import { CircleArrowUp } from 'lucide-react'
import * as React from 'react'
import { openUrl, updateRestart, updateRetry } from '../api'
import { useT } from '../i18n'
import { act, useLatest } from './data'
import { changesUrl, useUpdate } from './update'

export function UpdateBadge() {
  const t = useT()
  const u = useUpdate()
  const [open, setOpen] = React.useState(false)
  const [restarting, setRestarting] = React.useState(false)
  React.useEffect(() => setRestarting(false), [u?.phase])
  if (!u) return null
  const vars = { version: u.version }
  const about = u.phase === 'ready' ? t('shell.update_ready', vars) : u.phase === 'failed' ? t('shell.update_failed', vars) : t('shell.update_downloading', vars)
  const restart = () => {
    setRestarting(true)
    void act(updateRestart()).then((ok) => ok || setRestarting(false))
  }
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button
          size="sm"
          variant={u.phase === 'ready' ? 'accent' : 'ghost'}
          aria-label={about}
          data-testid="update"
          data-update={u.phase}
          className={cn('no-drag ml-1 shrink-0 tabular-nums', open && u.phase !== 'ready' && 'bg-hover text-ink')}
        >
          {u.phase === 'downloading' ? <Spinner className="size-3 border-input border-t-ink2" label={about} /> : u.phase === 'failed' ? <Dot tone="warn" /> : <CircleArrowUp />}
          {u.phase === 'downloading' && u.percent !== null ? t('shell.update_percent', { percent: u.percent }) : t('shell.update')}
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-scroll p-0" data-testid="update-card">
        <div className="flex flex-col gap-2 p-3">
          <div className="flex items-baseline gap-2">
            <span className="text-sub font-semibold">{t('shell.update')}</span>
            <span className="min-w-0 truncate text-meta tabular-nums text-ink2">{t('shell.update_current', { version: u.current })}</span>
          </div>
          <div className="text-sub">{about}</div>
          {u.phase === 'downloading' && u.percent !== null ? <Progress steady value={u.percent} /> : null}
          {u.phase === 'failed' && u.error ? <div className="break-words text-meta text-ink2">{u.error}</div> : null}
          {u.phase === 'ready' ? <Interrupted /> : null}
        </div>
        <div className="flex items-center justify-between gap-2 border-t border-line px-1.5 py-1.5">
          <Button size="sm" variant="ghost" onClick={() => void openUrl(changesUrl(u.current, u.version))}>
            {t('shell.update_changes')}
          </Button>
          {u.phase === 'ready' ? (
            <Button size="sm" variant="primary" disabled={restarting} onClick={restart} data-testid="update-restart">
              {restarting ? t('shell.update_restarting') : t('shell.update_restart')}
            </Button>
          ) : null}
          {u.phase === 'failed' ? (
            <Button size="sm" onClick={() => void act(updateRetry())} data-testid="update-retry">
              {t('common.retry')}
            </Button>
          ) : null}
        </div>
      </PopoverContent>
    </Popover>
  )
}

/** 다시 시작하면 끊기는 작업이 있을 때만 알린다 */
function Interrupted() {
  const t = useT()
  const n = useLatest('app.live', {}).data?.items.filter((i) => i.state === 'working').length ?? 0
  if (!n) return null
  return (
    <div className="flex items-center gap-1.5 text-meta text-ink2" data-testid="update-interrupts">
      <Dot tone="warn" />
      {t('shell.update_interrupts', { n })}
    </div>
  )
}
