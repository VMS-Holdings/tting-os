// 오늘 화면: 「내 차례」 · 오늘 할 일 · 일정, 처음 켰을 때의 「시작하기」, 빈 화면.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const open = (page: Page, hash: string, seed = '') => page.goto(`${APP}/${seed ? `?seed=${seed}` : ''}#/${hash}`)
const today = (page: Page) => page.frameLocator('[data-screen="today"] iframe')

test('My turn lists the same waiting work the heading does, plus mail, sign-in and requests', async ({ page }) => {
  await open(page, 'today')
  const turn = today(page).getByTestId('my-turn')
  await expect(turn.locator('[data-turn="approval"]')).toContainText('Automate ad billing report')
  await expect(turn.locator('[data-turn="approval"]')).toContainText('Approval · Start a new Run')
  const waiting = turn.locator('[data-turn="approval"], [data-turn="question"], [data-turn="result"]')
  await expect(waiting).toHaveCount(3)
  await expect(turn.locator('[data-turn="finish"]')).toContainText('Finish this task?')
  await expect(turn.locator('[data-turn="mail"]').first()).toContainText('Mail draft · to Mina Park · written by AI')

  // 다섯 줄 뒤는 더보기로 (heading 의 작업 목록과 같다)
  await expect(turn.locator('[data-turn]:not([data-turn="knowledge"])')).toHaveCount(5)
  await expect(today(page).getByTestId('my-turn-more')).toHaveText('3 more')
  await today(page).getByTestId('my-turn-more').click()
  await expect(turn.locator('[data-turn="reauth"]')).toContainText('Linear')
  await expect(turn.locator('[data-turn="request"]')).toContainText('Request · Slack')

  await page.getByTestId('live-work').click()
  await expect(page.getByTestId('live-work-list').locator('[data-live]:not([data-live="working"])')).toHaveCount(3)
})

test('an approval is not answered on Today: the row only opens its room', async ({ page }) => {
  await open(page, 'today')
  const row = today(page).locator('[data-turn="approval"]')
  await expect(row.getByRole('button')).toHaveText(['Open'])
  await row.getByRole('button', { name: 'Open' }).click()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001/)
})

test('the finish question keeps Done and close on its row', async ({ page }) => {
  await open(page, 'today')
  const row = today(page).locator('[data-turn="finish"]')
  await row.getByRole('button', { name: 'Close' }).click()
  await expect(row).toHaveCount(0)
  await page.reload()
  await today(page).locator('[data-turn="finish"]').getByRole('button', { name: 'Done' }).click()
  await expect(today(page).locator('[data-turn="finish"]')).toHaveCount(0)
  await expect(page.getByText('Marked done')).toBeVisible()
})

test('a hundred pieces of knowledge stay one line in My turn and five in their own list', async ({ page }) => {
  await open(page, 'today', 'many')
  const row = today(page).locator('[data-turn="knowledge"]')
  await expect(row).toContainText('102 pieces of knowledge to check')
  await expect(row).toContainText('Candidates 100 · Conflicts 2')
  const list = today(page).getByTestId('today-check')
  await expect(list.locator('[data-check]')).toHaveCount(5)
  await expect(today(page).getByTestId('today-check-more')).toHaveText('97 more')
  await today(page).getByTestId('today-check-more').click()
  await expect(list.locator('[data-check]')).toHaveCount(25)
  await list.locator('[data-check="candidate"]').first().getByRole('button', { name: 'Correct' }).click()
  await expect(row).toContainText('101 pieces of knowledge to check')
})

test("today's tasks put what is due first and show what each one waits for", async ({ page }) => {
  await open(page, 'today')
  const rows = today(page).getByTestId('today-todo').getByRole('button')
  await expect(rows.first()).toContainText('Scope down Slack alert bot permissions')
  await expect(rows.first()).toContainText('Due Today')
  await expect(rows.nth(1)).toContainText('ads-billing')
  await expect(rows.nth(1).locator('[data-live="approval"]')).toBeVisible()
  await expect(today(page).locator('[data-tour="board"]')).toHaveCount(0)
  await rows.nth(1).click()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001$/)
})

