import { defineConfig, devices } from '@playwright/test'

// 정식(vite build) 묶음을 WebKit 에서 연다: 셸 ↔ 칸 postMessage 왕복 (TNG-5285)
export default defineConfig({
  testDir: 'e2e',
  timeout: 60_000,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['list'], ['github']] : 'list',
  use: { ...devices['Desktop Safari'], trace: process.env.CI ? 'on-first-retry' : 'retain-on-failure' },
  projects: [{ name: 'webkit', use: { browserName: 'webkit' } }],
  webServer: [
    { command: 'vite preview -c e2e/vite.config.ts --host 127.0.0.1 --port 4801 --strictPort --bypass-lock', url: 'http://127.0.0.1:4801/shell.html', reuseExistingServer: !process.env.CI },
    { command: 'vite preview -c e2e/vite.config.ts --host 127.0.0.1 --port 4802 --strictPort --bypass-lock', url: 'http://127.0.0.1:4802/plugin.html', reuseExistingServer: !process.env.CI },
    { command: 'vite preview --host 127.0.0.1 --port 4803 --strictPort --bypass-lock', url: 'http://127.0.0.1:4803/', reuseExistingServer: !process.env.CI },
  ],
})
