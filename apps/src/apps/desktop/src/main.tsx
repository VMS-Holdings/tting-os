import * as React from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './shell/App'
import { go, parseHash } from './shell/nav'
import { QuickPanel } from './shell/QuickPanel'
import { initTheme } from './shell/theme'
import './styles.css'

initTheme()

// 주소 #/<screen>?... 로 첫 화면 정하기 (촬영 · 딥링크). #/quick 은 빠른 대화 패널 창
const first = parseHash(location.hash)
const quick = first === 'quick'
if (first && first !== 'quick') go(first)
if (!quick)
  window.addEventListener('hashchange', () => {
    const r = parseHash(location.hash)
    if (r && r !== 'quick') go(r)
  })

createRoot(document.getElementById('root')!).render(<React.StrictMode>{quick ? <QuickPanel /> : <App />}</React.StrictMode>)
