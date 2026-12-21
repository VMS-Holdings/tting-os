import { expect, test, type Page } from '@playwright/test'
import { refill } from './rich'

const APP = 'http://127.0.0.1:4803'
const bar = (page: Page) => page.locator('[data-tasks-bar] [data-screen-head]')
const board = (page: Page) => page.frameLocator('[data-screen="tasks"] iframe')

test('the task room head changes the assignee, due date and project in place', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1004`)
  const head = page.locator('[data-task-fields]')
  await expect(head.getByTestId('task-assignee')).toHaveText('Me')
  await expect(head.getByTestId('task-due')).toHaveText('No due date')

  await head.getByTestId('task-assignee').click()
  await page.getByRole('menuitemradio', { name: 'Sam Carter' }).click()
  await expect(head.getByTestId('task-assignee')).toHaveText('Sam Carter')

  await head.getByTestId('task-due').click()
  await page.getByRole('button', { name: 'Tomorrow' }).click()
  await expect(head.getByTestId('task-due')).toHaveText(/^Due \d/)

  await head.getByTestId('task-project').click()
  await page.getByRole('menuitemradio', { name: 'web' }).click()
  await expect(head.getByTestId('task-project')).toHaveText('web')

  await page.getByRole('button', { name: 'Details' }).click()
  await page.getByRole('tab', { name: /Activity/ }).click()
  const log = page.getByRole('tabpanel')
  await expect(log.getByText('Assigned to Sam Carter')).toBeVisible()
  await expect(log.getByText(/^Due date set to/)).toBeVisible()
  await expect(log.getByText('Moved to project web')).toBeVisible()
  await page.keyboard.press('Escape')

  await head.getByTestId('task-due').click()
  await page.getByTestId('task-due-clear').click()
  await expect(head.getByTestId('task-due')).toHaveText('No due date')

  // 사람 화면에 바로 반영된다
  await page.goto(`${APP}/#/people`)
  const people = page.frameLocator('[data-screen="people"] iframe')
  await people.getByRole('rowheader', { name: /Sam Carter/ }).click()
  // 그 할 일의 실행 기록 줄에도 같은 제목이 들어 있어 할 일 줄만 집는다
  await expect(people.getByText('Review extending impression log S3 retention from 90 to 180 days', { exact: true })).toBeVisible()
})

test('a task that came from outside says the original stays as it is', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  await page.locator('[data-task-fields]').getByTestId('task-assignee').click()
  await expect(page.getByText('The original in Linear stays as it is.', { exact: false })).toBeVisible()
})

test('new task: pick the fields, and @name offers a person from People', async ({ page }) => {
  await page.goto(`${APP}/#/mail`)
  await expect(page.locator('[data-screen="mail"] [data-screen-head]')).toBeVisible()
  await page.keyboard.press('n')
  const dialog = page.locator('[data-float] [data-float-composer]')
  const title = dialog.locator('[data-rich-input]')
  await title.fill('@Zed nobody by that name')
  await expect(dialog.getByTestId('task-assignee')).toHaveText('Me')
  await expect(dialog.getByTestId('mention-suggest')).toHaveCount(0)

  await refill(title, '@Mike Send the Q1 quote')
  // 편집기가 친 글을 다 받은 뒤에 고른다
  await expect(title).toHaveText('@Mike Send the Q1 quote')
  await expect(dialog.getByTestId('mention-suggest')).toBeVisible()
  await dialog.getByTestId('mention-suggest').click()
  await expect(title).toHaveText('Send the Q1 quote')
  await expect(dialog.getByTestId('task-assignee')).toHaveText('Mike Jensen')
  await dialog.getByTestId('task-due').click()
  await page.getByRole('dialog').getByRole('button', { name: 'Today', exact: true }).click()
  await title.press('Enter')
  await expect(dialog).toBeHidden()

  await page.goto(`${APP}/#/tasks`)
  const card = board(page).getByRole('button', { name: /Send the Q1 quote/ })
  await expect(card).toContainText('Mike Jensen')
  await expect(card).toContainText('Due today')
})

test('the task screen filters by assignee, due date and project in both views', async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 900 })
  await page.goto(`${APP}/#/tasks`)
  await expect(page.getByTestId('tasks-count')).toHaveText('16 tasks')
  await bar(page).getByRole('button', { name: 'Assignee' }).click()
  await page.getByRole('menuitemradio', { name: /Sam Carter/ }).click()
  await expect(page.getByTestId('tasks-count')).toHaveText('3 tasks')
  await expect(board(page).getByRole('button', { name: /Share agency API key rotation schedule/ })).toBeVisible()
  await expect(board(page).getByRole('button', { name: /Measure Neo4j index rebuild time/ })).toHaveCount(0)

  await bar(page).getByRole('radio', { name: 'List' }).click()
  await expect(board(page).locator('[draggable="true"]')).toHaveCount(3)
  await bar(page).getByRole('button', { name: 'Clear filters' }).click()
  await expect(page.getByTestId('tasks-count')).toHaveText('16 tasks')

  await bar(page).getByRole('button', { name: 'Due date' }).click()
  await page.getByRole('menuitemradio', { name: /^Today/ }).click()
  await expect(page.getByTestId('tasks-count')).toHaveText('1 task')
  await expect(board(page).locator('[draggable="true"]')).toHaveText(/Scope down Slack alert bot/)
  await bar(page).getByRole('button', { name: 'Clear filters' }).click()

  await bar(page).getByRole('button', { name: 'Project' }).click()
  await page.getByRole('menuitemradio', { name: /ads-billing/ }).click()
  await expect(page.getByTestId('tasks-count')).toHaveText('3 tasks')
})

test('a narrow window folds the three filters into one button and keeps the bar on one line', async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 720 })
  await page.goto(`${APP}/#/tasks`)
  await expect(page.getByTestId('more-filters')).toBeVisible()
  await expect(bar(page).getByRole('button', { name: 'Assignee' })).toBeHidden()
  expect((await bar(page).boundingBox())!.height).toBeLessThan(60)
  await page.getByTestId('more-filters').click()
  await page.getByRole('menuitem', { name: 'Assignee' }).click()
  await page.getByRole('menuitemradio', { name: /Mike Jensen/ }).click()
  await expect(page.getByTestId('tasks-count')).toHaveText('2 tasks')
})

test('the ⋯ menu of a card changes the assignee and the due date', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  const card = board(page).getByRole('button', { name: /Taxonomy of ad creative rejection reasons/ })
  await card.hover()
  await card.getByRole('button', { name: 'Menu' }).click()
  await board(page).getByRole('menuitem', { name: 'Assignee' }).click()
  await board(page).getByRole('menuitemradio', { name: 'Sarah Brooks' }).click()
  await expect(card).toContainText('Sarah Brooks')
  await card.hover()
  await card.getByRole('button', { name: 'Menu' }).click()
  await board(page).getByRole('menuitem', { name: 'Due date' }).click()
  await board(page).getByRole('menuitem', { name: 'Tomorrow', exact: true }).click()
  await expect(card).toContainText(/Due \d/)
})
