// 할 일을 지우면 대화 · Run 까지 함께, Run 만 따로. 확인 창이 함께 지워지는 것을 말하고 되돌리기로 살아난다. 일반 대화는 목록의 줄에서 지운다
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const board = (page: Page) => page.frameLocator('[data-screen="tasks"] iframe')
const rooms = (page: Page) => page.locator('[data-screen="rooms"]')
const confirm = (page: Page) => page.getByRole('alertdialog')
const BILLING = 'Automate ad billing report — clean up daily aggregation query'
const undo = (page: Page) => page.locator('[data-sonner-toast]', { hasText: 'Deleted' }).getByRole('button', { name: /^Undo/ })
const chatList = (page: Page) => page.locator('[data-screen="chats"] [data-tour="rooms-list"]')
const chatRow = (page: Page, id: string) => chatList(page).locator(`[data-pane-drag="chat:${id}"]`)
const pane = (page: Page, id: string) => page.locator(`[data-pane="chat:${id}"]`)
const deleteFromRow = async (page: Page, id: string) => {
  await chatRow(page, id).hover()
  await chatRow(page, id).getByRole('button', { name: 'Delete', exact: true }).click()
}
const removed = async (page: Page) => {
  await confirm(page).getByRole('button', { name: 'Delete' }).click()
  await expect(confirm(page)).toHaveCount(0)
}

test.beforeEach(async ({ page }) => page.setViewportSize({ width: 1440, height: 900 }))

test('deleting a card on the board says what goes with it, and undo brings all of it back', async ({ page }) => {
  await page.goto(`${APP}/#/board`)
  const card = board(page).getByRole('button', { name: new RegExp(BILLING) })
  await card.getByRole('button', { name: 'Menu' }).click()
  await board(page).getByRole('menuitem', { name: 'Delete' }).click()
  const ask = board(page).getByRole('alertdialog')
  await expect(ask).toContainText('Its chat and 2 Runs are deleted too.')
  await expect(ask).toContainText('1 running Run will be stopped.')
  await ask.getByRole('button', { name: 'Delete' }).click()
  await expect(card).toHaveCount(0)

  await undo(page).click()
  await expect(card).toBeVisible()
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  await expect(rooms(page).getByTestId('run-card')).toHaveCount(2)
})

test('a deleted task leaves the task rooms with its chat and Runs', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  await expect(rooms(page).getByTestId('run-card')).toHaveCount(2)
  await page.locator('[data-task-actions]').getByRole('button', { name: 'Delete' }).click()
  await expect(confirm(page)).toContainText(BILLING)
  await expect(confirm(page)).toContainText('Its chat and 2 Runs are deleted too.')
  await removed(page)
  await expect(page).toHaveURL(/#\/rooms$/)
  await expect(rooms(page).getByText(BILLING)).toHaveCount(0)
  await undo(page).click()
  await expect(rooms(page).getByText(BILLING)).toBeVisible()
})

test('the confirmation leaves out what the task does not have', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1005`)
  await page.locator('[data-task-actions]').getByRole('button', { name: 'Delete' }).click()
  await expect(confirm(page)).toContainText('Draft onboarding checklist for new advertisers')
  await expect(confirm(page).getByTestId('delete-with')).toHaveCount(0)
  await confirm(page).getByRole('button', { name: 'Cancel' }).click()

  await page.goto(`${APP}/#/rooms?task=%23T1002`)
  await page.locator('[data-task-actions]').getByRole('button', { name: 'Delete' }).click()
  await expect(confirm(page).getByTestId('delete-with')).toHaveText('Its chat and 1 Run are deleted too. 1 running Run will be stopped.')
})

test('a chat that began as a general chat is not named and stays in the general chats', async ({ page }) => {
  await page.goto(`${APP}/?seed=linked#/rooms?task=%23T1003`)
  await page.locator('[data-task-actions]').getByRole('button', { name: 'Delete' }).click()
  await expect(confirm(page)).toContainText('Scope down Slack alert bot permissions')
  await expect(confirm(page).getByTestId('delete-with')).toHaveCount(0)
  await removed(page)
  await page.goto(`${APP}/?seed=linked#/chats`)
  await expect(page.locator('[data-screen="chats"]').getByText('Fill in the loan plan PDF').first()).toBeVisible()
})

test('Explorer deletes a task the same way and can undo it', async ({ page }) => {
  // Explorer 는 끝난 할 일을 보관함에서 지운다
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  await page.locator('[data-task-actions]').getByRole('button', { name: 'Move' }).click()
  await page.getByRole('menuitem', { name: 'Done' }).click()
  await page.goto(`${APP}/#/explorer?tab=archive`)
  const explorer = page.locator('[data-screen="explorer"]')
  const file = explorer.locator('[data-entry="task:T1001"]')
  await file.click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Delete for good' }).click()
  await expect(confirm(page)).toContainText('Its chat and 2 Runs are deleted too.')
  await removed(page)
  await expect(file).toHaveCount(0)
  await undo(page).click()
  await expect(file).toBeVisible()
})

