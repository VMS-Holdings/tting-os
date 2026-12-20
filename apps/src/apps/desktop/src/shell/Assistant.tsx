// AI 비서: content 왼쪽 아래에 나오는 캐릭터와 말풍선. 막 나왔을 때는 부른 것을 알리고, 손을 떼면 앱 전체에 시킬 말을 글로 받는다. 더 누르고 있으면 말로 듣는다(보이스 모드).
// 여기서 나눈 말도 일반 대화 하나다. 다른 것은 이름과 persona 가 붙는 것뿐이다.
// 바탕화면의 AI 비서 창(`desk`)은 같은 말풍선을 캐릭터 왼쪽에 연다. 캐릭터와 자리는 그 창이 정한다.
import { Button, cn, ErrorLine, FloatComposer, IconButton, Kbd, type RichInputHandle, ScrollArea } from '@tting-os/ui'
import { Mic, X } from 'lucide-react'
import * as React from 'react'
import type { AssistantMoodId, SettingsView } from '../api-types'
import { type MsgKey, t as tt, useLang, useT } from '../i18n'
import { fileSize } from '../parts/files'
import { Transcript } from '../screens/rooms/Transcript'
import { useSession } from '../screens/rooms/useSession'
import { useSettings } from '../screens/settings/useSettings'
import { dismiss, getHoldTimes, setMode, setMood, talkIn, useAssistantMode, useAssistantMood, useAssistantSession, useHeldMs } from './assistant-state'
import { AssistantLook } from './AssistantLook'
import { act } from './data'
import { voiceRingAt } from './hold'
import { deskOpenApp } from './desk'
import { chatRoute, go } from './nav'
import { isDownloadError, onVoice, percentOf, voiceDownload, voiceError, voiceStart, voiceStatus, voiceStop } from './voice'
import { useWorkspace } from './workspace'

/** 설정에 이름이 없으면 그 언어의 기본 이름 */
export const assistantName = (s: SettingsView | undefined): string => s?.assistant.name?.trim() || tt('assistant.default_name')

const BALLOON = 'relative mb-7 w-balloon animate-balloon motion-reduce:animate-none'
const TAIL = 'absolute bottom-5 -left-1.5 size-3 rotate-45 border-b border-l border-input bg-panel'
/** 바탕화면: 말풍선이 캐릭터 왼쪽이라 꼬리는 오른쪽을 가리킨다 */
const DESK_TAIL = 'absolute bottom-5 -right-1.5 size-3 -rotate-135 border-b border-l border-input bg-panel'
const Desk = React.createContext(false)

function Tail() {
  return <span aria-hidden className={React.useContext(Desk) ? DESK_TAIL : TAIL} />
}
const MIC_RING = 2 * Math.PI * 16
/** 말이 없으면 보이스 모드를 스스로 끝내기까지 */
const SILENT_MS = 30_000
const BARS = 16
const BAR = { width: 6, gap: 4, height: 30, min: 3 }
/** 받아쓰지 못한 말 하나. 듣기는 이어진다 */
const PASSING: MsgKey = 'voice.error.transcribe_failed'

export function Assistant({ desk = false }: { desk?: boolean }) {
  const mode = useAssistantMode()
  const session = useAssistantSession()
  const mood = useAssistantMood()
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
  const balloon = mode === 'called' ? <Called /> : mode === 'voice' ? <Voice session={session} onMood={setMood} /> : <Form session={session} onMood={setMood} />
  if (desk)
    return (
      <Desk.Provider value>
        <div data-testid="assistant" data-mode={mode} data-desk-hit className="relative z-20">
          {balloon}
        </div>
      </Desk.Provider>
    )
  return (
    <div data-testid="assistant" data-mode={mode} className="pointer-events-none absolute bottom-4 left-4 z-20 flex items-end gap-3.5">
      <div data-testid="assistant-look" className="size-assistant shrink-0 animate-summon motion-reduce:animate-none">
        <AssistantLook mood={mode === 'called' ? 'called' : mood} className="size-full" />
      </div>
      {balloon}
    </div>
  )
}

