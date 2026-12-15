// 내장 window 보기 칸의 진입점 (plugin-ui/window/index.html). 셸의 init · context · event 만 듣는다.
import * as React from 'react'
import { createRoot } from 'react-dom/client'
import { setFrameLang } from '../../i18n'
import * as bridge from './bridge'
import { WindowView } from './WindowView'
import '../../styles.css'

const root = createRoot(document.getElementById('root')!)
let state: { init: bridge.FrameInit; context: bridge.FrameContext | null; tick: number } | null = null

function render() {
  if (!state) return
  root.render(
    <React.StrictMode>
      <WindowView view={state.init.view} context={state.context} tick={state.tick} />
    </React.StrictMode>,
  )
}

const setTheme = (theme: 'light' | 'dark') => (document.documentElement.dataset.theme = theme)

bridge.connect({
  init: (m) => {
    setFrameLang(m.lang)
    setTheme(m.theme)
    state = { init: m, context: m.context, tick: state?.tick ?? 0 }
    render()
  },
  context: (c) => {
    if (state) (state = { ...state, context: c }), render()
  },
  theme: setTheme,
  event: () => {
    if (state) (state = { ...state, tick: state.tick + 1 }), render()
  },
  tick: () => {
    if (state) (state = { ...state, tick: state.tick + 1 }), render()
  },
})
