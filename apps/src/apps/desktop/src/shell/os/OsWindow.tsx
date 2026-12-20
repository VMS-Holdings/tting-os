// 바탕화면 셸의 창 하나. 끌거나 크기를 바꾸는 동안에는 DOM 만 움직이고, 놓을 때 상태에 적는다(창 안 화면을 다시 그리지 않게).
import { cn, IconButton } from '@tting-os/ui'
import { Maximize2, Minus, Square, X } from 'lucide-react'
import * as React from 'react'
import { useT } from '../../i18n'
import { kept, MIN_H, MIN_W, type Win } from './windows'

interface Rect {
  x: number
  y: number
  w: number
  h: number
}

function place(el: HTMLElement, r: Rect | null): void {
  el.style.transform = r ? `translate(${r.x}px, ${r.y}px)` : ''
  el.style.width = r ? `${r.w}px` : ''
  el.style.height = r ? `${r.h}px` : ''
}

interface Props {
  win: Win
  title: string
  /** 제목 대신 제목 줄 가운데에 둘 것 */
  center?: React.ReactNode
  focused: boolean
  /** 창 단추를 왼쪽에 둔다 (macOS) */
  buttonsLeft: boolean
  onFocus: () => void
  onClose: () => void
  onMinimize: () => void
  /** 끌거나 크기를 바꾼 뒤, 최대화를 바꿀 때 */
  onPatch: (patch: Partial<Omit<Win, 'id'>>) => void
  minW?: number
  minH?: number
  children: React.ReactNode
}

export function OsWindow({ win, title, center, focused, buttonsLeft, onFocus, onClose, onMinimize, onPatch, minW = MIN_W, minH = MIN_H, children }: Props) {
  const t = useT()
  const ref = React.useRef<HTMLElement>(null)

  React.useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    place(el, win.max ? null : win)
    el.style.zIndex = String(win.z)
  }, [win])

  const drag = (e: React.PointerEvent<HTMLElement>, kind: 'move' | 'size') => {
    const el = ref.current
    const desk = el?.parentElement
    if (!el || !desk || e.button !== 0 || win.max) return
    if (kind === 'move' && (e.target as HTMLElement).closest('button')) return
    const grip = e.currentTarget
    const from = { x: e.clientX, y: e.clientY }
    const area = { w: desk.clientWidth, h: desk.clientHeight }
    let next: Rect = { x: win.x, y: win.y, w: win.w, h: win.h }
    grip.setPointerCapture(e.pointerId)
    const onMove = (m: PointerEvent) => {
      const dx = m.clientX - from.x
      const dy = m.clientY - from.y
      next =
        kind === 'move'
          ? { ...next, ...kept({ ...next, x: Math.round(win.x + dx), y: Math.round(win.y + dy) }, area) }
          : { ...next, w: Math.round(Math.max(minW, win.w + dx)), h: Math.round(Math.max(minH, win.h + dy)) }
      place(el, next)
    }
    const onUp = () => {
      grip.removeEventListener('pointermove', onMove)
      grip.removeEventListener('pointerup', onUp)
      grip.removeEventListener('pointercancel', onUp)
      onPatch(next)
    }
    grip.addEventListener('pointermove', onMove)
    grip.addEventListener('pointerup', onUp)
    grip.addEventListener('pointercancel', onUp)
  }

  const toggleMax = () => onPatch({ max: !win.max })
  const maxLabel = win.max ? t('os.window_restore') : t('os.window_maximize')

  const dot = 'flex size-3 items-center justify-center rounded-full text-ink [&_svg]:size-2 [&_svg]:opacity-0 group-hover/ctl:[&_svg]:opacity-100'
  const dots = (
    <div className="group/ctl flex items-center gap-2">
      <button type="button" aria-label={t('common.close')} data-testid={`win-close-${win.id}`} className={cn(dot, focused ? 'bg-danger' : 'bg-muted')} onClick={onClose}>
        <X />
      </button>
      <button type="button" aria-label={t('os.window_minimize')} className={cn(dot, focused ? 'bg-warn' : 'bg-muted')} onClick={onMinimize}>
        <Minus />
      </button>
      <button type="button" aria-label={maxLabel} className={cn(dot, focused ? 'bg-ok' : 'bg-muted')} onClick={toggleMax}>
        <Maximize2 />
      </button>
    </div>
  )
  const caption = (
    <div className="flex items-center">
      <IconButton label={t('os.window_minimize')} size="sm" onClick={onMinimize}>
        <Minus />
      </IconButton>
      <IconButton label={maxLabel} size="sm" onClick={toggleMax}>
        <Square />
      </IconButton>
      <IconButton label={t('common.close')} size="sm" data-testid={`win-close-${win.id}`} onClick={onClose}>
        <X />
      </IconButton>
    </div>
  )

  return (
    <section
      ref={ref}
      aria-label={title}
      data-os-window={win.id}
      data-focused={focused || undefined}
      hidden={win.min}
      onPointerDownCapture={focused ? undefined : onFocus}
      className={cn('absolute top-0 left-0 flex flex-col overflow-hidden bg-panel ring-1 ring-line', win.max ? 'size-full' : 'rounded-xl', focused ? 'shadow-window' : 'shadow-pop')}
    >
      <div
        data-os-titlebar
        className="grid h-9 shrink-0 grid-cols-[1fr_auto_1fr] items-center gap-3 bg-sidebar px-3 select-none"
        onPointerDown={(e) => drag(e, 'move')}
        onDoubleClick={(e) => !(e.target as HTMLElement).closest('button') && toggleMax()}
      >
        <div className="flex justify-start">{buttonsLeft ? dots : null}</div>
        {center ?? <span className={cn('min-w-0 truncate text-sub font-semibold', focused ? 'text-ink' : 'text-ink2')}>{title}</span>}
        <div className="flex justify-end">{buttonsLeft ? null : caption}</div>
      </div>
      <div className="relative flex min-h-0 flex-1 flex-col bg-bg">
        {children}
        {/* 보기 칸(iframe) 안의 누름은 셸에 오지 않는다. 뒤에 있는 창은 덮개가 첫 누름을 받아 앞으로 가져온다 */}
        {focused ? null : <div data-os-cover className="absolute inset-0 z-10" />}
      </div>
      {win.max ? null : <div aria-hidden className="absolute right-1 bottom-1 z-20 size-3 cursor-nwse-resize" onPointerDown={(e) => drag(e, 'size')} />}
    </section>
  )
}
