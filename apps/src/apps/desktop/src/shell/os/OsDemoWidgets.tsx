// 시연용 위젯: 아직 없는 기능을 움직이는 모습으로 보인다. 고정 자료 모드에서만 위젯 목록에 나오고 실제 앱에는 나오지 않는다.
import { Button, cn } from '@tting-os/ui'
import { Check, CloudUpload, Mic, Square, Upload } from 'lucide-react'
import * as React from 'react'
import { call } from '../../api'
import { DEMO } from '../../fixtures/demoWidgets'
import { openFile } from '../../screens/disk/ops'
import { useLatest } from '../data'

const TICK_MS = 1400
const FAST_MS = 110
const W = 240
const AVATAR = ['bg-app-blue', 'bg-app-green', 'bg-app-rose', 'bg-app-teal', 'bg-app-amber']
/** 난수 없이 흔들리는 값 (녹화가 매번 같게) */
const wobble = (i: number) => Math.sin(i * 1.7) * 0.5 + Math.sin(i * 0.6) * 0.5

function useTick(ms: number, on = true): number {
  const [n, setN] = React.useState(0)
  React.useEffect(() => {
    if (!on) return
    const id = window.setInterval(() => setN((v) => v + 1), ms)
    return () => window.clearInterval(id)
  }, [ms, on])
  return n
}

const GA_H = 96
const lineOf = (pts: readonly number[], count: number, max: number) => pts.map((p, i) => `${(i / (count - 1)) * W},${(GA_H - 4 - (p / max) * (GA_H - 10)).toFixed(1)}`).join(' ')

export function GaBody({ compact }: { compact: boolean }) {
  const tick = useTick(TICK_MS)
  const [pub, setPub] = React.useState<'idle' | 'busy' | number>('idle')
  React.useEffect(() => {
    if (pub === 'idle' || pub === DEMO.ga.people.length) return
    const id = window.setTimeout(() => setPub(pub === 'busy' ? 1 : pub + 1), pub === 'busy' ? 900 : 380)
    return () => window.clearTimeout(id)
  }, [pub])
  const g = DEMO.ga
  const dau = (g.dauStart + tick * 17 + Math.round(wobble(tick) * 5)).toLocaleString('en-US')
  if (compact)
    return (
      <div className="flex h-full flex-col items-center justify-center gap-0.5">
        <span className="text-title font-semibold text-ink tabular-nums">{dau}</span>
        <span className="text-meta text-ink2">{g.stats[0].label}</span>
      </div>
    )
  const max = Math.max(...g.today, ...g.lastWeek) * 1.08
  // 지금 시각의 점은 들어오는 방문에 따라 조금씩 오른다
  const today = g.today.slice(0, g.now + 1).map((p, i) => (i === g.now ? p + (tick % 6) * 0.12 : p))
  const end = { x: (g.now / (g.today.length - 1)) * W, y: GA_H - 4 - (today[g.now]! / max) * (GA_H - 10) }
  return (
    <div className="flex h-full flex-col gap-2 px-3" data-testid="demo-ga">
      <div className="grid grid-cols-3 gap-2">
        {g.stats.map((s, i) => (
          <span key={s.label} className="flex min-w-0 flex-col">
            <span className="truncate text-min text-ink2">{s.label}</span>
            <span className="text-heading font-semibold text-ink tabular-nums">{i === 0 ? dau : 'value' in s ? s.value : ''}</span>
            <span className="text-min font-medium text-ok tabular-nums">{s.delta}</span>
          </span>
        ))}
      </div>
      <svg viewBox={`0 0 ${W} ${GA_H}`} preserveAspectRatio="none" className="min-h-0 w-full flex-1" role="img" aria-label={g.title}>
        {[0.25, 0.5, 0.75].map((y) => (
          <line key={y} x1={0} x2={W} y1={GA_H * y} y2={GA_H * y} className="stroke-line" strokeWidth={1} vectorEffect="non-scaling-stroke" />
        ))}
        <polyline points={lineOf(g.lastWeek, g.lastWeek.length, max)} className="fill-none stroke-ink2" strokeWidth={1.5} strokeDasharray="4 4" opacity={0.55} vectorEffect="non-scaling-stroke" />
        <polyline points={lineOf(today, g.today.length, max)} className="fill-none stroke-accent" strokeWidth={2.5} strokeLinecap="round" strokeLinejoin="round" vectorEffect="non-scaling-stroke" />
        <circle cx={end.x} cy={end.y} r={3} className="fill-accent" />
      </svg>
      <span className="flex justify-between text-min text-ink2 tabular-nums">
        {g.hours.map((h) => (
          <span key={h}>{h}</span>
        ))}
      </span>
      <div className="flex h-8 items-center gap-3">
        {typeof pub === 'number' ? (
          <span className="flex min-w-0 flex-1 items-center gap-2 text-sub font-medium text-ink" data-testid="demo-ga-installed">
            <span className="flex pl-1.5">
              {g.people.slice(0, pub).map((p, i) => (
                <span key={p} className={cn('-ml-1.5 grid size-6 place-items-center rounded-full text-min font-semibold text-panel ring-2 ring-panel', AVATAR[i])}>
                  {p}
                </span>
              ))}
            </span>
            {g.installed.replace('{n}', String(pub))}
          </span>
        ) : (
          <>
            <span className="flex min-w-0 flex-1 items-center gap-3 text-min text-ink2">
              <span className="flex items-center gap-1">
                <span className="h-0.5 w-3 rounded-full bg-accent" />
                {g.legend[0]}
              </span>
              <span className="flex items-center gap-1 truncate">
                <span className="h-0.5 w-3 rounded-full bg-ink2 opacity-50" />
                {g.legend[1]}
              </span>
            </span>
            <Button size="sm" variant="primary" disabled={pub === 'busy'} onClick={() => setPub('busy')} data-testid="demo-ga-publish">
              <Upload />
              {pub === 'busy' ? g.publishing : g.publish}
            </Button>
          </>
        )}
      </div>
    </div>
  )
}

