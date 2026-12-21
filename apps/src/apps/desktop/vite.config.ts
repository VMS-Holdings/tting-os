import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { readFile } from 'node:fs/promises'
import { extname, join, normalize, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { Plugin } from 'vite'
import { defineConfig } from 'vitest/config'

// 화면 문구는 apps/locales/ 를 import.meta.glob 으로 읽는다
const appsRoot = fileURLToPath(new URL('../../..', import.meta.url))

const liveTarget = process.env.TTING_TASK_MANAGER_LIVE_TARGET ?? 'http://127.0.0.1:7990'
const TYPES: Record<string, string> = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2' }

// 개발 전용 VITE_TTING_TASK_MANAGER_LIVE=1: 브라우저에는 tting-task-manager-plugin:// 이 없어 플러그인 정적 UI 를 Vite 가 낸다 (데스크톱 plugin_scheme.rs 와 같은 규칙)
function pluginUi(): Plugin {
  return {
    name: 'tting-task-manager-plugin-ui',
    apply: 'serve',
    configureServer(server) {
      server.middlewares.use('/__plugin-ui/', async (req, res, next) => {
        const [id = '', ...rest] = decodeURIComponent((req.url ?? '').split('?')[0] ?? '').replace(/^\//, '').split('/')
        const rel = normalize(rest.join('/') || 'index.html')
        if (!/^[a-z][a-z0-9_]{1,40}$/.test(id) || rel.startsWith('..') || rel.includes(`..${sep}`)) return next()
        try {
          const r = await fetch(`${liveTarget}/agent/call`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ method: 'plugins.ui_root', args: { id } }) })
          const root = ((await r.json()) as { value?: { root?: string } }).value?.root
          if (!root) return next()
          const body = await readFile(join(root, rel))
          res.setHeader('content-type', TYPES[extname(rel)] ?? 'application/octet-stream')
          res.setHeader('cache-control', 'no-store')
          res.end(body)
        } catch {
          next()
        }
      })
    },
  }
}

export default defineConfig({
  plugins: [react(), tailwindcss(), pluginUi()],
  server: {
    host: '127.0.0.1',
    port: Number(process.env.TTING_TASK_MANAGER_UI_PORT ?? 5373),
    strictPort: true,
    fs: { allow: [appsRoot] },
    // 개발 전용 VITE_TTING_TASK_MANAGER_LIVE=1: 브라우저가 같은 출처로 실제 앱 서버를 부른다
    proxy: { '/agent': { target: liveTarget, changeOrigin: true } },
  },
  clearScreen: false,
  envPrefix: ['VITE_', 'TAURI_'],
  build: {
    target: 'safari16',
    outDir: 'dist',
    chunkSizeWarningLimit: 2000,
    // 내장 window 의 보기 칸(plugin-ui/window/index.html)도 앱과 함께 묶는다
    rollupOptions: { input: { main: fileURLToPath(new URL('index.html', import.meta.url)), window: fileURLToPath(new URL('plugin-ui/window/index.html', import.meta.url)) } },
  },
  test: { environment: 'node', include: ['src/**/*.test.ts'] },
})
