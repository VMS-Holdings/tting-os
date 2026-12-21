// Teams: 읽기에는 전체 디스크 접근만 있으면 되고, 보내기에만 손쉬운 사용이 필요하다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const service = (page: Page) => page.locator('[data-service="teams"]')
const connection = (page: Page) => page.locator('[data-connection^="teams"]')
const turns = (page: Page) => page.frameLocator('[data-screen="today"] iframe').locator('[data-turn="message"]')

test('Teams connects with Full Disk Access alone, and asks for Accessibility only to send', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  await service(page).getByRole('button', { name: 'Connect' }).click()
  const step = (name: string) => service(page).getByRole('listitem').filter({ hasText: name })
  await expect(step('Full Disk Access')).toHaveAttribute('data-done', 'false')
  await expect(step('Accessibility')).toContainText('Optional')
  await expect(service(page).getByRole('button', { name: 'Connect' })).toBeDisabled()
  await step('Full Disk Access').getByRole('button', { name: 'Open System Settings' }).click()
  await expect(step('Full Disk Access')).toHaveAttribute('data-done', 'true')
  await service(page).getByRole('button', { name: 'Open Microsoft Teams' }).click()
  await expect(service(page).getByRole('checkbox', { name: 'Show as tasks' })).toBeChecked()
  await expect(service(page).getByRole('checkbox', { name: 'Send messages' })).toBeChecked()
  await service(page).getByRole('button', { name: 'Connect' }).click()

  const row = connection(page)
  await expect(row).toContainText('alex@acme.test · this computer')
  await expect(row).toContainText('without marking them as read')
  await expect(row.getByLabel('Open chats to read them')).toHaveCount(0)
  await expect(row.getByLabel('Send messages')).toBeChecked()
  // 보낼 때 쓰는 허락은 보내기를 켠 동안에만 묻는다
  await expect(row).toContainText('Needed to send messages.')
  await row.getByRole('button', { name: 'Open System Settings' }).click()
  await expect(row).not.toContainText('Needed to send messages.')
  await expect(page.locator('[data-task-mcp*="teams"]')).toContainText('group and channel messages that mention you')

  await row.getByRole('button', { name: 'Menu' }).click()
  await page.getByRole('menuitem', { name: 'Disconnect' }).click()
  await expect(page.getByRole('alertdialog')).toContainText('The app stops reading and sending in Microsoft Teams.')
})

test('a Teams message waits on Today and says why it could not be sent', async ({ page }) => {
  await page.goto(`${APP}/?seed=teams#/today`)
  await page.frameLocator('[data-screen="today"] iframe').getByTestId('my-turn-more').click()
  await expect(turns(page)).toHaveCount(2)
  const first = turns(page).filter({ hasText: 'shared folder' })
  await expect(first).toContainText('Teams message · To: Mina Park · written by AI')
  await first.getByRole('button', { name: 'Open' }).click()
  const dialog = page.getByTestId('waiting-message')
  await expect(dialog).toContainText('Could you look at page 3 before Friday?')
  await dialog.getByRole('button', { name: 'Send' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(turns(page)).toHaveCount(1)

  await page.goto(`${APP}/?seed=teams#/today?key=T2`)
  await page.reload()
  await expect(dialog).toContainText('Sending on Teams needs the Accessibility permission.')
})
