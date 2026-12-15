import { expect, test } from '@playwright/test'

// 정식 묶음(vite build, 고정 자료): 내장 window 보기 칸이 셸 host 메시지로 자료를 받아 그린다
test('the built-in window frame gets its data from the shell', async ({ page }) => {
  await page.goto('http://127.0.0.1:4803/#/board')
  const frame = page.frameLocator('iframe[data-plugin-frame="window"]')
  await expect(frame.getByText('Scope down Slack alert bot', { exact: false })).toBeVisible()
  await expect(frame.getByText('Conversion pixel fires twice')).toBeVisible()
})
