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

test('a pending approval is shown and goes away once answered', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  await expect(page.getByText('Approval needed')).toBeVisible()
  await page.getByRole('button', { name: 'Allow' }).click()
  await expect(page.getByText('Approval needed')).toBeHidden()
})

test('the open task room is listed and selected before its first message', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1008`)
  const list = page.locator('[data-tour="rooms-list"]')
  await expect(list.getByText('Measure Neo4j index rebuild time')).toBeVisible()
  await expect(list.locator('.bg-selected', { hasText: 'Measure Neo4j index rebuild time' })).toHaveCount(1)
})

test('continue in terminal copies the folder of that session', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?session=S3005`)
  await page.getByTestId('continue-terminal').click()
  await expect(page.getByText(/cd '\/Users\/alex\/Projects\/acme-web' && claude --resume/)).toBeVisible()
})
