// 새 할 일의 정리: 만들면 바로 카드가 생겨 「정리하는 중」이 보이고, 끝나면 새로고침 없이 제목과 본문이 바뀐다.
// 고정 자료의 `?tidy=ok` · `?tidy=fail` 이 서버의 정리를 흉내 낸다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const input = (page: Page) => page.locator('[data-float] [data-rich-input]')
const board = (page: Page) => page.frameLocator('[data-screen="tasks"] iframe')
const room = (page: Page) => page.locator('[data-screen="rooms"]')
const tidy = (page: Page, how: 'ok' | 'fail', hash: string, more = '') => page.goto(`${APP}/?tidy=${how}${more}#/${hash}`)

test('the floating input: the card says it is being tidied, then shows the new title and body', async ({ page }) => {
  await tidy(page, 'ok', 'tasks')
  await input(page).fill('Look into why the pixel fires twice\nIt started on Monday.')
  await input(page).press('Enter')
  const card = board(page).locator('[data-task-card]', { hasText: 'Look into why the pixel fires twice' })
  await expect(card.locator('[data-tidy="waiting"]')).toHaveText('Tidying up')
  const after = board(page).locator('[data-task-card]', { hasText: 'Tidied title' })
  await expect(after).toBeVisible()
  await expect(after.locator('[data-tidy]')).toHaveCount(0)
  await expect(card).toHaveCount(0)

  await after.click()
  await expect(room(page).getByRole('heading', { name: 'Tidied title' })).toBeVisible()
  await room(page).getByRole('button', { name: 'Details' }).click()
  const details = page.getByRole('tabpanel')
  await expect(details.getByRole('heading', { name: 'Goal' })).toBeVisible()
  await expect(details.getByRole('heading', { name: 'What I wrote' })).toBeVisible()
  await expect(details.getByText('It started on Monday.')).toBeVisible()
  await page.getByRole('tab', { name: /Activity/ }).click()
  await expect(details.getByText('Tidied up: title · description')).toBeVisible()
})

test('the board’s “+ Task”: tidied the same way without a chat', async ({ page }) => {
  await tidy(page, 'ok', 'tasks')
  const todo = board(page).locator('section', { has: page.getByRole('heading', { name: 'Todo' }) })
  await todo.getByTestId('column-add').click()
  await todo.getByRole('textbox').fill('call the agency about the rates')
  await page.keyboard.press('Enter')
  await expect(todo.locator('[data-task-card]', { hasText: 'call the agency' }).locator('[data-tidy="waiting"]')).toBeVisible()
  await expect(todo.locator('[data-task-card]', { hasText: 'Tidied title' })).toBeVisible()
})

test('Explorer: the file says it is being tidied, then takes the new title', async ({ page }) => {
  await tidy(page, 'ok', 'explorer?key=FP-acme-web')
  await input(page).fill('tidy the sign-in copy please')
  await input(page).press('Enter')
  const entries = page.locator('[data-screen="explorer"] [data-entry-type="task"]')
  await expect(entries.filter({ hasText: 'tidy the sign-in copy' }).locator('[data-tidy="waiting"]')).toBeVisible()
  await expect(entries.filter({ hasText: 'Tidied title' })).toBeVisible()
})

test('the task room shows it too, and a title written meanwhile stays', async ({ page }) => {
  await tidy(page, 'ok', 'explorer')
  await input(page).fill('Open this one right away')
  await input(page).press('Meta+Enter')
  await expect(room(page).locator('[data-task-head] [data-tidy="waiting"]')).toBeVisible()
  await room(page).getByRole('button', { name: 'Edit', exact: true }).click()
  const dialog = page.getByRole('dialog')
  await dialog.locator('#task-title').fill('My own title')
  // 고치는 동안 정리가 끝나도 쓰던 글이 바뀌지 않는다
  await expect(room(page).locator('[data-task-head] [data-tidy]')).toHaveCount(0, { timeout: 10_000 })
  await expect(dialog.locator('#task-title')).toHaveValue('My own title')
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect(room(page).getByRole('heading', { name: 'My own title' })).toBeVisible()
  await room(page).getByRole('button', { name: 'Details' }).click()
  // 제목만 고쳤으므로 정리된 본문은 남는다
  await expect(page.getByRole('tabpanel').getByRole('heading', { name: 'Goal' })).toBeVisible()
})

test('when it fails the task stays, says so, and can be tidied again', async ({ page }) => {
  await tidy(page, 'fail', 'explorer')
  await input(page).fill('Check the invoices')
  await input(page).press('Meta+Enter')
  const head = room(page).locator('[data-task-head]')
  await expect(head.locator('[data-tidy="failed"]')).toHaveText('Not tidied')
  await expect(head.getByRole('heading', { name: 'Check the invoices' })).toBeVisible()
  await head.getByRole('button', { name: 'Tidy again' }).click()
  await expect(head.locator('[data-tidy="waiting"]')).toBeVisible()
  await expect(head.getByRole('heading', { name: 'Tidied title' })).toBeVisible()
  await expect(head.getByRole('button', { name: 'Tidy again' })).toHaveCount(0)
})

test('the board menu can tidy again, and the marks are in Korean', async ({ page }) => {
  await tidy(page, 'fail', 'tasks', '&lang=ko')
  await input(page).fill('송장 확인')
  await input(page).press('Enter')
  const card = board(page).locator('[data-task-card]', { hasText: '송장 확인' })
  await expect(card.locator('[data-tidy="failed"]')).toHaveText('정리하지 못함')
  await card.hover()
  await card.getByRole('button', { name: '메뉴' }).click()
  await board(page).getByRole('menuitem', { name: '다시 정리' }).click()
  await expect(card.locator('[data-tidy="waiting"]')).toHaveText('정리하는 중')
  await expect(board(page).locator('[data-task-card]', { hasText: 'Tidied title' })).toBeVisible()
})
