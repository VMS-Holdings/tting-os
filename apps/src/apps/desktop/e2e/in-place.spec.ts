// 새 할 일 · 할 일 합치기는 어느 화면에서나 그 자리에서 한다: 다른 탭 · 화면으로 옮겨 가지 않는다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'

/** `frame`: 제목 줄이 보기 칸 안에 있다. `own`: 그 화면이 스스로 받는 명령 (나머지는 셸의 창) */
const SCREENS: { hash: string; frame?: boolean; own?: ('new_task' | 'merge')[] }[] = [
  { hash: 'today', frame: true, own: ['new_task'] },
  { hash: 'tasks', own: ['merge'] },
  { hash: 'rooms' },
  { hash: 'rooms?task=%23T1001' },
  { hash: 'explorer?tab=archive' },
  { hash: 'note', frame: true },
  { hash: 'mail' },
  { hash: 'people', frame: true },
  { hash: 'trigger', frame: true },
  { hash: 'graph', frame: true },
  { hash: 'plugins' },
  { hash: 'market' },
  { hash: 'plugin?key=hello' },
  { hash: 'help' },
  { hash: 'help?tab=docs' },
  { hash: 'settings' },
  { hash: 'settings?tab=models' },
]

const here = (page: Page) => page.url().split('#')[1]
const unit = (page: Page, s: (typeof SCREENS)[number]) => {
  const at = `[data-screen="${s.hash.split('?')[0]}"]`
  return s.frame ? page.frameLocator(`${at} iframe`).locator('[data-shell-actions]') : page.locator(`${at} [data-shell-actions]`)
}

async function combineInDialog(page: Page) {
  const dialog = page.getByTestId('merge-dialog')
  await expect(dialog.getByTestId('merge-search')).toBeFocused()
  await expect(dialog.getByTestId('merge-run')).toBeDisabled()
  await dialog.locator('[data-merge-row="#T1003"]').click()
  await dialog.locator('[data-merge-row="#T1004"]').click()
  await expect(dialog.getByTestId('merge-picked')).toHaveText('2 picked')
  await dialog.getByTestId('merge-run').click()
  await expect(dialog).toBeHidden()
  await expect(page.getByText('Combined 1')).toBeVisible()
}

for (const s of SCREENS)
  test(`New task and Combine tasks happen on the screen you are on: ${s.hash}`, async ({ page }) => {
    await page.goto(`${APP}/#/${s.hash}`)
    const buttons = unit(page, s)
    await expect(buttons.getByRole('button')).toHaveCount(3)
    const at = here(page)

    await buttons.getByTestId('new-task').click()
    const title = `Written on ${s.hash.split('?')[0]}`
    if (s.own?.includes('new_task')) {
      const composer = page.frameLocator('[data-screen="today"] iframe').getByTestId('composer-title')
      await expect(composer).toBeFocused()
      await expect(page.getByTestId('new-task-dialog')).toHaveCount(0)
      await composer.fill(title)
      await page.keyboard.press('Enter')
      await expect(page.frameLocator('[data-screen="today"] iframe').getByTestId('today-todo')).toContainText(title)
    } else {
      const dialog = page.getByTestId('new-task-dialog')
      await expect(dialog.getByTestId('composer-title')).toBeFocused()
      await expect(dialog.locator('[data-task-fields]').getByRole('button')).toHaveCount(3)
      await dialog.getByTestId('composer-title').fill(title)
      await page.keyboard.press('Enter')
      await expect(dialog).toBeHidden()
      await expect(page.getByText(`Task created: ${title}`)).toBeVisible()
    }
    expect(here(page), 'after New task').toBe(at)

    await buttons.getByTestId('merge-tasks').click()
    if (s.own?.includes('merge')) {
      const board = page.frameLocator('[data-screen="tasks"] iframe')
      await expect(board.getByText('Pick two or more cards to combine')).toBeVisible()
      await expect(page.getByTestId('merge-dialog')).toHaveCount(0)
      await board.getByRole('button', { name: 'Cancel' }).click()
    } else await combineInDialog(page)
    expect(here(page), 'after Combine tasks').toBe(at)
    await expect(page.locator('[data-render-error]')).toHaveCount(0)
  })

