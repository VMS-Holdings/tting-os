// 할 일 합치기 모드: 카드 체크 → 남길 것 고르기 → app.merge
import { ActionBar, Button, Select, toast } from '@tting-task-manager/ui'
import * as React from 'react'
import type { Item } from '../api-types'
import { t } from '../i18n'
import { act } from '../shell/data'

/** 합치기 모드에서 카드 하나에 주는 값 */
export interface MergeCard {
  checked: boolean
  keep: boolean
  onToggle: () => void
}

interface MergeState {
  on: boolean
  picked: string[]
  keep: string | null
  start: () => void
  stop: () => void
  toggle: (ref: string) => void
  setKeep: (ref: string) => void
  cardProps: (item: Item) => MergeCard | undefined
}

export function useMerge(started = false): MergeState {
  const [on, setOn] = React.useState(started)
  const [picked, setPicked] = React.useState<string[]>([])
  const [keep, setKeepRef] = React.useState<string | null>(null)
  const toggle = (ref: string) =>
    setPicked((p) => {
      const next = p.includes(ref) ? p.filter((x) => x !== ref) : [...p, ref]
      setKeepRef((k) => (k && next.includes(k) ? k : (next[0] ?? null)))
      return next
    })
  return {
    on,
    picked,
    keep,
    start: () => setOn(true),
    stop: () => {
      setOn(false)
      setPicked([])
      setKeepRef(null)
    },
    toggle,
    setKeep: setKeepRef,
    cardProps: (item) => (on ? { checked: picked.includes(item.ref), keep: keep === item.ref, onToggle: () => toggle(item.ref) } : undefined),
  }
}

type MergeRun = (keep: string, merge: string[]) => Promise<{ merged: string[] } | undefined>

export const shellMerge: MergeRun = async (keep, merge) => {
  const r = await act('app.merge', { keep, merge })
  if (r) toast(t('tasks.merged', { n: r.merged.length }), { level: 'ok' })
  return r
}

/** 병합 작업 띠. `merge` 를 주면 그것으로 합친다 (플러그인 칸은 셸 메시지로) */
export function MergeBar({ m, items, onDone, merge = shellMerge }: { m: MergeState; items: Item[]; onDone: () => void; merge?: MergeRun }) {
  if (!m.on) return null
  const chosen = items.filter((i) => m.picked.includes(i.ref))
  const run = async () => {
    if (!m.keep || chosen.length < 2) return
    const r = await merge(m.keep, m.picked.filter((x) => x !== m.keep))
    if (r) {
      m.stop()
      onDone()
    }
  }
  return (
    <ActionBar label={chosen.length < 2 ? t('tasks.merge_hint') : t('tasks.merge_keep_hint')} count={t('tasks.merge_picked', { n: chosen.length })}>
      {chosen.length >= 2 ? (
        <Select
          aria-label={t('tasks.merge_keep')}
          size="sm"
          value={m.keep ?? undefined}
          onValueChange={m.setKeep}
          className="w-field-sm"
          options={chosen.map((i) => ({ value: i.ref, label: `${t('tasks.merge_keep')}: ${i.title ?? i.ref}` }))}
        />
      ) : null}
      <Button size="sm" variant="ghost" onClick={m.stop}>
        {t('common.cancel')}
      </Button>
      <Button size="sm" variant="primary" disabled={chosen.length < 2} onClick={() => void run()}>
        {t('tasks.merge_run')}
      </Button>
    </ActionBar>
  )
}
