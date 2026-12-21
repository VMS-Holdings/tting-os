// LINE · WhatsApp · Apple 메시지: 읽기만 한다. 전체 디스크 접근 하나만 묻고, 할 일이나 보내기는 고르지 않는다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const service = (page: Page, id: string) => page.locator(`[data-service="${id}"]`)
// `line` 이 `linear` 에 걸리지 않게 앱 이름을 끝까지 견준다
const connection = (page: Page, id: string) => page.locator(`[data-connection="${id}"], [data-connection^="${id}_"]`)

test('Apple Messages connects with Full Disk Access alone and only reads', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  const row = service(page, 'apple_messages')
  await expect(row).toContainText('Reads text messages and iMessages on this computer')
  await row.getByRole('button', { name: 'Connect' }).click()
  await expect(row.getByRole('listitem')).toHaveCount(2)
  await expect(row.getByRole('checkbox')).toHaveCount(0)
  await expect(row.getByRole('button', { name: 'Connect' })).toBeDisabled()
  await expect(row).toContainText('Needed to read the chats that Apple Messages keeps on this computer.')
  await row.getByRole('button', { name: 'Open System Settings' }).click()
  await row.getByRole('button', { name: 'Connect' }).click()

  const done = connection(page, 'apple_messages')
  await expect(done).toContainText('alex@acme.test · this computer')
  await expect(done).toContainText('turn on Text Message Forwarding')
  await expect(done.getByRole('switch')).toHaveCount(0)
  await expect(page.locator('[data-task-mcp*="apple_messages"]')).toHaveCount(0)
  await done.getByRole('button', { name: 'Menu' }).click()
  await page.getByRole('menuitem', { name: 'Disconnect' }).click()
  await expect(page.getByRole('alertdialog')).toContainText('The app stops reading Apple Messages.')
})

for (const [id, name, reads] of [
  ['whatsapp', 'WhatsApp', 'Only reads chats, without marking them as read'],
  ['line', 'LINE', 'Collects the notifications that arrive after you connect.'],
] as const)
  test(`${name} connects once the permission is on and the app is open`, async ({ page }) => {
    await page.goto(`${APP}/#/settings?tab=connections`)
    const row = service(page, id)
    await row.getByRole('button', { name: 'Connect' }).click()
    await row.getByRole('button', { name: 'Open System Settings' }).click()
    await row.getByRole('button', { name: `Open ${name}` }).click()
    await row.getByRole('button', { name: 'Connect' }).click()
    await expect(connection(page, id)).toContainText(reads)
  })
