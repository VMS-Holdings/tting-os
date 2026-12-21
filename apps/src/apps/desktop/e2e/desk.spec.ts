// 바탕화면의 AI 비서 창(#/desk): 투명한 창 오른쪽 아래에 캐릭터가 서 있고, 다른 앱을 쓰는 중에 Ctrl 을 두 번 누르면(데스크톱이 누름을 알림)
// 바로 floating form 이 열린다. 캐릭터를 누르면 floating form, 오른쪽 단추는 메뉴. 「바탕화면에 두기」를 끄면 부를 때만 나온다. tting-task-manager 창이 앞이면 숨는다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const character = (page: Page) => page.getByTestId('desk-character')
const assistant = (page: Page) => page.getByTestId('assistant')
/** 브라우저에는 데스크톱이 없어 데스크톱이 보낼 것을 넣어 준다 */
const desk = (page: Page, detail: Record<string, unknown>) => page.evaluate((d) => void window.dispatchEvent(new CustomEvent('tting-task-manager-desk', { detail: d })), detail)
/** 데스크톱은 누름 · 뗌(누른 시간) · 끊김을 보낸다 */
const press = (page: Page) => desk(page, { kind: 'hold', on: 'down', ms: 0 })
const letGo = (page: Page, ms: number) => desk(page, { kind: 'hold', on: 'up', ms })
const tap = async (page: Page) => (await press(page), await letGo(page, 90))
/** `?desktop=off` 는 숨긴 상태 */
const openDesk = (page: Page, ask = '') => page.goto(`${APP}/${ask}#/desk`)

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 560, height: 540 })
  await openDesk(page)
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

test('pressing the key twice in another app opens the form at once, and a long or slow press does not', async ({ page }) => {
  await tap(page)
  await tap(page)
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  await expect(assistant(page).locator('[data-rich-input]')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(assistant(page)).toHaveCount(0)

  await press(page)
  await letGo(page, 3200)
  await tap(page)
  await page.waitForTimeout(500)
  await tap(page)
  await page.waitForTimeout(300)
  await expect(assistant(page)).toHaveCount(0)

  // Ctrl+C 처럼 다른 키와 함께 누르면 처음부터
  await page.waitForTimeout(500)
  await tap(page)
  await press(page)
  await desk(page, { kind: 'hold', on: 'cancel', ms: 0 })
  await tap(page)
  await page.waitForTimeout(300)
  await expect(assistant(page)).toHaveCount(0)
})

test('hidden from the desktop, the character comes out only when called and leaves when closed', async ({ page }) => {
  await character(page).click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Hide from desktop' }).click()
  await expect(character(page)).toHaveCount(0)
  await tap(page)
  await tap(page)
  await expect(character(page)).toBeVisible()
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  await page.keyboard.press('Escape')
  await expect(assistant(page)).toHaveCount(0)
  await expect(character(page)).toHaveCount(0)

  await openDesk(page, '?desktop=off')
  await expect(page.getByTestId('desk')).toBeVisible()
  await expect(character(page)).toHaveCount(0)
  await tap(page)
  await tap(page)
  await expect(character(page)).toBeVisible()
  // 다른 앱을 쓰다 누른 Esc 도 닫는다 (데스크톱이 알림)
  await desk(page, { kind: 'escape' })
  await expect(assistant(page)).toHaveCount(0)
  await expect(character(page)).toHaveCount(0)
})

test('clicking the character opens the form and a right click opens its menu', async ({ page }) => {
  await character(page).click()
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  await expect(assistant(page).getByRole('heading', { name: 'How can I help?' })).toBeVisible()
  await assistant(page).getByRole('button', { name: 'Close' }).click()
  await expect(assistant(page)).toHaveCount(0)

  await character(page).click({ button: 'right' })
  const menu = page.getByRole('menu')
  await expect(menu.getByRole('menuitem')).toHaveText(['Open tting-task-manager', 'AI assistant settings', 'Hide from desktop'])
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

test('the widget hides while the tting-task-manager window is in front', async ({ page }) => {
  await character(page).click()
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  await desk(page, { kind: 'shown', shown: false })
  await expect(page.getByTestId('desk')).toHaveCount(0)
  await desk(page, { kind: 'shown', shown: true })
  await expect(character(page)).toBeVisible()
  await expect(assistant(page)).toHaveCount(0)
})

test('a press counted before the app came to the front does not add up with one after, and presses meant for the app are not counted here', async ({ page }) => {
  await tap(page)
  await desk(page, { kind: 'shown', shown: false })
  await desk(page, { kind: 'shown', shown: true })
  await tap(page)
  await page.waitForTimeout(500)
  await expect(character(page)).toBeVisible()
  await expect(assistant(page)).toHaveCount(0)

  // 데스크톱이 앱 창에 보낸 누름은 위젯 창에도 닿는다
  for (const on of ['down', 'up', 'down', 'up']) await desk(page, { kind: 'app_hold', on, ms: 90 })
  await page.waitForTimeout(300)
  await expect(assistant(page)).toHaveCount(0)
})

test('the assistant on the desktop stays out when told that it came out', async ({ page }) => {
  await tap(page)
  await tap(page)
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  // 앱 창에 보낸 「위젯의 비서가 나왔다」 는 위젯 창에도 닿는다
  await desk(page, { kind: 'widget_out' })
  await page.waitForTimeout(300)
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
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
