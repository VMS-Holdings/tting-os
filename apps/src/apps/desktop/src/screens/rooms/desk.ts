// 일반 대화의 패인 배치. 주제마다 하나이고 서버에 저장한다. 주제가 없는 대화의 배치는 그 대화들을 보는 동안만 있다.
import { closePane, hasPane, isLeaf, paneLeaf, paneLeaves, type PaneNode, parsePanes, prunePanes, replacePane } from '@tting-task-manager/ui'
import * as React from 'react'
import type { Session, Topic } from '../../api-types'
import { paneStore } from './pane-store'

export const chatPane = (session: string) => `chat:${session}`
export const filesPane = (session: string) => `files:${session}`
export const isChatPane = (open: string) => open.startsWith('chat:')
export const sessionOf = (open: string) => open.slice(open.indexOf(':') + 1)

/** 주제가 없는 대화들의 자리 */
const NONE = ''

const { use: useTrees, put, save } = paneStore('chat.set_layout', (id, layout) => ({ id, layout }))

/** 고른 대화가 든 배치: 배치에 없으면 마지막에 고른 칸에서 연다 */
export function resolve(base: PaneNode | null, session: string, last: string | undefined, keep: (open: string) => boolean): PaneNode {
  const open = chatPane(session)
  const kept = base && prunePanes(base, (o) => o === open || keep(o))
  if (!kept) return paneLeaf(open)
  if (hasPane(kept, open)) return kept
  const chats = paneLeaves(kept).filter(isChatPane)
  const at = last && chats.includes(last) ? last : chats[0]
  return at ? replacePane(kept, at, open) : paneLeaf(open)
}

export interface Desk {
  topic: Topic | null
  tree: PaneNode
  setTree: (next: PaneNode) => void
  close: (open: string) => string | null
}

/** 지금 고른 대화의 배치. 목록을 다 읽기 전에는 그 대화 하나만 보인다 */
export function useDesk(session: string, rooms: Session[] | undefined, topics: Topic[] | undefined): Desk {
  const all = useTrees()
  const room = rooms?.find((r) => r.id === session)
  const topic = topics?.find((t) => t.id === room?.topic_id) ?? null
  const ready = !!rooms && !!topics
  const key = topic?.id ?? NONE
  const last = React.useRef(new Map<string, string>())
  const base = React.useMemo(() => all.get(key) ?? (topic ? parsePanes(topic.layout) : null), [all, key, topic])
  const here = React.useMemo(() => new Set((rooms ?? []).filter((r) => (r.topic_id ?? null) === (topic?.id ?? null)).map((r) => r.id)), [rooms, topic])
  const tree = React.useMemo(
    () => (ready ? resolve(base, session, last.current.get(key), (o) => here.has(sessionOf(o))) : paneLeaf(chatPane(session))),
    [ready, base, session, key, here],
  )
  React.useEffect(() => {
    if (!ready) return
    last.current.set(key, chatPane(session))
    if (JSON.stringify(tree) === JSON.stringify(base)) return
    put(key, tree)
    if (key) save(key)
  }, [ready, key, session, tree, base])
  // 주제가 없는 대화의 배치는 다른 곳으로 가면 잊는다
  React.useEffect(() => {
    if (key === NONE) return () => put(NONE, null)
  }, [key])
  const setTree = (next: PaneNode) => {
    put(key, next)
    if (key) save(key)
  }
  return {
    topic,
    tree,
    setTree,
    close: (open) => {
      const next = closePane(tree, open)
      if (!next) return null
      const left = paneLeaves(next)
      // 파일 칸만 남으면 볼 대화가 없다
      if (!left.some(isChatPane)) return null
      setTree(next)
      return isLeaf(next) ? next.open : (left.find(isChatPane) ?? null)
    },
  }
}
