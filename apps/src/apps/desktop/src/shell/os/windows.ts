// 바탕화면 셸의 창 목록 계산. 창은 화면마다 하나이고 id 가 곧 화면 id 다. 묶음에 든 화면만 한 창에 함께 들어간다.
import type { ScreenId } from '../nav'

/** 한 창에 함께 들어가는 화면들. 창 id 는 묶음의 첫 화면이다: 대화 창(할 일 대화 · 일반 대화), 할 일 창(할 일 · 할 일 폴더) */
export const GROUPS = { rooms: ['rooms', 'chats'], tasks: ['tasks', 'explorer'] } as const satisfies Partial<Record<ScreenId, readonly ScreenId[]>>
export type GroupWin = keyof typeof GROUPS
export type ChatScreen = (typeof GROUPS.rooms)[number]
export const CHAT_WIN: GroupWin = 'rooms'
export const TASK_WIN: GroupWin = 'tasks'

export const isGroupWin = (win: ScreenId): win is GroupWin => win in GROUPS
/** 이 화면이 뜨는 창 */
export function winOf(s: ScreenId): ScreenId {
  for (const win of Object.keys(GROUPS) as GroupWin[]) if ((GROUPS[win] as readonly ScreenId[]).includes(s)) return win
  return s
}

export interface Win {
  id: ScreenId
  x: number
  y: number
  w: number
  h: number
  z: number
  min: boolean
  max: boolean
}

export interface Area {
  w: number
  h: number
}

export const MIN_W = 480
export const MIN_H = 320
const DEFAULT_W = 1040
const DEFAULT_H = 680
const EDGE = 24
/** 바탕화면 왼쪽의 폴더 아이콘 열을 가리지 않게 첫 창을 띄우는 자리 */
const ICON_COLUMN = 128
const CASCADE_X = 36
const CASCADE_Y = 30
const CASCADE_STEPS = 6

const topZ = (wins: Win[]): number => wins.reduce((m, w) => Math.max(m, w.z), 0)

/** 보이는 창 가운데 맨 위 */
export const topWin = (wins: Win[]): Win | null => wins.filter((w) => !w.min).reduce<Win | null>((top, w) => (!top || w.z > top.z ? w : top), null)

export function fronted(wins: Win[], id: ScreenId): Win[] {
  const z = topZ(wins) + 1
  return wins.map((w) => (w.id === id ? { ...w, z, min: false } : w))
}

/** 없으면 조금씩 어긋난 자리에 새로 열고, 있으면 앞으로 가져온다 */
export function opened(wins: Win[], id: ScreenId, area: Area): Win[] {
  if (wins.some((w) => w.id === id)) return fronted(wins, id)
  const step = wins.length % CASCADE_STEPS
  const w = Math.max(MIN_W, Math.min(DEFAULT_W, area.w - ICON_COLUMN - EDGE))
  const h = Math.max(MIN_H, Math.min(DEFAULT_H, area.h - EDGE * 2))
  const x = Math.max(0, Math.min(ICON_COLUMN + step * CASCADE_X, area.w - w))
  const y = Math.max(0, Math.min(EDGE + step * CASCADE_Y, area.h - h))
  return [...wins, { id, x, y, w, h, z: topZ(wins) + 1, min: false, max: false }]
}

export const closed = (wins: Win[], id: ScreenId): Win[] => wins.filter((w) => w.id !== id)

export const patched = (wins: Win[], id: ScreenId, patch: Partial<Omit<Win, 'id'>>): Win[] => wins.map((w) => (w.id === id ? { ...w, ...patch } : w))

/** 제목 줄이 늘 잡히도록 창을 영역 안에 둔다 */
export function kept(w: Pick<Win, 'x' | 'y' | 'w' | 'h'>, area: Area): { x: number; y: number } {
  const grip = 96
  return { x: Math.max(grip - w.w, Math.min(w.x, area.w - grip)), y: Math.max(0, Math.min(w.y, area.h - EDGE)) }
}
