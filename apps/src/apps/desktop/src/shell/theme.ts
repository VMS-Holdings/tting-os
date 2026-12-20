// 테마: system · light · dark. <html data-theme> 로 바꾼다. 정본은 config.yml `theme` (settings.get 이 알려 준다).
import * as React from 'react'
import { onShellEvent, shell } from '../api'
import type { ThemePref } from '../api-types'

const media = window.matchMedia('(prefers-color-scheme: dark)')
let pref: ThemePref = 'system'
let pinned = false
const subs = new Set<() => void>()

const resolved = (): 'light' | 'dark' => (pref === 'system' ? (media.matches ? 'dark' : 'light') : pref)

function apply() {
  document.documentElement.dataset.theme = resolved()
  subs.forEach((f) => f())
}

/** 설정이 바뀌면 부른다. 주소 ?theme= 로 고정했으면(촬영) 따르지 않는다 */
export function setTheme(p: ThemePref): void {
  if (pinned || p === pref) return
  pref = p
  apply()
  void shell('set_theme', { theme: p })
}

/** 보기 칸: 셸이 보낸 테마를 그대로 쓴다 */
export function pinTheme(t: 'light' | 'dark'): void {
  pref = t
  pinned = true
  apply()
}

export function initTheme(): void {
  const q = new URLSearchParams(location.search).get('theme')
  if (q === 'light' || q === 'dark') {
    pref = q
    pinned = true
  }
  apply()
  media.addEventListener('change', () => pref === 'system' && apply())
  void onShellEvent<ThemePref>('tting-task-manager://theme', (p) => setTheme(p))
}

const subscribe = (f: () => void) => {
  subs.add(f)
  return () => {
    subs.delete(f)
  }
}

export function useTheme(): { theme: 'light' | 'dark' } {
  return { theme: React.useSyncExternalStore(subscribe, resolved) }
}
