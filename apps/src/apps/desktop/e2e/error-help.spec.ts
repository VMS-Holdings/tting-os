// 오류 글 안의 「해결 시도하기」: 새 일반 대화의 입력에 오류 · 화면 · 실패한 요청 · 로그를 채워 두고, 보내기 전에는 시작하지 않는다
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const link = (at: ReturnType<Page['locator']>) => at.getByRole('button', { name: 'Try to fix this' })
const chats = (page: Page) => page.locator('[data-screen="chats"]')
const input = (page: Page) => page.locator('[data-rich-input]').filter({ visible: true }).first()

test.beforeEach(async ({ page }) => page.setViewportSize({ width: 1440, height: 900 }))

test('an error line fills a new chat with what happened, and nothing is sent until I send it', async ({ page }) => {
  await page.goto(`${APP}/?fail=settings.get#/settings?tab=connections`)
  const alert = page.locator('[data-error-box]').filter({ visible: true }).first()
  await link(alert).click()
  await expect(page).toHaveURL(/#\/chats\?session=/)
  await expect(input(page)).toContainText('Find the cause of this error and fix it.')
  await expect(input(page)).toContainText('Settings #/settings?tab=connections')
  await expect(input(page)).toContainText('settings.get')
  await expect(input(page)).toContainText('error sending request')
  await expect(input(page)).toContainText('WARN token refresh failed account=[email]')
  // 채워 두기만 한다
  await expect(chats(page).locator('[data-role="user"]')).toHaveCount(0)
})

test('a failed action says it in the toast too, and what I send is what was filled in', async ({ page }) => {
  await page.goto(`${APP}/?fail=chat.create#/chats`)
  await chats(page).getByTestId('new-chat').click()
  const toast = page.locator('[data-sonner-toast]').filter({ hasText: 'Error' })
  await link(toast).click()
  await expect(input(page)).toContainText('chat.create')
  await input(page).press('Enter')
  await expect(input(page)).not.toContainText('chat.create')
  await expect(chats(page).getByText('Find the cause of this error and fix it.').first()).toBeVisible()
  // 로그는 코드 칸으로 남는다
  await expect(chats(page).locator('pre').filter({ hasText: 'token refresh failed' })).toBeVisible()
})

test('a stopped Run and an error inside a view of the screen have it as well', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1006&run=R4004`)
  await link(page.locator('[data-screen="rooms"] [data-error-box]').first()).click()
  await expect(input(page)).toContainText('worktree conflict: branch run/pixel-dedupe already exists')
  await expect(input(page)).toContainText('#/rooms?task=%23T1006&run=R4004')

  await page.goto(`${APP}/?fail=app.my_turn#/today`)
  const frame = page.frameLocator('[data-screen="today"] iframe')
  await frame.getByRole('button', { name: 'Try to fix this' }).first().click()
  await expect(page).toHaveURL(/#\/chats\?session=/)
  await expect(input(page)).toContainText('app.my_turn')
  await expect(input(page)).toContainText('Today #/today')
})
