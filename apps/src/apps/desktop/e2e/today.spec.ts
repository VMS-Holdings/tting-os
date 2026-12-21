// 오늘 화면: 「내 차례」 · 오늘 할 일 · 일정, 처음 켰을 때의 「시작하기」, 빈 화면.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const open = (page: Page, hash: string, seed = '') => page.goto(`${APP}/${seed ? `?seed=${seed}` : ''}#/${hash}`)
const today = (page: Page) => page.frameLocator('[data-screen="today"] iframe')

test('My turn lists the same waiting work the heading does, plus mail, sign-in and requests', async ({ page }) => {
  await open(page, 'today')
  const turn = today(page).getByTestId('my-turn')
  await expect(turn.locator('[data-turn="approval"]')).toContainText('Automate ad billing report')
  await expect(turn.locator('[data-turn="approval"]')).toContainText('Start a new Run')
  const waiting = turn.locator('[data-turn="approval"], [data-turn="question"], [data-turn="result"]')
  await expect(waiting).toHaveCount(3)
  await expect(turn.locator('[data-turn="finish"]')).toContainText('Finish this task?')
  await expect(turn.locator('[data-turn="mail"]').first()).toContainText('Mail draft · to Mina Park · written by AI')

  // 다섯 줄 뒤는 더보기로 (heading 의 작업 목록과 같다)
  await expect(turn.locator('[data-turn]:not([data-turn="knowledge"])')).toHaveCount(5)
  await expect(today(page).getByTestId('my-turn-more')).toHaveText('4 more')
  await today(page).getByTestId('my-turn-more').click()
  await expect(turn.locator('[data-turn="reauth"]')).toContainText('Linear')
  await expect(turn.locator('[data-turn="request"]')).toContainText('Request · Slack')

  await page.getByTestId('live-work').click()
  await expect(page.getByTestId('live-work-list').locator('[data-live]:not([data-live="working"])')).toHaveCount(3)
})

test('the heading counts what Today counts, and closing the finish question lowers both', async ({ page }) => {
  await open(page, 'today')
  const section = today(page).getByRole('heading', { name: 'My turn' }).locator('..')
  const mine = page.getByTestId('live-mine')
  await expect(section).toContainText('10')
  await expect(mine).toHaveText('My turn 10')
  await today(page).locator('[data-turn="finish"]').getByRole('button', { name: 'Close' }).click()
  await expect(section).toContainText('9')
  await expect(mine).toHaveText('My turn 9')
})

test('an approval is not answered on Today: the row only opens its room', async ({ page }) => {
  await open(page, 'today')
  const row = today(page).locator('[data-turn="approval"]')
  await expect(row.getByRole('button')).toHaveText(['Open'])
  await row.getByRole('button', { name: 'Open' }).click()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001/)
})

test('the finish question keeps Done and close on its row', async ({ page }) => {
  await open(page, 'today')
  const row = today(page).locator('[data-turn="finish"]')
  await row.getByRole('button', { name: 'Close' }).click()
  await expect(row).toHaveCount(0)
  await page.reload()
  await today(page).locator('[data-turn="finish"]').getByRole('button', { name: 'Done' }).click()
  await expect(today(page).locator('[data-turn="finish"]')).toHaveCount(0)
  await expect(page.getByText('Marked done')).toBeVisible()
})

test('a hundred pieces of knowledge stay one line in My turn and five in their own list', async ({ page }) => {
  await open(page, 'today', 'many')
  const row = today(page).locator('[data-turn="knowledge"]')
  await expect(row).toContainText('102 pieces of knowledge to check')
  await expect(row).toContainText('Candidates 100 · Conflicts 2')
  const list = today(page).getByTestId('today-check')
  await expect(list.locator('[data-check]')).toHaveCount(5)
  await expect(today(page).getByTestId('today-check-more')).toHaveText('97 more')
  await today(page).getByTestId('today-check-more').click()
  await expect(list.locator('[data-check]')).toHaveCount(25)
  await list.locator('[data-check="candidate"]').first().getByRole('button', { name: 'Correct' }).click()
  await expect(row).toContainText('101 pieces of knowledge to check')
})

