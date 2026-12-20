// 바탕화면 위젯 층. 카드마다 굵은 제목과 오른쪽 요약, 그 아래에 줄 · 차트 · 고리가 온다.
// 격자 칸에 맞춰 놓고, 제목 줄을 끌어 옮기고 모서리를 끌어 크기를 바꾼다. 끄는 동안에는 DOM 만 움직인다.
import { Badge, UsageRing } from '@tting-os/ui'
import * as React from 'react'
import type { Item, TurnKind } from '../../api-types'
import { getLang, type MsgKey, useT } from '../../i18n'
import { providerName, withUsage } from '../../parts/providers'
import { parseCsv } from '../../screens/sheet/sheet'
import { useLatest } from '../data'
import { fromTarget, go, taskRoute } from '../nav'
import { DEMO } from '../../fixtures/demoWidgets'
import { CHART_FILE } from './firstRun'
import { clampSize, type Dims, moved, type Placed, settle } from './grid'
import { GaBody, GaMeta, MeetingBody, SyncBody } from './OsDemoWidgets'
import { setWidgets, useOs, WIDGET_IDS, type WidgetId } from './store'

const CELL = 148
const GAP = 12
const PAD = 16
const TICK_MS = 20_000

interface Box {
  left: number
  top: number
  width: number
  height: number
}

const boxOf = (c: { x: number; y: number; w: number; h: number }, ox: number): Box => ({
  left: ox + c.x * CELL,
  top: PAD + c.y * CELL,
  width: c.w * CELL - GAP,
  height: c.h * CELL - GAP,
})

function place(el: HTMLElement, b: Box): void {
  el.style.transform = `translate(${b.left}px, ${b.top}px)`
  el.style.width = `${b.width}px`
  el.style.height = `${b.height}px`
}

const ROW = 'flex h-8 w-full items-center gap-2.5 rounded-md px-3 text-left text-body text-ink hover:bg-hover'
const META = 'shrink-0 text-sub font-normal text-ink2 tabular-nums'

const TURN_LABEL: Record<TurnKind, MsgKey> = {
  approval: 'os.turn_approval',
  question: 'os.turn_question',
  result: 'os.turn_result',
  finish: 'today.finish_ask',
  mail: 'today.turn_mail',
  reauth: 'today.turn_reauth',
  request: 'today.turn_request',
  intake: 'today.turn_intake',
}
const TURN_TONE: Record<TurnKind, 'danger' | 'warn' | 'accent' | 'neutral'> = {
  approval: 'danger',
  reauth: 'danger',
  question: 'warn',
  intake: 'warn',
  mail: 'accent',
  request: 'accent',
  result: 'neutral',
  finish: 'neutral',
}
const TURN_SCOPES = ['tasks', 'runs', 'notices', 'outputs']

function Count({ n, label }: { n: number; label: string }) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-0.5">
      <span className="text-title font-semibold text-ink tabular-nums">{n}</span>
      <span className="text-meta text-ink2">{label}</span>
    </div>
  )
}

function Empty() {
  const t = useT()
  return <p className="px-3 text-sub text-ink2">{t('os.widget_empty')}</p>
}

