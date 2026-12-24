// Run 의 짧은 이름과, 그 자리에서 고치는 목표
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const room = (page: Page) => page.locator('[data-screen="rooms"]')
const open = (page: Page, hash: string, search = '') => page.goto(`${APP}/${search}#/rooms?${hash}`)
const goal = (page: Page) => room(page).getByTestId('run-goal')
const box = (page: Page) => room(page).getByRole('textbox', { name: 'Goal' })

test.beforeEach(async ({ page }) => page.setViewportSize({ width: 1440, height: 900 }))

test('a Run is called by its name on the card, the tab and the head; without one it is Run A', async ({ page }) => {
  await open(page, 'task=%23T1001&run=R4001', '?seed=names')
  await expect(room(page).getByTestId('run-name')).toHaveText('Daily billing query')
  await expect(room(page).getByRole('tab', { name: 'Slack report format' })).toBeVisible()
  await room(page).getByTestId('back-runs').click()
  await expect(room(page).getByTestId('run-card').filter({ hasText: 'Daily billing query' })).toBeVisible()
  await expect(room(page).getByTestId('run-card').filter({ hasText: 'Run A' })).toHaveCount(0)
  await open(page, 'task=%23T1002&run=R4003', '?seed=names')
  await expect(room(page).getByTestId('run-name')).toHaveText('Run A')
})

test('the goal opens in place, is saved, and says when the AI hears of it', async ({ page }) => {
  await open(page, 'task=%23T1006&run=R4004')
  await goal(page).click()
  await expect(box(page)).toBeFocused()
  await expect(room(page).getByText('when you restart or send a message')).toBeVisible()
  await box(page).press('Meta+a')
  await box(page).fill('Remove the second pixel tag.')
  await room(page).getByRole('button', { name: 'Save' }).click()
  await expect(box(page)).toHaveCount(0)
  await expect(goal(page)).toHaveText('Remove the second pixel tag.')
  await expect(room(page).getByRole('button', { name: 'Restart', exact: true })).toBeVisible()

  await open(page, 'task=%23T1001&run=R4001')
  await goal(page).click()
  await expect(room(page).getByText('Saving tells the AI right away.')).toBeVisible()
})

test('Esc puts the goal back, and an empty one cannot be saved', async ({ page }) => {
  await open(page, 'task=%23T1006&run=R4004')
  const before = await goal(page).innerText()
  await goal(page).click()
  await box(page).press('Meta+a')
  await box(page).press('Backspace')
  await expect(room(page).getByRole('button', { name: 'Save' })).toBeDisabled()
  await box(page).press('Meta+Enter')
  await expect(box(page)).toBeVisible()
  await box(page).press('Escape')
  await expect(goal(page)).toHaveText(before)
})