function Called() {
  const t = useT()
  const heldMs = useHeldMs()
  const times = getHoldTimes()
  return (
    <div role="status" className={BALLOON}>
      <div className="flex items-center gap-3 rounded-xl border border-input bg-panel px-4 py-3 shadow-pop">
        {times.voiceMs === null ? null : (
          <span aria-hidden className="relative inline-flex size-9 shrink-0 items-center justify-center text-ink2">
            <svg viewBox="0 0 36 36" data-testid="assistant-voice-ring" className="absolute inset-0 size-9 -rotate-90">
              <circle cx="18" cy="18" r="16" className="fill-none stroke-muted" strokeWidth="3" />
              <circle cx="18" cy="18" r="16" className="fill-none stroke-accent" strokeWidth="3" strokeLinecap="round" strokeDasharray={MIC_RING} strokeDashoffset={MIC_RING * (1 - voiceRingAt(heldMs, times))} />
            </svg>
            <Mic className="size-4" />
          </span>
        )}
        <div className="min-w-0 flex-1">
          <p className="text-body font-semibold text-ink">
            <span className="mr-1 text-accent">?</span>
            {t('assistant.called')}
          </p>
          <p className="text-meta text-ink2">{times.voiceMs === null ? t('assistant.called_release') : t('assistant.called_voice', { n: Math.round(times.voiceMs / 1000) })}</p>
        </div>
      </div>
      <Tail />
    </div>
  )
}

/** 비서와 나누는 대화 하나. 글로 시키든 말로 시키든 같은 일반 대화에 쌓인다 */
function useTalk(session: string | null) {
  const workspace = useWorkspace()
  const [starting, setStarting] = React.useState(false)
  const view = useSession(session, true)
  const now = React.useRef({ view, session, workspace })
  now.current = { view, session, workspace }
  const scroll = React.useRef<HTMLDivElement>(null)
  const working = starting || view.busy || view.running
  React.useEffect(() => {
    if (scroll.current) scroll.current.scrollTop = scroll.current.scrollHeight
  }, [view.messages, view.live, view.approvals, view.failure, view.busy])
  const send = React.useCallback(async (text: string): Promise<boolean> => {
    const { view, session, workspace } = now.current
    setStarting(true)
    view.setBusy(true)
    const r = await act('assistant.send', { session: session ?? undefined, text, workspace: workspace ?? undefined })
    setStarting(false)
    if (!r) {
      now.current.view.setBusy(false)
      return false
    }
    talkIn(r.session)
    now.current.view.reload()
    return true
  }, [])
  return { view, working, starting, scroll, send }
}

function Talk({ session, talk }: { session: string | null; talk: ReturnType<typeof useTalk> }) {
  if (!session) return null
  const { view } = talk
  return (
    <ScrollArea className="max-h-60" viewportRef={talk.scroll}>
      <div className="px-1.5">
        <Transcript session={session} messages={view.messages} live={view.live} busy={view.busy} running={talk.working} approvals={view.approvals} failure={view.failure} onAnswered={view.reload} />
      </div>
    </ScrollArea>
  )
}

function Form({ session, onMood }: { session: string | null; onMood: (m: AssistantMoodId) => void }) {
  const t = useT()
  const { data: settings } = useSettings()
  const [text, setText] = React.useState('')
  const talk = useTalk(session)
  const { view, working } = talk
  const input = React.useRef<RichInputHandle>(null)

  React.useEffect(() => input.current?.focus(), [])
  React.useEffect(() => onMood(working ? (view.live ? 'speak' : 'think') : 'idle'), [working, view.live, onMood])

  const send = async () => {
    const q = text.trim()
    if (!q || talk.starting) return
    setText('')
    if (!(await talk.send(q))) setText(q)
  }
  const desk = React.useContext(Desk)
  const openChat = () => {
    if (session) {
      if (desk) void deskOpenApp(chatRoute(session))
      else go(chatRoute(session))
    }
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
          <>
            {settings?.assistant.voice.enabled ? (
              <Button size="sm" variant="ghost" data-testid="assistant-to-voice" onClick={() => setMode('voice')}>
                <Mic />
                {t('assistant.voice')}
              </Button>
            ) : null}
            {session ? (
              <Button size="sm" variant="ghost" onClick={openChat}>
                {t('assistant.open_chat', { screen: t('shell.nav_chats') })}
              </Button>
            ) : null}
          </>
        }
        top={
          <>
            <div className="flex items-center gap-2 pt-1 pl-1.5">
              <h2 className="min-w-0 flex-1 truncate text-sub font-semibold text-ink">{t('assistant.ask')}</h2>
              <IconButton size="sm" label={t('common.close')} onClick={dismiss}>
                <X />
              </IconButton>
            </div>
            <Talk session={session} talk={talk} />
          </>
        }
      />
      <Tail />
    </div>
  )
}

