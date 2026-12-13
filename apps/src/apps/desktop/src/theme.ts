// 테마: system · light · dark. <html data-theme> 로 바꾼다. 정본은 config.yml `theme`.
import type { ThemePref } from './api'
import { shell } from './api'

const media = window.matchMedia('(prefers-color-scheme: dark)')
let pref: ThemePref = 'system'

function apply() {
  const dark = pref === 'dark' || (pref === 'system' && media.matches)
  document.documentElement.dataset.theme = dark ? 'dark' : 'light'
}

export function setTheme(p: ThemePref) {
  pref = p
  apply()
  void shell('set_theme', { theme: p })
}

export function initTheme() {
  const q = new URLSearchParams(location.search).get('theme')
  if (q === 'light' || q === 'dark') pref = q
  apply()
  media.addEventListener('change', () => pref === 'system' && apply())
}
