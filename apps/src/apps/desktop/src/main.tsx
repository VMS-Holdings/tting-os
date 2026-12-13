import * as React from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './shell/App'
import { initTheme } from './theme'
import './styles.css'

initTheme()
createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
)
