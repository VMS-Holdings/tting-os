// People 타임라인: 사람마다 한 줄(나 · 그룹별), 날짜는 모든 줄이 같은 가로축. 아무도 닿지 않은 날은 좁게 줄인다.
import { Badge, cn, Tooltip } from '@tting-task-manager/ui'
import * as React from 'react'
import type { Connection } from '../api-types'
import { shortDate, useT } from '../i18n'
import { connectionMarks, dayDiff, daysBetween } from './connections-data'

/** 칸 안에 보이는 상대 이름 수 (나머지는 +n) */
const NAMES_IN_CELL = 1
const TITLES_IN_TIP = 6

export interface Lane {
  handle: string
  name: string
  me?: boolean
  /** 오늘까지 가장 최근 연결 날짜 */
  last?: string
}

export interface LaneGroup {
  title: string | null
  lanes: Lane[]
}

/** 축 위에는 이름 첫 낱말만 (Sam Carter → Sam, 김민지 → 김민지) */
const shortName = (name: string) => name.trim().split(/\s+/)[0] || name

export function PeopleTimeline({
  from,
  to,
  today,
  items,
  groups,
  names,
  selected,
  onPick,
}: {
  from: string
  to: string
  today: string
  items: Connection[]
  groups: LaneGroup[]
  names: Map<string, string>
  selected: string | null
  onPick: (handle: string) => void
}) {
  const t = useT()
  const days = daysBetween(from, to)
  const busy = React.useMemo(() => new Set(items.map((c) => c.date)), [items])
  const wide = (d: string, i: number) => busy.has(d) || d === today || i === 0 || i === days.length - 1
  const label = (d: string) => {
    const n = dayDiff(today, d)
    if (n === 0) return t('people.day_today')
    if (n === 1) return t('people.day_tomorrow')
    if (n === 2) return t('people.day_after')
    if (n === -1) return t('people.day_yesterday')
    return shortDate(d)
  }
  const cell = (d: string, i: number) =>
    cn('relative flex shrink-0 items-center justify-center', wide(d, i) ? 'w-16' : 'w-3', d === today && 'bg-accent-soft')

  return (
    <div className="overflow-x-auto">
      <div role="table" aria-label={t('people.connections')} className="inline-flex min-w-full flex-col pb-2">
        <div role="row" className="flex h-8 items-end">
          <div className="sticky left-0 z-10 h-full w-40 shrink-0 bg-panel" />
          {days.map((d, i) => (
            <div key={d} role="columnheader" className={cn(cell(d, i), 'h-full items-end pb-1 text-meta whitespace-nowrap', d === today ? 'font-semibold text-ink' : 'text-ink2')}>
              {wide(d, i) ? label(d) : null}
            </div>
          ))}
          <div className="flex-1" />
        </div>
        {groups.map((g) => (
          <React.Fragment key={g.title ?? ''}>
            {g.title !== null ? (
              <div role="row" className="flex h-8 items-stretch border-t border-line">
                <div className="sticky left-0 z-10 flex w-40 shrink-0 items-end truncate bg-panel px-3 pb-1 text-meta font-semibold text-ink2">{g.title}</div>
                {days.map((d, i) => (
                  <div key={d} aria-hidden className={cell(d, i)} />
                ))}
                <div className="flex-1" />
              </div>
            ) : null}
            {g.lanes.map((l) => (
              <LaneRow
                key={l.handle}
                lane={l}
                marks={connectionMarks(items, l.handle, false)}
                days={days}
                today={today}
                cell={cell}
                names={names}
                selected={selected === l.handle}
                onPick={onPick}
              />
            ))}
          </React.Fragment>
        ))}
      </div>
    </div>
  )
}

type LaneRowProps = {
  lane: Lane
  marks: Map<string, Map<string, Connection[]>>
  days: string[]
  today: string
  cell: (d: string, i: number) => string
  names: Map<string, string>
  selected: boolean
  onPick: (handle: string) => void
}

