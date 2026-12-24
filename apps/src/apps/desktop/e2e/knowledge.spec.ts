// 작업이 쌓여 만들어진 지식: 그래프의 지식 한 건과 끝난 Run 이 만드는 지식 (TNG-5644)
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const graph = (page: Page) => page.frameLocator('[data-screen="graph"] iframe')
const inspector = (page: Page) => graph(page).getByTestId('inspector')
const card = (page: Page) => page.getByTestId('run-knowledge')

test.beforeEach(async ({ page }) => page.setViewportSize({ width: 1440, height: 900 }))

test('a knowledge entry shows what holds now, what changed, and the work that made it', async ({ page }) => {
  await page.goto(`${APP}/#/graph?key=settlement%3A0`)
  await expect(inspector(page).getByTestId('knowledge-now')).toContainText('매일 00:00 UTC 에 전날 노출을 집계하고 D+2 에 마감한다.')
  for (const badge of ['Confirmed', 'Evidence 6', /^Updated \d+\/\d+$/]) await expect(inspector(page).getByText(badge, { exact: true })).toBeVisible()

  const changes = inspector(page).getByTestId('knowledge-changes').locator('li')
  await expect(changes).toHaveCount(3)
  await expect(changes.nth(0)).toContainText('중복 노출을 걸러 내는 규칙을 더함')
  await expect(changes.nth(0)).toContainText('Run A · PR #231')
  await expect(changes.nth(1)).toContainText('광고주 정정 요청이 D+1 에 몰려서 · Slack #ads-dev')

  const order = await inspector(page).locator('section h2').allInnerTexts()
  expect(order).toEqual(['Changes', 'Work behind it', 'Evidence', 'People', '1-hop neighbours', 'Ontology meta'])
  await expect(inspector(page).getByText('Dana Kim')).toBeVisible()

  const works = inspector(page).getByTestId('knowledge-work')
  await expect(works).toHaveCount(2)
  await expect(works.nth(0)).toContainText('Run A · Write the daily ad billing aggregation query')
  await expect(works.nth(0)).toContainText('Working · PR #231')
  await expect(works.nth(1)).toContainText('#T1001 Automate ad billing report')
  await works.nth(0).click()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001&run=R4001$/)
  await expect(page.locator('[data-pane="run:R4001"]')).toBeVisible()
})

test('an entry written before changes were kept shows its one line as what holds now', async ({ page }) => {
  await page.goto(`${APP}/#/graph?key=tracking%3A3`)
  await expect(inspector(page).getByTestId('knowledge-now')).toContainText('iOS conversion drop-off analysis (Conversion tracking).')
  await expect(inspector(page).getByTestId('knowledge-changes')).toHaveCount(0)
  await expect(inspector(page).getByTestId('knowledge-work')).toHaveCount(0)
  expect(await inspector(page).locator('section h2').allInnerTexts()).toEqual(['Community', 'Evidence', '1-hop neighbours', 'Ontology meta'])
  await expect(inspector(page).getByText('Evidence 2', { exact: true })).toBeVisible()
})

test('the kind filter offers decisions, facts, rules, promises and preferences', async ({ page }) => {
  await page.goto(`${APP}/#/graph`)
  for (const kind of ['Decision', 'Fact', 'Rule', 'Promise', 'Preference', 'Proposal', 'Goal', 'Request']) await expect(graph(page).getByRole('button', { name: kind, exact: true })).toBeVisible()
})

test('a finished Run lists the knowledge it makes; accepting turns the lines into links to what was saved', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  await expect(card(page)).toContainText('Knowledge from this Run')
  await expect(card(page)).toContainText('Saved when you accept')
  await expect(card(page).getByText('New', { exact: true })).toBeVisible()
  await expect(card(page).getByText('Update', { exact: true })).toBeVisible()
  await expect(card(page)).toContainText('Slack 보고 메시지 형식 (#ads-report)')
  await expect(card(page)).toContainText('Adds a line to Changes: 집계 결과를 Slack #ads-report 로 매일 보낸다.')
  await expect(card(page).getByRole('button')).toHaveCount(0)
  // 결과 아래, 질문 위
  const y = async (l: ReturnType<Page['getByTestId']>) => (await l.boundingBox())!.y
  expect(await y(page.getByTestId('run-result'))).toBeLessThan(await y(card(page)))
  expect(await y(card(page))).toBeLessThan(await y(page.getByPlaceholder('Type your answer')))

  await page.getByTestId('accept-run').click()
  await expect(card(page)).not.toContainText('Saved when you accept')
  await expect(card(page).getByRole('button')).toHaveCount(2)
  await card(page).getByRole('button').filter({ hasText: 'Billing batch (ads-billing)' }).click()
  await expect(page).toHaveURL(/#\/graph\?key=settlement%3A0$/)
  await expect(inspector(page).getByTestId('knowledge-now')).toBeVisible()
})

test('a Run with no knowledge shows no card, and a discarded Run drops what it would have saved', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await page.getByText('Transcript', { exact: true }).click()
  await expect(page.getByTestId('run-result')).toBeVisible()
  await expect(card(page)).toHaveCount(0)

  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  await expect(card(page)).toBeVisible()
  await page.locator('[data-pane="run:R4002"]').getByRole('button', { name: 'Discard', exact: true }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Discard', exact: true }).click()
  await expect(card(page)).toHaveCount(0)
})
