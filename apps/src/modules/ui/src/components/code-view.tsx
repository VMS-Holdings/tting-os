// 코드 · 원문 보기: 줄 번호와 바뀐 줄 표시. 읽기만 한다.
import * as React from 'react'
import { cn } from '../lib/cn'

const inside = (ranges: readonly (readonly [number, number])[], n: number) => ranges.some(([a, b]) => n >= a && n <= b)

export function CodeView({
  text,
  changed = [],
  marked,
  className,
  ...p
}: Omit<React.ComponentProps<'div'>, 'children'> & {
  text: string
  /** 바뀐 줄 범위 (1부터, 양 끝 포함) */
  changed?: readonly (readonly [number, number])[]
  marked?: ReadonlyMap<number, 'pick' | 'comment'>
}) {
  const lines = React.useMemo(() => text.replace(/\n$/, '').split('\n'), [text])
  return (
    <div className={cn('rounded-lg border border-line bg-panel py-3', className)} {...p}>
      <pre className="overflow-x-auto font-mono text-meta leading-relaxed">
        {lines.map((l, i) => {
          const n = i + 1
          const add = inside(changed, n)
          const mark = marked?.get(n)
          return (
            <div
              key={n}
              data-line={n}
              data-changed={add ? '' : undefined}
              className={cn(
                'flex min-w-max border-l-2 pr-4',
                add ? 'border-ok bg-ok/10' : 'border-transparent',
                mark === 'pick' && 'bg-warn-soft',
                mark === 'comment' && 'bg-accent-soft',
              )}
            >
              <span aria-hidden className="w-11 shrink-0 pr-2 text-right text-ink2 tabular-nums select-none">
                {n}
              </span>
              <span aria-hidden className="w-4 shrink-0 text-ok select-none">
                {add ? '+' : ''}
              </span>
              <code className="whitespace-pre text-ink">{l || ' '}</code>
            </div>
          )
        })}
      </pre>
    </div>
  )
}
