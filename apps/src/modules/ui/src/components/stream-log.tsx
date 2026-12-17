// 명령 기록: 돌린 명령마다 한 덩이(명령 · 시각 · 끝난 코드 · 나온 줄)로 이어 쌓고 아래로 따라 내려간다.
import * as React from 'react'
import { cn } from '../lib/cn'
import { Dot, Spinner, type Tone } from './basics'

export interface StreamLine {
  stream: 'out' | 'err'
  text: string
}

export interface StreamEntry {
  id: string
  command: string
  time: string
  lines: readonly StreamLine[]
  /** 끝난 모양. 없으면 아직 돈다 */
  tone?: Tone
  /** 끝난 뒤의 글: 끝난 코드 · 취소됨 · 실행하지 못한 까닭 */
  status?: React.ReactNode
}

/** 바닥에서 이만큼 안쪽이면 새 줄을 따라 내려간다 */
const STICK_PX = 24

export function StreamLog({
  entries,
  notice,
  empty,
  label,
  runningLabel,
  className,
}: {
  entries: readonly StreamEntry[]
  /** 맨 위 안내 (오래된 출력을 지웠을 때) */
  notice?: React.ReactNode
  empty: React.ReactNode
  label: string
  runningLabel: string
  className?: string
}) {
  const ref = React.useRef<HTMLDivElement>(null)
  const stick = React.useRef(true)
  const count = entries.length
  // 새로 돌린 명령은 위를 보고 있었어도 보여 준다
  React.useLayoutEffect(() => void (stick.current = true), [count])
  React.useLayoutEffect(() => {
    const el = ref.current
    if (el && stick.current) el.scrollTop = el.scrollHeight
  }, [entries])
  return (
    <div
      ref={ref}
      role="log"
      aria-label={label}
      tabIndex={0}
      onScroll={(e) => {
        const el = e.currentTarget
        stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < STICK_PX
      }}
      className={cn('overflow-auto font-mono text-meta text-ink focus-visible:-outline-offset-2', className)}
    >
      {notice ? <div className="pb-2 text-ink2">{notice}</div> : null}
      {count ? null : <div className="text-ink2">{empty}</div>}
      {entries.map((e) => (
        <section key={e.id} data-stream-entry className="border-t border-line py-2 first:border-t-0 first:pt-0">
          <div className="flex items-start">
            <span aria-hidden className="w-4 shrink-0 text-ink2">
              $
            </span>
            <span className="mr-3 min-w-0 flex-1 font-semibold break-all">{e.command}</span>
            <span className="mr-3 shrink-0 text-ink2 tabular-nums">{e.time}</span>
            <span data-stream-status className="inline-flex max-w-1/2 shrink-0 items-center gap-1.5 text-ink2">
              {e.tone ? <Dot tone={e.tone} /> : <Spinner className="size-3" label={runningLabel} />}
              {e.tone ? e.status : runningLabel}
            </span>
          </div>
          {e.lines.map((l, i) => (
            <div key={i} data-stream={l.stream} className={cn('border-l-2 pl-3.5 break-all whitespace-pre-wrap', l.stream === 'err' ? 'border-danger' : 'border-transparent')}>
              {l.text || ' '}
            </div>
          ))}
        </section>
      ))}
    </div>
  )
}
