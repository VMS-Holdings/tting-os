// Figma: 사용자가 만든 토큰으로 연결하고, 댓글은 오늘 화면에서 확인해야 올라간다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const service = (page: Page) => page.locator('[data-service="figma"]')

test('the Figma window lists what to choose and takes the token', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  await service(page).getByRole('button', { name: 'Add account' }).click()
  const dialog = page.getByRole('dialog', { name: 'Connect Figma' })
  await expect(dialog.getByRole('button', { name: 'Open Figma' })).toBeVisible()
  for (const scope of ['current_user:read', 'file_content:read', 'file_metadata:read', 'file_comments:read', 'file_comments:write']) await expect(dialog.getByText(scope, { exact: true })).toBeVisible()

  await dialog.getByRole('button', { name: 'See pictures' }).click()
  await expect(dialog.getByRole('img')).toHaveCount(4)
  await dialog.getByRole('button', { name: 'Hide pictures' }).click()
  const save = dialog.getByRole('button', { name: 'Check & save' })
  await expect(save).toBeDisabled()
  await dialog.getByLabel('Token', { exact: true }).fill('not-a-real-token')
  await expect(dialog.getByRole('checkbox', { name: 'Show as tasks' })).toBeChecked()
  await expect(dialog.getByRole('checkbox', { name: 'Post comments' })).toBeChecked()
  await save.click()
  await expect(dialog).toHaveCount(0)

  const row = page.locator('[data-connection^="figma"]')
  await expect(row.getByLabel('Post comments')).toBeChecked()
  await expect(page.locator('[data-task-mcp*="figma"]')).toContainText('Comments that mention you, in files linked on Slack, Linear, or mail')

  // 새 토큰을 넣으면 같은 연결이 이어진다
  await row.getByRole('button', { name: 'Menu' }).click()
  await page.getByRole('menuitem', { name: 'Change…' }).click()
  await dialog.getByLabel('Token', { exact: true }).fill('another-token')
  await save.click()
  await expect(dialog).toHaveCount(0)
  await expect(row).toHaveCount(1)
})

const connect = async (page: Page) => {
  await service(page).getByRole('button', { name: 'Add account' }).click()
  const dialog = page.getByRole('dialog', { name: 'Connect Figma' })
  await dialog.getByLabel('Token', { exact: true }).fill('not-a-real-token')
  await dialog.getByRole('button', { name: 'Check & save' }).click()
  await expect(dialog).toHaveCount(0)
  // 읽고 난 모습은 다시 켜서 본다
  const row = page.locator('[data-task-mcp*="figma"]')
  await expect(row.getByRole('switch')).toBeChecked()
  await row.getByRole('switch').click()
  await expect(row.getByRole('switch')).not.toBeChecked()
  await row.getByRole('switch').click()
  await expect(row.getByRole('switch')).toBeChecked()
  return row
}

test('the app finds the files, and a link is only for one it cannot find', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  const row = await connect(page)
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(row).toContainText('4 files · 3 open tasks')
  await expect(row.getByRole('button', { name: 'Add file links' })).toHaveCount(0)
  await row.getByRole('button', { name: 'Task MCP settings' }).click()
  const dialog = page.getByRole('dialog', { name: 'Task MCP settings' })
  await expect(dialog.getByLabel('More file links (optional)')).toHaveValue('')
  await expect(dialog.getByRole('button', { name: 'Save' })).toBeEnabled()
})

test('when no file is found, the row says where files come from and takes a link', async ({ page }) => {
  await page.goto(`${APP}/?seed=empty#/settings?tab=connections`)
  const row = await connect(page)
  await expect(row).toContainText('No files found yet')
  await row.getByRole('button', { name: 'Add file links' }).click()
  await expect(page.getByRole('dialog', { name: 'Task MCP settings' }).getByLabel('More file links (optional)')).toBeVisible()
})

test('a Figma comment is posted only after its whole text is shown and confirmed', async ({ page }) => {
  await page.goto(`${APP}/?seed=figma#/today`)
  const today = page.frameLocator('[data-screen="today"] iframe')
  await today.getByTestId('my-turn-more').click()
  const turns = today.locator('[data-turn="message"]')
  await expect(turns).toHaveCount(1)
  await expect(turns).toContainText('Figma comment · On: Billing page · Invoice table · written by AI')
  await turns.getByRole('button', { name: 'Open' }).click()
  const dialog = page.getByTestId('waiting-message')
  await expect(dialog).toContainText('Post this comment on Figma?')
  await expect(dialog).toContainText('Which one should we use?')
  await dialog.getByRole('button', { name: 'Post' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(turns).toHaveCount(0)
})

test('the Figma guide shows every step in the docs', async ({ page }) => {
  await page.goto(`${APP}/#/help?tab=docs&doc=figma`)
  await expect(page.getByRole('heading', { name: 'Connect Figma' })).toBeVisible()
  await expect(page.locator('figure img')).toHaveCount(4)
})
