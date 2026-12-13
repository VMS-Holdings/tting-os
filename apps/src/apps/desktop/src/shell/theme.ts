// 테마: system · light · dark. <html data-theme> 로 바꾼다. 정본은 config.yml `theme` (settings.get 이 알려 준다).
import * as React from 'react'
import { onShellEvent, shell, type ThemePref } from '../api'

export type { ThemePref }

const media = typeof window !== 'undefined' ? window.matchMedia('(prefers-color-scheme: dark)') : null
let pref: ThemePref = 'system'
let pinned = false
const subs = new Set<() => void>()

export const resolved = (): 'light' | 'dark' => (pref === 'system' ? (media?.matches ? 'dark' : 'light') : pref)

function apply() {
  document.documentElement.dataset.theme = resolved()
  subs.forEach((f) => f())
}

export function getThemePref(): ThemePref {
  return pref
}

/** 설정이 바뀌면 부른다. 주소 ?theme= 로 고정했으면(촬영) 따르지 않는다 */
export function setTheme(p: ThemePref): void {
  if (pinned || p === pref) return
  pref = p
  apply()
  void shell('set_theme', { theme: p })
}

export function initTheme(): void {
  const q = new URLSearchParams(location.search).get('theme')
  if (q === 'light' || q === 'dark') {
    pref = q
    pinned = true
  }
  apply()
  media?.addEventListener('change', () => pref === 'system' && apply())
  void onShellEvent<ThemePref>('tting-os://theme', (p) => setTheme(p))
}

export function useTheme(): { pref: ThemePref; theme: 'light' | 'dark' } {
  const [, force] = React.useReducer((x: number) => x + 1, 0)
  React.useEffect(() => {
    subs.add(force)
    return () => {
      subs.delete(force)
    }
  }, [])
  return { pref, theme: resolved() }
}
