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
          {u.phase === 'ready' ? <InProgress /> : null}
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

/** 다시 시작할 때 도는 일이 있으면 어떻게 되는지 알린다. 대화와 Run 은 계속되고, 앱 서버 안에서 도는 수집 · 예약 작업은 끊긴다 */
function InProgress() {
  const t = useT()
  const working = useLatest('app.live', {}).data?.items.filter((i) => i.state === 'working') ?? []
  const keeps = working.filter((i) => i.kind === 'run' || i.kind === 'chat').length
  const stops = working.length - keeps
  return (
    <>
      {keeps ? (
        <div className="flex items-center gap-1.5 text-meta text-ink2" data-testid="update-keeps">
          <Dot tone="ok" />
          {t('shell.update_keeps', { n: keeps })}
        </div>
      ) : null}
      {stops ? (
        <div className="flex items-center gap-1.5 text-meta text-ink2" data-testid="update-interrupts">
          <Dot tone="warn" />
          {t('shell.update_interrupts', { n: stops })}
        </div>
      ) : null}
    </>
  )
}
