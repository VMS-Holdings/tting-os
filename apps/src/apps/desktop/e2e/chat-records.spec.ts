import { expect, test } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'

test('run steps show their name and what they did', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4001`)
  const step = page.getByRole('button', { name: /Bash\s*cargo test -p settlement/ })
  await step.click()
  await expect(page.getByText('running 12 tests')).toBeVisible()
  await page.getByRole('button', { name: /Edit\s*sql\/daily_settlement/ }).click()
  await expect(page.getByText('SELECT DISTINCT ON', { exact: false })).toBeVisible()
})

test('a pending approval says what is asked in plain words, keeps the raw request folded, and goes away once answered', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  const card = page.locator('[data-approval]')
  await expect(card.getByText('Start a new Run?')).toBeVisible()
  await expect(card.getByRole('button', { name: 'Allow' })).toBeInViewport({ ratio: 1 })
  await expect(card.locator('dd', { hasText: 'Add weekly billing rollup view — Mon–Sun, migration + tests + PR' })).toBeVisible()
  await expect(card.locator('dd', { hasText: 'Developer' })).toBeVisible()
  await expect(card.locator('pre')).toBeHidden()
  await card.getByText('Show the raw request').click()
  await expect(card.locator('pre')).toContainText('"task": "#T1001"')
  await expect(card.getByText('run_request', { exact: true })).toBeVisible()
  await card.getByRole('button', { name: 'Allow' }).click()
  await expect(card).toHaveCount(0)
})

test('a plugin tool asks with the words the plugin wrote, line by line', async ({ page }) => {
  await page.goto(`${APP}/?seed=plugin-tools#/rooms?session=S3801`)
  const card = page.locator('[data-approval]')
  await expect(card.getByText('송장 2건을 쇼핑몰로 보낼까요?')).toBeVisible()
  await expect(card.getByText('쇼핑몰', { exact: true }).first()).toBeVisible()
  const orders = card.locator('dd', { hasText: '#20421' })
  await expect(orders).toContainText('6012-3344-5567')
  expect((await orders.innerText()).split('\n')).toHaveLength(2)
  await expect(card.locator('pre')).toBeHidden()
  await card.getByRole('button', { name: 'Allow' }).click()
  await expect(card).toHaveCount(0)
})

test('ids nobody can read are not shown: the session id of a task chat and long task refs', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  await expect(page.getByText('Task chat')).toBeVisible()
  await expect(page.getByText('S3001', { exact: true })).toHaveCount(0)
  await expect(page.locator('[data-screen="rooms"]').getByText('#T1001').first()).toBeVisible()
})

test('an error without its own wording says what happened and what to do', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T9999`)
  await expect(page.locator('[data-screen="rooms"]').getByText(/could not be found\. It may have been deleted or moved/)).toBeVisible()
  await expect(page.getByText('not found: task', { exact: false })).toHaveCount(0)
})

test('the open task room is listed and selected before its first message', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1008`)
  const list = page.locator('[data-tour="rooms-list"]')
  await expect(list.getByText('Measure Neo4j index rebuild time')).toBeVisible()
  await expect(list.locator('.bg-selected', { hasText: 'Measure Neo4j index rebuild time' })).toHaveCount(1)
})

test('continue in terminal copies the folder of that session', async ({ page }) => {
  await page.goto(`${APP}/#/chats?session=S3005`)
  await page.getByTestId('continue-terminal').click()
  await expect(page.getByText(/cd '\/Users\/alex\/Projects\/acme-web' && claude --resume/)).toBeVisible()
})
