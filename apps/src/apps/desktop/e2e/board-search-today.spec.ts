import { expect, type Locator, test } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const center = async (l: Locator) => {
  // 떠 있는 입력칸 뒤에 가려지지 않게 가운데로 올린다
  await l.evaluate((el) => el.scrollIntoView({ block: 'center' }))
  const b = (await l.boundingBox())!
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 }
}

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
  const row = list.locator('[data-pane-drag]', { hasText: 'Share agency API key rotation schedule' })
  const grab = async () => {
    const from = await center(row)
    await page.mouse.move(from.x, from.y)
    await page.mouse.down()
    await page.mouse.move(from.x + 20, from.y - 20, { steps: 4 })
    await expect(page.locator('[data-drop-status]')).toHaveCount(6)
    await expect(page.locator('[data-pane-ghost]')).toHaveText('Share agency API key rotation schedule')
    const to = await center(page.locator('[data-drop-status="in_review"]'))
    await page.mouse.move(to.x, to.y, { steps: 8 })
    await expect(page.locator('[data-drop-status="in_review"]')).toHaveClass(/bg-selected/)
  }
  // Esc 로 그만두면 놓을 곳 위였어도 옮기지 않는다
  await grab()
  await page.keyboard.press('Escape')
  await expect(page.locator('[data-drop-status]')).toHaveCount(0)
  await page.mouse.up()
  await expect(list.locator('section', { has: page.getByRole('heading', { name: 'In Review' }) }).getByText('Share agency API key rotation schedule')).toHaveCount(0)

  await grab()
  await page.mouse.up()
  await expect(page.locator('[data-drop-status]')).toHaveCount(0)
  await expect(page.locator('[data-pane-ghost]')).toHaveCount(0)
  const review = list.locator('section', { has: page.getByRole('heading', { name: 'In Review' }) })
  await expect(review.getByText('Share agency API key rotation schedule')).toBeVisible()
})

test('⌘K finds screens and settings menus by name', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  await expect(page.getByTestId('nav-back')).toBeVisible()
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

test('the Requests filter on the Task screen lists the requests Today shows in My turn', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  const today = page.frameLocator('[data-screen="today"] iframe')
  await today.getByTestId('my-turn-more').click()
  const mine = today.locator('[data-turn="request"]')
  await expect(mine).toHaveCount(1)
  const n = await mine.count()
  await page.goto(`${APP}/#/tasks?tab=requests`)
  const chip = page.locator('[data-screen="tasks"]').getByRole('button', { name: new RegExp(`Requests.*${n}`) })
  await expect(chip).toBeVisible()
  const rows = page.frameLocator('[data-screen="tasks"] iframe').locator('[data-pane-drag]')
  await expect(rows).toHaveCount(n)
  await chip.click()
  await expect(rows).not.toHaveCount(n)
})
