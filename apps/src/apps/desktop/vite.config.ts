import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vitest/config'

// 화면 문구는 apps/locales/ 를 import.meta.glob 으로 읽는다
const appsRoot = fileURLToPath(new URL('../../..', import.meta.url))

export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    host: '127.0.0.1',
    port: Number(process.env.TTING_OS_UI_PORT ?? 5373),
    strictPort: true,
    fs: { allow: [appsRoot] },
    // 개발 전용 VITE_TTING_OS_LIVE=1: 브라우저가 같은 출처로 실제 앱 서버를 부른다
    proxy: { '/agent': { target: process.env.TTING_OS_LIVE_TARGET ?? 'http://127.0.0.1:7990', changeOrigin: true } },
  },
  clearScreen: false,
  envPrefix: ['VITE_', 'TAURI_'],
  build: { target: 'safari16', outDir: 'dist', chunkSizeWarningLimit: 2000 },
  test: { environment: 'node', include: ['src/**/*.test.ts'] },
})
