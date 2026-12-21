// Slack: 내 워크스페이스에 만든 앱의 Client ID 로 연결하고, 보낼 글은 오늘 화면에서 확인해야 나간다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const CLIENT_ID = '1234567890123.1234567890123'
const service = (page: Page) => page.locator('[data-service="slack.messenger"]')
const connection = (page: Page) => page.locator('[data-connection^="slack"]')

test('the Slack window walks through making the app, and takes only a Client ID', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  await service(page).getByRole('button', { name: 'Add account' }).click()
  const dialog = page.getByRole('dialog', { name: 'Connect Slack' })
  await expect(dialog.getByRole('listitem')).toHaveCount(3)
  await expect(dialog.getByRole('button', { name: 'Create Slack app' })).toBeVisible()
  await expect(dialog.getByRole('img')).toHaveCount(0)
  await dialog.getByRole('button', { name: 'See pictures' }).click()
  await expect(dialog.getByRole('img')).toHaveCount(5)
  await dialog.getByRole('button', { name: 'Hide pictures' }).click()
  await expect(dialog.getByRole('img')).toHaveCount(0)

  const signIn = dialog.getByRole('button', { name: 'Sign in with browser' })
  const field = dialog.getByLabel('Client ID')
  await expect(signIn).toBeDisabled()
  for (const wrong of ['A0000000000', '0123456789abcdef0123456789abcdef']) {
    await field.fill(wrong)
    await expect(signIn).toBeDisabled()
  }
  await field.fill(` ${CLIENT_ID} `)
  await expect(dialog.getByRole('checkbox', { name: 'Show as tasks' })).toBeChecked()
  await expect(dialog.getByRole('checkbox', { name: 'Send messages' })).toBeChecked()
  await signIn.click()
  await expect(page.getByText('Finish signing in in your browser.')).toBeVisible()

  const row = connection(page)
  await expect(row).toBeVisible()
  await expect(row.getByLabel('Send messages')).toBeChecked()
  // 같은 워크스페이스의 동료에게 줄 값
  await expect(row).toContainText(`Client ID${CLIENT_ID}`)
  await expect(page.locator('[data-task-mcp*="slack"]')).toContainText('Messages that mention you')
})

test('a Slack message goes out only after its whole text is shown and confirmed', async ({ page }) => {
  await page.goto(`${APP}/?seed=slack#/today`)
  const turns = page.frameLocator('[data-screen="today"] iframe').locator('[data-turn="message"]')
  await page.frameLocator('[data-screen="today"] iframe').getByTestId('my-turn-more').click()
  await expect(turns).toHaveCount(1)
  await expect(turns).toContainText('Slack message · To: #ads-billing · written by AI')
  await turns.getByRole('button', { name: 'Open' }).click()
  const dialog = page.getByTestId('waiting-message')
  await expect(dialog).toContainText('Send this message on Slack?')
  await expect(dialog).toContainText('Please check the report again.')
  await dialog.getByRole('button', { name: 'Send' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(turns).toHaveCount(0)
})

test('the Slack guide shows every step in the docs', async ({ page }) => {
  await page.goto(`${APP}/#/help?tab=docs&doc=slack`)
  await expect(page.getByRole('heading', { name: 'Connect Slack' })).toBeVisible()
  await expect(page.locator('figure img')).toHaveCount(5)
})
