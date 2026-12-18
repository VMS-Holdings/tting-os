// AI 비서: ⌘ 를 누르고 있으면 1초에 side navigation 의 아이콘이 떨리며 고리가 차고, 3초에 비서가 content 왼쪽 아래에 나온다.
// 손을 떼면 글로 시키고, 나눈 말은 일반 대화에 남는다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const open = (page: Page, hash: string) => page.goto(`${APP}/#/${hash}`)
const row = (page: Page) => page.getByTestId('nav-assistant')
const assistant = (page: Page) => page.getByTestId('assistant')
const float = (page: Page) => page.locator('[data-float] [data-float-composer]')
const today = (page: Page) => page.frameLocator('[data-screen="today"] iframe')

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 840 })
})

test('the assistant and my profile are the last two rows of the side navigation', async ({ page }) => {
  await open(page, 'today')
  const rows = page.getByRole('navigation', { name: 'Main navigation' }).getByRole('button')
  await expect(rows.nth(-2)).toHaveAccessibleName('Tting, AI assistant')
  await expect(rows.nth(-1)).toHaveAccessibleName('Open the account of Alex Morgan')
  await rows.nth(-2).click()
  await expect(page).toHaveURL(/#\/settings\?tab=assistant/)
  await expect(page.locator('[data-screen="settings"]').getByRole('heading', { name: 'AI assistant' })).toBeVisible()
})

test('holding ⌘ shakes the icon from one second and brings the assistant out at three', async ({ page }) => {
  await open(page, 'today')
  await expect(float(page)).toBeVisible()
  await page.keyboard.down('Meta')
  await page.waitForTimeout(600)
  await expect(row(page)).not.toHaveAttribute('data-warm', 'true')
  await expect(row(page)).toHaveAttribute('data-warm', 'true', { timeout: 1500 })
  await expect(page.getByTestId('nav-assistant-ring')).toBeVisible()
  await expect(assistant(page)).toHaveCount(0)
  await expect(assistant(page)).toHaveAttribute('data-mode', 'called', { timeout: 3000 })
  await expect(assistant(page).getByText('Did you call me?')).toBeVisible()
  await expect(row(page)).not.toHaveAttribute('data-warm', 'true')
  await expect(float(page)).toBeHidden()

  await page.keyboard.up('Meta')
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  await expect(assistant(page).getByRole('heading', { name: 'How can I help?' })).toBeVisible()
  await expect(assistant(page).locator('[data-rich-input]')).toBeFocused()

  const face = (await assistant(page).locator('svg[data-mood]').boundingBox())!
  const main = (await page.locator('main').boundingBox())!
  expect(face.x - main.x).toBeLessThan(40)
  expect(main.y + main.height - (face.y + face.height)).toBeLessThan(40)

  await page.keyboard.press('Escape')
  await expect(assistant(page)).toHaveCount(0)
  await expect(float(page)).toBeVisible()
})

test('letting go early, or pressing another key, brings nothing out', async ({ page }) => {
  await open(page, 'today')
  await expect(float(page)).toBeVisible()
  await page.keyboard.down('Meta')
  await expect(row(page)).toHaveAttribute('data-warm', 'true', { timeout: 2000 })
  await page.keyboard.up('Meta')
  await expect(row(page)).not.toHaveAttribute('data-warm', 'true')
  await page.waitForTimeout(2500)
  await expect(assistant(page)).toHaveCount(0)

  await page.keyboard.down('Meta')
  await expect(row(page)).toHaveAttribute('data-warm', 'true', { timeout: 2000 })
  await page.keyboard.press('k')
  await page.keyboard.up('Meta')
  await expect(page.getByRole('dialog')).toBeVisible()
  await page.waitForTimeout(2500)
  await expect(assistant(page)).toHaveCount(0)
})

test('holding works while the focus is inside a view', async ({ page }) => {
  await open(page, 'today')
  await today(page).getByRole('heading', { name: 'My turn' }).click()
  await page.keyboard.down('Meta')
  await expect(row(page)).toHaveAttribute('data-warm', 'true', { timeout: 2000 })
  await expect(assistant(page)).toHaveAttribute('data-mode', 'called', { timeout: 3000 })
  await page.keyboard.up('Meta')
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
})

test('what I tell the assistant is a general chat', async ({ page }) => {
  await open(page, 'settings?tab=assistant')
  await page.getByTestId('assistant-try').click()
  await expect(assistant(page)).toHaveAttribute('data-mode', 'called')
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form', { timeout: 3000 })
  const input = assistant(page).locator('[data-rich-input]')
  await input.fill('Make a task to draft the weekly report')
  await input.press('Enter')
  await expect(assistant(page).getByText('Make a task to draft the weekly report')).toBeVisible()
  await expect(input).toHaveText('')

  await assistant(page).getByRole('button', { name: 'Open in Free chats' }).click()
  await expect(page).toHaveURL(/#\/chats\?session=S/)
  await expect(assistant(page)).toHaveCount(0)
  await expect(page.locator('[data-screen="chats"]').getByRole('heading', { name: 'Make a task to draft the weekly report' })).toBeVisible()
})

test('the name and the time to hold come from Settings', async ({ page }) => {
  await open(page, 'settings?tab=assistant')
  const settings = page.locator('[data-screen="settings"]')
  const time = settings.getByRole('combobox', { name: 'Until the assistant appears' })
  await time.click()
  await page.getByRole('option', { name: '1 sec' }).click()
  await expect(time).toHaveText('1 sec')
  const name = settings.getByRole('textbox', { name: 'Name' })
  await expect(name).toBeEnabled()
  await name.fill('Dana')
  await name.blur()
  await expect(name).toBeEnabled()
  await page.getByRole('button', { name: 'Back to app' }).click()
  await expect(row(page)).toHaveAccessibleName('Dana, AI assistant')

  await page.keyboard.down('Meta')
  await expect(assistant(page)).toHaveAttribute('data-mode', 'called', { timeout: 2500 })
  await page.keyboard.up('Meta')
})

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64')

test('my own images go into the persona, and the character is made from it', async ({ page }) => {
  await open(page, 'settings?tab=assistant')
  const settings = page.locator('[data-screen="settings"]')
  const persona = settings.locator('section', { has: page.getByRole('heading', { name: 'persona', exact: true }) })
  const character = settings.locator('section', { has: page.getByRole('heading', { name: 'Character', exact: true }) })
  const tiles = character.locator('[data-mood-tile]')

  await expect(persona.getByTestId('assistant-drop')).toBeVisible()
  await expect(character.locator('input')).toHaveCount(0)
  await expect(tiles).toHaveText([/At rest\s*Default$/, /Called\s*Default$/, /Listening\s*Default$/, /Thinking\s*Default$/, /Speaking\s*Default$/])

  await persona.getByLabel('Images · videos').setInputFiles({ name: 'me.png', mimeType: 'image/png', buffer: PNG })
  await expect(persona.getByTestId('assistant-source')).toContainText('me.png')
  await persona.getByRole('textbox', { name: 'Look' }).fill('A small blue dog with a red collar')
  await persona.getByRole('button', { name: 'Make the character' }).click()
  await expect(persona.getByRole('button', { name: 'Make again' })).toBeVisible()
  await expect(tiles.locator('[data-made]')).toHaveCount(5)
  await expect(tiles.first()).toContainText('Made from the persona')
  await tiles.nth(4).click()
  await expect(tiles.nth(4)).toHaveAttribute('aria-pressed', 'true')

  await settings.getByTestId('assistant-try').click()
  await expect(assistant(page).getByTestId('assistant-look').locator('[data-made]')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(assistant(page)).toHaveCount(0)
  await expect(settings).toBeVisible()
  await page.getByRole('button', { name: 'Back to app' }).click()
  await expect(row(page).locator('[data-made]')).toBeVisible()

  await open(page, 'settings?tab=assistant')
  await persona.getByRole('button', { name: 'Remove me.png' }).click()
  await expect(persona.getByTestId('assistant-source')).toHaveCount(0)
})