export function GaMeta() {
  return <span className="shrink-0 text-sub font-normal text-ink2">{DEMO.ga.meta}</span>
}

const BARS = 28
const LINE_MS = 850
const clock = (s: number) => `${String(Math.floor(s / 60)).padStart(2, '0')}:${String(s % 60).padStart(2, '0')}`

export function MeetingBody() {
  const [phase, setPhase] = React.useState<'idle' | 'rec' | 'writing' | 'done'>('idle')
  const tick = useTick(FAST_MS, phase === 'rec')
  const heard = Math.min(DEMO.meeting.lines.length, Math.floor((tick * FAST_MS) / LINE_MS))
  const desk = useLatest('disk.roots', {}, { scopes: ['disk'] }).data?.items.find((r) => r.builtin)
  const stop = async () => {
    setPhase('writing')
    await new Promise((r) => window.setTimeout(r, 1300))
    if (desk) {
      await call('disk.create', { root: desk.path, name: DEMO.meeting.file, kind: 'file' }).catch(() => undefined)
      await call('disk.write', { root: desk.path, path: DEMO.meeting.file, text: DEMO.meeting.minutes }).catch(() => undefined)
      openFile(desk.path, DEMO.meeting.file)
    }
    setPhase('done')
  }
  const press = () => (phase === 'rec' ? void stop() : phase === 'writing' ? undefined : setPhase('rec'))
  const label = { idle: DEMO.meeting.idle, rec: DEMO.meeting.recording, writing: DEMO.meeting.writing, done: DEMO.meeting.done }[phase]
  return (
    <div className="flex h-full flex-col gap-3 px-3" data-testid="demo-meeting">
      <div className="flex items-center gap-3">
        <button
          type="button"
          aria-label={DEMO.meeting.title}
          data-testid="demo-meeting-rec"
          className={cn('grid size-12 shrink-0 place-items-center rounded-full bg-app-coral text-panel shadow-pop', phase === 'rec' && 'animate-pulse')}
          onClick={press}
        >
          {phase === 'rec' ? <Square className="size-4 fill-current" /> : <Mic className="size-5" />}
        </button>
        <div className="flex min-w-0 flex-1 flex-col">
          <span className="truncate text-sub font-medium text-ink">{label}</span>
          {phase === 'rec' ? <span className="text-meta text-ink2 tabular-nums">{clock(Math.floor((tick * FAST_MS) / 1000))}</span> : null}
        </div>
      </div>
      {phase === 'rec' ? (
        <svg viewBox={`0 0 ${BARS * 8} 40`} preserveAspectRatio="none" className="h-10 w-full" aria-hidden>
          {Array.from({ length: BARS }, (_, i) => {
            const h = 6 + Math.abs(wobble(i * 3 + tick)) * 34
            return <rect key={i} x={i * 8 + 2} y={(40 - h) / 2} width={4} height={h} rx={2} className="fill-ink" />
          })}
        </svg>
      ) : null}
      {phase === 'rec'
        ? DEMO.meeting.lines.slice(Math.max(0, heard - 3), heard).map(([who, said]) => (
            <span key={said} className="flex items-baseline gap-2 text-meta text-ink">
              <span className="shrink-0 font-semibold text-accent">{who}</span>
              <span className="min-w-0 flex-1 truncate">{said}</span>
            </span>
          ))
        : null}
      {phase === 'done'
        ? DEMO.meeting.todos.map((todo) => (
            <span key={todo} className="flex items-center gap-2 text-sub text-ink">
              <Check className="size-4 shrink-0 text-accent" />
              <span className="min-w-0 flex-1 truncate">{todo}</span>
            </span>
          ))
        : null}
    </div>
  )
}

const STEP_MS = 650

export function SyncBody() {
  const [step, setStep] = React.useState(-1)
  const steps = DEMO.sync.steps
  React.useEffect(() => {
    if (step < 0 || step >= steps.length) return
    const id = window.setTimeout(() => setStep(step + 1), STEP_MS)
    return () => window.clearTimeout(id)
  }, [step, steps.length])
  if (step < 0)
    return (
      <div className="flex h-full items-center gap-3 px-3" data-testid="demo-sync">
        <span className="min-w-0 flex-1 text-sub text-ink2">{DEMO.sync.idle}</span>
        <Button size="sm" variant="primary" onClick={() => setStep(0)} data-testid="demo-sync-start">
          <CloudUpload />
          {DEMO.sync.start}
        </Button>
      </div>
    )
  const done = step >= steps.length
  return (
    <div className="flex h-full flex-col justify-center gap-2 px-3" data-testid="demo-sync">
      <span className="flex items-center gap-2 text-sub font-medium text-ink">
        {done ? <Check className="size-4 shrink-0 text-accent" /> : <CloudUpload className="size-4 shrink-0 text-ink2" />}
        <span className="min-w-0 flex-1 truncate">{done ? DEMO.sync.done : steps[step]}</span>
      </span>
      <svg viewBox="0 0 100 4" preserveAspectRatio="none" className="h-1.5 w-full" aria-hidden>
        <rect width={100} height={4} rx={2} className="fill-hover" />
        <rect width={(Math.min(step + 1, steps.length) / steps.length) * 100} height={4} rx={2} className="fill-accent" />
      </svg>
    </div>
  )
}
