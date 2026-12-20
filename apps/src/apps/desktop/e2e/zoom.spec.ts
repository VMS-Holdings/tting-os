import { expect, test, type Page } from '@playwright/test'

// 앱 전체 확대 · 축소 (⌘+ · ⌘- · ⌘0). 브라우저 고정 자료 묶음에서는 셸이 data-zoom 과 CSS zoom 으로 같은 단계를 보인다
const APP = 'http://127.0.0.1:4803'
const zoom = (page: Page) => page.locator('html')
/** 사라지는 중(data-removed)인 앞 알림은 빼고, 지금 보이는 확대 알림 */
const toast = (page: Page, text: string) => page.locator('[data-sonner-toast]:not([data-removed="true"])').filter({ hasText: text })

test.beforeEach(async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  await page.evaluate(() => localStorage.removeItem('tting-task-manager.zoom'))
  await page.reload()
  await expect(page.locator('[data-screen="today"]')).toBeVisible()
})

test('⌘= three times zooms in step by step, ⌘- steps back, ⌘0 returns to 100%, with a toast each time', async ({ page }) => {
  await expect(zoom(page)).toHaveAttribute('data-zoom', '100')
  await page.keyboard.press('Meta+Equal')
  await expect(zoom(page)).toHaveAttribute('data-zoom', '110')
  await page.keyboard.press('Meta+Equal')
  await page.keyboard.press('Meta+Equal')
  await expect(zoom(page)).toHaveAttribute('data-zoom', '150')
  await expect(toast(page, '150%')).toBeVisible()
  await page.keyboard.press('Meta+Minus')
  await expect(zoom(page)).toHaveAttribute('data-zoom', '125')
  await expect(toast(page, '125%')).toBeVisible()
  await page.keyboard.press('Meta+Digit0')
  await expect(zoom(page)).toHaveAttribute('data-zoom', '100')
  await expect(toast(page, '100%')).toBeVisible()
})

test('⌘+ (Shift+=) also zooms in, and the level stops at 200% and 50%', async ({ page }) => {
  await page.keyboard.press('Meta+Shift+Equal')
  await expect(zoom(page)).toHaveAttribute('data-zoom', '110')
  for (let i = 0; i < 10; i++) await page.keyboard.press('Meta+Equal')
  await expect(zoom(page)).toHaveAttribute('data-zoom', '200')
  for (let i = 0; i < 15; i++) await page.keyboard.press('Meta+Minus')
  await expect(zoom(page)).toHaveAttribute('data-zoom', '50')
})

test('zoom keys work while typing in a text field and do not type into it', async ({ page }) => {
  await page.keyboard.press('Meta+k')
  const box = page.getByRole('dialog').getByRole('combobox').or(page.getByRole('dialog').getByRole('textbox')).first()
  await expect(box).toBeFocused()
  await page.keyboard.type('ab')
  await page.keyboard.press('Meta+Equal')
  await expect(zoom(page)).toHaveAttribute('data-zoom', '110')
  await page.keyboard.press('Meta+Minus')
  await page.keyboard.press('Meta+Minus')
  await expect(zoom(page)).toHaveAttribute('data-zoom', '90')
  await expect(box).toHaveValue('ab')
})

test('the zoom level is kept after the app reloads', async ({ page }) => {
  await page.keyboard.press('Meta+Equal')
  await page.keyboard.press('Meta+Equal')
  await expect(zoom(page)).toHaveAttribute('data-zoom', '125')
  await page.reload()
  await expect(zoom(page)).toHaveAttribute('data-zoom', '125')
  await page.keyboard.press('Meta+Digit0')
  await page.reload()
  await expect(zoom(page)).toHaveAttribute('data-zoom', '100')
})

test('Settings > Appearance shows the zoom level and can change it', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=appearance`)
  const pick = page.getByRole('combobox', { name: 'Zoom' })
  await expect(pick).toContainText('100%')
  await page.keyboard.press('Meta+Minus')
  await expect(pick).toContainText('90%')
  await pick.click()
  await page.getByRole('option', { name: '150%' }).click()
  await expect(zoom(page)).toHaveAttribute('data-zoom', '150')
})

test('Help lists the zoom shortcuts', async ({ page }) => {
  await page.goto(`${APP}/#/help`)
  for (const name of ['Zoom in', 'Zoom out', 'Actual size']) await expect(page.getByText(name, { exact: true }).first()).toBeVisible()
})

// 960px 창을 150% · 200% 로 보면 CSS 폭이 640 · 480 이다. 그 폭에서 사이드바와 본문이 겹치거나 가로로 넘치지 않고,
// heading 이 잘리지 않으며, 설정 줄의 이름이 글자마다 꺾이지 않고, 칸반 칸이 읽을 수 있는 폭을 지킨다
for (const [pct, width] of [
  [150, 640],
  [200, 480],
] as const) {
  test(`at ${pct}% of the 960px minimum window the sidebar and main area still fit`, async ({ page }) => {
    await page.setViewportSize({ width, height: Math.round(720 / (pct / 100)) })
    for (const hash of ['today', 'tasks', 'rooms', 'settings?tab=appearance']) {
      await page.goto(`${APP}/#/${hash}`)
      await expect(page.locator('[data-shell-main]')).toBeVisible()
      const fit = await page.evaluate(() => {
        const nav = document.querySelector('[data-shell-main] > :first-child')!.getBoundingClientRect()
        const main = document.querySelector('[data-shell-main] main')!.getBoundingClientRect()
        const head = document.querySelector('[data-shell-main] header')!
        const labels = [...document.querySelectorAll('[data-screen="settings"] label')].map((l) => l.getBoundingClientRect().width).filter((w) => w > 0)
        return {
          overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
          headOverflow: head.scrollWidth - head.clientWidth,
          navRight: nav.right,
          mainLeft: main.left,
          mainWidth: main.width,
          narrowestLabel: labels.length ? Math.min(...labels) : Infinity,
        }
      })
      expect(fit.overflow, hash).toBeLessThanOrEqual(0)
      expect(fit.headOverflow, hash).toBeLessThanOrEqual(0)
      expect(fit.mainLeft, hash).toBeGreaterThanOrEqual(fit.navRight - 1)
      expect(fit.mainWidth, hash).toBeGreaterThan(width / 2)
      expect(fit.narrowestLabel, hash).toBeGreaterThanOrEqual(120)
      if (hash === 'tasks') {
        const frame = page.frameLocator('[data-screen="tasks"] iframe').first()
        const cols = frame.locator('section')
        await expect(cols.first()).toBeVisible()
        for (const w of await cols.evaluateAll((els) => els.map((e) => e.getBoundingClientRect().width))) expect(w, 'board column').toBeGreaterThanOrEqual(120)
      }
    }
  })
}
