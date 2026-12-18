import * as React from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './shell/App'
import { go, parseHash } from './shell/nav'
import { QuickPanel } from './shell/QuickPanel'
import { initTheme } from './shell/theme'
import { initZoom } from './shell/zoom-app'
import './styles.css'

initTheme()
// 저장된 확대 단계를 첫 그림 전에 건다
initZoom()

// 주소 #/<screen>?... 로 첫 화면 정하기 (촬영 · 딥링크). #/quick 은 빠른 대화 창
function openHash(): boolean {
  const r = parseHash(location.hash)
  if (r && r !== 'quick') go(r)
  return r === 'quick'
}

const first = openHash()

function Root() {
  const [quick, setQuick] = React.useState(first)
  React.useEffect(() => {
    const onHash = () => setQuick(openHash())
    window.addEventListener('hashchange', onHash)
    return () => window.removeEventListener('hashchange', onHash)
  }, [])
  return quick ? <QuickPanel /> : <App />
}

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <Root />
  </React.StrictMode>,
)
