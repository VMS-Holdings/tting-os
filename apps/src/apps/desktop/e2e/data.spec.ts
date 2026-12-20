// 설정 → 가져오기 · 내보내기: 날짜별 폴더로 내보내고, 먼저 확인한 뒤 가져오고, AI 가 쓸 폴더를 만든다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const open = (page: Page) => page.goto(`${APP}/#/settings?tab=data`)
const screen = (page: Page) => page.locator('[data-screen="settings"]')

test('the menu is under System and exports every section by default into the downloads folder', async ({ page }) => {
  await open(page)
  const nav = page.getByRole('navigation', { name: 'Settings' })
  await expect(nav.locator('[data-menu="data"]')).toHaveText('Import & export')
  await expect(screen(page).getByRole('heading', { name: 'Import & export', level: 1 })).toBeVisible()
  const boxes = page.getByTestId('data-sections').getByRole('checkbox')
  await expect(boxes).toHaveCount(9)
  for (const b of await boxes.all()) await expect(b).toBeChecked()
  await expect(page.getByLabel('Make the folder in')).toHaveValue('/Users/alex/Downloads')
  await page.getByTestId('data-export').click()
  await expect(screen(page)).toContainText('Exported 1,284 records over 47 days')
  await expect(screen(page)).toContainText('/Users/alex/Downloads/tting-task-manager-20261218-091500')
})

test('days can be picked, and an empty or backwards range cannot be exported', async ({ page }) => {
  await open(page)
  const go = page.getByTestId('data-export')
  await page.getByRole('radio', { name: 'Pick days' }).click()
  await expect(go).toBeDisabled()
  await page.getByLabel('From').fill('2026-12-12')
  await page.getByLabel('Until').fill('2026-12-10')
  await expect(go).toBeDisabled()
  await page.getByLabel('Until').fill('2026-12-14')
  await expect(go).toBeEnabled()
  // 아무것도 고르지 않으면 내보낼 수 없다
  for (const b of await page.getByTestId('data-sections').getByRole('checkbox').all()) await b.click()
  await expect(go).toBeDisabled()
  await page.getByRole('checkbox', { name: 'Tasks' }).click()
  await go.click()
  await expect(screen(page)).toContainText('Exported 18 records over 3 days')
})

test('a folder is checked first, then imported, and problems and warnings are listed', async ({ page }) => {
  await open(page)
  const path = page.getByLabel('Folder to import')
  const run = page.getByTestId('data-import')
  await expect(run).toBeDisabled()
  await path.fill('/Users/alex/tting-task-manager-20261218-091500')
  await page.getByTestId('data-check').click()
  const preview = page.getByTestId('data-preview')
  await expect(preview).toContainText('Check: 55 new · 2 changed · 30 unchanged · 0 different · 0 failed. Nothing has changed yet.')
  await expect(preview.locator('[data-kind]')).toHaveText([/^Tasks12230/, /^Chats3/, /^Activity40/])
  await run.click()
  await expect(page.getByTestId('data-result')).toContainText('Imported: 55 new')
  await expect(page.getByTestId('data-preview')).toHaveCount(0)
  await expect(run).toBeDisabled()

  await path.fill('/Users/alex/bad')
  await page.getByTestId('data-check').click()
  await expect(page.getByTestId('data-preview')).toContainText('1 line could not be read')
  await expect(page.getByTestId('data-danger')).toContainText('task tracker:404 is not here')
  await expect(page.getByTestId('data-warn')).toContainText('put it in records/2026-12-11/')

  await path.fill('/Users/alex/missing')
  await page.getByTestId('data-check').click()
  await expect(screen(page)).toContainText('No such file or directory')
  await expect(page.getByTestId('data-preview')).toHaveCount(0)
})

test('a folder for an AI agent is made, and the request to paste names it', async ({ page }) => {
  await open(page)
  await expect(screen(page)).toContainText('Bring data from another tool with AI')
  const make = page.getByTestId('data-prepare')
  await expect(make).toBeDisabled()
  await page.getByLabel('2. Make a folder for the AI').fill('/Users/alex/from-jira')
  await make.click()
  await expect(page.getByTestId('data-prompt')).toContainText('into a tting-task-manager data folder at /Users/alex/from-jira')
  await expect(page.getByRole('button', { name: 'Copy' })).toBeEnabled()
  await page.getByRole('button', { name: 'Install in CLIs' }).click()
  await expect(page).toHaveURL(/doc=setup/)
})
