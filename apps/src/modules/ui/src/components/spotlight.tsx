// 첫 실행 안내: 실제 화면 요소를 비추는 단계별 카드. → / Enter 다음 · ← 이전 · Esc 닫기.
import * as React from 'react'
import { createPortal } from 'react-dom'
import { cn } from '../lib/cn'
import { Kbd } from './basics'
import { Button } from './button'

export interface SpotlightLabels {
  next: string
  back: string
  done: string
  close: string
  /** 「2 / 7」 */
  step: (n: number, total: number) => string
}

/** 보이는 첫 요소 (숨은 화면 안의 같은 표시는 건너뛴다) */
function findVisible(selector: string): HTMLElement | null {
  for (const el of Array.from(document.querySelectorAll<HTMLElement>(selector))) {
    const r = el.getBoundingClientRect()
    if (r.width > 0 && r.height > 0) return el
  }
  return null
}

type Rect = { x: number; y: number; w: number; h: number }
const PAD = 6
const CARD_W = 320
const GAP = 12

/** 안내 카드 자리: 아래 → 위 → 오른쪽 → 가운데 (화면 안으로 자른다) */
export function placeCard(t: Rect | null, vw: number, vh: number, cardH: number): { left: number; top: number } {
  const clampX = (x: number) => Math.max(GAP, Math.min(vw - CARD_W - GAP, x))
  const clampY = (y: number) => Math.max(GAP, Math.min(vh - cardH - GAP, y))
  if (!t) return { left: clampX((vw - CARD_W) / 2), top: clampY((vh - cardH) / 2) }
  if (t.y + t.h + PAD + GAP + cardH <= vh) return { left: clampX(t.x), top: t.y + t.h + PAD + GAP }
  if (t.y - PAD - GAP - cardH >= 0) return { left: clampX(t.x), top: t.y - PAD - GAP - cardH }
  if (t.x + t.w + PAD + GAP + CARD_W <= vw) return { left: t.x + t.w + PAD + GAP, top: clampY(t.y) }
  return { left: clampX((vw - CARD_W) / 2), top: clampY((vh - cardH) / 2) }
}

export function Spotlight({
  target,
  title,
  body,
  step,
  total,
  onNext,
  onBack,
  onClose,
  labels,
}: {
  /** 비출 요소의 CSS 선택자. 없거나 못 찾으면 가운데 카드만 */
  target?: string | null
  title: React.ReactNode
  body?: React.ReactNode
  /** 0부터 */
  step: number
  total: number
  onNext: () => void
  onBack?: () => void
  onClose: () => void
  labels: SpotlightLabels
}) {
  const [rect, setRect] = React.useState<Rect | null>(null)
  const [vp, setVp] = React.useState({ w: window.innerWidth, h: window.innerHeight })
  const cardRef = React.useRef<HTMLDivElement>(null)
  const [cardH, setCardH] = React.useState(160)
  const last = step >= total - 1

  // 대상 위치를 따라간다 (화면 전환 · 크기 변경)
  React.useEffect(() => {
    let raf = 0
    let prev = ''
    const tick = () => {
      const el = target ? findVisible(target) : null
      const r = el?.getBoundingClientRect()
      const next = r ? { x: r.left, y: r.top, w: r.width, h: r.height } : null
      const key = JSON.stringify([next, window.innerWidth, window.innerHeight])
      if (key !== prev) {
        prev = key
        setRect(next)
        setVp({ w: window.innerWidth, h: window.innerHeight })
      }
      raf = requestAnimationFrame(tick)
    }
    tick()
    return () => cancelAnimationFrame(raf)
  }, [target])

  React.useLayoutEffect(() => {
    if (cardRef.current) setCardH(cardRef.current.offsetHeight)
  }, [step, title, body])

  React.useEffect(() => {
    cardRef.current?.focus()
  }, [step])

  // 전역 단축키보다 먼저 받는다
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'ArrowRight' || e.key === 'Enter') onNext()
      else if (e.key === 'ArrowLeft') onBack?.()
      else if (e.key === 'Escape') onClose()
      else return
      e.preventDefault()
      e.stopImmediatePropagation()
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [onNext, onBack, onClose])

  const pos = placeCard(rect, vp.w, vp.h, cardH)
  return createPortal(
    <div data-spotlight className="fixed inset-0 z-[60]">
      {/* 바깥을 누르면 막기만 한다 */}
      <div className={cn('absolute inset-0', !rect && 'bg-scrim')} />
      {rect ? (
        <div
          aria-hidden
          data-spotlight-hole
          className="pointer-events-none absolute rounded-lg ring-2 ring-accent shadow-[0_0_0_9999px_var(--scrim)] transition-all duration-200"
          style={{ left: rect.x - PAD, top: rect.y - PAD, width: rect.w + PAD * 2, height: rect.h + PAD * 2 }}
        />
      ) : null}
      <div
        ref={cardRef}
        role="dialog"
        aria-modal="true"
        aria-label={typeof title === 'string' ? title : undefined}
        tabIndex={-1}
        className="absolute flex flex-col gap-2 rounded-xl border border-line bg-panel p-4 text-ink shadow-pop outline-none"
        style={{ left: pos.left, top: pos.top, width: CARD_W }}
      >
        <div className="flex items-center gap-2">
          <span className="font-mono text-min text-ink2">{labels.step(step + 1, total)}</span>
          <div className="flex flex-1 justify-end gap-1" aria-hidden>
            {Array.from({ length: total }, (_, i) => (
              <span key={i} className={cn('h-1 w-3 rounded-full', i <= step ? 'bg-accent' : 'bg-line')} />
            ))}
          </div>
        </div>
        <div className="text-body font-semibold">{title}</div>
        {body ? <div className="text-sub text-ink2">{body}</div> : null}
        <div className="mt-1 flex items-center gap-2">
          <Button size="sm" variant="ghost" onClick={onClose}>
            {labels.close}
            <Kbd>Esc</Kbd>
          </Button>
          <div className="flex-1" />
          {onBack && step > 0 ? (
            <Button size="sm" variant="ghost" onClick={onBack}>
              {labels.back}
            </Button>
          ) : null}
          <Button size="sm" variant="primary" onClick={onNext} data-spotlight-next>
            {last ? labels.done : labels.next}
            <Kbd className="border-transparent bg-transparent text-bg">→</Kbd>
          </Button>
        </div>
      </div>
    </div>,
    document.body,
  )
}
