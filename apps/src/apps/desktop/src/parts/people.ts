// People 명부를 카드 · 담당자 고르기 · 거르기가 같이 쓴다. 한 번 불러 두고 명부가 바뀌면 다시 부른다.
import * as React from 'react'
import { call, onServerEvent } from '../api'
import type { Item } from '../api-types'

export interface Who {
  handle: string
  name: string
  me: boolean
}

let list: Who[] = []
let asked = false
const subs = new Set<() => void>()

function load(): void {
  asked = true
  call('app.people', {}).then(
    (r) => {
      list = r.people.map((p) => ({ handle: p.handle, name: p.name, me: p.me }))
      subs.forEach((f) => f())
    },
    () => {
      asked = false
    },
  )
}

let wired = false

function subscribe(f: () => void): () => void {
  subs.add(f)
  if (!wired) {
    wired = true
    onServerEvent((e) => e.kind === 'changed' && e.data.scope === 'people' && load())
  }
  if (!asked) load()
  return () => {
    subs.delete(f)
  }
}

/** 명부 (불러오기 전에는 빈 목록) */
export function usePeople(): Who[] {
  return React.useSyncExternalStore(subscribe, () => list)
}

const bare = (h: string) => h.replace(/^@/, '')

/** 할 일에 적힌 담당자 handle. 없으면 null */
export const assigneeOf = (i: Item): string | null => (typeof i.meta.assignee === 'string' && i.meta.assignee ? i.meta.assignee : null)

/** 서버의 사람 거르기와 같다: 담당이 비면 나, 태그 `@handle` 도 그 사람 것 */
export function belongsTo(i: Item, handle: string, me: string | null): boolean {
  const a = assigneeOf(i)
  if (a) return bare(a) === bare(handle)
  return (me !== null && bare(me) === bare(handle)) || i.tags.some((t) => bare(t) === bare(handle))
}

export const findPerson = (people: Who[], handle: string | null): Who | undefined =>
  handle ? people.find((p) => bare(p.handle) === bare(handle)) : people.find((p) => p.me)

/** 제목의 `@이름` 이 명부의 한 사람만 가리킬 때 그 사람과 그 낱말. 여럿이 맞거나 아무도 없으면 null */
export function mentioned(title: string, people: Who[]): { who: Who; token: string } | null {
  const norm = (s: string) => s.toLowerCase().replace(/\s+/g, '')
  for (const m of title.matchAll(/(^|\s)@([\p{L}\p{N}_.-]+)/gu)) {
    const raw = m[2]!.replace(/[._-]+$/, '')
    const word = norm(raw)
    const hits = people.filter((p) => norm(bare(p.handle)) === word || norm(p.name) === word || p.name.toLowerCase().split(/\s+/).includes(word))
    if (hits.length === 1) return { who: hits[0]!, token: `@${raw}` }
  }
  return null
}

/** `@이름` 낱말을 뺀 제목 */
export const withoutMention = (title: string, token: string): string => title.replace(token, '').replace(/\s{2,}/g, ' ').trim()