test('a Run is deleted from its card; the task, the chat and the other Run stay', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  const cards = rooms(page).getByTestId('run-card')
  const billing = cards.filter({ hasText: 'daily ad billing aggregation query' })
  await billing.getByRole('button', { name: 'Delete Run' }).click()
  await expect(page).not.toHaveURL(/run=/)
  await expect(confirm(page)).toContainText('Delete this Run?')
  await expect(confirm(page)).toContainText('It is going, so it is stopped first.')
  await removed(page)
  await expect(cards).toHaveCount(1)
  await expect(cards).toContainText('Slack #ads-report')
  await expect(page.locator('[data-task-head]')).toContainText(BILLING)
  await expect(rooms(page).getByText('Where are we on the billing report automation?').first()).toBeVisible()

  await undo(page).click()
  await expect(cards).toHaveCount(2)
  await expect(billing).toContainText('Stopped')
})

test('deleting the open Run goes back to the list of Runs', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  const bench = page.locator('[data-pane="run:R4002"]')
  await bench.getByRole('button', { name: 'Delete Run' }).click()
  await expect(confirm(page)).toContainText('The task, its chat and the other Runs stay.')
  await expect(confirm(page)).not.toContainText('It is going')
  await removed(page)
  await expect(bench).toHaveCount(0)
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001$/)
  await expect(rooms(page).getByTestId('run-card')).toHaveCount(1)
  await undo(page).click()
  await expect(rooms(page).getByTestId('run-card')).toHaveCount(2)
})

test('a general chat is deleted from its row in the list, after asking', async ({ page }) => {
  await page.goto(`${APP}/#/chats`)
  const row = chatRow(page, 'S3003')
  await expect(row).toContainText('Billing SQL question')
  await expect(row.getByTestId('chat-delete')).toBeHidden()
  await row.focus()
  await expect(row.getByTestId('chat-delete')).toBeVisible()

  await deleteFromRow(page, 'S3003')
  await expect(page).not.toHaveURL(/session=/)
  await expect(confirm(page)).toContainText('Delete this chat?')
  await expect(confirm(page)).toContainText('Billing SQL question')
  await confirm(page).getByRole('button', { name: 'Cancel' }).click()
  await expect(row).toBeVisible()

  await deleteFromRow(page, 'S3003')
  await removed(page)
  await expect(row).toHaveCount(0)
  await expect(chatRow(page, 'S3006')).toContainText('Neo4j index question')
  await expect(chatRow(page, 'S3005')).toBeVisible()
})

test('deleting the open chat from the list leaves no chat picked', async ({ page }) => {
  await page.goto(`${APP}/#/chats?session=S3003`)
  await expect(pane(page, 'S3003')).toBeVisible()
  await deleteFromRow(page, 'S3003')
  await removed(page)
  await expect(page).toHaveURL(/#\/chats$/)
  await expect(pane(page, 'S3003')).toHaveCount(0)
  await expect(page.locator('[data-screen="chats"]')).toContainText('Pick a chat')
})

test('deleting one of the open panes from the list closes that pane and keeps the other', async ({ page }) => {
  await page.goto(`${APP}/?seed=topics#/chats?session=S3003`)
  await pane(page, 'S3003').getByTestId('pane-split').click()
  await page.getByRole('menuitem', { name: 'Neo4j index question' }).click()
  await expect(page).toHaveURL(/session=S3006/)
  await deleteFromRow(page, 'S3006')
  await removed(page)
  await expect(pane(page, 'S3006')).toHaveCount(0)
  await expect(pane(page, 'S3003')).toBeVisible()
  await expect(page).toHaveURL(/session=S3003/)
  await expect(chatRow(page, 'S3006')).toHaveCount(0)
})

test('a chat deleted from the list takes the jobs it handed over with it', async ({ page }) => {
  await page.goto(`${APP}/?seed=topics#/chats?session=S3010`)
  const topic = chatList(page).locator('[data-topic="TP1"]')
  await expect(pane(page, 'S3010')).toBeVisible()
  await expect(chatRow(page, 'S3010')).toBeVisible()
  await deleteFromRow(page, 'S3003')
  await removed(page)
  await expect(topic.getByTestId('delegated')).toHaveCount(0)
  await expect(chatRow(page, 'S3010')).toHaveCount(0)
  await expect(pane(page, 'S3010')).toHaveCount(0)
  await expect(page).toHaveURL(/#\/chats$/)
  await expect(chatRow(page, 'S3006')).toBeVisible()
})

test('a handed-over job is deleted from its own row; the chat that asked stays', async ({ page }) => {
  await page.goto(`${APP}/?seed=topics#/chats?session=S3010`)
  await deleteFromRow(page, 'S3011')
  await expect(confirm(page)).toContainText('Query cost')
  await removed(page)
  await expect(chatRow(page, 'S3011')).toHaveCount(0)
  await expect(chatRow(page, 'S3010')).toBeVisible()
  await expect(chatRow(page, 'S3003')).toBeVisible()
  await expect(page).toHaveURL(/session=S3010/)
})

test('task rooms have no delete in the list: a room goes when its task is deleted', async ({ page }) => {
  await page.goto(`${APP}/#/rooms`)
  const list = rooms(page).locator('[data-tour="rooms-list"]')
  await list.getByText(BILLING).hover()
  await expect(list.getByRole('button', { name: 'Delete', exact: true })).toHaveCount(0)
})
