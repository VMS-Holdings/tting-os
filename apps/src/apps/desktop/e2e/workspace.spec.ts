import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const settings = (page: Page) => page.locator('[data-screen="settings"]')
const row = (page: Page, name: string) => settings(page).locator(`[data-workspace="${name}"]`)
const picker = (page: Page) => page.getByTestId('workspace-picker')

test('Settings lists the workspaces; a new one is made and becomes the one in use', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=workspace`)
  await expect(settings(page).getByRole('heading', { name: 'Workspace' })).toBeVisible()
  await expect(row(page, 'acme')).toContainText('In use')
  await expect(row(page, 'side')).toBeVisible()

  await settings(page).getByTestId('workspace-new').click()
  const dialog = page.getByTestId('workspace-dialog')
  await expect(dialog.getByRole('button', { name: 'Create' })).toBeDisabled()
  await dialog.getByLabel('Name').fill('개인')
  await expect(dialog.getByTestId('workspace-where')).toHaveText('Kept in ~/.tting/workspace/개인')
  await dialog.getByRole('button', { name: 'Create' }).click()
  await expect(row(page, '개인')).toContainText('In use')
  await expect(row(page, 'acme')).not.toContainText('In use')
  await page.getByTestId('settings-back').click()
  await expect(picker(page)).toBeVisible()
  await expect(picker(page)).toContainText('개인')
})

test('renaming carries the tasks along, and only an empty workspace can be deleted', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=workspace`)
  await page.getByTestId('workspace-menu-acme').click()
  await expect(page.getByRole('menuitem', { name: 'Delete' })).toBeDisabled()
  await page.getByRole('menuitem', { name: 'Rename' }).click()
  const dialog = page.getByTestId('workspace-dialog')
  await expect(dialog.getByLabel('Name')).toHaveValue('acme')
  await dialog.getByLabel('Name').fill('우리 팀')
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect(row(page, '우리 팀')).toContainText('In use')
  await expect(row(page, 'acme')).toHaveCount(0)

  await page.getByTestId('workspace-menu-side').click()
  await page.getByRole('menuitem', { name: 'Delete' }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Delete' }).click()
  await expect(row(page, 'side')).toHaveCount(0)
  await expect(picker(page)).toHaveCount(0)

  await page.goto(`${APP}/#/explorer`)
  await expect(page.locator('[data-screen="explorer"]').getByRole('navigation', { name: 'Path' }).getByRole('button')).toHaveText(['우리 팀'])
  await expect(page.locator('[data-screen="explorer"] [data-entry-type="folder"]', { hasText: 'web' })).toBeVisible()
})

test('the workspace picker in the side navigation makes a new workspace and leads to renaming', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  await picker(page).click()
  await page.getByRole('menuitem', { name: 'New workspace' }).click()
  await page.getByTestId('workspace-dialog').getByLabel('Name').fill('lab')
  await page.getByTestId('workspace-dialog').getByRole('button', { name: 'Create' }).click()
  await expect(picker(page)).toContainText('lab')
  await picker(page).click()
  await page.getByRole('menuitem', { name: 'Rename' }).click()
  await expect(page).toHaveURL(/#\/settings\?tab=workspace$/)
})
