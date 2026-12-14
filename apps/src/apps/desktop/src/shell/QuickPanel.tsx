import { ChatMessage, Composer, Markdown, ScrollArea, Toaster, TooltipProvider, Button } from '@tting-os/ui'
import * as React from 'react'
import { useT } from '../i18n'
import { useLiveChat } from '../parts/live-chat'
import { toHash } from './nav'
import { useTheme } from './theme'

/** ⌥Space 빠른 대화 패널 (창 `quick`, 주소 #/quick) */
export function QuickPanel() {
  const t = useT()
  const { theme } = useTheme()
  const [text, setText] = React.useState('')
  const { session, lines, busy, send } = useLiveChat()

  const submit = () => {
    const q = text.trim()
    if (!q) return
    setText('')
    void send(q)
  }

  return (
    <TooltipProvider>
      <div className="flex h-screen flex-col bg-bg text-ink">
        <div className="app-drag flex h-10 shrink-0 items-center justify-between border-b border-line px-3">
          <span className="text-meta font-semibold text-ink2">{t('shell.quick_title')}</span>
          {session ? (
            <Button size="sm" variant="ghost" className="no-drag" onClick={() => window.open(toHash({ screen: 'rooms', session: session.id }), '_self')}>
              {t('shell.quick_open_app')}
            </Button>
          ) : null}
        </div>
        <ScrollArea className="flex-1">
          <div className="flex flex-col gap-3 p-3">
            {lines.map((l, i) => (
              <ChatMessage key={i} role={l.role}>
                {l.role === 'assistant' ? <Markdown compact>{l.text}</Markdown> : <span className="text-sub">{l.text}</span>}
              </ChatMessage>
            ))}
          </div>
        </ScrollArea>
        <div className="p-3 pt-0">
          <Composer value={text} onChange={setText} onSubmit={submit} busy={busy} placeholder={t('shell.quick_placeholder')} labels={{ send: t('chat.send'), stop: t('chat.stop') }} minRows={1} />
        </div>
      </div>
      <Toaster theme={theme} />
    </TooltipProvider>
  )
}