test('the schedule shows the events collected for today', async ({ page }) => {
  await open(page, 'today')
  const agenda = today(page).getByTestId('today-agenda')
  await expect(agenda.locator('time')).toHaveText(['10:30', '14:00', '17:00'])
  await expect(agenda).toContainText('Sarah Brooks, Mike Jensen · Room 3F')
  await expect(today(page).getByTestId('today-waiting')).toContainText('Reply from partner contact')
})

test('a first run shows four steps, follows what is really done, and closes for good', async ({ page }) => {
  await open(page, 'today', 'empty')
  const start = today(page).getByTestId('getting-started')
  await expect(start).toContainText('1 / 4')
  await expect(start.locator('[data-step]')).toHaveCount(4)
  await expect(start.locator('[data-step="model"]')).toHaveAttribute('data-done', 'true')
  await expect(start.locator('[data-step="model"]')).toContainText('Found Claude Code signed in')
  await expect(today(page).getByTestId('my-turn')).toHaveCount(0)
  await expect(page.getByTestId('usage-rings')).toHaveCount(0)

  await start.locator('[data-step="connect"]').getByRole('button', { name: 'Connect' }).click()
  await expect(page).toHaveURL(/#\/settings\?tab=connections$/)
  // 칸에서 연 설정도 Esc 로 돌아온다 (초점이 가려진 칸에 남지 않는다)
  await page.keyboard.press('Escape')
  await expect(page).toHaveURL(/#\/today$/)
  await start.locator('[data-step="folder"]').getByRole('button', { name: 'Pick a folder' }).click()
  await expect(page.getByRole('radiogroup', { name: 'Views' }).getByRole('radio', { name: 'Explorer' })).toBeChecked()
  await page.getByTestId('nav-today').click()

  await start.locator('[data-step="task"]').getByRole('button', { name: 'Write' }).click()
  const title = page.locator('[data-float-composer] textarea')
  await expect(title).toBeFocused()
  await title.fill('Draft the launch plan')
  await page.keyboard.press('Enter')
  await expect(start).toContainText('2 / 4')
  await expect(start.locator('[data-step="task"]')).toHaveAttribute('data-done', 'true')
  await expect(today(page).getByTestId('today-todo')).toContainText('Draft the launch plan')

  await start.getByRole('button', { name: 'Close Get started' }).click()
  await expect(start).toHaveCount(0)
  await today(page).getByTestId('today-agenda').getByRole('button', { name: 'Connect a calendar' }).click()
  await expect(page).toHaveURL(/#\/settings\?tab=connections$/)
})

test('empty Task and Chatting screens say what to do with one button', async ({ page }) => {
  await open(page, 'tasks', 'empty')
  const none = page.frameLocator('[data-screen="tasks"] iframe').getByTestId('tasks-none')
  await expect(none).toContainText('Write a task and it shows up here by status.')
  await expect(none.getByRole('button')).toHaveText(['Write your first task'])
  await none.getByRole('button').click()
  await expect(page.locator('[data-float-composer] textarea')).toBeFocused()

  await open(page, 'rooms', 'empty')
  const rooms = page.getByTestId('rooms-none')
  await expect(rooms).toContainText('Every task gets a room where you talk with AI.')
  await expect(rooms.getByRole('button')).toHaveText(['Write your first task'])
  await rooms.getByRole('button').click()
  await expect(page.locator('[data-float-composer] textarea')).toBeFocused()
})

test('the tutorial points at today’s tasks, at My turn and then at the floating input', async ({ page }) => {
  await page.goto(`${APP}/?tour=1#/today`)
  await expect(page.getByRole('dialog').getByText('Here are today\'s tasks, what waits for your answer', { exact: false })).toBeVisible()
  await expect(page.locator('[data-tour-overlay] .outline-accent')).toHaveCount(1)
  await page.keyboard.press('ArrowRight')
  await expect(page.getByRole('dialog').getByText('Everything that waits for your answer is in this one list')).toBeVisible()
  await expect(page.locator('[data-tour-overlay] .outline-accent')).toHaveCount(1)
  await page.keyboard.press('ArrowRight')
  await expect(page.getByRole('dialog').getByText('pick a model and press Enter', { exact: false })).toBeVisible()
  await expect(page.locator('[data-tour-overlay] .outline-accent')).toHaveCount(1)
})
