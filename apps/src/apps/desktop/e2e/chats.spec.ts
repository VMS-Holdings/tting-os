// 일반 대화: 사이드바 항목 · 할 일에 묶이지 않은 대화와 터미널 세션만 있는 화면. 대화 탭에는 할 일 방만 남는다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const open = (page: Page, hash: string, query = '') => page.goto(`${APP}/${query}#/${hash}`)
const side = (page: Page, screen: string) => page.getByRole('navigation', { name: 'Main navigation' }).getByTestId(`nav-${screen}`)
const tabs = (page: Page) => page.getByRole('radiogroup', { name: 'Views' }).getByRole('radio')
const chats = (page: Page) => page.locator('[data-screen="chats"]')
const rooms = (page: Page) => page.locator('[data-screen="rooms"]')
const list = (page: Page, screen: 'chats' | 'rooms') => page.locator(`[data-screen="${screen}"] [data-tour="rooms-list"]`)

test('Free chats sits right under Task in the sidebar and belongs to no tab', async ({ page }) => {
  await open(page, 'today')
  const y = async (screen: string) => (await side(page, screen).boundingBox())!.y
  expect(await y('tasks')).toBeLessThan(await y('chats'))
  expect(await y('chats')).toBeLessThan(await y('note'))
  await side(page, 'chats').click()
  await expect(page).toHaveURL(/#\/chats$/)
  await expect(side(page, 'chats')).toHaveAttribute('aria-current', 'page')
  await expect(tabs(page)).toHaveCount(0)
  await expect(chats(page).locator('[data-screen-head]')).toContainText('Free chats')
  await expect(chats(page).locator('[data-screen-head]')).toContainText('3 chats')
})

test('Free chats lists chats with no task and terminal sessions by day, Chatting lists task rooms only', async ({ page }) => {
  await open(page, 'chats')
  // 주제가 하나도 없으면 날짜로 묶는다
  const rows = list(page, 'chats').getByRole('button').filter({ hasText: /Claude|Gemini/ })
  await expect(rows).toHaveText([/Billing SQL question/, /acme\/web terminal session.*Terminal/, /Neo4j index question/])
  await expect(list(page, 'chats').getByText('Today')).toBeVisible()
  await expect(list(page, 'chats').getByText('Yesterday')).toBeVisible()
  await expect(chats(page).getByTestId('new-chat')).toBeVisible()
  await expect(chats(page).getByText('Pick a chat on the left, or start a new one.')).toBeVisible()

  await open(page, 'rooms')
  await expect(rooms(page).locator('[data-screen-head]')).toContainText('Chatting')
  await expect(rooms(page).locator('[data-screen-head]')).toContainText('4 rooms')
  await expect(list(page, 'rooms').getByText('Automate ad billing report')).toBeVisible()
  await expect(list(page, 'rooms').getByText('Campaign dashboard mockup')).toBeVisible()
  await expect(list(page, 'rooms').getByText('Billing SQL question')).toHaveCount(0)
  await expect(list(page, 'rooms').getByText('acme/web terminal session')).toHaveCount(0)
  await expect(rooms(page).getByTestId('new-chat')).toHaveCount(0)
  await expect(rooms(page).getByText('Write below and send: the room opens and the chat starts.')).toBeVisible()
  await expect(rooms(page).getByRole('button', { name: 'New chat' })).toHaveCount(0)
})

test('New chat starts a chat on the Free chats screen and it stays in that list', async ({ page }) => {
  await open(page, 'chats')
  await chats(page).getByTestId('new-chat').click()
  await expect(page).toHaveURL(/#\/chats\?session=S/)
  await expect(chats(page).locator('[data-screen-head]')).toContainText('4 chats')
  await expect(list(page, 'chats').locator('.bg-selected')).toHaveText(/Untitled chat/)
  const box = page.locator('[data-float] [data-float-composer] [data-rich-input]')
  await box.fill('What is the UTC cutoff?')
  await box.press('Enter')
  await expect(list(page, 'chats').locator('.bg-selected')).toHaveText(/What is the UTC cutoff\?/)
  await side(page, 'tasks').click()
  await tabs(page).filter({ hasText: 'Chatting' }).click()
  await expect(list(page, 'rooms').getByText('What is the UTC cutoff?')).toHaveCount(0)
})

test('an old address of a chat with no task opens on Free chats, and a task room chat goes to Chatting', async ({ page }) => {
  await open(page, 'rooms?session=S3005')
  await expect(page).toHaveURL(/#\/chats\?session=S3005$/)
  await expect(chats(page).getByRole('heading', { name: 'acme/web terminal session' })).toBeVisible()
  await expect(side(page, 'chats')).toHaveAttribute('aria-current', 'page')

  await open(page, 'chats?session=S3001')
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001$/)
  await expect(rooms(page).getByText('Task chat')).toBeVisible()
  await side(page, 'chats').click()
  await expect(page).toHaveURL(/#\/chats$/)
})

test('⌘K opens a chat with no task on Free chats and a task chat in its room', async ({ page }) => {
  await open(page, 'today')
  await expect(side(page, 'chats')).toBeVisible()
  await page.keyboard.press('Meta+k')
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByRole('combobox')).toBeFocused()
  await page.keyboard.type('Billing SQL')
  await dialog.getByRole('option', { name: /Billing SQL question/ }).click()
  await expect(page).toHaveURL(/#\/chats\?session=S3003&seq=\d+$/)
  await expect(chats(page).getByRole('heading', { name: 'Billing SQL question' })).toBeVisible()

  await page.keyboard.press('Meta+k')
  await expect(dialog.getByRole('combobox')).toBeFocused()
  await page.keyboard.type('Conversion pixel')
  await dialog.getByRole('group', { name: /^Chats/ }).getByRole('option', { name: /Conversion pixel fires twice/ }).click()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1006&session=S3004&seq=\d+$/)
})

test('the sidebar item reopens the picked chat, and deleting it returns to the list', async ({ page }) => {
  await open(page, 'chats')
  await list(page, 'chats').getByText('Neo4j index question').click()
  await expect(page).toHaveURL(/#\/chats\?session=S3006$/)
  await side(page, 'mail').click()
  await side(page, 'chats').click()
  await expect(page).toHaveURL(/#\/chats\?session=S3006$/)
  await chats(page).getByRole('button', { name: 'Menu' }).click()
  await page.getByRole('menuitem', { name: 'Delete' }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Delete' }).click()
  await expect(page).toHaveURL(/#\/chats$/)
  await expect(chats(page).locator('[data-screen-head]')).toContainText('2 chats')
})

test('an empty Free chats screen offers a new chat', async ({ page }) => {
  await open(page, 'chats', '?seed=empty')
  const none = chats(page).getByTestId('rooms-none')
  await expect(none).toContainText('Chats that aren’t tied to a task live here.')
  await expect(none.getByRole('button')).toHaveText(['New chat'])
})

test('the sidebar item reads 일반 대화 in Korean, the word Settings uses for that area', async ({ page }) => {
  await open(page, 'chats', '?lang=ko')
  await expect(page.getByTestId('nav-chats')).toHaveText('일반 대화')
  await expect(chats(page).locator('[data-screen-head]')).toContainText('일반 대화')
  await open(page, 'settings?tab=work', '?lang=ko')
  await expect(page.locator('[data-screen="settings"]').getByText('일반 대화', { exact: true }).first()).toBeVisible()
})
