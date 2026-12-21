// 지금 끌고 있는 것 (패인 제목 줄 · 대화 목록 줄). dragover 에서는 무엇을 끄는지 읽을 수 없어 여기에 둔다.
import * as React from 'react'

/** 우리만 아는 종류: 글로 실으면 입력칸에 놓았을 때 그대로 써진다 */
const MIME = 'application/x-tting-task-manager-pane'

let dragging: string | null = null
const subs = new Set<() => void>()
const set = (v: string | null) => {
  if (dragging === v) return
  dragging = v
  subs.forEach((f) => f())
}

export const usePaneDragging = (): string | null =>
  React.useSyncExternalStore(
    (f) => {
      subs.add(f)
      return () => {
        subs.delete(f)
      }
    },
    () => dragging,
  )

/** 끌 수 있는 것에 붙이는 속성 */
export const paneDragProps = (open: string) => ({
  draggable: true,
  onDragStart: (e: React.DragEvent) => {
    e.stopPropagation()
    e.dataTransfer.effectAllowed = 'move'
    e.dataTransfer.setData(MIME, open)
    // 놓을 자리를 바로 그리면 WebKit 이 끌기를 거둔다
    window.setTimeout(() => set(open))
  },
  onDragEnd: () => set(null),
})

export const endPaneDrag = (): void => set(null)
