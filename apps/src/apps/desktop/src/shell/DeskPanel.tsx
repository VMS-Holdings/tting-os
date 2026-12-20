// 바탕화면의 AI 비서 창 (#/desk): 투명한 창의 오른쪽 아래에 캐릭터가 늘 서 있고, 부르면 왼쪽에 말풍선을 연다.
// 누르기 · 끌어 옮기기 · 오른쪽 단추. 다른 앱을 쓰는 중의 ⌘ · Ctrl 누름은 데스크톱이 알려 준다. tting-os 창이 앞이면 숨는다.
import { cn, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Toaster, TooltipProvider } from '@tting-os/ui'
import * as React from 'react'
import { inTauri } from '../api'
import { useT } from '../i18n'
import { SettingsProvider, useSetter, useSettings } from '../screens/settings/useSettings'
import { Assistant, assistantName } from './Assistant'
import { dismiss, getHoldTimes, held, interrupted, released, setHoldTimes, setMode, useAssistantMode, useAssistantMood, useHeldMs } from './assistant-state'
import { AssistantLook } from './AssistantLook'
import { collectHits, deskFocus, deskHits, deskOpenApp, deskShown, type HitRect, onDesk, sameHits } from './desk'
import { holdCancel, holdDown, holdSink, holdUp, phaseAt, ringAt } from './hold'
import { useTheme } from './theme'

const RING = 2 * Math.PI * 58
const DRAG_PX = 4
const HIT_EVERY_MS = 200

export function DeskPanel() {
  const { theme } = useTheme()
  return (
    <TooltipProvider>
      <SettingsProvider>
        <Desk />
      </SettingsProvider>
      <Toaster theme={theme} />
    </TooltipProvider>
  )
}

function Desk() {
  const [shown, setShown] = React.useState(!inTauri)
  const mode = useAssistantMode()
  const { data: settings } = useSettings()

  React.useEffect(() => {
    document.documentElement.dataset.desk = ''
    void deskShown().then(setShown)
    const offSink = holdSink({ mac: () => true, tick: held, release: released, cancel: interrupted })
    const off = onDesk((e) => {
      if (e.kind === 'shown') {
        setShown(e.shown)
        if (!e.shown) (holdCancel(), dismiss())
      } else if (e.on === 'down') holdDown()
      else if (e.on === 'up') holdUp()
      else holdCancel()
    })
    return () => (off(), offSink())
  }, [])

  const hold = settings?.assistant.hold
  const voiceOn = settings?.assistant.voice.enabled
  React.useEffect(() => {
    if (hold) setHoldTimes({ showMs: hold.show_ms, voiceMs: voiceOn ? hold.voice_ms : null })
  }, [hold, voiceOn])

  const typing = mode === 'form' || mode === 'voice'
  React.useEffect(() => deskFocus(typing), [typing])

  useHits(shown)
  if (!shown) return null
  return (
    <div data-testid="desk" data-mode={mode} className="pointer-events-none fixed inset-0 flex flex-row-reverse items-end gap-3.5 overflow-hidden p-3">
      <Character name={assistantName(settings)} />
      <Assistant desk />
    </div>
  )
}

/** 말풍선은 답이 오는 동안 자라서 누름을 받을 칸을 자주 다시 잰다 */
function useHits(shown: boolean) {
  const last = React.useRef<HitRect[] | null>(null)
  React.useEffect(() => {
    const send = () => {
      const now = shown ? collectHits(document) : []
      if (last.current && sameHits(last.current, now)) return
      last.current = now
      deskHits(now)
    }
    send()
    const timer = window.setInterval(send, HIT_EVERY_MS)
    return () => window.clearInterval(timer)
  }, [shown])
}

function Character({ name }: { name: string }) {
  const t = useT()
  const mode = useAssistantMode()
  const mood = useAssistantMood()
  const heldMs = useHeldMs()
  const { set } = useSetter()
  const [menu, setMenu] = React.useState(false)
  const press = React.useRef<{ x: number; y: number } | null>(null)
  const warm = mode === 'idle' && phaseAt(heldMs, getHoldTimes()) === 'warm'
  const look = mode === 'idle' ? 'idle' : mode === 'called' ? 'called' : mood

  const open = () => {
    if (mode === 'idle' || mode === 'called') setMode('form')
  }
  const drag = () => {
    if (!inTauri) return
    void import('@tauri-apps/api/window').then(({ getCurrentWindow }) => getCurrentWindow().startDragging())
  }

  return (
    <Menu open={menu} onOpenChange={setMenu}>
      <MenuTrigger asChild>
        <button
          type="button"
          data-testid="desk-character"
          data-desk-hit
          data-warm={warm || undefined}
          aria-label={t('assistant.row', { name })}
          className="no-drag pointer-events-auto relative size-assistant shrink-0 cursor-default outline-none focus-visible:rounded-full focus-visible:ring-2 focus-visible:ring-ring"
          onPointerDown={(e) => {
            if (e.button !== 0) return
            // 왼쪽 단추는 메뉴가 아니라 누르기 · 끌기다
            e.preventDefault()
            press.current = { x: e.screenX, y: e.screenY }
          }}
          onPointerMove={(e) => {
            const p = press.current
            if (p && Math.hypot(e.screenX - p.x, e.screenY - p.y) > DRAG_PX) {
              press.current = null
              drag()
            }
          }}
          onPointerUp={() => {
            if (press.current) open()
            press.current = null
          }}
          onKeyDown={(e) => {
            if (e.key !== 'Enter' && e.key !== ' ') return
            e.preventDefault()
            open()
          }}
          onContextMenu={(e) => {
            e.preventDefault()
            setMenu(true)
          }}
        >
          <span className={cn('block size-full drop-shadow-lg', warm && 'animate-shake motion-reduce:animate-none')}>
            <AssistantLook mood={look} className="size-full" />
          </span>
          {warm ? (
            <svg viewBox="0 0 120 120" aria-hidden data-testid="desk-ring" className="absolute -inset-2 size-[calc(100%+1rem)] -rotate-90">
              <circle cx="60" cy="60" r="58" className="fill-none stroke-input" strokeWidth="3" />
              <circle cx="60" cy="60" r="58" className="fill-none stroke-accent" strokeWidth="3" strokeLinecap="round" strokeDasharray={RING} strokeDashoffset={RING * (1 - ringAt(heldMs, getHoldTimes().showMs))} />
            </svg>
          ) : null}
        </button>
      </MenuTrigger>
      <MenuContent side="top" align="end" data-desk-hit data-testid="desk-menu">
        <MenuItem onSelect={() => void deskOpenApp()}>{t('assistant.desk_open_app')}</MenuItem>
        <MenuItem onSelect={() => void deskOpenApp({ screen: 'settings', tab: 'assistant' })}>{t('assistant.desk_settings')}</MenuItem>
        <MenuSeparator />
        <MenuItem onSelect={() => void set('assistant.desktop.enabled', false)}>{t('assistant.desk_hide')}</MenuItem>
      </MenuContent>
    </Menu>
  )
}