test('knowledge waiting over a week sits in its own list, outside My turn, and is archived at once', async ({ page }) => {
  await open(page, 'today', 'many')
  const stale = today(page).getByTestId('today-check-stale')
  await expect(stale).toContainText('3 unconfirmed for over 7 days')
  await expect(stale.locator('[data-check="stale"]').first()).toContainText('Fact 1 still unconfirmed after a week')
  await expect(stale.locator('[data-check="stale"]')).toHaveCount(3)
  await expect(today(page).locator('[data-turn="knowledge"]')).toContainText('102 pieces of knowledge to check')
  await today(page).getByTestId('today-check-archive').click()
  await expect(page.getByText('Archived 3')).toBeVisible()
  await expect(stale).toHaveCount(0)
  await expect(today(page).getByTestId('today-check').locator('[data-check]')).toHaveCount(5)
})

test("today's tasks put what is due first and show what each one waits for", async ({ page }) => {
  await open(page, 'today')
  const rows = today(page).getByTestId('today-todo').locator('[role="button"]')
  await expect(rows.first()).toContainText('Scope down Slack alert bot permissions')
  await expect(rows.first()).toContainText('Due today')
  await expect(rows.nth(1)).toContainText('ads-billing')
  await expect(rows.nth(1).locator('[data-live="approval"]')).toBeVisible()
  await expect(today(page).locator('[data-tour="board"]')).toHaveCount(0)
  await rows.nth(1).click()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001$/)
})

