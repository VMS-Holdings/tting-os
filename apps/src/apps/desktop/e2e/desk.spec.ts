// 바탕화면의 AI 비서 창(#/desk): 투명한 창 오른쪽 아래에 캐릭터가 서 있고, 다른 앱을 쓰는 중의 ⌘ · Ctrl 누름(데스크톱이 알림)으로
// 1초에 떨리며 고리가 차고 3초에 말풍선이 캐릭터 왼쪽에 열린다. 캐릭터를 누르면 floating form, 오른쪽 단추는 메뉴. tting-os 창이 앞이면 숨는다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const character = (page: Page) => page.getByTestId('desk-character')
const assistant = (page: Page) => page.getByTestId('assistant')
/** 브라우저에는 데스크톱이 없어 데스크톱이 보낼 것을 넣어 준다 */
const desk = (page: Page, detail: Record<string, unknown>) => page.evaluate((d) => void window.dispatchEvent(new CustomEvent('tting-os-desk', { detail: d })), detail)
/** 데스크톱은 누른 시간을 세어 1초에 20번 보낸다. 시험에서는 그 시각만 넣는다 */
const heldFor = (page: Page, ms: number) => desk(page, { kind: 'hold', on: ms === 0 ? 'down' : 'tick', ms })
const letGo = (page: Page, ms: number) => desk(page, { kind: 'hold', on: 'up', ms })

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 560, height: 540 })
  await page.goto(`${APP}/#/desk`)
  await expect(character(page)).toBeVisible()
})

test('the character stands at the bottom right of a see-through window', async ({ page }) => {
  const bg = await page.evaluate(() => [document.documentElement, document.body].map((el) => getComputedStyle(el).backgroundColor))
  expect(bg).toEqual(['rgba(0, 0, 0, 0)', 'rgba(0, 0, 0, 0)'])
  // 고리와 그림자가 잘리지 않게 창 안쪽에 여백(p-3)을 둔다 (창은 화면 가장자리에 붙는다)
  const box = (await character(page).boundingBox())!
  for (const gap of [560 - (box.x + box.width), 540 - (box.y + box.height)]) {
    expect(gap).toBeGreaterThanOrEqual(8)
    expect(gap).toBeLessThanOrEqual(14)
  }
  await expect(character(page)).toHaveAccessibleName('Tting, AI assistant')
  await expect(assistant(page)).toHaveCount(0)
})

test('holding the key in another app shakes the character and opens the balloon on its left at three seconds', async ({ page }) => {
  await heldFor(page, 0)
  await heldFor(page, 600)
  await expect(character(page)).not.toHaveAttribute('data-warm', 'true')
  await heldFor(page, 1500)
  await expect(character(page)).toHaveAttribute('data-warm', 'true')
  await expect(page.getByTestId('desk-ring')).toBeVisible()
  await expect(assistant(page)).toHaveCount(0)
  await heldFor(page, 3050)
  await expect(assistant(page)).toHaveAttribute('data-mode', 'called')
  await expect(assistant(page).getByText('Did you call me?')).toBeVisible()
  await expect(character(page)).not.toHaveAttribute('data-warm', 'true')
  const balloon = (await assistant(page).boundingBox())!
  const face = (await character(page).boundingBox())!
  expect(balloon.x + balloon.width).toBeLessThanOrEqual(face.x)

  await letGo(page, 3200)
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  const input = assistant(page).locator('[data-rich-input]')
  await expect(input).toBeFocused()
  await input.pressSequentially('Make a task to prepare for tomorrow')
  await input.press('Enter')
  await expect(assistant(page).getByText('Make a task to prepare for tomorrow')).toBeVisible()
  await expect(assistant(page).getByRole('button', { name: 'Open in Free chats' })).toBeVisible()

  await page.keyboard.press('Escape')
  await expect(assistant(page)).toHaveCount(0)
  await expect(character(page)).toBeVisible()
})

test('another key or letting go early brings nothing out', async ({ page }) => {
  await heldFor(page, 0)
  await heldFor(page, 1800)
  await expect(character(page)).toHaveAttribute('data-warm', 'true')
  await desk(page, { kind: 'hold', on: 'cancel', ms: 0 })
  await expect(character(page)).not.toHaveAttribute('data-warm', 'true')
  await expect(assistant(page)).toHaveCount(0)

  await heldFor(page, 0)
  await heldFor(page, 400)
  await letGo(page, 450)
  await page.waitForTimeout(500)
  await expect(assistant(page)).toHaveCount(0)
  await expect(character(page)).not.toHaveAttribute('data-warm', 'true')
})

test('holding on to six seconds turns on voice mode', async ({ page }) => {
  await heldFor(page, 0)
  await heldFor(page, 3050)
  await expect(assistant(page)).toHaveAttribute('data-mode', 'called')
  await heldFor(page, 6050)
  await expect(page.getByTestId('assistant-voice')).toBeVisible()
  await letGo(page, 6200)
  await expect(page.getByTestId('assistant-voice')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(assistant(page)).toHaveCount(0)
})

test('clicking the character opens the form and a right click opens its menu', async ({ page }) => {
  await character(page).click()
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  await expect(assistant(page).getByRole('heading', { name: 'How can I help?' })).toBeVisible()
  await assistant(page).getByRole('button', { name: 'Close' }).click()
  await expect(assistant(page)).toHaveCount(0)

  await character(page).click({ button: 'right' })
  const menu = page.getByRole('menu')
  await expect(menu.getByRole('menuitem')).toHaveText(['Open tting-os', 'AI assistant settings', 'Hide from desktop'])
  await page.keyboard.press('Escape')
  await expect(menu).toHaveCount(0)
  await expect(assistant(page)).toHaveCount(0)
  await expect(character(page)).not.toBeFocused()
  // 다른 앱으로 가면 메뉴가 닫힌다
  await character(page).click({ button: 'right' })
  await expect(menu).toBeVisible()
  await page.evaluate(() => window.dispatchEvent(new Event('blur')))
  await expect(menu).toHaveCount(0)

  await character(page).focus()
  await page.keyboard.press('Enter')
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
})

test('the widget hides while the tting-os window is in front', async ({ page }) => {
  await character(page).click()
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  await desk(page, { kind: 'shown', shown: false })
  await expect(page.getByTestId('desk')).toHaveCount(0)
  await desk(page, { kind: 'shown', shown: true })
  await expect(character(page)).toBeVisible()
  await expect(assistant(page)).toHaveCount(0)
})

test('Settings → AI assistant turns the desktop widget on and off', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 840 })
  await page.goto(`${APP}/#/settings?tab=assistant`)
  const sw = page.locator('[data-screen="settings"]').getByRole('switch', { name: 'Keep on desktop' })
  await expect(sw).toBeChecked()
  await expect(page.getByText('Keeps the assistant at the bottom right of your desktop', { exact: false })).toBeVisible()
  await sw.click()
  await expect(sw).not.toBeChecked()
  await sw.click()
  await expect(sw).toBeChecked()
})
