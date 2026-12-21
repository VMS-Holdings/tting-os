// 할 일 설명을 그 자리에서 고치는 동안의 글. 칸이 다시 그려지거나 방을 옮겨도 저장될 때까지 남고, 다시 읽은 할 일이 덮지 않는다.
import { toast } from '@tting-task-manager/ui'
import * as React from 'react'
import { call, errorText } from '../../api'
import type { Item } from '../../api-types'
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
  /** 저장하는 동안 칸을 벗어났다: 그사이 더 쓴 글까지 저장하고 닫는다 */
  const closing = new Set<string>()
  const subs = new Set<() => void>()
  const put = (ref: string, d: DescDraft | null) => {
    const next = new Map(drafts)
    if (d) next.set(ref, d)
    else next.delete(ref)
    drafts = next
    subs.forEach((f) => f())
  }

  /** 바뀐 것이 있으면 저장하고 닫는다. `stay` 면 닫지 않는다. 저장했으면 저장된 할 일을 돌려준다 */
  async function save(ref: string, stay = false): Promise<T | undefined> {
    const d = drafts.get(ref)
    if (!d) return undefined
    if (d.saving) {
      if (!stay) closing.add(ref)
      return undefined
    }
    if (d.text === d.from) {
      if (!stay) put(ref, null)
      return undefined
    }
    if (stay) closing.delete(ref)
    else closing.add(ref)
    put(ref, { text: d.text, from: d.from, saving: true })
    let made: T
    try {
      made = await write(ref, d.text)
    } catch (e) {
      const error = failed(e)
      const now = drafts.get(ref)
      closing.delete(ref)
      if (now) put(ref, { text: now.text, from: now.from, error })
      return undefined
    }
    const now = drafts.get(ref)
    const close = closing.delete(ref)
    if (!now) return made
    const same = now.text === d.text
    put(ref, same && close ? null : { text: now.text, from: d.text })
    return !same && close ? ((await save(ref)) ?? made) : made
  }

  return {
    save,
    get: (ref: string) => drafts.get(ref),
    subscribe: (f: () => void) => {
      subs.add(f)
      return () => void subs.delete(f)
    },
    begin: (ref: string, body: string) => {
      closing.delete(ref)
      if (!drafts.has(ref)) put(ref, { text: body, from: body })
    },
    change: (ref: string, text: string) => {
      const d = drafts.get(ref)
      if (d && d.text !== text) put(ref, { ...d, text })
    },
    /** 다시 쓰러 왔다: 저장이 끝나도 닫지 않는다 */
    hold: (ref: string) => void closing.delete(ref),
    cancel: (ref: string) => {
      closing.delete(ref)
      if (drafts.has(ref)) put(ref, null)
    },
  }
}

export const taskDesc = descDrafts<Item>(
  (ref, body) => call('app.update', { ref, body }),
  (e) => {
    const message = errorText(e)
    // 칸을 떠난 뒤에 실패할 수도 있다
    toast(t('common.error', { message }), { level: 'error' })
    return message
  },
)

export const useDescDraft = (ref: string): DescDraft | undefined => React.useSyncExternalStore(taskDesc.subscribe, () => taskDesc.get(ref))
