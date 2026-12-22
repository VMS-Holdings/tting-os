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

test('at 125% the panes of a task room keep one size instead of flipping their scrollbars on and off', async ({ page }) => {
  await page.setViewportSize({ width: 1700, height: 1000 })
  await page.keyboard.press('Meta+Equal')
  await page.keyboard.press('Meta+Equal')
  await expect(zoom(page)).toHaveAttribute('data-zoom', '125')
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  const grid = page.getByTestId('preview-frame').locator('xpath=ancestor::*[@data-panes][1]')
  await expect(grid).toBeVisible()
  // 확대하면 칸 묶음의 크기가 소수가 된다: 안을 반올림한 크기로 채우면 넘쳤다 줄었다를 되풀이한다
  const seen = new Set<string>()
  for (let i = 0; i < 20; i++) {
    seen.add(await grid.evaluate((el) => `${el.clientWidth}x${el.clientHeight}`))
    await page.waitForTimeout(40)
  }
  expect([...seen]).toHaveLength(1)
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

// 창 × 저장된 단계 × 다른 창에서 바꿈 (pairwise.mjs). 바탕화면의 비서 창은 크기가 고정이고 누름을 받을 자리를 100% 로 재므로 따라 커지지 않는다
for (const [hash, saved, change] of [
  ['today', null, null],
  ['today', '0.5', '1.25'],
  ['today', '1.5', null],
  ['today', '2', null],
  ['quick', null, '1.25'],
  ['quick', '0.5', null],
  ['quick', '1.5', '1.25'],
  ['quick', '2', '1.25'],
  ['desk', null, null],
  ['desk', '0.5', '1.25'],
  ['desk', '1.5', null],
  ['desk', '2', null],
] as const) {
  test(`the ${hash} window opened with ${saved ?? 'no'} zoom saved${change ? `, then ${change} picked in another window` : ''}`, async ({ page, context }) => {
    const desk = hash === 'desk'
    const pct = (z: string | null) => (desk ? 100 : Math.round(Number(z ?? 1) * 100))
    if (saved) await page.evaluate((z) => localStorage.setItem('tting-task-manager.zoom', z), saved)
    const win = await context.newPage()
    await win.setViewportSize({ width: 560, height: 540 })
    await win.goto(`${APP}/#/${hash}`)
    const sizes = async (z: string | null) => {
      if (!desk) return expect(zoom(win)).toHaveAttribute('data-zoom', String(pct(z)))
      const character = win.getByTestId('desk-character')
      await expect(character).toBeVisible()
      expect(await win.evaluate(() => getComputedStyle(document.documentElement).zoom)).toBe('1')
      const box = (await character.boundingBox())!
      const right = 560 - (box.x + box.width)
      expect(right).toBeGreaterThanOrEqual(8)
      expect(right).toBeLessThanOrEqual(14)
    }
    await sizes(saved)
    if (!change) return
    await page.evaluate((z) => localStorage.setItem('tting-task-manager.zoom', z), change)
    if (desk) await win.waitForTimeout(300)
    await sizes(change)
  })
}

// 속성: 어느 단계를 저장해 두어도 비서 창의 캐릭터 자리는 같고(불변), 다시 읽어도 같다(멱등)
test('every zoom level leaves the desktop assistant exactly where it is at 100%', async ({ page }) => {
  await page.setViewportSize({ width: 560, height: 540 })
  const place = async (z: number) => {
    await page.evaluate((v) => localStorage.setItem('tting-task-manager.zoom', v), String(z))
    await page.goto(`${APP}/#/desk`)
    await page.reload()
    await expect(page.getByTestId('desk-character')).toBeVisible()
    return page.getByTestId('desk-character').boundingBox()
  }
  const base = await place(1)
  for (const z of [0.5, 0.67, 0.75, 0.8, 0.9, 1.1, 1.25, 1.5, 1.75, 2]) expect(await place(z), String(z)).toEqual(base)
})