/** preparing: 마이크와 모델을 여는 중 · model: 모델을 받아야 한다 · listening: 듣는 중 · failed: 들을 수 없다 */
type VoicePhase = 'preparing' | 'model' | 'listening' | 'failed'

function Voice({ session, onMood }: { session: string | null; onMood: (m: AssistantMoodId) => void }) {
  const t = useT()
  const lang = useLang()
  const { data: settings } = useSettings()
  const talk = useTalk(session)
  const { view, working } = talk
  const [phase, showPhase] = React.useState<VoicePhase>('preparing')
  const at = React.useRef<VoicePhase>('preparing')
  const setPhase = React.useCallback((p: VoicePhase) => {
    at.current = p
    showPhase(p)
  }, [])
  const [model, setModel] = React.useState<{ bytes: number; percent: number | null }>({ bytes: 0, percent: null })
  const [error, setError] = React.useState<MsgKey | null>(null)
  const [speaking, setSpeaking] = React.useState(false)
  /** 말이 끝난 뒤 받아쓴 글이 오기까지 */
  const [writing, setWriting] = React.useState(false)
  const [said, setSaid] = React.useState('')
  const [waiting, setWaiting] = React.useState<string[]>([])

  const shown = React.useRef(true)

  const begin = React.useCallback(async () => {
    setPhase('preparing')
    try {
      await voiceStart(lang)
      // 마이크 허락을 기다리는 사이 말풍선이 닫혔으면 듣지 않는다
      if (!shown.current) return void voiceStop()
      setError(null)
      setPhase('listening')
    } catch (e) {
      const key = voiceError(e)
      setError(key)
      setPhase(isDownloadError(key) ? 'model' : 'failed')
    }
  }, [lang, setPhase])

  React.useEffect(() => {
    shown.current = true
    setPhase('preparing')
    const off = onVoice((e) => {
      if (e.kind === 'speech') (setSpeaking(e.on), e.on || setWriting(true))
      else if (e.kind === 'final') {
        setWriting(false)
        const text = e.text.trim()
        if (text) (setSaid(text), setWaiting((w) => [...w, text]))
      } else if (e.kind === 'model') {
        if (e.done < e.total) return setModel((m) => ({ ...m, percent: percentOf(e) }))
        setModel((m) => ({ ...m, percent: null }))
        void begin()
      } else if (e.kind === 'error') {
        const key = voiceError(e.key)
        setError(key)
        setWriting(false)
        if (isDownloadError(key)) (setModel((m) => ({ ...m, percent: null })), setPhase('model'))
        else if (key !== PASSING) setPhase('failed')
      } else if (e.kind === 'state' && !e.listening) {
        setSpeaking(false)
        setWriting(false)
        // 창을 숨기면 데스크톱이 듣기를 멈춘다. 듣지 않으면서 듣는 척하지 않게 닫는다
        if (at.current === 'listening') dismiss()
      }
    })
    void voiceStatus().then((s) => {
      if (!shown.current) return
      setModel({ bytes: s.model.bytes, percent: s.model.downloading ? percentOf(s.model.downloading) : null })
      if (s.model.present) void begin()
      else setPhase('model')
    })
    return () => {
      shown.current = false
      off()
      void voiceStop()
    }
  }, [begin, setPhase])

  // 다른 앱으로 가면 마이크를 닫고 글로 받는다. 보기 칸(iframe)으로 간 초점은 창 안이라 그대로 듣는다
  React.useEffect(() => {
    const away = () => window.setTimeout(() => !document.hasFocus() && at.current === 'listening' && setMode('form'), 0)
    window.addEventListener('blur', away)
    return () => window.removeEventListener('blur', away)
  }, [])

  // 비서가 답하는 동안 들은 말은 줄 세웠다가 답이 끝나면 보낸다
  React.useEffect(() => {
    if (working || !waiting.length) return
    setWaiting([])
    // 보낸 말은 대화에 나오니 들은 글 줄은 비운다
    void talk.send(waiting.join(' ')).then(() => setSaid(''))
  }, [working, waiting, talk.send])

  React.useEffect(() => {
    if (phase !== 'listening' || speaking || writing || working || waiting.length) return
    const timer = window.setTimeout(dismiss, SILENT_MS)
    return () => clearTimeout(timer)
  }, [phase, speaking, writing, working, waiting])

  const hearing = phase === 'listening' && !working
  React.useEffect(() => onMood(working ? (view.live ? 'speak' : 'think') : !hearing ? 'idle' : writing && !speaking ? 'think' : 'listen'), [working, view.live, hearing, writing, speaking, onMood])

  const download = () => {
    setError(null)
    setModel((m) => ({ ...m, percent: 0 }))
    void voiceDownload()
  }
  const title: MsgKey =
    phase === 'model'
      ? 'assistant.voice'
      : phase === 'failed'
        ? 'assistant.voice_failed'
        : phase === 'preparing'
          ? 'assistant.voice_preparing'
          : working
            ? 'assistant.voice_answering'
            : writing && !speaking
              ? 'assistant.voice_writing'
              : 'assistant.voice_listening'

  return (
    <div role="dialog" aria-label={assistantName(settings)} data-testid="assistant-voice" data-phase={phase} className={`pointer-events-auto ${BALLOON}`}>
      <div className="flex flex-col rounded-xl border border-input bg-panel shadow-pop">
        <div className="flex items-center gap-2 px-3.5 pt-2.5">
          <span aria-hidden className={cn('size-2 shrink-0 rounded-full', hearing ? 'bg-accent' : 'bg-input', speaking && 'animate-pulse motion-reduce:animate-none')} />
          <h2 aria-live="polite" className="min-w-0 flex-1 truncate text-sub font-semibold text-ink">
            {t(title)}
          </h2>
          <IconButton size="sm" label={t('common.close')} onClick={dismiss}>
            <X />
          </IconButton>
        </div>
        {phase === 'model' ? (
          <div className="flex flex-col items-start gap-2 px-3.5 py-2">
            <p className="text-sub text-ink">{t('voice.model_needed', { size: fileSize(model.bytes) })}</p>
            <p className="text-meta text-ink2">{t('voice.model_private')}</p>
            {model.percent === null ? (
              <Button size="sm" variant="primary" data-testid="assistant-voice-download" onClick={download}>
                {t('voice.model_download')}
              </Button>
            ) : (
              <p role="status" className="text-sub text-ink2">
                {t('voice.model_downloading', { percent: model.percent })}
              </p>
            )}
          </div>
        ) : phase === 'failed' ? null : (
          <>
            <Bars />
            <p data-testid="assistant-voice-said" className={cn('min-h-6 px-3.5 pb-2 text-sub', said ? 'text-ink' : 'text-ink2')}>
              {said || t('assistant.voice_said_empty')}
            </p>
          </>
        )}
        {!error ? null : phase === 'failed' ? (
          <ErrorLine className="mx-3.5 mb-2" onRetry={() => void begin()} retryLabel={t('common.retry')}>
            {t(error)}
          </ErrorLine>
        ) : (
          <ErrorLine className="mx-3.5 mb-2">{t(error)}</ErrorLine>
        )}
        <Talk session={session} talk={talk} />
        <div className="flex h-11 items-center gap-1.5 px-2 pb-1">
          <Button size="sm" variant="ghost" data-testid="assistant-to-form" onClick={() => setMode('form')}>
            {t('assistant.voice_to_text')}
          </Button>
          <span className="flex-1" />
          <Button size="sm" variant="ghost" onClick={dismiss}>
            {t('assistant.voice_end')}
            <Kbd>{'Esc'}</Kbd>
          </Button>
        </div>
      </div>
      <Tail />
    </div>
  )
}

