import { expect, test } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'

test('work in progress lists the latest five, expands, and opens the room of a row', async ({ page }) => {
  await page.goto(`${APP}/#/note`)
  const button = page.getByTestId('live-work')
  await expect(button).toHaveText('Work 6')
  await expect(button.getByRole('status')).toBeVisible()
  await button.click()
  const list = page.getByTestId('live-work-list')
  await expect(list.locator('[data-live]')).toHaveCount(5)
  await expect(list.getByText(/^Next · /)).toContainText('Weekly billing summary')
  await page.getByTestId('live-work-more').click()
  await expect(list.locator('[data-live]')).toHaveCount(6)
  await expect(list.locator('[data-live="working"]').first()).toContainText(/Scheduled job|Collection|Run/)
  await list.locator('[data-live="approval"]').click()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001/)
  await expect(list).toBeHidden()
})

test('the automations button under the list opens the schedules', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  await page.getByTestId('live-work').click()
  await page.getByTestId('live-work-list').getByRole('button', { name: 'Automations' }).click()
  await expect(page).toHaveURL(/#\/trigger\?tab=scheduler/)
})

test('a usage ring opens on hover, stays while the pointer is on the card, and closes when it leaves', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  const rings = page.getByTestId('usage-rings')
  await expect(rings.locator('[data-usage]')).toHaveCount(3)
  await expect(rings.locator('[data-usage="grok"]')).toHaveCount(0)
  const claude = rings.locator('[data-usage="claude"]')
  await expect(claude.locator('svg circle[data-level]')).toHaveCount(2)
  const card = page.getByTestId('usage-popover')
  await expect(card).toHaveCount(0)
  await claude.getByRole('button').first().hover()
  await expect(card).toBeVisible()
  await expect(card).toContainText('Claude Code')
  await expect(card).toContainText('Primary account work')
  await expect(card.getByRole('progressbar')).toHaveCount(3)
  await expect(card.locator('[data-level="warn"]')).toHaveCount(1)
  await expect(card).toContainText('Today $3.10 · Chats 7 · Runs 4')
  await card.getByText('Opus weekly').hover()
  await page.waitForTimeout(300)
  await expect(card).toBeVisible()
  await page.mouse.move(300, 500)
  await expect(card).toHaveCount(0)
})

test('a usage ring opens on keyboard focus and Model settings is reachable with Tab', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  const claude = page.locator('[data-usage="claude"]')
  await claude.getByRole('button').first().focus()
  const card = page.getByTestId('usage-popover')
  await expect(card).toBeVisible()
  // WebKit 은 ⌥Tab 이어야 단추로 초점이 간다
  await page.keyboard.press('Alt+Tab')
  await expect(card.getByRole('button', { name: 'Model settings' })).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/#\/settings\?tab=models/)
  await expect(card).toHaveCount(0)
})
