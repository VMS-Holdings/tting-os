import { Button, Composer, EmptyState, ErrorLine, IconButton, Kbd, type RichInputHandle, ScrollArea, Toaster, Tooltip, TooltipProvider } from '@tting-task-manager/ui'
import { MessagesSquare, Plus, X } from 'lucide-react'
import * as React from 'react'
import { flushSync } from 'react-dom'
import { quickHide, quickOpenApp } from '../api'
import { useT } from '../i18n'
import { Transcript } from '../screens/rooms/Transcript'
import { useSession } from '../screens/rooms/useSession'
import { SettingsProvider } from '../screens/settings/useSettings'
import { act, useLatest } from './data'
import { chatRoute, toHash } from './nav'
import { useTheme } from './theme'
import { track } from './usage'
import { followStoredWorkspace, setWorkspaces } from './workspace'
import { handleZoomKey } from './zoom-app'

/** 빠른 대화 창 (창 `quick`, 주소 #/quick). 여기서 한 대화는 일반 대화 화면에 남는다 */
export function QuickPanel() {
  const { theme } = useTheme()
  return (
    <TooltipProvider>
      <SettingsProvider>
        <Panel />
      </SettingsProvider>
      <Toaster theme={theme} />
    </TooltipProvider>
  )
}

function Panel() {
  const t = useT()
  const [session, setSession] = React.useState<string | null>(null)
  const [text, setText] = React.useState('')
  const [starting, setStarting] = React.useState(false)
  const view = useSession(session, true)
  const latest = React.useRef(view)
  latest.current = view
  const input = React.useRef<RichInputHandle>(null)
  const scroll = React.useRef<HTMLDivElement>(null)

  const workspaces = useLatest('workspaces.list', {}, { scopes: ['settings'] }).data
  React.useEffect(() => {
    if (workspaces) setWorkspaces(workspaces.items)
  }, [workspaces])

  React.useEffect(() => {
    const onFocus = () => {
      followStoredWorkspace()
      input.current?.focus()
    }
    const onKey = (e: KeyboardEvent) => {
      if (handleZoomKey(e) !== null) return
      if (e.key === 'Escape' && !e.isComposing) void quickHide()
    }
    const onShow = () => {
      if (document.visibilityState === 'visible') track('open_quick_chat')
    }
    onFocus()
    onShow()
    document.addEventListener('visibilitychange', onShow)
    window.addEventListener('focus', onFocus)
    window.addEventListener('keydown', onKey)
    return () => {
      document.removeEventListener('visibilitychange', onShow)
      window.removeEventListener('focus', onFocus)
      window.removeEventListener('keydown', onKey)
    }
  }, [])

  React.useEffect(() => {
    if (scroll.current) scroll.current.scrollTop = scroll.current.scrollHeight
  }, [view.messages, view.live, view.approvals, view.failure, view.busy])

  const reset = () => {
    setSession(null)
    input.current?.focus()
  }
  const openInApp = async () => {
    if (!session) return
    if (!(await quickOpenApp(session))) window.location.hash = toHash(chatRoute(session))
    setSession(null)
  }
  const send = async () => {
    const q = text.trim()
    if (!q || starting) return
    setText('')
    let id = session
    if (!id) {
      setStarting(true)
      id = (await act('chat.create', {}))?.id ?? null
      flushSync(() => {
        setStarting(false)
        setSession(id)
      })
      if (!id) return setText(q)
    }
    latest.current.setBusy(true)
    if ((await act('chat.send', { session: id, text: q })) === undefined) {
      latest.current.setBusy(false)
      setText(q)
    }
    latest.current.reload()
  }

  return (
    <div data-testid="quick-panel" className="flex h-screen flex-col bg-bg text-ink">
      <div data-tauri-drag-region className="app-drag flex h-heading shrink-0 items-center gap-1 border-b border-line pr-2 pl-4">
        <h1 data-tauri-drag-region className="min-w-0 flex-1 truncate text-sub font-semibold text-ink">{t('shell.quick_title')}</h1>
        {session ? (
          <>
            <IconButton label={t('chat.new_chat')} className="no-drag" onClick={reset}>
              <Plus />
            </IconButton>
            <Button size="sm" variant="ghost" className="no-drag" onClick={() => void openInApp()}>
              {t('shell.quick_open_app')}
            </Button>
          </>
        ) : null}
        <Tooltip
          content={
            <span className="flex items-center gap-1.5">
              {t('common.close')}
              <Kbd>{'Esc'}</Kbd>
            </span>
          }
        >
          <IconButton noTooltip label={t('common.close')} className="no-drag" onClick={() => void quickHide()}>
            <X />
          </IconButton>
        </Tooltip>
      </div>
      <ScrollArea className="flex-1" viewportRef={scroll}>
        <div className="p-3">
          {view.error ? <ErrorLine onRetry={view.reload} retryLabel={t('common.retry')}>{view.error}</ErrorLine> : null}
          {session ? (
            <Transcript session={session} messages={view.messages} live={view.live} busy={view.busy} running={view.busy || view.running} approvals={view.approvals} failure={view.failure} onAnswered={view.reload} />
          ) : (
            <EmptyState compact icon={<MessagesSquare />} title={t('shell.quick_kept', { screen: t('shell.nav_chats') })} />
          )}
        </div>
      </ScrollArea>
      <div className="shrink-0 p-3 pt-0">
        <Composer
          ref={input}
          value={text}
          onChange={setText}
          onSubmit={() => void send()}
          busy={starting || view.busy || view.running}
          onStop={session ? () => void act('chat.stop', { session }) : undefined}
          placeholder={t('shell.quick_placeholder')}
          labels={{ send: t('chat.send'), stop: t('chat.stop') }}
        />
      </div>
    </div>
  )
}
