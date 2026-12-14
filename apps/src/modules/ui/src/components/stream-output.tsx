// 명령 실시간 출력: stdout · stderr · 안내 줄을 보여 주고 아래로 따라 내려간다.
import * as React from 'react'
import { cn } from '../lib/cn'
import { Dot, Spinner } from './basics'

export interface StreamLine {
  stream: 'out' | 'err' | 'info'
  text: string
}

export function StreamOutput({
  command,
  lines,
  running,
  exitCode,
  status,
  empty,
  maxHeight = 320,
  className,
  label,
  runningLabel,
}: {
  command: string
  lines: StreamLine[]
  running?: boolean
  /** 끝났을 때 종료 코드 (null = 취소 · 신호) */
  exitCode?: number | null
  /** 머리 오른쪽 글 (취소됨 등) */
  status?: React.ReactNode
  empty?: React.ReactNode
  maxHeight?: number
  className?: string
  /** 출력 영역 aria-label */
  label?: string
  runningLabel: string
}) {
  const ref = React.useRef<HTMLDivElement>(null)
  const stick = React.useRef(true)
  React.useEffect(() => {
    const el = ref.current
    if (el && stick.current) el.scrollTop = el.scrollHeight
  }, [lines.length])
  return (
    <div className={cn('overflow-hidden rounded-md border border-line bg-panel', className)}>
      <div className="flex items-center gap-2 border-b border-line px-2.5 py-1 font-mono text-meta text-ink">
        <span aria-hidden className="text-ink2">
          $
        </span>
        <span className="min-w-0 flex-1 truncate">{command}</span>
        {status ? <span className="text-ink2">{status}</span> : null}
        {running ? <Spinner className="size-3" label={runningLabel} /> : null}
        {!running && exitCode !== undefined ? (
          <span className="inline-flex items-center gap-1 text-ink2" data-exit-code={exitCode ?? ''}>
            <Dot tone={exitCode === 0 ? 'ok' : 'danger'} />
            {exitCode ?? '—'}
          </span>
        ) : null}
      </div>
      <div
        ref={ref}
        role="log"
        aria-live="polite"
        aria-label={label}
        onScroll={(e) => {
          const el = e.currentTarget
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 24
        }}
        className="overflow-auto px-2.5 py-1.5 font-mono text-meta"
        style={{ maxHeight }}
      >
        {lines.length ? (
          lines.map((l, i) => (
            <div
              key={i}
              data-stream={l.stream}
              className={cn('break-all whitespace-pre-wrap', l.stream === 'err' ? 'text-danger' : l.stream === 'info' ? 'text-ink2 italic' : 'text-ink')}
            >
              {l.text || ' '}
            </div>
          ))
        ) : (
          <div className="py-2 text-ink2">{empty}</div>
        )}
      </div>
    </div>
  )
}
