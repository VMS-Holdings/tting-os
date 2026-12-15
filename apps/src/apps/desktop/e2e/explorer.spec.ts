import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const open = (page: Page, hash = 'explorer') => page.goto(`${APP}/#/${hash}`)
const screen = (page: Page) => page.locator('[data-screen="explorer"]')
const entry = (page: Page, key: string) => screen(page).locator(`[data-entry="${key}"]`)
const crumbs = (page: Page) => screen(page).getByRole('navigation', { name: 'Path' })
const tab = (page: Page, name: string) => page.getByRole('radiogroup', { name: 'Views' }).getByRole('radio', { name, exact: true })

test('the Explorer tab opens folders: projects, my folders, the screens and the archive', async ({ page }) => {
  await open(page, 'today')
  await tab(page, 'Explorer').click()
  await expect(page).toHaveURL(/#\/explorer$/)
  await expect(crumbs(page).getByRole('button')).toHaveText(['acme'])
  for (const key of ['folder:FP-acme-web', 'folder:FP-acme-ads-billing', 'folder:F-reading', 'sys:note', 'sys:mail', 'sys:people', 'sys:archive', 'group:active']) await expect(entry(page, key)).toBeVisible()
  await expect(entry(page, 'sys:archive')).toContainText('3 finished tasks')
  await expect(entry(page, 'folder:FP-acme-web')).toContainText('2 tasks')

  await entry(page, 'sys:note').dblclick()
  await expect(page).toHaveURL(/#\/note$/)
  await expect(tab(page, 'Explorer')).toBeChecked()
  await page.getByTestId('nav-explorer').click()
  await expect(page).toHaveURL(/#\/explorer$/)
})

test('a project folder holds a group for work in progress, the other tasks as files, and folders', async ({ page }) => {
  await open(page)
  await entry(page, 'folder:FP-acme-ads-billing').dblclick()
  await expect(page).toHaveURL(/#\/explorer\?key=FP-acme-ads-billing$/)
  await expect(crumbs(page).getByRole('button')).toHaveText(['acme', 'ads-billing'])
  await expect(entry(page, 'group:active')).toContainText('1 task')
  await expect(entry(page, 'task:T1016')).toContainText('Backlog')
  await expect(entry(page, 'sys:archive')).toHaveCount(0)

  await entry(page, 'group:active').dblclick()
  await expect(crumbs(page).getByRole('button')).toHaveText(['acme', 'ads-billing', 'In progress'])
  await expect(entry(page, 'task:T1001')).toBeVisible()
  await entry(page, 'task:T1001').dblclick()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001$/)

  await page.getByTestId('nav-back').click()
  await page.getByTestId('nav-back').click()
  await expect(crumbs(page).getByRole('button')).toHaveText(['acme', 'ads-billing'])
  await crumbs(page).getByRole('button', { name: 'acme' }).click()
  await expect(page).toHaveURL(/#\/explorer$/)
})

test('a new folder with a kind and an emoji, renamed from the right-click menu, and undone', async ({ page }) => {
  await open(page)
  await page.getByTestId('new-folder').click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel('Name').fill('Launch plan')
  await dialog.getByTestId('folder-emoji-pick').click()
  await dialog.getByRole('option', { name: '🚀' }).click()
  await dialog.getByRole('button', { name: 'Create' }).click()
  const made = screen(page).locator('[data-entry-type="folder"]', { hasText: 'Launch plan' })
  await expect(made).toContainText('🚀')

  await made.click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Rename' }).click()
  await page.getByRole('dialog').getByLabel('Name').fill('Launch')
  await page.getByRole('dialog').getByRole('button', { name: 'Save' }).click()
  const renamed = screen(page).getByRole('button', { name: /^Launch,/ })
  await expect(renamed).toBeVisible()
  await expect(screen(page).getByText('Launch plan')).toHaveCount(0)

  await renamed.click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Info' }).click()
  await expect(page.getByRole('dialog')).toContainText('Folder')
  await page.keyboard.press('Escape')

  await page.locator('body').press('z')
  await expect(screen(page).getByText('Launch plan')).toBeVisible()
})

test('dragging moves a task into a folder and into the archive, and it comes back', async ({ page }) => {
  await open(page)
  await expect(entry(page, 'folder:F-reading')).toContainText('Empty')
  await entry(page, 'task:T1004').dragTo(entry(page, 'folder:F-reading'))
  await expect(entry(page, 'folder:F-reading')).toContainText('1 task')
  await expect(entry(page, 'task:T1004')).toHaveCount(0)

  await entry(page, 'task:T1003').dragTo(entry(page, 'sys:archive'))
  await expect(entry(page, 'sys:archive')).toContainText('4 finished tasks')
  await entry(page, 'sys:archive').dblclick()
  await expect(page).toHaveURL(/#\/explorer\?tab=archive$/)
  await expect(entry(page, 'task:T1003')).toContainText('Done')
  await expect(entry(page, 'folder:F-sprint41')).toBeVisible()

  await entry(page, 'task:T1003').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Restore' }).click()
  await expect(entry(page, 'task:T1003')).toHaveCount(0)
  await crumbs(page).getByRole('button', { name: 'acme' }).click()
  await expect(entry(page, 'task:T1003')).toContainText('Todo')
})

test('arrow keys move between icons, Enter opens, and the list shows the same things', async ({ page }) => {
  await open(page)
  await entry(page, 'folder:FP-acme-ads-billing').click()
  await page.keyboard.press('ArrowRight')
  await expect(entry(page, 'folder:FP-acme-audience')).toHaveAttribute('aria-pressed', 'true')
  await page.keyboard.press('ArrowRight')
  await page.keyboard.press('Enter')
  await expect(crumbs(page).getByRole('button')).toHaveText(['acme', 'web'])
  await page.keyboard.press('Meta+ArrowUp')
  await expect(page).toHaveURL(/#\/explorer$/)

  const icons = await screen(page).locator('[data-entry]').count()
  await screen(page).getByRole('radio', { name: 'List' }).click()
  await expect(screen(page).locator('[data-list-view] [data-entry]')).toHaveCount(icons)
  await entry(page, 'folder:FP-acme-web').dblclick()
  await expect(entry(page, 'folder:F-launch')).toContainText('Q1 launch')
  await page.reload()
  await expect(screen(page).locator('[data-list-view]')).toBeVisible()
})

test('the Folders plugin is shown as part of the app and adds no view to the task screen', async ({ page }) => {
  await open(page, 'tasks')
  await expect(page.locator('[data-tasks-bar]').getByRole('radio')).toHaveText(['Board', 'List'])
  await open(page, 'plugins')
  await expect(page.locator('[data-screen="plugins"]').getByText('Now part of the app').first()).toBeVisible()
})
