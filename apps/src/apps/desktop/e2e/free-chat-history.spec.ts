// 일반 대화 기록: 대화 중에 할 일이 생겨 할 일에 붙은 대화도 일반 대화 목록에 남고, 다시 열면 기록이 그대로 보인다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const open = (page: Page, hash: string) => page.goto(`${APP}/?seed=linked#/${hash}`)
const side = (page: Page, screen: string) => page.getByRole('navigation', { name: 'Main navigation' }).getByTestId(`nav-${screen}`)
const tabs = (page: Page) => page.getByRole('radiogroup', { name: 'Views' }).getByRole('radio')
const chats = (page: Page) => page.locator('[data-screen="chats"]')
const list = (page: Page, screen: 'chats' | 'rooms') => page.locator(`[data-screen="${screen}"] [data-tour="rooms-list"]`)

const LINKED = 'Fill in the loan plan PDF'
const FIRST = 'Fill in the loan plan form and save it as a PDF.'
const LAST = 'The PDF is saved under out/loan-plan.pdf.'

test('a free chat that made a task stays in Free chats under its own first message', async ({ page }) => {
  await open(page, 'chats')
  await expect(chats(page).locator('[data-screen-head]')).toContainText('4 chats')
  const row = list(page, 'chats').getByRole('button', { name: new RegExp(LINKED) })
  await expect(row).toBeVisible()
  await expect(row).toContainText('Task: Scope down Slack alert bot permissions')
  await expect(row).not.toContainText('#T1003')
})

test('opening it shows the whole conversation in place, with a way to its task', async ({ page }) => {
  await open(page, 'chats')
  await list(page, 'chats').getByRole('button', { name: new RegExp(LINKED) }).click()
  await expect(page).toHaveURL(/#\/chats\?session=S3007$/)
  await expect(chats(page).getByRole('heading', { name: LINKED })).toBeVisible()
  await expect(chats(page).getByText(FIRST)).toBeVisible()
  await expect(chats(page).getByText(LAST)).toBeVisible()
  // 할 일 방으로 옮겨 가지 않는다
  await page.waitForTimeout(300)
  await expect(page).toHaveURL(/#\/chats\?session=S3007$/)

  const link = chats(page).getByTestId('chat-task-link')
  await expect(link).toHaveText(/^Scope down Slack alert bot permissions/)
  await link.hover()
  await expect(page.getByRole('tooltip')).toHaveText('Open the task')
  await link.click()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1003$/)
})

test('going to another screen and back reopens the same conversation', async ({ page }) => {
  await open(page, 'chats?session=S3007')
  await expect(chats(page).getByText(LAST)).toBeVisible()
  await side(page, 'mail').click()
  await side(page, 'chats').click()
  await expect(page).toHaveURL(/#\/chats\?session=S3007$/)
  await expect(chats(page).getByText(FIRST)).toBeVisible()
})

test('after a restart, Free chats reopens the last conversation', async ({ page }) => {
  await open(page, 'chats')
  await list(page, 'chats').getByRole('button', { name: new RegExp(LINKED) }).click()
  await expect(chats(page).getByText(LAST)).toBeVisible()
  await open(page, 'today')
  await page.reload()
  await side(page, 'chats').click()
  await expect(page).toHaveURL(/#\/chats\?session=S3007$/)
  await expect(chats(page).getByText(FIRST)).toBeVisible()
})

test('the task room in Chatting is unchanged: it is still that task’s room', async ({ page }) => {
  await open(page, 'today')
  await side(page, 'tasks').click()
  await tabs(page).filter({ hasText: 'Chatting' }).click()
  await expect(list(page, 'rooms').getByText('Scope down Slack alert bot permissions')).toBeVisible()
  await expect(list(page, 'rooms').getByText(LINKED)).toHaveCount(0)
})

test('an old address of a plain task room chat still goes to Chatting', async ({ page }) => {
  await open(page, 'chats?session=S3001')
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001$/)
})
