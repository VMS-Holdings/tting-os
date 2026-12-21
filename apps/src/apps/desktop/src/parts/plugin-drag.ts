// 플러그인 칸과 셸 사이의 끌기 상태: 칸 밖으로 나온 할 일 끌기 · Finder 에서 들어오는 파일 끌기.
import * as React from 'react'

/** 칸에서 시작된 할 일 끌기. 셸의 놓을 곳(상태 탭)이 이 플러그인 권한으로 옮긴다 */
export interface PluginDrag {
  plugin: string
  label: string
  ref: string | null
}

/** 칸이 자리를 알려 주는 끌기를 셸의 놓을 곳이 알아보는 이름 */
export const PLUGIN_TASK = 'plugin-task:'

const FILE_DRAG_IDLE_MS = 400

let drag: PluginDrag | null = null
let files = false
const subs = new Set<() => void>()
const emit = () => subs.forEach((f) => f())
const subscribe = (f: () => void) => {
  subs.add(f)
  return () => {
    subs.delete(f)
  }
}

export function setPluginDrag(d: PluginDrag | null): void {
  drag = d
  emit()
}

export const usePluginDrag = () => React.useSyncExternalStore(subscribe, () => drag)

let idle: ReturnType<typeof setTimeout> | undefined
const setFiles = (on: boolean) => {
  if (files !== on) (files = on), emit()
}

/** 받는 곳이 없는 자리에 파일을 놓으면 웹뷰가 앱 대신 그 파일을 연다: 놓지 못하게 한다 */
function refuse(e: DragEvent): void {
  if (e.defaultPrevented || !e.dataTransfer?.types.includes('Files')) return
  e.preventDefault()
  e.dataTransfer.dropEffect = 'none'
}

/** 셸 문서 위로 Finder 파일이 지나가는 동안 true. 끌기가 창을 나가면 dragover 가 멎어 꺼진다 */
export function watchFileDrag(): () => void {
  const over = (e: DragEvent) => {
    if (!e.dataTransfer?.types.includes('Files')) return
    refuse(e)
    setFiles(true)
    clearTimeout(idle)
    idle = setTimeout(() => setFiles(false), FILE_DRAG_IDLE_MS)
  }
  const done = (e: DragEvent) => {
    refuse(e)
    clearTimeout(idle)
    setFiles(false)
  }
  window.addEventListener('dragenter', over)
  window.addEventListener('dragover', over)
  window.addEventListener('drop', done)
  return () => {
    window.removeEventListener('dragenter', over)
    window.removeEventListener('dragover', over)
    window.removeEventListener('drop', done)
  }
}

export const useFileDrag = () => React.useSyncExternalStore(subscribe, () => files)