function ClockBody() {
  const [now, setNow] = React.useState(() => new Date())
  React.useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), TICK_MS)
    return () => window.clearInterval(id)
  }, [])
  const lang = getLang()
  return (
    <div className="flex h-full flex-col items-center justify-center gap-0.5">
      <span className="text-title font-semibold text-ink tabular-nums">{new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit' }).format(now)}</span>
      <span className="text-meta text-ink2">{new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', weekday: 'short' }).format(now)}</span>
    </div>
  )
}

function TurnBody({ compact }: { compact: boolean }) {
  const t = useT()
  const items = useLatest('app.my_turn', {}, { scopes: TURN_SCOPES }).data?.items ?? []
  if (compact) return <Count n={items.length} label={t('today.turn')} />
  if (!items.length) return <Empty />
  return (
    <>
      {items.map((i) => (
        <button key={`${i.kind}:${i.subject}`} type="button" className={ROW} onClick={() => go(fromTarget(i.route) ?? { screen: 'today' })}>
          <Badge tone={TURN_TONE[i.kind]} size="md" className="shrink-0 rounded-full px-2.5">
            {t(TURN_LABEL[i.kind])}
          </Badge>
          <span className="min-w-0 flex-1 truncate">{i.title ?? i.detail ?? i.subject}</span>
        </button>
      ))}
    </>
  )
}

function TodoBody({ compact }: { compact: boolean }) {
  const t = useT()
  const todo = useLatest('app.today', {}, { scopes: ['tasks'] }).data?.todo
  if (compact) return <Count n={todo?.total ?? 0} label={t('today.todo')} />
  if (!todo?.items.length) return <Empty />
  return (
    <>
      {todo.items.map((i: Item) => (
        <button key={i.ref} type="button" className={ROW} onClick={() => go(taskRoute(i.ref))}>
          <span className="min-w-0 flex-1 truncate">{i.title ?? i.ref}</span>
        </button>
      ))}
    </>
  )
}

function AgendaBody({ compact }: { compact: boolean }) {
  const t = useT()
  const items = useLatest('app.agenda', {}, { scopes: ['outputs'] }).data?.items ?? []
  if (compact) return <Count n={items.length} label={t('today.agenda')} />
  if (!items.length) return <Empty />
  const time = new Intl.DateTimeFormat(getLang(), { hour: '2-digit', minute: '2-digit' })
  return (
    <>
      {items.map((i) => (
        <div key={`${i.start}:${i.title}`} className="flex h-8 items-center gap-2.5 px-3 text-body">
          {i.all_day ? null : <span className="shrink-0 text-ink2 tabular-nums">{time.format(new Date(i.start))}</span>}
          <span className="min-w-0 flex-1 truncate text-ink">{i.title}</span>
        </div>
      ))}
    </>
  )
}

function TurnMeta() {
  const t = useT()
  const n = useLatest('app.my_turn', {}, { scopes: TURN_SCOPES }).data?.items.length ?? 0
  return n ? <span className={META}>{t('os.turn_waiting', { n })}</span> : null
}

function TodoMeta() {
  const n = useLatest('app.today', {}, { scopes: ['tasks'] }).data?.todo.total ?? 0
  return n ? <span className={META}>{n}</span> : null
}

/** 제공자마다 고리 하나: 가장 많이 쓴 한도의 % */
function UsageBody({ compact }: { compact: boolean }) {
  const t = useT()
  const list = withUsage(useLatest('agents.overview', {}, { scopes: ['agents'] }).data?.providers)
  if (!list.length) return <Empty />
  return (
    <div className="flex h-full items-center justify-around gap-2 px-2">
      {list.slice(0, compact ? 1 : 3).map((p) => {
        const top = Math.round(Math.max(0, ...p.usage.map((u) => u.percent)))
        return (
          <button key={p.id} type="button" className="flex min-w-0 flex-1 flex-col items-center rounded-md p-1 hover:bg-hover" onClick={() => go({ screen: 'settings', tab: 'models' })}>
            <UsageRing provider={p.id} name={providerName(p.id)} limits={p.usage.map((u) => u.percent)} className="size-11" />
            <span className="text-sub font-semibold text-ink tabular-nums" aria-label={t('shell.usage_of', { name: providerName(p.id), percent: top })}>
              {top}%
            </span>
            <span className="max-w-full truncate text-min text-ink2">{providerName(p.id)}</span>
          </button>
        )
      })}
    </div>
  )
}

const BAR = 10
const CHART_H = 40

/** 바탕화면 폴더의 CSV 를 막대로 그린다. 파일을 고치면 따라 바뀐다 */
function ChartBody({ compact }: { compact: boolean }) {
  const t = useT()
  const desk = useLatest('disk.roots', {}, { scopes: ['disk'] }).data?.items.find((r) => r.builtin)
  const file = useLatest('disk.read', { root: desk?.path ?? '', path: CHART_FILE }, { skip: !desk, scopes: ['disk'] })
  if (file.error) return <p className="px-2 text-sub text-ink2">{t('os.chart_missing', { name: CHART_FILE })}</p>
  if (!desk || !file.data) return null
  const [head, ...body] = parseCsv(file.data.text)
  const rows = body.map((r) => ({ label: r[0] ?? '', n: Number(r[1]) })).filter((r) => r.label && Number.isFinite(r.n))
  const last = rows.at(-1)
  if (!last) return <Empty />
  if (compact) return <Count n={last.n} label={head?.[1] ?? ''} />
  const max = Math.max(1, ...rows.map((r) => r.n))
  return (
    <button type="button" className="flex size-full flex-col gap-1 px-3 text-left" data-testid="os-chart" onClick={() => go({ screen: 'sheet', key: desk.path, doc: CHART_FILE })}>
      <span className="flex items-baseline gap-2">
        <span className="text-title font-semibold text-ink tabular-nums">{last.n}</span>
        <span className="truncate text-meta text-ink2">{head?.[1]}</span>
      </span>
      <svg viewBox={`0 0 ${rows.length * BAR} ${CHART_H}`} preserveAspectRatio="none" className="min-h-0 w-full flex-1" role="img" aria-label={head?.[1]}>
        {rows.map((r, i) => {
          const h = Math.max(1, (r.n / max) * CHART_H)
          return (
            <rect key={r.label} x={i * BAR + 1} y={CHART_H - h} width={BAR - 2} height={h} rx={1} className="fill-accent">
              <title>{`${r.label} ${r.n}`}</title>
            </rect>
          )
        })}
      </svg>
      <span className="flex justify-between text-meta text-ink2">
        <span>{rows[0]!.label}</span>
        <span>{last.label}</span>
      </span>
    </button>
  )
}

const BODY: Record<WidgetId, React.ComponentType<{ compact: boolean }>> = { clock: ClockBody, turn: TurnBody, todo: TodoBody, agenda: AgendaBody, chart: ChartBody, usage: UsageBody, ga: GaBody, meeting: MeetingBody, sync: SyncBody }
const HEAD_META: Partial<Record<WidgetId, React.ComponentType>> = { turn: TurnMeta, todo: TodoMeta, ga: GaMeta }

type Grab = React.PointerEvent<HTMLElement>
type WidgetCell = Placed<WidgetId>

interface FrameProps {
  cell: WidgetCell
  ox: number
  title: string
  resizeLabel: string
  onDrag: (e: Grab, el: HTMLElement, cell: WidgetCell, kind: 'move' | 'size') => void
}

function WidgetFrame({ cell, ox, title, resizeLabel, onDrag }: FrameProps) {
  const ref = React.useRef<HTMLElement>(null)
  React.useLayoutEffect(() => {
    if (ref.current) place(ref.current, boxOf(cell, ox))
  }, [cell, ox])
  const Body = BODY[cell.id]
  const Meta = HEAD_META[cell.id]
  const compact = cell.w === 1 && cell.h === 1
  const start = (kind: 'move' | 'size') => (e: Grab) => ref.current && onDrag(e, ref.current, cell, kind)
  return (
    <section
      ref={ref}
      aria-label={title}
      data-os-widget={cell.id}
      className="group pointer-events-auto absolute top-0 left-0 flex flex-col overflow-hidden rounded-2xl bg-panel/60 shadow-pop ring-1 ring-panel/70 backdrop-blur-2xl backdrop-saturate-150"
    >
      <div className="flex h-10 shrink-0 cursor-grab items-end gap-2 px-4 pb-1 text-heading font-semibold text-ink select-none" onPointerDown={start('move')}>
        <span className="min-w-0 flex-1 truncate">{title}</span>
        {Meta && !compact ? <Meta /> : null}
      </div>
      <div className="min-h-0 flex-1 overflow-hidden px-1 pb-2.5">
        <Body compact={compact} />
      </div>
      <div
        role="separator"
        aria-label={resizeLabel}
        className="absolute right-1 bottom-1 size-3 cursor-nwse-resize rounded-br-md border-r-2 border-b-2 border-ink2 opacity-0 group-hover:opacity-100"
        onPointerDown={start('size')}
      />
    </section>
  )
}

export function OsWidgets() {
  const t = useT()
  const { widgets } = useOs()
  const layer = React.useRef<HTMLDivElement>(null)
  const ghost = React.useRef<HTMLDivElement>(null)
  const [size, setSize] = React.useState({ w: 0, h: 0 })

  React.useLayoutEffect(() => {
    const el = layer.current
    if (!el) return
    const read = () => setSize({ w: el.clientWidth, h: el.clientHeight })
    read()
    const ro = new ResizeObserver(read)
    ro.observe(el)
    return () => ro.disconnect()
  }, [])

  const dims: Dims = React.useMemo(
    () => ({ cols: Math.max(1, Math.floor((size.w - PAD * 2 + GAP) / CELL)), rows: Math.max(1, Math.floor((size.h - PAD * 2 + GAP) / CELL)) }),
    [size],
  )
  // 격자를 오른쪽에 붙인다
  const ox = size.w - PAD - dims.cols * CELL + GAP
  const placed = React.useMemo(() => (size.w ? settle(widgets.filter((w) => WIDGET_IDS.includes(w.id)), dims) : []), [widgets, dims, size.w])

  const titles: Record<WidgetId, string> = { clock: t('os.widget_clock'), turn: t('today.turn'), todo: t('today.todo'), agenda: t('today.agenda'), chart: t('os.widget_chart'), usage: t('os.widget_usage'), ga: DEMO.ga.title, meeting: DEMO.meeting.title, sync: DEMO.sync.title }

  const onDrag = (e: Grab, el: HTMLElement, cell: WidgetCell, kind: 'move' | 'size') => {
    if (e.button !== 0) return
    e.stopPropagation()
    const grip = e.currentTarget
    const from = { x: e.clientX, y: e.clientY }
    const box = boxOf(cell, ox)
    let next = cell
    grip.setPointerCapture(e.pointerId)
    const onMove = (m: PointerEvent) => {
      const dx = m.clientX - from.x
      const dy = m.clientY - from.y
      if (kind === 'move') {
        const free = { ...box, left: box.left + dx, top: box.top + dy }
        place(el, free)
        next = {
          ...cell,
          x: Math.max(0, Math.min(dims.cols - cell.w, Math.round((free.left - ox) / CELL))),
          y: Math.max(0, Math.min(dims.rows - cell.h, Math.round((free.top - PAD) / CELL))),
        }
      } else {
        const free = { ...box, width: Math.max(CELL / 2, box.width + dx), height: Math.max(CELL / 2, box.height + dy) }
        place(el, free)
        const s = clampSize((free.width + GAP) / CELL, (free.height + GAP) / CELL, { cols: dims.cols - cell.x, rows: dims.rows - cell.y })
        next = { ...cell, ...s }
      }
      if (ghost.current) {
        ghost.current.hidden = false
        place(ghost.current, boxOf(next, ox))
      }
    }
    const onUp = () => {
      grip.removeEventListener('pointermove', onMove)
      grip.removeEventListener('pointerup', onUp)
      grip.removeEventListener('pointercancel', onUp)
      if (ghost.current) ghost.current.hidden = true
      if (next === cell) place(el, box)
      else setWidgets(moved(widgets, next, dims))
    }
    grip.addEventListener('pointermove', onMove)
    grip.addEventListener('pointerup', onUp)
    grip.addEventListener('pointercancel', onUp)
  }

  return (
    <div ref={layer} data-os-widgets className="pointer-events-none absolute inset-0">
      <div ref={ghost} hidden aria-hidden className="absolute top-0 left-0 rounded-2xl border-2 border-dashed border-accent bg-accent-soft opacity-60" />
      {placed.map((c) => (
        <WidgetFrame key={c.id} cell={c} ox={ox} title={titles[c.id]} resizeLabel={t('os.widget_resize')} onDrag={onDrag} />
      ))}
    </div>
  )
}
