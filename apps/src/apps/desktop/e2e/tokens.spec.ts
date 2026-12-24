// Run · 대화방의 토큰: 막대와 숫자를 누르면 패널이 열리고 바깥을 누르면 닫힌다. 문맥의 구성을 주지 않는 엔진은 까닭을 적는다 (TNG-5643)
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const meter = (page: Page) => page.getByTestId('token-meter')
const panel = (page: Page) => page.getByTestId('token-panel')

test.beforeEach(async ({ page }) => page.setViewportSize({ width: 1440, height: 900 }))

test('the token row of a Run opens a panel with what fills the context and what was used so far', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4001`)
  const row = meter(page).filter({ hasText: 'so far' })
  await expect(row).toHaveText(/285\.9K \/ 1M · 29%\s*25\.5M so far/)
  await expect(row).toHaveAttribute('aria-expanded', 'false')
  await expect(panel(page)).toHaveCount(0)

  await row.click()
  await expect(row).toHaveAttribute('aria-expanded', 'true')
  await expect(panel(page)).toContainText('Run A · Claude Opus 5.5')
  await expect(panel(page).getByTestId('token-context')).toHaveText('Context 29% used')
  const parts = panel(page).getByTestId('token-parts')
  for (const line of ['Messages', 'My messages', 'Tool results', '176.3K', 'Read 98.2K · Bash 41K · Grep 21.6K · Agent 15.5K', 'MCP server instructions', 'Subagents', 'Auto-summary reserve', 'Free space', '681.1K', '68.1%']) await expect(parts).toContainText(line)
  // 대화가 맨 앞, 나머지는 많이 쓴 것부터
  const names = await parts.locator('[data-part-name]').allTextContents()
  expect(names).toEqual(['Messages', 'MCP tools', 'Built-in tools', 'Skills', 'MCP server instructions', 'System prompt', 'Memory files', 'Subagents'])
  for (const line of ['Used so far', '25.5M · $3.79', 'Output', '102K', 'Cache write', '570K', 'Cache read', '24.8M', 'Input (uncached)', '0.2K', 'Turns']) await expect(panel(page)).toContainText(line)

  await page.mouse.click(8, 8)
  await expect(panel(page)).toHaveCount(0)
  await expect(row).toHaveAttribute('aria-expanded', 'false')
  await row.click()
  await expect(panel(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(panel(page)).toHaveCount(0)
})

test('the Task Chat head opens the same panel, and Run cards say how full the context is', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  const cards = page.getByTestId('run-card')
  await expect(cards.filter({ hasText: 'Run A' })).toContainText('Context 29%')
  await expect(cards.filter({ hasText: 'Run B' })).toContainText('Context 4%')

  await expect(meter(page)).toHaveText('119K / 1M')
  await meter(page).click()
  await expect(panel(page)).toContainText('Task Chat · Claude Opus 5.5')
  await expect(panel(page).getByTestId('token-context')).toHaveText('Context 12% used')
  await expect(panel(page)).toContainText('get_item 14.2K · list_runs 9.1K · Agent 8.5K')
  await expect(panel(page)).toContainText('1.2M · $1.28')
})

test('an Antigravity chat shows the size of the context and says why there are no parts', async ({ page }) => {
  await page.goto(`${APP}/#/chats`)
  await page.getByText('Billing SQL question').first().click()
  const head = page.locator('[data-pane-head]').filter({ has: meter(page) })
  await expect(head).toContainText(/4 turns ·\s*9\.3K \/ 1M\s*· \$0\.27/)
  await meter(page).click()
  await expect(panel(page)).toContainText('Gemini 4 Neon')
  await expect(panel(page).getByTestId('token-context')).toHaveText('Context 1% used')
  await expect(panel(page).getByTestId('token-no-parts')).toHaveText("Antigravity doesn't report what fills the context.")
  await expect(panel(page).getByTestId('token-parts')).toHaveCount(0)
  for (const line of ['52.4K · $0.27', '27.9K', '22.6K']) await expect(panel(page)).toContainText(line)
  await page.keyboard.press('Escape')

  // 터미널에서 돈 세션은 기록 파일로 센 크기와 쓴 양뿐이다: 한도도 구성도 까닭도 없다
  await page.getByText('acme/web terminal session').first().click()
  await expect(meter(page)).toHaveText('63.4K')
  await meter(page).click()
  await expect(panel(page).getByTestId('token-context')).toHaveText('Context')
  await expect(panel(page).getByTestId('token-no-parts')).toHaveCount(0)
  await expect(panel(page)).toContainText('484.5K · $0.41')
  await page.keyboard.press('Escape')

  // 문맥도 쓴 양도 없는 대화의 머리 줄은 그대로다
  await page.getByText('Neo4j index question').first().click()
  await expect(page.getByText(/^\d+ turns · \$\d+\.\d\d$/)).toBeVisible()
  await expect(meter(page)).toHaveCount(0)
})
