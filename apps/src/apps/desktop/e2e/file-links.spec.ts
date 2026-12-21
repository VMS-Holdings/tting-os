// 대화 속 로컬 파일 경로: 인라인 코드 · 글 · file:// 링크가 눌리는 링크가 되고, http 링크는 그대로다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const PDF = '/Users/alex/.tting/workspace/out/자금조달계획서_조용진.pdf'
const msg = (page: Page) => page.locator('[data-screen="chats"]').getByText('Saved the filled form to').locator('xpath=ancestor::div[contains(@class,"min-w-0")][1]')
const fileLinks = (page: Page) => msg(page).locator('[data-file-link]')

test('a Korean file path in inline code is a link that names the file and opens on click', async ({ page }) => {
  await page.goto(`${APP}/#/chats?session=S3003`)
  const link = fileLinks(page).filter({ hasText: '자금조달계획서_조용진.pdf' })
  await expect(link).toHaveCount(1)
  await expect(link).toHaveText(PDF)
  await expect(link).toHaveAttribute('data-file-link', PDF)
  await expect(link).toHaveAttribute('title', `Open ${PDF}`)
  await link.click()
  // 브라우저(고정 자료)에서는 앱에서만 열린다고 알린다. 앱에서는 기본 앱(PDF 는 미리보기)이 연다
  await expect(page.getByText('Files open in the desktop app.')).toBeVisible()
})

test('a plain-text path drops the line suffix and the Korean particle, and file:// links decode', async ({ page }) => {
  await page.goto(`${APP}/#/chats?session=S3003`)
  await expect(fileLinks(page)).toHaveCount(3)
  const sql = fileLinks(page).filter({ hasText: 'billing.sql' })
  await expect(sql).toHaveText('/Users/alex/.tting/workspace/out/billing.sql:12')
  await expect(sql).toHaveAttribute('data-file-link', '/Users/alex/.tting/workspace/out/billing.sql')
  await expect(msg(page)).toContainText('billing.sql:12에 있어요')
  const sheet = fileLinks(page).filter({ hasText: 'the Q1 sheet' })
  await expect(sheet).toHaveAttribute('data-file-link', '/Users/alex/My Files/rates Q1.xlsx')
})

test('http links in the same message stay plain web links', async ({ page }) => {
  await page.goto(`${APP}/#/chats?session=S3003`)
  const web = msg(page).getByRole('link', { name: 'the docs site' })
  await expect(web).toHaveAttribute('href', 'https://example.com/spec.pdf')
  await expect(web).not.toHaveAttribute('data-file-link', /.*/)
})

test('paths that are not files (routes, globs, relative names) stay text', async ({ page }) => {
  await page.goto(`${APP}/#/chats?session=S3003`)
  const other = page.locator('[data-screen="chats"]').getByText('Apply').locator('xpath=ancestor::div[contains(@class,"min-w-0")][1]')
  await expect(other.locator('[data-file-link]')).toHaveCount(0)
})

test('a file this chat made opens in the file pane beside it, not in another app', async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 960 })
  await page.goto(`${APP}/?seed=topics#/chats?session=S3003`)
  const link = page.locator('[data-file-link$="/acme/report.pdf"]')
  await expect(link).toHaveText('/Users/alex/.tting/workspace/acme/report.pdf')
  await link.click()
  const files = page.getByTestId('files-pane')
  await expect(files.getByTestId('file-pdf')).toBeVisible()
  await expect(files.getByRole('tab', { name: /report\.pdf/ })).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByText('Files open in the desktop app.')).toHaveCount(0)
})