test('a reply waiting in a task chat shows on its Today row and its room row until the room is opened', async ({ page }) => {
  const title = 'Review extending impression log S3 retention'
  await open(page, 'today')
  const row = today(page).getByTestId('today-todo').locator('[role="button"]').filter({ hasText: title })
  await expect(row.locator('[data-live]')).toHaveText('New reply')

  await open(page, 'rooms')
  const rooms = page.locator('[data-screen="rooms"]')
  const room = rooms.locator('[data-tour="rooms-list"]').getByRole('button', { name: /#T1004/ })
  await expect(room.locator('[data-live="answered"]')).toHaveText('New reply')
  await room.click()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1004$/)
  await expect(rooms.getByText('roughly $28 more a month')).toBeVisible()
  await expect(rooms.locator('[data-live="answered"]')).toHaveCount(0)

  await open(page, 'today')
  await expect(row).toBeVisible()
  await expect(row.locator('[data-live]')).toHaveCount(0)
})

test('a task written on Today says AI is answering, then that the reply has come', async ({ page }) => {
  await open(page, 'today')
  await expect(today(page).getByTestId('today-todo')).toContainText('Scope down Slack alert bot permissions')
  await page.keyboard.press('n')
  const text = page.locator('[data-float] [data-float-composer] [data-rich-input]')
  await expect(text).toBeFocused()
  await text.fill('Check the Q1 invoice totals')
  await page.keyboard.press('Enter')
  const row = today(page).getByTestId('today-todo').locator('[role="button"]').filter({ hasText: 'Check the Q1 invoice totals' })
  await expect(row.locator('[data-live="working"]')).toBeVisible()
  await expect(row.locator('[data-live="answered"]')).toHaveText('New reply')
  // 방을 열어 보고 있는 동안 온 답은 안 읽은 답이 되지 않는다
  await row.click()
  await expect(page).toHaveURL(/#\/rooms\?task=/)
  const rooms = page.locator('[data-screen="rooms"]')
  const mine = rooms.locator('[data-task-head], [data-tour="rooms-list"] .bg-selected')
  await expect(mine).toHaveCount(2)
  const box = page.getByTestId('task-composer').locator('[data-rich-input]')
  await box.fill('And the totals for Q2?')
  await box.press('Enter')
  await expect(rooms.getByText('Let me know if you need anything else.')).toBeVisible()
  await expect(mine.locator('[data-live]')).toHaveCount(0)
  await open(page, 'today')
  await expect(row).toBeVisible()
  await expect(row.locator('[data-live]')).toHaveCount(0)
})

test('a reply read in Free chats is read for the task that chat belongs to', async ({ page }) => {
  await open(page, 'chats?session=S3007', 'linked')
  const chats = page.locator('[data-screen="chats"]')
  await expect(chats.getByText('The PDF is saved under out/loan-plan.pdf.')).toBeVisible()
  const float = page.locator('[data-float] [data-float-composer]')
  await float.locator('[data-rich-input]').fill('Which scopes did you drop?')
  await float.locator('[data-rich-input]').press('Enter')
  await expect(float.getByRole('button', { name: 'Stop' })).toBeVisible()
  await expect(float.getByRole('button', { name: 'Stop' })).toHaveCount(0)
  await expect(chats.getByText('send a follow-up to that Run instead of starting a new one')).toBeVisible()

  await open(page, 'today', 'linked')
  const todo = today(page).getByTestId('today-todo')
  await expect(todo.locator('[data-live="approval"]')).toBeVisible()
  await expect(todo.locator('[role="button"]').filter({ hasText: 'Scope down Slack alert bot permissions' }).locator('[data-live]')).toHaveCount(0)
})

test('the schedule shows the events collected for today', async ({ page }) => {
  await open(page, 'today')
  const agenda = today(page).getByTestId('today-agenda')
  await expect(agenda.locator('time')).toHaveText(['10:30', '14:00', '17:00'])
  await expect(agenda).toContainText('Sarah Brooks, Mike Jensen · Room 3F')
  await expect(today(page).getByTestId('today-waiting')).toContainText('Reply from partner contact')
})

test('a first run shows four steps, follows what is really done, and closes for good', async ({ page }) => {
  await open(page, 'today', 'empty')
  const start = today(page).getByTestId('getting-started')
  await expect(start).toContainText('1 / 4')
  await expect(start.locator('[data-step]')).toHaveCount(4)
  await expect(start.locator('[data-step="model"]')).toHaveAttribute('data-done', 'true')
  await expect(start.locator('[data-step="model"]')).toContainText('Found Claude Code signed in')
  await expect(today(page).getByTestId('my-turn')).toHaveCount(0)
  await expect(page.getByTestId('usage-rings')).toHaveCount(0)

  await expect(start.locator('[data-step]').first()).toHaveAttribute('data-step', 'model')

  await start.locator('[data-step="connect"]').getByRole('button', { name: 'Connect' }).click()
  await expect(page).toHaveURL(/#\/tasks$/)
  await expect(page.locator('[data-screen="tasks"]').getByTestId('tasks-guide')).toBeVisible()
  await page.keyboard.press('1')
  await expect(page).toHaveURL(/#\/today$/)
  await start.locator('[data-step="task"]').getByRole('button', { name: 'Write' }).click()
  const title = page.locator('[data-float] [data-float-composer] [data-rich-input]')
  await expect(title).toBeFocused()
  await title.fill('Draft the launch plan')
  await page.keyboard.press('Enter')
  await expect(start).toContainText('2 / 4')
  await expect(start.locator('[data-step="task"]')).toHaveAttribute('data-done', 'true')
  await expect(today(page).getByTestId('today-todo')).toContainText('Draft the launch plan')

  // 작업 폴더 단계는 오늘 화면에 있는 채로 「새 프로젝트」 창을 열고, 만들면 끝난다
  // 할 일이 생긴 뒤에는 할 일 화면에 안내가 없으므로 설정으로 간다. Esc 로 돌아온다 (초점이 가려진 칸에 남지 않는다)
  await start.locator('[data-step="connect"]').getByRole('button', { name: 'Connect' }).click()
  await expect(page).toHaveURL(/#\/settings\?tab=connections$/)
  await page.keyboard.press('Escape')
  await expect(page).toHaveURL(/#\/today$/)
  await start.locator('[data-step="folder"]').getByRole('button', { name: 'Pick a folder' }).click()
  const project = page.getByTestId('new-project-dialog')
  await expect(page).toHaveURL(/#\/today$/)
  await project.getByRole('radio', { name: 'Empty project' }).click()
  await project.getByLabel('Name').fill('launch')
  await project.getByRole('button', { name: 'Create' }).click()
  await expect(project).toHaveCount(0)
  await expect(page).toHaveURL(/#\/today$/)
  await expect(start).toContainText('3 / 4')
  await expect(start.locator('[data-step="folder"]')).toHaveAttribute('data-done', 'true')

  await start.getByRole('button', { name: 'Close Get started' }).click()
  await expect(start).toHaveCount(0)
  await today(page).getByTestId('today-agenda').getByRole('button', { name: 'Connect a calendar' }).click()
  await expect(page).toHaveURL(/#\/settings\?tab=connections$/)
})

test('an empty Chatting screen says what to do with one button', async ({ page }) => {
  await open(page, 'rooms', 'empty')
  const rooms = page.getByTestId('rooms-none')
  await expect(rooms).toContainText('Every task gets a room where you talk with AI.')
  await expect(rooms.getByRole('button')).toHaveText(['Write your first task'])
  await rooms.getByRole('button').click()
  await expect(page.locator('[data-float] [data-float-composer] [data-rich-input]')).toBeFocused()
})

test('the tutorial points at the task views, the floating input, the rooms, My turn and Help', async ({ page }) => {
  await page.goto(`${APP}/?tour=0#/today`)
  const card = page.getByRole('dialog')
  const spot = page.locator('[data-tour-overlay] .outline-accent')
  await expect(card.getByText('Gather tasks, hand them over, answer')).toBeVisible()
  await expect(spot).toHaveCount(0)
  for (const title of ['Where tasks gather', 'Hand it to AI', 'The chat where AI works', 'My turn', 'Learn more']) {
    await page.keyboard.press('ArrowRight')
    await expect(card.getByText(title)).toBeVisible()
    await expect(spot).toHaveCount(1)
  }
  await page.keyboard.press('Enter')
  await expect(card).toHaveCount(0)
})

test('on a first run the tutorial highlights nothing where a card is missing, and puts the highlight straight on the floating input', async ({ page }) => {
  await page.goto(`${APP}/?seed=empty&tour=1#/today`)
  const card = page.getByRole('dialog')
  const spot = page.locator('[data-tour-overlay] .outline-accent')
  await expect(card.getByText('2 / 6')).toBeVisible()
  await expect(spot).toHaveCount(1)

  // 다음 단계로 넘긴 뒤 입력을 처음 비추는 프레임부터 칸이 입력 자리에 있다 (앞 단계의 자리에서 옮겨 오지 않는다)
  const first = await page.evaluate(
    () =>
      new Promise<number[]>((resolve) => {
        const read = () => {
          const el = document.querySelector('[data-tour-overlay] .outline-accent')
          const at = document.querySelector('[data-tour="float-composer"]')
          const on = document.querySelector('[role=dialog]')?.textContent?.includes('3 / 6')
          if (!el || !at || !on) return void requestAnimationFrame(read)
          const [r, t] = [el.getBoundingClientRect(), at.getBoundingClientRect()]
          resolve([r.x - t.x, r.y - t.y, r.width - t.width, r.height - t.height].map(Math.round))
        }
        window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }))
        requestAnimationFrame(read)
      }),
  )
  expect(first).toEqual([-6, -6, 12, 12])

  // 처음 켠 오늘에는 「내 차례」 카드가 없다. 앞에서 비추던 것을 계속 비추지 않는다
  await page.keyboard.press('ArrowRight')
  await page.keyboard.press('ArrowRight')
  await expect(card.getByText('5 / 6')).toBeVisible()
  await expect(spot).toHaveCount(0)
})
