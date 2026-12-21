// 확대 단계를 화면에 건다: Tauri webview zoom 또는 (브라우저) CSS zoom, 저장, 다른 창 따라가기, 알림.
import { toast } from '@tting-task-manager/ui'
import * as React from 'react'
import { t } from '../i18n'
import { clampZoom, loadZoom, nextZoom, saveZoom, ZOOM_KEY, zoomAction, zoomPct } from './zoom'

type Press = Pick<KeyboardEvent, 'key' | 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>
type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>

let level = 1
const subs = new Set<() => void>()
const store = (): Store | null => (typeof localStorage === 'undefined' ? null : localStorage)

function apply(z: number) {
  level = z
  const root = document.documentElement
  root.dataset.zoom = String(zoomPct(z))
  if ('__TAURI_INTERNALS__' in globalThis) {
    void import('@tauri-apps/api/webview')
      .then(({ getCurrentWebview }) => getCurrentWebview().setZoom(z))
      .catch((e: unknown) => console.debug('[zoom]', e))
  } else root.style.setProperty('zoom', z === 1 ? '' : String(z))
  subs.forEach((f) => f())
}

/** 단계를 바꾸고 저장한다. 바뀐 단계를 돌려준다 */
export function setZoom(z: number): number {
  const next = clampZoom(z)
  const s = store()
  if (s) saveZoom(s, next)
  apply(next)
  return next
}

export const getZoom = (): number => level

/** 첫 그림 전에 앱 창과 빠른 대화 창에서 부른다 (main.tsx). 다른 창에서 바꾸면 따라간다 */
export function initZoom(): void {
  const s = store()
  apply(s ? loadZoom(s) : 1)
  window.addEventListener('storage', (e) => {
    if (e.key === ZOOM_KEY && s) apply(loadZoom(s))
  })
}

let shown: string | number | null = null

/** 바뀐 단계를 짧게 알린다. 키를 여러 번 누르면 앞 알림을 바꿔 하나만 남긴다 */
export function showZoomToast(z: number): void {
  if (shown !== null) toast.dismiss(shown)
  shown = toast(t('shell.zoom_level', { pct: zoomPct(z) }), { duration: 1500 })
}

/** 셸 전역 키 처리에서 부른다 (입력칸에 초점이 있어도). 처리했으면 바뀐 단계, 아니면 null */
export function handleZoomKey(e: Press & { preventDefault(): void }): number | null {
  const a = zoomAction(e)
  if (!a) return null
  e.preventDefault()
  const z = setZoom(nextZoom(level, a))
  showZoomToast(z)
  return z
}

const subscribe = (f: () => void) => {
  subs.add(f)
  return () => {
    subs.delete(f)
  }
}

export function useZoom(): number {
  return React.useSyncExternalStore(subscribe, getZoom)
}
