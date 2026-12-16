import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const open = (page: Page, hash: string) => page.goto(`${APP}/#/${hash}`)
const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Main navigation' })
const tabs = (page: Page) => page.getByRole('radiogroup', { name: 'Views' }).getByRole('radio')
const tab = (page: Page, name: string) => page.getByRole('radiogroup', { name: 'Views' }).getByRole('radio', { name, exact: true })
/** 사이드바 항목 (화면 id). 숫자가 붙는 항목이 있어 이름으로 찾지 않는다 */
const side = (page: Page, screen: string) => sidebar(page).getByTestId(`nav-${screen}`)

test('the side navigation and the heading stay on every screen, Settings included', async ({ page }) => {
  for (const hash of ['today', 'tasks', 'rooms', 'chats', 'explorer', 'note', 'mail', 'people', 'trigger', 'graph', 'plugins', 'skills', 'market', 'help', 'settings']) {
    await open(page, hash)
    await expect(sidebar(page), hash).toBeVisible()
    await expect(page.locator('[data-render-error]')).toHaveCount(0)
  }
  const box = await sidebar(page).boundingBox()
  expect(box?.y).toBe(0)
  expect(box?.height).toBe(page.viewportSize()!.height)
  await expect(sidebar(page).getByRole('button')).toHaveText([/^Today/, /^Explorer/, /^Task/, /^Free chats/, /^Note/, /^Mail/, /^People/, /^Automations/, /^Graph/, /^Plugins/, /^Skills/, /^Hello/, /acme/, /^Help/, /^Settings/])
})

