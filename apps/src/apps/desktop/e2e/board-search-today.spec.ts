import { expect, test } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'

test('a card dropped inside the board leaves no drop targets behind', async ({ page }) => {
  await page.goto(`${APP}/#/board`)
  const board = page.frameLocator('[data-screen="tasks"] iframe')
  const card = board.getByRole('button', { name: /Scope down Slack alert bot/ })
  const progress = board.locator('section', { has: page.getByRole('heading', { name: 'In Progress' }) })
  await card.dragTo(progress)
  await expect(progress.getByText(/Scope down Slack alert bot/)).toBeVisible()
  await page.locator('[data-tasks-bar]').getByRole('radio', { name: 'List' }).click()
  await expect(page.getByTestId('tasks-count')).toBeVisible()
  await expect(page.locator('[data-drop-status]')).toHaveCount(0)
})

test('dragging a row out of the list offers the statuses and moves it there', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  await page.locator('[data-tasks-bar]').getByRole('radio', { name: 'List' }).click()
  const list = page.frameLocator('[data-screen="tasks"] iframe')
  const row = list.locator('[draggable="true"]', { hasText: 'Share agency API key rotation schedule' })
  await expect(row).toBeVisible()
  await row.evaluate((el) => el.dispatchEvent(new DragEvent('dragstart', { bubbles: true, dataTransfer: new DataTransfer() })))
  await expect(page.locator('[data-drop-status]')).toHaveCount(6)
  await page.locator('[data-drop-status="in_review"]').dispatchEvent('drop')
  await row.evaluate((el) => el.dispatchEvent(new DragEvent('dragend', { bubbles: true })))
  await expect(page.locator('[data-drop-status]')).toHaveCount(0)
  const review = list.locator('section', { has: page.getByRole('heading', { name: 'In Review' }) })
  await expect(review.getByText('Share agency API key rotation schedule')).toBeVisible()
})

test('⌘K finds screens and settings menus by name', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  await page.keyboard.press('Meta+k')
  const dialog = page.getByRole('dialog')
  for (const name of ['Mail', 'Marketplace', 'Plugins', 'Models', 'Connections']) await expect(dialog.getByRole('option', { name }).first()).toBeAttached()
  await page.keyboard.type('메일')
  await expect(dialog.getByRole('option', { name: 'Mail' })).toBeVisible()
  await page.keyboard.press('Meta+a')
  await page.keyboard.type('models')
  await dialog.getByRole('option', { name: 'Models' }).click()
  await expect(page).toHaveURL(/#\/settings\?tab=models/)
})

test('Today numbers match what they open', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  const today = page.frameLocator('[data-screen="today"] iframe')
  const stat = (name: string) => today.getByRole('button', { name: new RegExp(`^${name}`) }).first()
  const num = async (name: string) => Number((await stat(name).innerText()).match(/\d+/)![0])
  await expect(stat('Requests')).toContainText(/\d/)
  await expect(stat('Check')).toContainText(/\d/)
  for (const name of ['Check', 'Waiting']) {
    const head = today.getByRole('heading', { name }).first()
    await expect(head.locator('xpath=..')).toContainText(String(await num(name)))
  }
  const n = await num('Requests')
  await stat('Requests').click()
  const chip = page.locator('[data-screen="tasks"]').getByRole('button', { name: new RegExp(`Requests.*${n}`) })
  await expect(chip).toBeVisible()
  const rows = page.frameLocator('[data-screen="tasks"] iframe').locator('[draggable="true"]')
  await expect(rows).toHaveCount(n)
  await chip.click()
  await expect(rows).not.toHaveCount(n)
})
