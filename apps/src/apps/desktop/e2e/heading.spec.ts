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
  await expect(list.getByRole('button').filter({ has: page.locator('[data-live="working"]') }).first()).toContainText(/Scheduled job|Collection|Run/)
  await list.locator('[data-live="approval"]').click()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001/)
  await expect(list).toBeHidden()
})

test('the automations button under the list opens the schedules', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  await page.getByTestId('live-work').click()
  await expect(page.getByTestId('live-work-list').locator('[data-live]')).toHaveCount(5)
  await page.getByTestId('live-work-list').getByRole('button', { name: 'Automations' }).click()
  await expect(page).toHaveURL(/#\/trigger\?tab=scheduler/)
})

test('a usage ring opens on hover, stays while the pointer is on the card, and closes when it leaves', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  const rings = page.getByTestId('usage-rings')
  await expect(rings.locator('[data-usage]')).toHaveCount(3)
  await expect(rings.locator('[data-usage="grok"]')).toHaveCount(0)
  const claude = rings.locator('[data-usage="claude"]')
  // 한도 셋(42 · 71 · 93) 가운데 가장 많이 쓴 둘만, 바깥이 가장 많이 쓴 것
  const drawn = claude.locator('svg circle[data-level]')
  await expect(drawn).toHaveCount(2)
  await expect(drawn.first()).toHaveAttribute('data-level', 'warn')
  await expect(drawn.last()).toHaveAttribute('data-level', 'normal')
  const card = page.getByTestId('usage-popover')
  await expect(card).toHaveCount(0)
  await claude.getByRole('button').first().hover()
  await expect(card).toBeVisible()
  await expect(card).toContainText('Claude Code')
  await expect(card).toContainText('Primary account alex@acme.example')
  await expect(card.getByRole('progressbar')).toHaveCount(3)
  await expect(card.locator('[data-level="warn"]')).toHaveCount(1)
  await expect(card).toContainText('Today $3.10 · Chats 7 · Runs 4')
  // 읽은 지 30분 된 자료라 펼치면서 새로 읽는다: 읽은 시각이 지금으로 바뀐다
  const clock = (d: Date) => `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
  const now = Date.now()
  await expect(card.getByTestId('usage-as-of')).toHaveText(new RegExp(`^Usage as of (${clock(new Date(now))}|${clock(new Date(now + 60_000))})$`))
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