test('Today is the first sidebar item, above Explorer, and the app opens on it', async ({ page }) => {
  await page.goto(`${APP}/`)
  await expect(page.locator('[data-screen="today"]')).toBeVisible()
  await expect(side(page, 'today')).toHaveAttribute('aria-current', 'page')
  await expect(tabs(page)).toHaveCount(0)
  const y = async (testid: string) => (await page.getByTestId(testid).boundingBox())!.y
  expect(await y('nav-today')).toBeLessThan(await y('nav-explorer'))
  expect(await y('nav-graph')).toBeLessThan(await y('nav-extensions'))
  expect(await y('nav-extensions')).toBeLessThan(await y('nav-plugins'))
  expect(await y('nav-plugins')).toBeLessThan(await y('nav-skills'))
  // 켜진 플러그인의 메뉴는 Extensions 묶음 안, 플러그인 항목 아래다
  const hello = (await sidebar(page).getByRole('button', { name: 'Hello' }).boundingBox())!.y
  expect(await y('nav-skills')).toBeLessThan(hello)
  await side(page, 'mail').click()
  await side(page, 'today').click()
  await expect(page).toHaveURL(/#\/today$/)
})

test('the three tabs show only on the Task screens, where the Task item stays lit', async ({ page }) => {
  const picked = { tasks: 'Task', rooms: 'Chatting', explorer: 'Explorer' } as Record<string, string>
  for (const hash of ['today', 'tasks', 'rooms', 'chats', 'explorer', 'note', 'mail', 'people', 'trigger', 'graph', 'plugins', 'skills', 'market', 'plugin?key=hello', 'help', 'settings']) {
    await open(page, hash)
    await expect(page.getByTestId('nav-back')).toBeVisible()
    if (!picked[hash]) {
      await expect(tabs(page), hash).toHaveCount(0)
      continue
    }
    await expect(tabs(page), hash).toHaveText(['Task', 'Chatting', 'Explorer'])
    await expect(tabs(page).and(page.locator('[aria-checked=true]')), hash).toHaveText([picked[hash]])
    await expect(side(page, 'tasks'), hash).toHaveAttribute('aria-current', 'page')
  }
})

test('the Explorer tab always opens the folder screen, not the last sidebar screen', async ({ page }) => {
  await open(page, 'explorer?key=FP-acme-web')
  await side(page, 'mail').click()
  await expect(page).toHaveURL(/#\/mail$/)
  await side(page, 'tasks').click()
  await tab(page, 'Explorer').click()
  await expect(page).toHaveURL(/#\/explorer\?key=FP-acme-web$/)
  await tab(page, 'Explorer').click()
  await expect(page).toHaveURL(/#\/explorer$/)
  await side(page, 'plugins').click()
  await side(page, 'tasks').click()
  await tab(page, 'Explorer').click()
  await expect(page).toHaveURL(/#\/explorer$/)
})

test('1 to 4 go to Today, Task, Chatting and Explorer', async ({ page }) => {
  await open(page, 'mail')
  await expect(page.locator('[data-screen="mail"] [data-shell-actions]')).toBeVisible()
  for (const [key, url] of [['2', /#\/tasks$/], ['3', /#\/rooms$/], ['4', /#\/explorer$/], ['1', /#\/today$/]] as const) {
    await page.keyboard.press(key)
    await expect(page, key).toHaveURL(url)
  }
  await expect(side(page, 'today')).toHaveAttribute('aria-current', 'page')
})

test('Task is one menu: the sidebar item stays lit while the tabs switch between its three views', async ({ page }) => {
  await open(page, 'today')
  await sidebar(page).getByRole('button', { name: 'Task' }).click()
  await expect(page).toHaveURL(/#\/tasks$/)
  await expect(tab(page, 'Task')).toBeChecked()
  await expect(tab(page, 'Explorer')).not.toBeChecked()
  await expect(sidebar(page).getByRole('button', { name: 'Task' })).toHaveAttribute('aria-current', 'page')
  const board = page.frameLocator('[data-screen="tasks"] iframe')
  await expect(board.getByRole('heading', { name: 'In Progress' })).toBeVisible()
  await page.locator('[data-tasks-bar]').getByRole('radio', { name: 'List' }).click()
  await expect(board.locator('[draggable="true"]').first()).toBeVisible()
  await expect(board.getByText('Needs approval')).toBeVisible()

  await tab(page, 'Explorer').click()
  await expect(page).toHaveURL(/#\/explorer$/)
  await expect(tab(page, 'Explorer')).toBeChecked()
  await expect(side(page, 'tasks')).toHaveAttribute('aria-current', 'page')
  await side(page, 'mail').click()
  await expect(page).toHaveURL(/#\/mail$/)
  await expect(tabs(page)).toHaveCount(0)
  await expect(side(page, 'mail')).toHaveAttribute('aria-current', 'page')
})

test('N brings up the floating input away from the four screens and puts the cursor in it on Today', async ({ page }) => {
  await open(page, 'mail')
  await expect(page.locator('[data-screen="mail"] [data-shell-actions]')).toBeVisible()
  const text = page.locator('[data-float-composer] textarea')
  await expect(text).toHaveCount(0)
  await page.keyboard.press('n')
  await expect(text).toBeFocused()
  await text.fill('Write the launch checklist')
  await page.keyboard.press('Enter')
  await expect(text).toHaveCount(0)
  await page.getByText('Task created: Write the launch checklist').click()
  await expect(page).toHaveURL(/#\/rooms\?task=/)

  await open(page, 'today')
  const today = page.frameLocator('[data-screen="today"] iframe')
  await expect(text).toBeVisible()
  await expect(today.getByTestId('merge-tasks')).toBeVisible()
  await page.keyboard.press('n')
  await expect(text).toBeFocused()
  await page.keyboard.type('n is just a letter here')
  await expect(text).toHaveValue('n is just a letter here')
})

test('Combine tasks from another screen opens a window there, and the Task screen combines in place', async ({ page }) => {
  await open(page, 'mail')
  await page.locator('[data-screen="mail"]').getByTestId('merge-tasks').click()
  await expect(page.getByTestId('merge-dialog')).toBeVisible()
  await expect(page).toHaveURL(/#\/mail$/)
  await page.keyboard.press('Escape')

  await open(page, 'tasks')
  await page.locator('[data-screen="tasks"]').getByTestId('merge-tasks').click()
  const board = page.frameLocator('[data-screen="tasks"] iframe')
  await expect(board.getByText('Pick two or more cards to combine')).toBeVisible()
  await expect(board.getByRole('checkbox').first()).toBeVisible()
  await expect(page.getByTestId('merge-dialog')).toHaveCount(0)
})

test('a board column adds a task in place', async ({ page }) => {
  await open(page, 'tasks')
  const board = page.frameLocator('[data-screen="tasks"] iframe')
  const todo = board.locator('section', { has: page.getByRole('heading', { name: 'Todo' }) })
  await todo.getByTestId('column-add').click()
  await todo.getByRole('textbox').fill('Call the agency')
  await page.keyboard.press('Enter')
  await expect(todo.getByText('Call the agency')).toBeVisible()
})

test('Settings opens inside the frame and Escape goes back', async ({ page }) => {
  await open(page, 'tasks')
  await page.keyboard.press('Meta+,')
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible()
  await expect(sidebar(page).getByRole('button', { name: 'Settings' })).toHaveAttribute('aria-current', 'page')
  await expect(tabs(page)).toHaveCount(0)
  await page.getByRole('navigation', { name: 'Settings' }).getByRole('button', { name: 'Models' }).click()
  await expect(page).toHaveURL(/#\/settings\?tab=models/)
  await page.keyboard.press('Escape')
  await expect(page).toHaveURL(/#\/tasks$/)
})

test('back and forward walk the history from the heading and the keyboard', async ({ page }) => {
  await open(page, 'today')
  await expect(page.getByTestId('nav-back')).toBeDisabled()
  await side(page, 'tasks').click()
  await tab(page, 'Chatting').click()
  await page.getByTestId('nav-back').click()
  await expect(page).toHaveURL(/#\/tasks$/)
  await page.getByTestId('nav-forward').click()
  await expect(page).toHaveURL(/#\/rooms$/)
  await page.keyboard.press('Meta+[')
  await expect(page).toHaveURL(/#\/tasks$/)
  await page.keyboard.press('Meta+]')
  await expect(page).toHaveURL(/#\/rooms$/)
  await expect(page.getByTestId('nav-forward')).toBeDisabled()
})

test('old addresses land on the new screens', async ({ page }) => {
  await open(page, 'board')
  await expect(page).toHaveURL(/#\/tasks\?key=window\.board$/)
  await expect(page.locator('[data-tasks-bar]').getByRole('radio', { name: 'Board' })).toBeChecked()
  await open(page, 'docs')
  await expect(page).toHaveURL(/#\/help\?tab=docs$/)
  await expect(page.getByRole('tab', { name: 'Docs' })).toHaveAttribute('data-state', 'active')
  await expect(page.getByText(/^tting-os \d/)).toBeVisible()
})

test('switching the workspace changes tasks, chats and today together', async ({ page }) => {
  await open(page, 'tasks')
  await expect(page.getByTestId('tasks-count')).toHaveText('16 tasks')
  await page.getByTestId('workspace-picker').click()
  await page.getByRole('menuitemradio', { name: 'side' }).click()
  await expect(page.getByTestId('tasks-count')).toHaveText('0 tasks')
  await tab(page, 'Chatting').click()
  await expect(page.getByText('0 rooms')).toBeVisible()
  await side(page, 'chats').click()
  await expect(page.getByText('0 chats')).toBeVisible()
  await side(page, 'today').click()
  await expect(page.frameLocator('[data-screen="today"] iframe').getByTestId('today-todo')).toContainText('No tasks for today')
  await page.getByTestId('workspace-picker').click()
  await page.getByRole('menuitemradio', { name: 'acme' }).click()
  await side(page, 'tasks').click()
  await tab(page, 'Chatting').click()
  await expect(page.getByText('3 rooms')).toBeVisible()
  await side(page, 'chats').click()
  await expect(page.getByText('3 chats')).toBeVisible()
})

test('the tutorial starts on Today, then shows the three tabs on the Task screen', async ({ page }) => {
  await page.goto(`${APP}/?tour=0#/mail`)
  const card = page.getByRole('dialog')
  await expect(card.getByText('Welcome to tting-os')).toBeVisible()
  await expect(page).toHaveURL(/#\/today$/)
  await page.keyboard.press('ArrowRight')
  await expect(card.getByText('The app opens on Today, the first item in the sidebar', { exact: false })).toBeVisible()
  await expect(page.locator('[data-tour-overlay] .outline-accent')).toHaveCount(1)
  await page.keyboard.press('ArrowRight')
  await page.keyboard.press('ArrowRight')
  await expect(card.getByText('This input floats at the bottom of Today, Task, Chatting and Explorer.', { exact: false })).toBeVisible()
  await expect(page.locator('[data-tour-overlay] .outline-accent')).toHaveCount(1)
  await page.keyboard.press('ArrowRight')
  await expect(card.getByText('Three tabs')).toBeVisible()
  await expect(card.getByText('three ways to look at your tasks', { exact: false })).toBeVisible()
  await expect(page).toHaveURL(/#\/tasks$/)
  await expect(tab(page, 'Task')).toBeChecked()
  await expect(page.locator('[data-tour-overlay] .outline-accent')).toHaveCount(1)
  for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowRight')
  await expect(card.getByText('Today is at the top.', { exact: false })).toBeVisible()
})
