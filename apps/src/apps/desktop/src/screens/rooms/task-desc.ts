// 할 일의 설명 · 제목과 Run 의 목표를 그 자리에서 고치는 동안의 글. 저장하거나 취소할 때까지 남는다: 칸을 벗어나거나 방을 옮겨도 저장하지 않고 들고 있고, 다시 읽은 할 일이 덮지 않는다.
import { toast } from '@tting-task-manager/ui'
import * as React from 'react'
import { call, errorText } from '../../api'
import type { Item, Run } from '../../api-types'
import { t } from '../../i18n'

export interface DescDraft {
  text: string
  /** 고치기 시작한 글(저장한 뒤에는 저장한 글). `text` 와 같으면 저장할 것이 없다 */
  from: string
  saving?: boolean
  error?: string
}

export function descDrafts<T>(write: (ref: string, body: string) => Promise<T>, failed: (e: unknown) => string) {
  let drafts: ReadonlyMap<string, DescDraft> = new Map()
  const subs = new Set<() => void>()
  const put = (ref: string, d: DescDraft | null) => {
    const next = new Map(drafts)
    if (d) next.set(ref, d)
    else next.delete(ref)
    drafts = next
    subs.forEach((f) => f())
  }

  return {
    /** 바뀐 것이 있으면 저장하고 닫는다. 저장했으면 저장된 할 일을 돌려준다 */
    save: async (ref: string): Promise<T | undefined> => {
      const d = drafts.get(ref)
      if (!d || d.saving) return undefined
      if (d.text === d.from) {
        put(ref, null)
        return undefined
      }
      put(ref, { text: d.text, from: d.from, saving: true })
      try {
        const made = await write(ref, d.text)
        // 저장하는 동안 더 썼으면 열어 둔다
        const { text } = drafts.get(ref)!
        put(ref, text === d.text ? null : { text, from: d.text })
        return made
      } catch (e) {
        const error = failed(e)
        put(ref, { text: drafts.get(ref)!.text, from: d.from, error })
        return undefined
      }
    },
    get: (ref: string) => drafts.get(ref),
    subscribe: (f: () => void) => {
      subs.add(f)
      return () => void subs.delete(f)
    },
    begin: (ref: string, body: string) => {
      if (!drafts.has(ref)) put(ref, { text: body, from: body })
    },
    change: (ref: string, text: string) => {
      const d = drafts.get(ref)
      if (d && d.text !== text) put(ref, { ...d, text })
    },
    /** 칸을 벗어났다: 고친 것이 없을 때만 닫는다 */
    leave: (ref: string) => {
      const d = drafts.get(ref)
      if (d && !d.saving && d.text === d.from) put(ref, null)
    },
    /** 이미 보낸 저장은 거둘 수 없다 */
    cancel: (ref: string) => {
      if (drafts.get(ref) && !drafts.get(ref)!.saving) put(ref, null)
    },
  }
}

export type DraftStore<T> = ReturnType<typeof descDrafts<T>>

const failed = (e: unknown) => {
  const message = errorText(e)
  // 저장을 누르고 방을 옮긴 뒤에 실패할 수도 있다
  toast(t('common.error', { message }), { level: 'error' })
  return message
}

export const taskDesc = descDrafts<Item>((ref, body) => call('app.update', { ref, body }), failed)
export const taskTitle = descDrafts<Item>((ref, title) => call('app.update', { ref, title: title.trim() }), failed)
export const runGoal = descDrafts<Run>((run, note) => call('runs.set_note', { run, note: note.trim() }), failed)

export const useDraft = <T,>(store: DraftStore<T>, id: string): DescDraft | undefined => React.useSyncExternalStore(store.subscribe, () => store.get(id))
