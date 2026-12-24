// 작업이 쌓여 만들어진 지식: 그래프의 지식 한 건 · 엔티티 한 건과 끝난 Run 이 만드는 지식 (TNG-5644 · TNG-5647)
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

test('an entity shows what it is, its other names, and the knowledge about it by kind', async ({ page }) => {
  await page.goto(`${APP}/#/graph?key=entity%3Aexporter`)
  await expect(inspector(page).getByTestId('knowledge-now')).toContainText('Writes the daily billing report to a file and posts the link to Slack.')
  await expect(graph(page).getByText('System · Also called 리포트 내보내기, report-exporter')).toBeVisible()
  for (const badge of ['Confirmed', 'Knowledge 5']) await expect(inspector(page).getByText(badge, { exact: true })).toBeVisible()
  expect(await inspector(page).locator('section h2').allInnerTexts()).toEqual(['Policy', 'Rule', 'Decision', 'Fact', 'Proposal', 'Changes', 'Work behind it', 'People', 'Parts', '1-hop neighbours', 'Ontology meta'])

  const statements = inspector(page).getByTestId('entity-statement')
  await expect(statements).toHaveCount(6)
  await expect(statements.nth(0)).toContainText('Export file retention')
  // 제안 · 목표 · 요청은 정해진 지식 아래에 따로 묶인다
  await expect(inspector(page).getByTestId('entity-unsettled')).toHaveText('Not settled yet')
  await expect(statements.nth(5)).toContainText('Keep a CSV copy for finance')
  await expect(statements.nth(0)).toContainText('Exported report files are kept for 90 days, then deleted.')
  await expect(inspector(page).getByText('Applies here')).toHaveCount(0)

  const changes = inspector(page).getByTestId('knowledge-changes').locator('li')
  await expect(changes).toHaveCount(4)
  await expect(changes.nth(0)).toContainText('Export file format · From CSV to Parquet')
  await expect(changes.nth(0)).toContainText('The CSV files grew too large · Run A · PR #231')
  await expect(changes.nth(1)).toContainText('Export time · From 08:00 to 09:00 KST')
  await expect(inspector(page).getByText('Report exporter queue')).toHaveCount(1)
  await expect(inspector(page).getByRole('button').filter({ hasText: 'mentions' })).toHaveText(['Export retriesmentions'])

  await statements.filter({ hasText: 'Export file format' }).click()
  await expect(page).toHaveURL(/#\/graph\?key=ads%3Adecision-format$/)
  await expect(inspector(page).getByTestId('knowledge-now')).toContainText('The exporter writes Parquet.')
  await expect(inspector(page).getByTestId('entity-statement')).toHaveCount(0)
  await inspector(page).getByRole('button').filter({ hasText: 'Report exporter' }).first().click()
  await expect(page).toHaveURL(/#\/graph\?key=entity%3Aexporter$/)
})

test('a person shows what they decided and asked for, a part names what it belongs to, and an entity nothing points at says so', async ({ page }) => {
  await page.goto(`${APP}/#/graph?key=entity%3Adana`)
  const statements = inspector(page).getByTestId('entity-statement')
  await expect(statements).toHaveCount(2)
  await expect(statements.filter({ hasText: 'Export time' })).toContainText('Decided')
  await expect(statements.filter({ hasText: 'Export file format' })).toContainText('Requested')

  await page.goto(`${APP}/#/graph?key=entity%3Aads-billing`)
  await expect(statements).toHaveCount(5)
  await expect(statements.nth(0)).toContainText('Export file retention')
  await expect(statements.nth(0)).toContainText('Applies here')
  expect((await inspector(page).locator('section h2').allInnerTexts()).slice(0, 3)).toEqual(['Policy', 'Rule', 'Fact'])

  await page.goto(`${APP}/#/graph?key=entity%3Aexporter-queue`)
  await expect(statements).toHaveText(['Export retriesA failed export is retried up to three times.'])
  expect(await inspector(page).locator('section h2').allInnerTexts()).toEqual(['Fact', 'Part of', 'Ontology meta'])
  await expect(inspector(page).getByRole('button').filter({ hasText: 'Report exporter' }).first()).toContainText('System')

  await page.goto(`${APP}/#/graph?key=entity%3Aclose-runbook`)
  await expect(inspector(page).getByTestId('entity-empty')).toHaveText('No knowledge is linked to this yet')
  await expect(inspector(page).getByTestId('knowledge-now')).toHaveCount(0)
  await expect(inspector(page).getByText('Knowledge 0', { exact: true })).toBeVisible()
})

test('the filter offers the entity kinds on their own, and picking one leaves only those', async ({ page }) => {
  await page.goto(`${APP}/#/graph`)
  for (const kind of ['system', 'feature', 'external_service', 'project', 'dataset', 'spec', 'guide', 'glossary', 'person', 'analysis']) await expect(graph(page).getByTestId(`entity-type-${kind}`)).toBeVisible()
  await expect(graph(page).getByTestId('entity-type-glossary')).toHaveText('Term')
  expect((await graph(page).locator('aside section h2').allInnerTexts()).slice(0, 3)).toEqual(['Tier', 'Entities', 'Types'])
  await expect(graph(page).getByText(/^7 · unlinked \d+$/)).toBeVisible()
  await graph(page).getByTestId('entity-type-dataset').click()
  await expect(graph(page).locator('[data-screen-head]')).toContainText('1 concept')
  await graph(page).getByTestId('entity-type-project').click()
  await expect(graph(page).locator('[data-screen-head]')).toContainText('2 concepts')
  await expect(graph(page).getByRole('button').filter({ hasText: 'Entities' }).first()).toBeVisible()
})

test('General turns linking of already saved knowledge on, off by default', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=general`)
  const row = page.getByTestId('link-existing')
  const toggle = row.getByRole('switch', { name: 'Link saved knowledge to entities' })
  await expect(toggle).not.toBeChecked()
  await expect(row).toContainText('It uses AI while it runs.')
  await toggle.click()
  await expect(toggle).toBeChecked()
  await toggle.click()
  await expect(toggle).not.toBeChecked()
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
