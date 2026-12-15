import { expect, test } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'

test('the bell counts unread notices; opening one goes to its screen and reads it', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  const bell = page.getByTestId('notices')
  await expect(page.getByTestId('notices-unread')).toHaveText('3')
  await bell.click()
  const list = page.getByTestId('notices-list')
  await expect(list.locator('[data-notice]')).toHaveCount(4)
  await expect(list.locator('[data-read="false"]')).toHaveCount(3)
  await expect(list.locator('[data-notice="approval"]')).toContainText('run_request is waiting for your approval')
  await list.locator('[data-notice="mail"]').click()
  await expect(page).toHaveURL(/#\/mail$/)
  await expect(list).toBeHidden()
  await expect(page.getByTestId('notices-unread')).toHaveText('2')
})

test('mark all read clears the count, and the settings link opens Notifications', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  await page.getByTestId('notices').click()
  await page.getByTestId('notices-read-all').click()
  await expect(page.getByTestId('notices-unread')).toHaveCount(0)
  await expect(page.getByTestId('notices-list').locator('[data-read="false"]')).toHaveCount(0)
  await expect(page.getByTestId('notices-read-all')).toBeDisabled()
  await page.getByTestId('notices-list').getByRole('button', { name: 'Notification settings' }).click()
  await expect(page).toHaveURL(/#\/settings\?tab=notifications/)
  await expect(page.getByRole('heading', { name: 'Notifications' })).toBeVisible()
})

test('each kind has an app switch and an OS switch, and quiet hours unlock their times', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=notifications`)
  const rows = page.locator('[data-notice-kind]')
  await expect(rows).toHaveCount(7)
  const mailOs = page.getByRole('switch', { name: 'Mail drafts · macOS notification' })
  await expect(mailOs).not.toBeChecked()
  await expect(page.getByRole('switch', { name: 'Mail drafts · In the app' })).toBeChecked()
  await mailOs.click()
  await expect(mailOs).toBeChecked()

  const from = page.getByLabel('From')
  await expect(from).toBeDisabled()
  await expect(from).toHaveValue('21:00')
  await page.locator('#quiet-hours').click()
  await expect(from).toBeEnabled()
  await expect(page.getByLabel('Until')).toHaveValue('08:00')
})
