// 같은 할 일은 화면마다 같은 이름 · 같은 기한 · 같은 색 · 같은 카드로 보인다.
import { expect, type Locator, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const open = (page: Page, hash: string) => page.goto(`${APP}/#/${hash}`)
const list = (page: Page, screen: 'chats' | 'rooms') => page.locator(`[data-screen="${screen}"] [data-tour="rooms-list"]`)
const frame = (page: Page, screen: string) => page.frameLocator(`[data-screen="${screen}"] iframe`)
const day = (offset: number) => {
  const d = new Date(Date.now() + offset * 86_400_000)
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}

test('a task room is named after its task and follows a new title, a free chat keeps its own name', async ({ page }) => {
  await open(page, 'rooms?task=%23T1001')
  const row = list(page, 'rooms').getByRole('button', { name: /#T1001/ })
  await expect(row).toContainText('Automate ad billing report — clean up daily aggregation query')
  await expect(list(page, 'rooms').getByText('Where are we on the billing report automation?')).toHaveCount(0)

  await page.locator('[data-screen="rooms"]').getByRole('button', { name: 'Edit' }).click()
  await page.getByLabel('Title').fill('Ship the billing report')
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('heading', { name: 'Ship the billing report' })).toBeVisible()
  await expect(row).toContainText('Ship the billing report')
  await page.locator('[data-screen="rooms"]').getByRole('button', { name: /Campaign dashboard mockup/ }).click()
  await expect(list(page, 'rooms').getByText('Ship the billing report')).toBeVisible()

  await page.getByRole('navigation', { name: 'Main navigation' }).getByTestId('nav-chats').click()
  await expect(list(page, 'chats').getByText('Billing SQL question')).toBeVisible()
})

test('due today is not overdue on any screen, and yesterday is overdue on all of them', async ({ page }) => {
  const title = /^Todo Scope down Slack alert bot permissions/
  const cards = {
    today: frame(page, 'today').getByTestId('today-todo').getByRole('button', { name: title }),
    tasks: frame(page, 'tasks').getByRole('button', { name: /^Scope down Slack alert bot permissions/ }),
    rooms: page.locator('[data-screen="rooms"] [data-task-fields]').getByTestId('task-due'),
    people: frame(page, 'people').getByRole('button', { name: title }),
  }
  const nav = { today: 'today', tasks: 'tasks', rooms: 'rooms?task=%23T1003', people: 'people' }
  const go = (hash: string) => page.evaluate((h) => void (location.hash = `#/${h}`), hash)
  await open(page, 'rooms?task=%23T1003')
  for (const s of ['rooms', 'tasks', 'today', 'people'] as const) {
    await go(nav[s])
    await expect(cards[s]).toContainText('Due today')
    await expect(cards[s].getByRole('img', { name: 'Overdue' })).toHaveCount(0)
  }
  const stat = frame(page, 'people').getByText('Overdue', { exact: true }).locator('..')
  await expect(stat).toContainText('0')

  await go('rooms?task=%23T1003')
  await cards.rooms.click()
  await page.getByLabel('Pick a date').fill(day(-1))
  for (const s of ['rooms', 'tasks', 'today', 'people'] as const) {
    await go(nav[s])
    await expect(cards[s]).toContainText(/Due \d/)
    await expect(cards[s].getByRole('img', { name: 'Overdue' })).toBeVisible()
  }
  await expect(stat).toContainText('1')
})

const css = (l: Locator, names: string[]) => l.evaluate((e, ns) => ns.map((n) => getComputedStyle(e).getPropertyValue(n)), names)

test('task cards and Run cards share one shape, and a state has one color on both', async ({ page }) => {
  await open(page, 'tasks')
  const card = frame(page, 'tasks').getByRole('button', { name: /^Automate ad billing report/ })
  const inProgress = await frame(page, 'tasks').locator('[data-status="in_progress"] g').first().evaluate((e) => getComputedStyle(e).color)
  const done = await frame(page, 'tasks').locator('[data-status="done"] g').first().evaluate((e) => getComputedStyle(e).color)
  const shape = ['border-radius', 'padding', 'box-shadow', 'border-color', 'background-color']
  const taskCard = await css(card, shape)
  expect(taskCard[2]).toBe('none')

  await open(page, 'rooms?task=%23T1001')
  const run = (name: RegExp) => page.locator('[data-screen="rooms"]').getByRole('button', { name })
  const dot = (l: Locator) => l.locator('.rounded-full').last().evaluate((e) => getComputedStyle(e).backgroundColor)
  expect(await css(run(/^Run A/), shape)).toEqual(taskCard)
  expect(await dot(run(/^Run A/))).toBe(inProgress)
  expect(await dot(run(/^Run B/))).toBe(done)
})

for (const theme of ['light', 'dark']) {
  test(`keyboard focus draws the same 2px ring on rows and cards (${theme})`, async ({ page }) => {
    const ring = theme === 'light' ? 'rgb(135, 132, 130)' : 'rgb(128, 125, 123)'
    const focused = async (l: Locator) => {
      await l.focus()
      await page.keyboard.press('Shift+Tab')
      await l.focus()
      await expect(l).toHaveCSS('outline-style', 'solid')
      expect(await css(l, ['outline-width', 'outline-color', 'outline-offset'])).toEqual(['2px', ring, '-2px'])
    }
    await page.goto(`${APP}/?theme=${theme}#/tasks`)
    await focused(frame(page, 'tasks').getByRole('button', { name: /^Draft onboarding checklist/ }))
    await page.goto(`${APP}/?theme=${theme}#/rooms?task=%23T1001`)
    await focused(list(page, 'rooms').getByRole('button').nth(1))
    await focused(page.locator('[data-screen="rooms"]').getByRole('button', { name: /^Run A/ }))
  })
}
