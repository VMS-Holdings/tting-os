// 승인 · 결과 확인을 기다리는 할 일은 저장된 상태와 상관없이 모든 화면에서 「검토」에 있고, 답하면 원래 자리로 돌아간다
import { expect, test, type Locator, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803/?seed=waiting'
const open = (page: Page, hash: string) => page.goto(`${APP}#/${hash}`)
/** 자료를 다시 만들지 않고 화면만 옮긴다 */
const go = (page: Page, hash: string) => page.evaluate((h) => void (location.hash = `#/${h}`), hash)
const frame = (page: Page, screen: string) => page.frameLocator(`[data-screen="${screen}"] iframe`)
const room = (page: Page, title: string) =>
  page.locator('[data-screen="rooms"] [data-tour="rooms-list"] section').filter({ has: page.locator('h2').getByText(title, { exact: true }) })
const column = (page: Page, status: string) => frame(page, 'tasks').locator('section').filter({ has: page.locator(`h3 [data-status="${status}"]`) })
const toast = (page: Page) => page.getByText(/stays in “In Review” while it waits for you/)

const APPROVAL = 'Scope down Slack alert bot permissions'
const DRAFT = 'Share agency API key rotation schedule'
const QUESTION = 'Draft onboarding checklist'
const BOTH = 'Reproduce retargeting segment size miscount'
const RUNNING = 'Automate ad billing report'
const DONE = 'Add index for billing query'
const WAITING = [APPROVAL, DRAFT, BOTH, RUNNING]

const has = async (l: Locator, titles: string[], yes = true) => {
  for (const x of titles) await expect(l.getByText(x)).toHaveCount(yes ? 1 : 0)
}
const count = async (page: Page, name: RegExp) => {
  await page.locator('[data-tasks-bar]').getByRole('button', { name: 'Status' }).click()
  const text = await page.getByRole('menuitemradio', { name }).innerText()
  await page.keyboard.press('Escape')
  return Number(text.match(/\d+/)![0])
}

test.beforeEach(async ({ page }) => page.setViewportSize({ width: 1600, height: 1000 }))

test('tasks that wait for my approval or my review sit in In Review on every screen; questions and finished tasks stay', async ({ page }) => {
  await open(page, 'rooms')
  await has(room(page, 'In Review'), WAITING)
  await has(room(page, 'Todo'), [QUESTION])
  await has(room(page, 'Todo'), [APPROVAL, DRAFT], false)
  await has(room(page, 'Done'), [DONE])
  await expect(room(page, 'In Review').getByRole('button').filter({ hasText: APPROVAL }).locator('[data-status]')).toHaveAttribute('data-status', 'in_review')

  await go(page, 'board')
  await has(column(page, 'in_review'), WAITING)
  await has(column(page, 'todo'), [QUESTION])
  await has(column(page, 'todo'), [APPROVAL, DRAFT], false)
  await has(column(page, 'in_progress'), [BOTH, RUNNING], false)
  await has(column(page, 'done'), [DONE])
  // 거르기의 개수와 칸의 카드 수가 같다
  for (const [status, name] of [['in_review', /In Review/], ['todo', /Todo/], ['in_progress', /In Progress/]] as const)
    expect(await count(page, name)).toBe(await column(page, status).locator('[role="button"][data-pane-drag]').count())

  await go(page, 'people')
  const stat = (label: string) => frame(page, 'people').getByText(label, { exact: true }).first().locator('..')
  await expect(stat('Review')).toContainText('3')

  await go(page, 'explorer')
  const active = page.locator('[data-screen="explorer"] [data-entry="group:active"]').first()
  await active.dblclick()
  await expect(page.locator('[data-screen="explorer"] [data-entry="task:T1003"]')).toContainText('Needs approval')
})

test('answering puts the task back where it was: approval in the chat, draft in the Run', async ({ page }) => {
  await open(page, 'rooms?task=%23T1003')
  const head = page.locator('[data-screen="rooms"] [data-task-head] [data-status]').first()
  await expect(head).toHaveAttribute('data-status', 'in_review')
  await page.locator('[data-approval]').getByRole('button', { name: 'Allow', exact: true }).click()
  await expect(head).toHaveAttribute('data-status', 'todo')
  await has(room(page, 'Todo'), [APPROVAL])
  await has(room(page, 'In Review'), [APPROVAL], false)

  await go(page, 'rooms?task=%23T1014&run=R4301')
  await page.getByTestId('run-composer').locator('[data-rich-input]').click()
  await page.keyboard.type('Shorten it')
  await page.keyboard.press('Enter')
  await has(room(page, 'Todo'), [DRAFT])

  await go(page, 'board')
  await has(column(page, 'todo'), [APPROVAL, DRAFT])
  await has(column(page, 'in_review'), [APPROVAL, DRAFT], false)
})

test('dragging a waiting card says where it will go, and Done takes it right away', async ({ page }) => {
  await open(page, 'board')
  const card = (status: string, title: string) => column(page, status).getByRole('button', { name: new RegExp(title) })
  // 저장된 상태와 같은 칸: 바뀌는 것은 없지만 까닭을 말한다
  await card('in_review', APPROVAL).dragTo(column(page, 'todo'))
  await expect(toast(page).filter({ hasText: 'Todo' })).toBeVisible()
  await expect(card('in_review', APPROVAL)).toBeVisible()

  await card('in_review', APPROVAL).dragTo(column(page, 'in_progress'))
  await expect(toast(page).filter({ hasText: 'In Progress' })).toBeVisible()
  await expect(card('in_review', APPROVAL)).toBeVisible()
  await go(page, 'rooms?task=%23T1003')
  await page.locator('[data-approval]').getByRole('button', { name: 'Allow', exact: true }).click()
  await go(page, 'board')
  await expect(card('in_progress', APPROVAL)).toBeVisible()

  await card('in_review', DRAFT).dragTo(column(page, 'done'))
  await expect(card('done', DRAFT)).toBeVisible()
})

test('the status strip of the list view answers the same way', async ({ page }) => {
  await open(page, 'tasks?key=window.list')
  const list = frame(page, 'tasks')
  const row = list.locator('[data-pane-drag]', { hasText: APPROVAL })
  // 떠 있는 입력칸 뒤에 가려지지 않게 가운데로 올린다
  await row.evaluate((el) => el.scrollIntoView({ block: 'center' }))
  const from = (await row.boundingBox())!
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2)
  await page.mouse.down()
  await page.mouse.move(from.x + from.width / 2 + 20, from.y + from.height / 2 - 20, { steps: 4 })
  const to = (await page.locator('[data-drop-status="todo"]').boundingBox())!
  await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 8 })
  await page.mouse.up()
  await expect(toast(page).filter({ hasText: 'Todo' })).toBeVisible()
  await expect(list.locator('section', { has: page.getByRole('heading', { name: 'In Review' }) }).getByText(APPROVAL)).toBeVisible()
})
