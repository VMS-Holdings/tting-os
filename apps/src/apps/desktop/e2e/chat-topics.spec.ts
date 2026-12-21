// 일반 대화 목록: 주제로 묶기 · 새 주제 · 끌어 옮기기 · 맡긴 대화 · 접기, 그리고 아이콘만 남는 메뉴 (TNG-5553)
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803/?seed=topics'
const list = (page: Page) => page.locator('[data-tour="rooms-list"]')
const topic = (page: Page, id: string) => list(page).locator(`[data-topic="${id}"]`)

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto(`${APP}#/chats`)
  await expect(topic(page, 'TP1')).toBeVisible()
})

test('chats sit under their topic, and handed-over chats under the chat that asked', async ({ page }) => {
  await expect(topic(page, 'TP1')).toContainText('Ad DB cleanup')
  await expect(topic(page, 'TP1')).toContainText('Neo4j index question')
  await expect(topic(page, 'TP2')).toContainText('Plan names')
  const handed = topic(page, 'TP1').getByTestId('delegated').first()
  await expect(topic(page, 'TP1').getByTestId('delegated')).toHaveCount(1)
  await expect(handed.getByRole('button', { name: /Index candidates/ })).toHaveCount(0)
  await handed.getByRole('button').first().click()
  await expect(handed.getByRole('button', { name: /Index candidates|Query cost/ })).toHaveCount(2)
  await expect(topic(page, '')).toContainText('Refund policy wording')

  // 맡은 대화가 다시 맡긴 일은 그 아래에
  const deeper = handed.getByTestId('delegated')
  await expect(deeper).toHaveCount(1)
  await deeper.getByRole('button').first().click()
  await deeper.getByRole('button', { name: /Index size/ }).click()
  await expect(page).toHaveURL(/session=S3015/)
})

test('a chat dropped on a topic moves there', async ({ page }) => {
  await list(page).getByRole('button', { name: /Refund policy wording/ }).dragTo(topic(page, 'TP2').getByRole('button', { name: /^Pricing revamp \d/ }))
  await expect(topic(page, 'TP2')).toContainText('Refund policy wording')
  await expect(topic(page, '')).toHaveCount(0)
})

test('a new topic is named in place and stays empty until a chat joins it', async ({ page }) => {
  await page.getByTestId('new-topic').click()
  const name = list(page).getByRole('textbox').last()
  await name.fill('Launch week')
  await name.press('Enter')
  await expect(list(page).getByText('Launch week')).toBeVisible()
})

test('the list folds away and comes back over the chat', async ({ page }) => {
  await list(page).getByRole('button', { name: /Refund policy wording/ }).click()
  await page.getByTestId('list-fold').click()
  await expect(list(page)).toHaveCount(0)
  await page.getByTestId('list-peek').click()
  await expect(page.getByTestId('list-over')).toContainText('Ad DB cleanup')
  await page.getByTestId('list-over').getByRole('button', { name: /Plan names/ }).click()
  await expect(page).toHaveURL(/session=S3012/)
  await expect(page.getByTestId('list-over')).toHaveCount(0)
})

test('the side menu shrinks to icons and remembers it', async ({ page }) => {
  const nav = page.locator('[data-tour="side-nav"]')
  const wide = (await nav.boundingBox())!.width
  await page.getByTestId('nav-rail').click()
  await expect.poll(async () => (await nav.boundingBox())!.width).toBeLessThan(wide / 2)
  await page.reload()
  await expect.poll(async () => (await nav.boundingBox())!.width).toBeLessThan(wide / 2)
  await page.getByTestId('nav-rail').click()
  await expect.poll(async () => (await nav.boundingBox())!.width).toBe(wide)
})
