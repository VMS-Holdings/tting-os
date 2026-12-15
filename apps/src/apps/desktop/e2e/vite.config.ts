import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vite'

const here = (p: string) => fileURLToPath(new URL(p, import.meta.url))

export default defineConfig({
  root: here('harness'),
  base: './',
  build: {
    target: 'safari16',
    outDir: here('.out'),
    emptyOutDir: true,
    rollupOptions: { input: { shell: here('harness/shell.html'), plugin: here('harness/plugin.html'), legacy: here('harness/legacy.html') } },
  },
})
