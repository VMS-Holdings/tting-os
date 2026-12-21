// 대화 탭 방 목록: 최근 7일은 In Review · In Progress · Todo · Done, 남은 최근 방은 날짜별, 더 오래된 방은 접힌 주 묶음(b01 §4-1-1)
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const list = (page: Page) => page.locator('[data-screen="rooms"] [data-tour="rooms-list"]')
const heads = (page: Page) => list(page).locator('section h2')
const group = (page: Page, title: string) => list(page).locator('section').filter({ has: page.locator('h2').getByText(title, { exact: true }) })
const weeks = (page: Page) => list(page).locator('section[data-open]')
const fold = (page: Page, at: 'first' | 'last') => weeks(page)[at]().locator('button[aria-expanded]')
const DAY = /^\d{1,2}\/\d{1,2}$/
const WEEK = /^\d{1,2}\/\d{1,2}( – \d{1,2}\/\d{1,2})?$/

test('recent task rooms are grouped by status, then by day, and older rooms sit in folded weeks', async ({ page }) => {
  await page.goto(`${APP}/?seed=many#/rooms`)
  await expect(heads(page).first()).toHaveText('In Review')
  const titles = await heads(page).allTextContents()
  expect(titles.slice(0, 5)).toEqual(['In Review', 'In Progress', 'Todo', 'Done', expect.stringMatching(DAY)])
  expect(titles.length).toBeGreaterThan(5)
  for (const w of titles.slice(5)) expect(w).toMatch(WEEK)

  await expect(group(page, 'In Review')).toContainText('Conversion pixel fires twice')
  // 승인을 기다리는 할 일은 진행 중이어도 In Review 에 있다
  await expect(group(page, 'In Review')).toContainText('Automate ad billing report')
  await expect(group(page, 'In Progress')).toContainText('Campaign dashboard mockup')
  await expect(group(page, 'Todo')).toContainText('Scope down Slack alert bot permissions')
  await expect(group(page, 'Todo')).toContainText('Measure Neo4j index rebuild time')
  await expect(group(page, 'Done')).toContainText('Add index for billing query')
  await expect(group(page, titles[4]!)).toContainText('Old agency invoice format')

  const old = ['Clean up Linear labels', 'Reproduce retargeting segment size miscount', 'Ad billing report — add weekly rollup']
  await expect(weeks(page)).toHaveCount(titles.length - 5)
  for (const w of await weeks(page).all()) await expect(w.locator('button[aria-expanded]')).toHaveAttribute('aria-expanded', 'false')
  for (const t of old) await expect(list(page).getByText(t)).toHaveCount(0)

  for (const w of await weeks(page).all()) await w.locator('button[aria-expanded]').click()
  for (const t of old) await expect(list(page).getByText(t)).toBeVisible()
  await fold(page, 'last').click()
  await expect(list(page).getByText('Ad billing report — add weekly rollup')).toHaveCount(0)
})

test('opening an old room unfolds its week', async ({ page }) => {
  await page.goto(`${APP}/?seed=many#/rooms?task=%23T1016`)
  await expect(list(page).locator('.bg-selected')).toContainText('Ad billing report — add weekly rollup')
  await expect(fold(page, 'last')).toHaveAttribute('aria-expanded', 'true')
  await expect(fold(page, 'first')).toHaveAttribute('aria-expanded', 'false')
})

test('without old rooms only the status groups show, and Free chats keeps day groups', async ({ page }) => {
  await page.goto(`${APP}/#/rooms`)
  await expect(heads(page)).toHaveText(['In Review', 'In Progress', 'Todo'])
  await page.goto(`${APP}/#/chats`)
  await expect(page.locator('[data-screen="chats"] [data-tour="rooms-list"] section h2')).toHaveText(['Today', 'Yesterday'])
})