test('the Explorer folder screen takes both buttons itself: the task goes into the open folder and files are picked to combine', async ({ page }) => {
  await page.goto(`${APP}/#/explorer?key=FP-acme-web`)
  const screen = page.locator('[data-screen="explorer"]')
  await screen.getByTestId('new-task').click()
  const composer = screen.getByTestId('explorer-composer')
  await expect(composer.getByTestId('composer-title')).toBeFocused()
  await expect(page.getByTestId('new-task-dialog')).toHaveCount(0)
  await composer.getByTestId('composer-title').fill('Written in the web folder')
  await page.keyboard.press('Enter')
  await expect(screen.locator('[data-entry-type="task"]', { hasText: 'Written in the web folder' })).toBeVisible()
  await expect(page).toHaveURL(/#\/explorer\?key=FP-acme-web$/)

  await page.goto(`${APP}/#/explorer`)
  await screen.getByTestId('merge-tasks').click()
  await expect(screen.getByTestId('explorer-merge')).toBeVisible()
  await expect(page.getByTestId('merge-dialog')).toHaveCount(0)
  await expect(page).toHaveURL(/#\/explorer$/)
})

test('the combine window finds tasks by name and keeps the one you choose', async ({ page }) => {
  await page.goto(`${APP}/#/mail`)
  await page.locator('[data-screen="mail"]').getByTestId('merge-tasks').click()
  const dialog = page.getByTestId('merge-dialog')
  const rows = dialog.locator('[data-merge-row]')
  await expect(rows.first()).toBeVisible()
  const all = await rows.count()
  await dialog.getByTestId('merge-search').fill('pixel')
  await expect(rows).toHaveText([/Conversion pixel fires twice/])
  await rows.first().click()
  await dialog.getByTestId('merge-search').fill('no such task')
  await expect(dialog.getByText('No tasks match')).toBeVisible()
  await dialog.getByTestId('merge-search').fill('')
  await expect(rows).toHaveCount(all)
  await expect(dialog.getByTestId('merge-picked')).toHaveText('1 picked')
  await expect(dialog.getByTestId('merge-run')).toBeDisabled()
  await dialog.locator('[data-merge-row="#T1003"]').click()
  await dialog.getByRole('combobox', { name: 'Keep' }).click()
  await page.getByRole('option', { name: /Scope down Slack alert bot/ }).click()
  await dialog.getByTestId('merge-run').click()
  await expect(dialog).toBeHidden()
  await expect(page).toHaveURL(/#\/mail$/)

  await page.goto(`${APP}/#/tasks`)
  const board = page.frameLocator('[data-screen="tasks"] iframe')
  await expect(board.getByText(/Scope down Slack alert bot/)).toBeVisible()
  await expect(board.getByText('Conversion pixel fires twice')).toHaveCount(0)
})

test('Escape closes either window and leaves the screen as it was', async ({ page }) => {
  await page.goto(`${APP}/#/plugins`)
  const screen = page.locator('[data-screen="plugins"]')
  await screen.getByTestId('merge-tasks').click()
  await expect(page.getByTestId('merge-dialog')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByTestId('merge-dialog')).toHaveCount(0)
  await page.keyboard.press('n')
  await expect(page.getByTestId('new-task-dialog').getByTestId('composer-title')).toBeFocused()
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await expect(page.getByTestId('new-task-dialog')).toHaveCount(0)
  await expect(page).toHaveURL(/#\/plugins$/)

  // 설정에서는 Esc 가 창만 닫고, 한 번 더 눌러야 설정에서 나간다
  await page.goto(`${APP}/#/settings?tab=models`)
  await page.locator('[data-screen="settings"]').getByTestId('merge-tasks').click()
  await expect(page.getByTestId('merge-dialog')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByTestId('merge-dialog')).toHaveCount(0)
  await page.keyboard.press('n')
  await expect(page.getByTestId('new-task-dialog').getByTestId('composer-title')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(page.getByTestId('new-task-dialog')).toHaveCount(0)
  await expect(page).toHaveURL(/#\/settings\?tab=models$/)
  await page.keyboard.press('Escape')
  await expect(page).toHaveURL(/#\/plugins$/)
})

test('⌘Enter in the new-task window adds the task and opens its room', async ({ page }) => {
  await page.goto(`${APP}/#/graph`)
  await page.frameLocator('[data-screen="graph"] iframe').getByTestId('new-task').click()
  const dialog = page.getByTestId('new-task-dialog')
  await dialog.getByTestId('composer-title').fill('Open this one right away')
  await page.keyboard.press('Meta+Enter')
  await expect(page).toHaveURL(/#\/rooms\?task=/)
  await expect(dialog).toHaveCount(0)
})
