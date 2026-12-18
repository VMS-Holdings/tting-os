// AI 비서: content 왼쪽 아래에 나오는 캐릭터와 말풍선. 막 나왔을 때는 부른 것을 알리고, 손을 떼면 앱 전체에 시킬 말을 받는다.
// 여기서 나눈 말도 일반 대화 하나다. 다른 것은 이름과 persona 가 붙는 것뿐이다.
import { Button, FloatComposer, IconButton, type RichInputHandle, ScrollArea } from '@tting-os/ui'
import { X } from 'lucide-react'
import * as React from 'react'
import type { AssistantMoodId, SettingsView } from '../api-types'
import { t as tt, useT } from '../i18n'
import { Transcript } from '../screens/rooms/Transcript'
import { useSession } from '../screens/rooms/useSession'
import { useSettings } from '../screens/settings/useSettings'
import { dismiss, talkIn, useAssistantMode, useAssistantSession } from './assistant-state'
import { AssistantLook } from './AssistantLook'
import { act } from './data'
import { chatRoute, go } from './nav'
import { useWorkspace } from './workspace'

/** 설정에 이름이 없으면 그 언어의 기본 이름 */
export const assistantName = (s: SettingsView | undefined): string => s?.assistant.name?.trim() || tt('assistant.default_name')

const BALLOON = 'relative mb-7 w-balloon animate-balloon motion-reduce:animate-none'
const TAIL = 'absolute bottom-5 -left-1.5 size-3 rotate-45 border-b border-l border-input bg-panel'

export function Assistant() {
  const mode = useAssistantMode()
  const session = useAssistantSession()
  const [mood, setMood] = React.useState<AssistantMoodId>('idle')
  React.useEffect(() => {
    if (mode === 'idle') return
    // 비서가 나와 있으면 Esc 는 비서만 닫는다 (설정에서 나가기 같은 화면의 Esc 까지 가지 않게 먼저 받는다)
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.isComposing) return
      e.stopPropagation()
      dismiss()
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [mode])
  if (mode === 'idle') return null
  return (
    <div data-testid="assistant" data-mode={mode} className="pointer-events-none absolute bottom-4 left-4 z-20 flex items-end gap-3.5">
      <div data-testid="assistant-look" className="size-assistant shrink-0 animate-summon motion-reduce:animate-none">
        <AssistantLook mood={mode === 'called' ? 'called' : mood} className="size-full" />
      </div>
      {mode === 'called' ? <Called /> : <Form session={session} onMood={setMood} />}
    </div>
  )
}

function Called() {
  const t = useT()
  return (
    <div role="status" className={BALLOON}>
      <div className="rounded-xl border border-input bg-panel px-4 py-3 shadow-pop">
        <p className="text-body font-semibold text-ink">
          <span className="mr-1 text-accent">?</span>
          {t('assistant.called')}
        </p>
        <p className="text-meta text-ink2">{t('assistant.called_release')}</p>
      </div>
      <span aria-hidden className={TAIL} />
    </div>
  )
}

function Form({ session, onMood }: { session: string | null; onMood: (m: AssistantMoodId) => void }) {
  const t = useT()
  const { data: settings } = useSettings()
  const workspace = useWorkspace()
  const [text, setText] = React.useState('')
  const [starting, setStarting] = React.useState(false)
  const view = useSession(session, true)
  const latest = React.useRef(view)
  latest.current = view
  const input = React.useRef<RichInputHandle>(null)
  const scroll = React.useRef<HTMLDivElement>(null)
  const working = starting || view.busy || view.running

  React.useEffect(() => input.current?.focus(), [])
  React.useEffect(() => {
    if (scroll.current) scroll.current.scrollTop = scroll.current.scrollHeight
  }, [view.messages, view.live, view.approvals, view.failure, view.busy])
  React.useEffect(() => onMood(working ? (view.live ? 'speak' : 'think') : 'idle'), [working, view.live, onMood])

  const send = async () => {
    const q = text.trim()
    if (!q || starting) return
    setText('')
    setStarting(true)
    latest.current.setBusy(true)
    const r = await act('assistant.send', { session: session ?? undefined, text: q, workspace: workspace ?? undefined })
    setStarting(false)
    if (!r) {
      latest.current.setBusy(false)
      return setText(q)
    }
    talkIn(r.session)
    latest.current.reload()
  }
  const openChat = () => {
    if (session) go(chatRoute(session))
    dismiss()
  }

  return (
    <div role="dialog" aria-label={assistantName(settings)} className={`pointer-events-auto ${BALLOON}`}>
      <FloatComposer
        ref={input}
        value={text}
        onChange={setText}
        onSubmit={() => void send()}
        onStop={session ? () => void act('chat.stop', { session }) : undefined}
        onEscape={() => (dismiss(), true)}
        busy={working}
        placeholder={t('assistant.placeholder')}
        labels={{ send: t('chat.send'), stop: t('chat.stop') }}
        tools={
          session ? (
            <Button size="sm" variant="ghost" onClick={openChat}>
              {t('assistant.open_chat', { screen: t('shell.nav_chats') })}
            </Button>
          ) : null
        }
        top={
          <>
            <div className="flex items-center gap-2 pt-1 pl-1.5">
              <h2 className="min-w-0 flex-1 truncate text-sub font-semibold text-ink">{t('assistant.ask')}</h2>
              <IconButton size="sm" label={t('common.close')} onClick={dismiss}>
                <X />
              </IconButton>
            </div>
            {session ? (
              <ScrollArea className="max-h-60" viewportRef={scroll}>
                <div className="px-1.5">
                  <Transcript session={session} messages={view.messages} live={view.live} busy={view.busy} running={working} approvals={view.approvals} failure={view.failure} onAnswered={view.reload} />
                </div>
              </ScrollArea>
            ) : null}
          </>
        }
      />
      <span aria-hidden className={TAIL} />
    </div>
  )
}
