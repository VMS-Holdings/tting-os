// 카카오톡: 허락과 로그인이 되면 연결하고, 보낼 글은 오늘 화면에서 전체를 보고 눌러야 나간다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const service = (page: Page) => page.locator('[data-service="kakaotalk"]')
const connection = (page: Page) => page.locator('[data-connection^="kakaotalk"]')
const turns = (page: Page) => page.frameLocator('[data-screen="today"] iframe').locator('[data-turn="message"]')

test('KakaoTalk can be connected once the permission and the sign-in are there', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  await expect(connection(page)).toHaveCount(0)
  await service(page).getByRole('button', { name: 'Connect' }).click()
  const step = (name: string) => service(page).getByRole('listitem').filter({ hasText: name })
  await expect(step('Accessibility')).toHaveAttribute('data-done', 'false')
  await expect(step('Full Disk Access')).toContainText('Optional')

  await step('Accessibility').getByRole('button', { name: 'Open System Settings' }).click()
  await expect(step('Accessibility')).toHaveAttribute('data-done', 'true')
  await expect(service(page)).toContainText('any other computer is signed out')
  await expect(service(page).getByRole('button', { name: 'Connect' })).toBeDisabled()
  await service(page).getByRole('button', { name: 'Open KakaoTalk' }).click()
  // 다른 연결처럼 할 일로 보기와 쓰기를 켠 채 시작한다
  await expect(service(page).getByRole('checkbox', { name: 'Show as tasks' })).toBeChecked()
  await expect(service(page).getByRole('checkbox', { name: 'Send messages' })).toBeChecked()
  await service(page).getByRole('checkbox', { name: 'Send messages' }).click()
  await service(page).getByRole('button', { name: 'Connect' }).click()

  const row = connection(page)
  await expect(row).toContainText('Alex Morgan · this computer')
  await expect(service(page).getByRole('button')).toHaveCount(0)
  // 방을 열면 상대에게 읽음으로 보이므로 꺼 둔 채 시작한다
  await expect(row.getByLabel('Open chats to read them')).not.toBeChecked()
  await expect(row.getByLabel('Send messages')).not.toBeChecked()
  await row.getByLabel('Open chats to read them').click()
  await expect(row.getByLabel('Open chats to read them')).toBeChecked()

  await expect(row).toContainText('Reads the chat list')
  await row.getByRole('button', { name: 'Open System Settings' }).click()
  await expect(row).toContainText('Reads the chat list and notifications')
  await expect(page.locator('[data-task-mcp*="kakaotalk"]')).toContainText('Direct messages, and group messages that call your name')
  await expect(page.locator('[data-task-mcp*="kakaotalk"]').getByRole('switch')).toBeChecked()
})

test('canceling leaves KakaoTalk unconnected', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  await service(page).getByRole('button', { name: 'Connect' }).click()
  await service(page).getByRole('button', { name: 'Cancel' }).click()
  await expect(service(page).getByRole('listitem')).toHaveCount(0)
  await expect(service(page).getByRole('button', { name: 'Connect' })).toBeVisible()
})

test('a KakaoTalk message goes out only after its whole text is shown and confirmed', async ({ page }) => {
  await page.goto(`${APP}/?seed=kakaotalk#/today`)
  await page.frameLocator('[data-screen="today"] iframe').getByTestId('my-turn-more').click()
  await expect(turns(page)).toHaveCount(3)
  const first = turns(page).filter({ hasText: 'Thursday at 3' })
  await expect(first).toContainText('KakaoTalk message · Chat: Mina Park · written by AI')
  await expect(first.getByRole('button')).toHaveText(['Open'])

  await first.getByRole('button', { name: 'Open' }).click()
  const dialog = page.getByTestId('kakaotalk-message')
  await expect(dialog).toContainText('Chat: Mina Park')
  await expect(dialog).toContainText('I will bring the revised quote and the June numbers.')
  await dialog.getByRole('button', { name: 'Send' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(turns(page)).toHaveCount(2)
})

test('a message that did not go out says why, and an uncertain one can only be deleted', async ({ page }) => {
  await page.goto(`${APP}/?seed=kakaotalk#/today?key=K2`)
  const dialog = page.getByTestId('kakaotalk-message')
  await expect(dialog).toContainText('That chat already has text you were writing.')
  await expect(dialog.getByRole('button', { name: 'Send' })).toBeEnabled()
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await expect(page).toHaveURL(/#\/today$/)

  await page.goto(`${APP}/?seed=kakaotalk#/today?key=K3`)
  await page.reload()
  await expect(dialog).toContainText('It is not clear whether this message was sent.')
  await expect(dialog.getByRole('button', { name: 'Send' })).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Delete' }).click()
  await expect(dialog).toHaveCount(0)
})
