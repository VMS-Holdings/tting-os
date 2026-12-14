// Note 페이지 트리 계산 (화면 밖에서 시험한다).
import type { NoteNode } from '../../api-types'

export const INBOX = '@inbox'
export const SUMMARY = '@summary'
export const TRASH = '@trash'

export const isPinned = (key: string | undefined): boolean => key === INBOX || key === SUMMARY || key === TRASH

export const parentPath = (path: string): string => (path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '')

/** 맨 위부터 그 페이지까지의 조상 경로 (자기 자신은 빼고) */
export function ancestors(path: string): string[] {
  const parts = path.split('/')
  return parts.slice(0, -1).map((_, i) => parts.slice(0, i + 1).join('/'))
}

export function findNode(nodes: NoteNode[], path: string): NoteNode | undefined {
  for (const n of nodes) {
    if (n.path === path) return n
    if (path.startsWith(`${n.path}/`)) return findNode(n.children, path)
  }
  return undefined
}

/** 옮길 수 있는 부모 후보: 자기 자신과 그 아래는 뺀다. 깊이는 들여쓰기용 */
export function moveTargets(nodes: NoteNode[], moving: string, depth = 0): { path: string; title: string; depth: number }[] {
  const out: { path: string; title: string; depth: number }[] = []
  for (const n of nodes) {
    if (n.path === moving) continue
    out.push({ path: n.path, title: n.title, depth })
    out.push(...moveTargets(n.children, moving, depth + 1))
  }
  return out
}

/** 경로가 바뀐 페이지(옮김)를 따라 열린 경로를 고친다 */
export function rebase(path: string, from: string, to: string): string {
  if (path === from) return to
  return path.startsWith(`${from}/`) ? `${to}${path.slice(from.length)}` : path
}

/** 끌어 놓을 자리: 행 위쪽 1/4 은 그 앞, 아래쪽 1/4 은 그 뒤(다음 형제 앞), 가운데는 그 안 */
export type DropAt = { parent: string; before?: string }
export function dropAt(nodes: NoteNode[], target: string, ratio: number): DropAt {
  const parent = parentPath(target)
  if (ratio > 0.25 && ratio < 0.75) return { parent: target }
  if (ratio <= 0.25) return { parent, before: target }
  const siblings = parent ? (findNode(nodes, parent)?.children ?? []) : nodes
  const i = siblings.findIndex((n) => n.path === target)
  const next = siblings[i + 1]
  return next ? { parent, before: next.path } : { parent }
}

/** 끄는 페이지를 자기 안(또는 자기 아래)에 놓을 수 없다 */
export const canDrop = (moving: string, at: DropAt): boolean => at.parent !== moving && !at.parent.startsWith(`${moving}/`) && at.before !== moving

/** 본문 끝에 그림 줄을 넣는다 (커서가 있으면 그 자리) */
export function insertAt(text: string, at: number | null, snippet: string): { text: string; cursor: number } {
  const pos = at === null ? text.length : Math.min(Math.max(at, 0), text.length)
  const before = text.slice(0, pos)
  const lead = before && !before.endsWith('\n') ? '\n' : ''
  const piece = `${lead}${snippet}\n`
  return { text: before + piece + text.slice(pos), cursor: pos + piece.length }
}