/** 볼륨 막대: 방금 들어온 소리 크기를 오른쪽에 넣고 왼쪽으로 민다. 소리가 없으면 모두 낮은 채로 멈춰 있다 */
function Bars() {
  const [levels, setLevels] = React.useState<number[]>(() => Array<number>(BARS).fill(0))
  React.useEffect(
    () =>
      onVoice((e) => {
        if (e.kind === 'level') setLevels((l) => (e.value <= 0 && l.every((v) => v === 0) ? l : [...l.slice(1), Math.min(1, Math.max(0, e.value))]))
        else if (e.kind === 'state' && !e.listening) setLevels((l) => (l.every((v) => v === 0) ? l : Array<number>(BARS).fill(0)))
      }),
    [],
  )
  const step = BAR.width + BAR.gap
  return (
    <svg viewBox={`0 0 ${BARS * step - BAR.gap} ${BAR.height}`} aria-hidden data-testid="assistant-voice-bars" data-level={Math.max(...levels).toFixed(2)} className="mx-3.5 my-1.5 h-7 w-40 fill-accent">
      {levels.map((v, i) => {
        const h = Math.max(BAR.min, v * BAR.height)
        return <rect key={i} x={i * step} y={(BAR.height - h) / 2} width={BAR.width} height={h} rx={BAR.width / 2} />
      })}
    </svg>
  )
}