function LaneRow({ lane, marks, days, today, cell, names, selected, onPick }: LaneRowProps) {
  const t = useT()
  return (
    <div role="row" className="group flex h-10 items-stretch border-t border-line">
      <button
        type="button"
        role="rowheader"
        aria-current={selected ? 'true' : undefined}
        onClick={() => onPick(lane.handle)}
        className={cn(
          'sticky left-0 z-10 flex w-40 shrink-0 cursor-default flex-col justify-center bg-panel px-3 text-left outline-none focus-visible:ring-2 focus-visible:ring-ring',
          selected ? 'bg-selected' : 'hover:bg-hover',
        )}
      >
        <span className="flex min-w-0 items-center gap-1.5">
          <span className="truncate text-sub font-medium text-ink">{lane.name}</span>
          {lane.me ? <Badge tone="outline">{t('people.me')}</Badge> : null}
        </span>
        {lane.last ? <span className="truncate text-min text-ink2">{t('people.last_contact', { date: shortDate(lane.last) })}</span> : null}
      </button>
      {days.map((d, i) => {
        const day = marks.get(d)
        return (
          <div key={d} role="cell" className={cn(cell(d, i), d < today && 'opacity-60')}>
            <span aria-hidden className="absolute inset-x-0 top-1/2 h-px bg-line" />
            {day ? <Mark day={day} focus={lane.handle} names={names} onPick={onPick} /> : null}
          </div>
        )
      })}
      <div className="flex flex-1 items-center">
        <span aria-hidden className="h-px flex-1 bg-line" />
        <span aria-hidden className="h-3 w-px bg-ink2" />
      </div>
    </div>
  )
}

type MarkProps = {
  day: Map<string, Connection[]>
  focus: string
  names: Map<string, string>
  onPick: (handle: string) => void
}

/** 그날 이 줄의 사람과 닿은 상대(혼자면 종류). 누르면 그 상대 줄로 */
function Mark({ day, focus, names, onPick }: MarkProps) {
  const t = useT()
  const all = [...day.entries()].sort((a, b) => b[1].length - a[1].length)
  const shown = all.slice(0, NAMES_IN_CELL)
  const rest = all.length - shown.length
  const entries = all.flatMap(([, list]) => list).filter((c, i, arr) => arr.indexOf(c) === i)
  const text = (h: string, list: Connection[]) => (h === focus ? t(`people.kind_${list[0]!.kind}`) : shortName(names.get(h) ?? h))
  const [first, firstList] = shown[0]!
  return (
    <Tooltip
      side="top"
      content={
        <div className="flex max-w-field flex-col gap-0.5">
          {entries.slice(0, TITLES_IN_TIP).map((c, i) => (
            <span key={i} className="truncate text-ink2">
              <span className="text-ink">{t(`people.kind_${c.kind}`)}</span> · {c.title}
              {c.handles.length > 1 ? ` — ${c.handles.map((h) => shortName(names.get(h) ?? h)).join(', ')}` : ''}
            </span>
          ))}
          {entries.length > TITLES_IN_TIP ? <span className="text-ink2">{t('people.more', { n: entries.length - TITLES_IN_TIP })}</span> : null}
        </div>
      }
    >
      <button
        type="button"
        aria-label={text(first, firstList)}
        onClick={() => onPick(first === focus ? focus : first)}
        className={cn(
          'tap-target relative z-[1] flex h-5 max-w-full cursor-default items-center gap-0.5 truncate rounded-full px-1.5 text-min font-medium outline-none hover:bg-selected focus-visible:ring-2 focus-visible:ring-ring',
          first === focus ? 'border border-dashed border-line bg-panel text-ink2' : 'border border-line bg-muted text-ink',
        )}
      >
        <span className="truncate">{text(first, firstList)}</span>
        {rest > 0 ? <span className="shrink-0 text-ink2">{t('people.more', { n: rest })}</span> : null}
      </button>
    </Tooltip>
  )
}
