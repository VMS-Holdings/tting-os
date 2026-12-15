import { expect, test } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'

test('status tabs stop offering a drop target once the card is dropped', async ({ page }) => {
  await page.goto(`${APP}/#/board`)
  const board = page.frameLocator('[data-screen="board"] iframe')
  const card = board.getByRole('button', { name: /Scope down Slack alert bot/ })
  const progress = board.locator('section', { has: page.getByRole('heading', { name: 'In Progress' }) })
  await card.dragTo(progress)
  await expect(progress.getByText(/Scope down Slack alert bot/)).toBeVisible()
  await expect(page.locator('[data-drop-status]')).toHaveCount(0)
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
