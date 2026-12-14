// 날짜 축 위의 사람 연결. 연결이 있는 날만 넓히고 빈 날은 짧은 선으로 줄인다 (오늘 - A -- B 모레 ----- C 12/28 ---|).
import { cn, Tooltip } from '@tting-os/ui'
import * as React from 'react'
import type { Connection } from '../api-types'
import { shortDate, useT } from '../i18n'
import { connectionMarks, dayDiff, daysBetween } from './connections-data'

/** 하루에 얼굴을 몇 개까지 쌓나 (나머지는 +n) */
const FACES_PER_DAY = 3
const TITLES_IN_TIP = 4

export function ConnectionRail({
  from,
  to,
  today,
  items,
  focus,
  focusIsMe,
  names,
  onPick,
}: {
  from: string
  to: string
  today: string
  items: Connection[]
  focus: string
  focusIsMe: boolean
  names: Map<string, string>
  onPick: (handle: string) => void
}) {
  const t = useT()
  const marks = React.useMemo(() => connectionMarks(items, focus, focusIsMe), [items, focus, focusIsMe])
  const label = (d: string) => {
    const n = dayDiff(today, d)
    if (n === 0) return t('people.day_today')
    if (n === 1) return t('people.day_tomorrow')
    if (n === 2) return t('people.day_after')
    if (n === -1) return t('people.day_yesterday')
    return shortDate(d)
  }
  const days = daysBetween(from, to)
  return (
    <div className="overflow-x-auto pb-1">
      <ol aria-label={t('people.connections')} className="flex min-w-full items-stretch">
        {days.map((d, i) => {
          const day = marks.get(d)
          const isToday = d === today
          const wide = !!day || isToday || i === 0 || i === days.length - 1
          return (
            <li key={d} className={cn('flex flex-col items-center', wide ? 'px-1.5' : 'w-3', d < today && 'opacity-60')}>
              <div className="flex h-24 flex-col-reverse items-center gap-0.5">
                {day ? <Faces day={day} focus={focus} names={names} onPick={onPick} /> : null}
              </div>
              <div className="relative flex h-3 w-full items-center justify-center">
                <span className={cn('h-px w-full', isToday ? 'bg-accent' : 'bg-line')} />
                {day || isToday ? (
                  <span className={cn('absolute size-2 rounded-full', isToday ? 'bg-accent' : 'bg-ink2')} />
                ) : null}
              </div>
              <div className={cn('h-5 pt-0.5 text-meta whitespace-nowrap', isToday ? 'font-semibold text-ink' : 'text-ink2')}>
                {wide ? label(d) : null}
              </div>
            </li>
          )
        })}
        <li aria-hidden className="flex flex-1 flex-col">
          <div className="h-24" />
          <div className="flex h-3 items-center">
            <span className="h-px flex-1 bg-line" />
            <span className="h-3 w-px bg-ink2" />
          </div>
        </li>
      </ol>
    </div>
  )
}

/** 축 위에는 이름 첫 낱말만 (Sam Carter → Sam, 김민지 → 김민지) */
const shortName = (name: string) => name.trim().split(/\s+/)[0] || name

type FacesProps = {
  day: Map<string, Connection[]>
  focus: string
  names: Map<string, string>
  onPick: (h: string) => void
}

function Faces({ day, focus, names, onPick }: FacesProps) {
  const t = useT()
  const all = [...day.entries()].sort((a, b) => b[1].length - a[1].length)
  const shown = all.slice(0, FACES_PER_DAY)
  const rest = all.length - shown.length
  return (
    <>
      {shown.map(([h, list]) => {
        const name = names.get(h) ?? h
        return (
          <Tooltip
            key={h}
            side="top"
            content={
              <div className="flex max-w-field flex-col gap-0.5">
                <span className="font-semibold text-ink">{name}</span>
                {list.slice(0, TITLES_IN_TIP).map((c, i) => (
                  <span key={i} className="truncate text-ink2">
                    {t(`people.kind_${c.kind}`)} · {c.title}
                  </span>
                ))}
                {list.length > TITLES_IN_TIP ? <span className="text-ink2">{t('people.more', { n: list.length - TITLES_IN_TIP })}</span> : null}
              </div>
            }
          >
            <button
              type="button"
              aria-label={name}
              onClick={() => onPick(h)}
              className={cn(
                'tap-target h-5 max-w-pane-xs cursor-default truncate rounded-full px-2 text-min font-medium outline-none hover:bg-selected focus-visible:ring-2 focus-visible:ring-ring',
                h === focus ? 'border border-line bg-panel text-ink2' : 'bg-muted text-ink',
              )}
            >
              {h === focus ? t(`people.kind_${list[0]!.kind}`) : shortName(name)}
            </button>
          </Tooltip>
        )
      })}
      {rest > 0 ? <span className="text-min text-ink2">{t('people.more', { n: rest })}</span> : null}
    </>
  )
}
