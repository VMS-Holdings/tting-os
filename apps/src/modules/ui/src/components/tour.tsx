// 둘러보기: `[data-tour="<target>"]` 요소를 비추고 옆에 설명 칸을 띄운다. 대상이 없으면 가운데 칸만.
import * as React from 'react'
import { Button } from './button'

export interface TourCardProps {
  /** `data-tour` 값. null 이면 대상 없이 가운데 */
  target: string | null
  title: string
  body: string
  /** "2 / 9" */
  progress: string
  nextLabel: string
  backLabel: string
  skipLabel: string
  onNext: () => void
  onBack?: () => void
  onSkip: () => void
  /** 문서에 없는 대상(플러그인 칸 안)의 자리 */
  locate?: (target: string) => DOMRect | null
}

const PAD = 6
const GAP = 12
const CARD_W = 340

/** 보이는 대상 하나 (숨은 살려 둔 화면 안의 같은 이름은 넘긴다) */
function findTarget(name: string): HTMLElement | null {
  for (const el of document.querySelectorAll<HTMLElement>(`[data-tour="${CSS.escape(name)}"]`)) {
    const r = el.getBoundingClientRect()
    if (r.width > 0 && r.height > 0) return el
  }
  return null
}

/** 지금 단계의 대상 자리. 대상이 화면에 없으면 null 이다 (앞 단계에서 잰 자리를 이어 쓰지 않는다) */
function useTargetRect(target: string | null, locate?: (target: string) => DOMRect | null): DOMRect | null {
  const [found, setFound] = React.useState<{ target: string; rect: DOMRect } | null>(null)
  // 이미 그려진 대상은 화면에 그리기 전에 잰다 (가운데 칸이 잠깐 보였다가 옮겨 가지 않게)
  React.useLayoutEffect(() => {
    if (!target) return
    let last = ''
    const measure = () => {
      const r = findTarget(target)?.getBoundingClientRect() ?? locate?.(target) ?? null
      const key = r ? `${r.x},${r.y},${r.width},${r.height}` : ''
      if (key !== last) {
        last = key
        setFound(r && { target, rect: r })
      }
    }
    measure()
    // 화면을 바꾼 뒤 대상이 늦게 그려지거나 창 크기가 바뀌어도 따라간다
    const h = window.setInterval(measure, 150)
    window.addEventListener('resize', measure)
    return () => {
      window.clearInterval(h)
      window.removeEventListener('resize', measure)
      // 이 단계에 다시 왔을 때 예전에 잰 자리에서 시작하지 않게 지운다
      setFound(null)
    }
  }, [target, locate])
  return found?.target === target ? found.rect : null
}

function cardPosition(rect: DOMRect | null): React.CSSProperties {
  const vw = window.innerWidth
  const vh = window.innerHeight
  if (!rect) return { left: Math.max(GAP, (vw - CARD_W) / 2), top: Math.max(GAP, vh / 2 - 110) }
  const left = Math.min(Math.max(GAP, rect.left), vw - CARD_W - GAP)
  if (rect.bottom + GAP + 200 < vh) return { left, top: rect.bottom + PAD + GAP }
  if (rect.top - GAP - 200 > 0) return { left, bottom: vh - rect.top + PAD + GAP }
  const side = rect.right + GAP + CARD_W < vw ? rect.right + PAD + GAP : Math.max(GAP, rect.left - CARD_W - PAD - GAP)
  return { left: side, top: Math.min(Math.max(GAP, rect.top), vh - 240) }
}

export function TourCard({ target, title, body, progress, nextLabel, backLabel, skipLabel, onNext, onBack, onSkip, locate }: TourCardProps) {
  const rect = useTargetRect(target, locate)
  const next = React.useRef<HTMLButtonElement>(null)
  React.useEffect(() => next.current?.focus(), [title])
  return (
    <div className="fixed inset-0 z-50" data-tour-overlay="">
      {/* 비추는 칸과 전체 덮개는 서로 다른 요소이고, 비추는 칸은 대상마다 새로 놓는다: 덮개나 앞 단계의 자리에서 transition 으로 옮겨 오면 그 사이(또는 창이 가려져 transition 이 멈춘 동안) 엉뚱한 자리가 비친다 */}
      {rect ? (
        <div
          key={`at:${target}`}
          aria-hidden
          className="pointer-events-none fixed rounded-md outline-2 outline-accent transition-all duration-200"
          style={{
            left: rect.left - PAD,
            top: rect.top - PAD,
            width: rect.width + PAD * 2,
            height: rect.height + PAD * 2,
            boxShadow: '0 0 0 9999px var(--spotlight)',
          }}
        />
      ) : (
        <div key="dim" aria-hidden className="fixed inset-0 bg-spotlight" />
      )}
      <section
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className="fixed flex flex-col gap-2 rounded-lg border border-line bg-panel p-4 text-ink shadow-pop"
        style={{ width: CARD_W, ...cardPosition(rect) }}
      >
        <div className="text-meta text-ink2">{progress}</div>
        <h2 className="text-heading font-semibold">{title}</h2>
        <p className="whitespace-pre-line text-sub text-ink2">{body}</p>
        <div className="mt-2 flex items-center gap-2">
          <Button size="sm" variant="ghost" onClick={onSkip}>
            {skipLabel}
          </Button>
          <span className="flex-1" />
          {onBack ? (
            <Button size="sm" onClick={onBack}>
              {backLabel}
            </Button>
          ) : null}
          <Button ref={next} size="sm" variant="primary" onClick={onNext}>
            {nextLabel}
          </Button>
        </div>
      </section>
    </div>
  )
}
