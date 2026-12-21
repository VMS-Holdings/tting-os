// 작업 현황: 급한 것부터 묶인 목록과 그 자리에서 답하는 오른쪽 칸 (TNG-5553)
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803/?seed=topics'
const rows = (page: Page, group: string) => page.locator(`[data-work="${group}"]`)

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto(`${APP}#/today`)
  await page.getByTestId('live-work').click()
  await page.getByTestId('live-work-details').click()
  await expect(page).toHaveURL(/#\/work/)
  await expect(page.getByTestId('work-list')).toBeVisible()
})

test('groups come in order of urgency', async ({ page }) => {
  await expect(rows(page, 'mine').first()).toBeVisible()
  const order = await page.locator('[data-work]').evaluateAll((els) => els.map((e) => e.getAttribute('data-work')))
  const rank = ['mine', 'broken', 'done', 'working', 'seen']
  expect(order).toEqual([...order].sort((a, b) => rank.indexOf(a!) - rank.indexOf(b!)))
  expect(new Set(order).size).toBeGreaterThan(3)
})

test('an approval is answered in the right pane and leaves the group', async ({ page }) => {
  const mine = rows(page, 'mine').filter({ hasText: 'Plan names' })
  await mine.getByRole('button', { name: 'Read it' }).click()
  const detail = page.locator('[data-panel]#detail')
  await expect(detail).toContainText('#design')
  await detail.getByRole('button', { name: 'Allow', exact: true }).first().click()
  await expect(mine).toHaveCount(0)
})

test('my turn holds everything Today asks, and each row is settled in its own way', async ({ page }) => {
  const mine = rows(page, 'mine')
  await expect(mine.filter({ hasText: 'Mail draft' }).first()).toBeVisible()
  await expect(mine.last()).toContainText('to check')
  // 할 일이 있는 것은 그 자리에 열리고, 끝내면 줄이 사라진다
  const finish = mine.filter({ hasText: 'Finish this task?' })
  await finish.getByRole('button', { name: 'Open' }).click()
  await expect(page.locator('[data-panel]#detail').getByTestId('work-open')).toBeVisible()
  await finish.getByRole('button', { name: 'Done' }).click()
  await expect(finish).toHaveCount(0)
  // 할 일인지 정할 것은 글을 보고 정한다
  const unclear = mine.filter({ has: page.getByRole('button', { name: 'Not a task' }) }).first()
  await unclear.getByRole('button', { name: 'Not a task' }).click()
  await mine.filter({ hasText: 'Mail draft' }).first().getByRole('button', { name: 'Open' }).click()
  await expect(page).toHaveURL(/#\/mail/)
})

test('a finished job leaves the unseen group once it is checked', async ({ page }) => {
  const n = await rows(page, 'done').count()
  expect(n).toBeGreaterThan(0)
  await rows(page, 'done').first().getByRole('button', { name: 'Mark as seen' }).click()
  await expect(rows(page, 'done')).toHaveCount(n - 1)
})

test('the list has the focus on arrival, the arrow keys walk it, and the room opens from the detail', async ({ page }) => {
  await expect(rows(page, 'mine').first()).toBeVisible()
  await page.keyboard.press('ArrowDown')
  await expect(page.locator('[data-work]').first()).toBeFocused()
  await page.keyboard.press('ArrowDown')
  await expect(page.locator('[data-work]').nth(1)).toBeFocused()
  await page.keyboard.press('Enter')
  await page.getByTestId('work-open').click()
  await expect(page).toHaveURL(/#\/(rooms|chats)\?/)
})

test('opening finished work with Enter moves it to Seen and the keys go on from there', async ({ page }) => {
  const n = await rows(page, 'done').count()
  await rows(page, 'done').first().focus()
  await page.keyboard.press('Enter')
  await expect(rows(page, 'done')).toHaveCount(n - 1)
  await page.keyboard.press('ArrowDown')
  await expect(page.locator('[data-work]:focus')).toHaveCount(1)
})
