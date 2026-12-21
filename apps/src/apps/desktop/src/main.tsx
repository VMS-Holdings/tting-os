import * as React from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './shell/App'
import { DeskPanel } from './shell/DeskPanel'
import { go, parseHash } from './shell/nav'
import { QuickPanel } from './shell/QuickPanel'
import { initTheme } from './shell/theme'
import { initZoom } from './shell/zoom-app'
import './styles.css'

initTheme()

type Pane = 'app' | 'quick' | 'desk'

// 주소 #/<screen>?... 로 첫 화면 정하기 (촬영 · 딥링크). #/quick 은 빠른 대화 창, #/desk 는 바탕화면의 AI 비서 창
function openHash(): Pane {
  const r = parseHash(location.hash)
  if (r === 'quick' || r === 'desk') return r
  if (r) go(r)
  return 'app'
}

const first = openHash()

// 저장된 확대 단계를 첫 그림 전에 건다. 비서 창은 크기가 고정이고 누름을 받을 자리(desk.ts collectHits)를 100% 로 재므로 걸지 않는다
if (first !== 'desk') initZoom()

function Root() {
  const [win, setWin] = React.useState(first)
  React.useEffect(() => {
    const onHash = () => setWin(openHash())
    window.addEventListener('hashchange', onHash)
    return () => window.removeEventListener('hashchange', onHash)
  }, [])
  return win === 'quick' ? <QuickPanel /> : win === 'desk' ? <DeskPanel /> : <App />
}

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <Root />
  </React.StrictMode>,
)
