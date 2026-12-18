// 떠 있는 입력: 오늘 · 할 일 · 대화 · Explorer 에 같은 부품이 같은 자리에 늘 떠 있고, 그 밖의 화면에서는 N · 「새 할 일」로 같은 자리에 불러낸다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const float = (page: Page) => page.locator('[data-float-composer]')
const input = (page: Page) => float(page).locator('[data-rich-input]')
/** 글 칸의 블록마다 글 (문단 · 제목 · 목록 항목) */
const blocks = (page: Page) => input(page).evaluate((el) => Array.from(el.children, (c) => c.textContent))
const target = (page: Page) => float(page).getByTestId('float-target')
const board = (page: Page) => page.frameLocator('[data-screen="tasks"] iframe')
const today = (page: Page) => page.frameLocator('[data-screen="today"] iframe')
const box = async (page: Page) => {
  await expect(float(page)).toHaveCount(1)
  await expect(float(page)).toBeVisible()
  const b = (await float(page).boundingBox())!
  return [b.x, b.y, b.width, b.height]
}
/** 화면이 다 그려진 뒤에 잰다 */
const settled = async (page: Page, hash: string) => {
  const name = hash.split('?')[0]!
  const framed = ['today', 'note', 'people', 'trigger', 'graph'].includes(name)
  const scope = framed ? page.frameLocator(`[data-screen="${name}"] iframe`) : page.locator(`[data-screen="${name}"]`)
  await expect(scope.locator('[data-screen-head]').first(), hash).toBeVisible()
}

const ALWAYS = ['today', 'tasks', 'rooms', 'rooms?task=%23T1001', 'chats?session=S3003', 'explorer', 'explorer?key=FP-acme-web', 'explorer?tab=archive']
const CALLED = ['chats', 'note', 'mail', 'people', 'trigger', 'graph', 'plugins', 'market', 'plugin?key=hello', 'help', 'settings']

for (const [width, height] of [[1024, 800], [1280, 800], [1440, 900], [960, 620]] as const)
  test(`the floating input is one part at one place on every screen (${width}×${height})`, async ({ page }) => {
    await page.setViewportSize({ width, height })
    const seen: number[][] = []
    for (const hash of ALWAYS) {
      await page.goto(`${APP}/#/${hash}`)
      await settled(page, hash)
      seen.push(await box(page))
      await expect(float(page).getByRole('combobox', { name: 'Model' }), hash).toBeVisible()
      // 글 칸과 아래 줄이 입력 밖으로 넘치지 않는다
      expect(await float(page).evaluate((el) => el.scrollWidth <= el.clientWidth + 1), hash).toBe(true)
    }
    for (const hash of CALLED) {
      await page.goto(`${APP}/#/${hash}`)
      await settled(page, hash)
      await expect(float(page), hash).toHaveCount(0)
      await page.keyboard.press('n')
      await expect(input(page), hash).toBeFocused()
      seen.push(await box(page))
      await page.keyboard.press('Escape')
      await expect(float(page), hash).toHaveCount(0)
    }
    for (const b of seen) expect(b).toEqual(seen[0])
    // 본문 아래쪽 가운데에 떠 있다: 본문 가로 가운데, 아래에서 16px, 폭은 720px 까지
    await page.goto(`${APP}/#/explorer`)
    const body = (await page.locator('[data-screen="explorer"] [data-screen-body]').boundingBox())!
    const [x, y, w, h] = seen[0]!
    expect(Math.abs(x! + w! / 2 - (body.x + body.width / 2))).toBeLessThan(1)
    expect(Math.round(body.y + body.height - (y! + h!))).toBe(16)
    expect(w).toBe(Math.min(720, body.width - 48))
  })

test('the input is the same in dark and in Korean', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  const light = await box(page)
  await page.goto(`${APP}/?theme=dark&lang=ko#/tasks`)
  await expect(target(page)).toHaveText('새 할 일')
  expect(await box(page)).toEqual(light)
  await page.goto(`${APP}/?theme=dark&lang=ko#/rooms?task=%23T1001`)
  await expect(target(page)).toContainText('Automate ad billing report')
  expect(await box(page)).toEqual(light)
})

test('Task: sending makes the task right there and sends what was written to the picked model', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  await expect(board(page).getByText('Conversion pixel fires twice')).toBeVisible()
  await page.keyboard.press('n')
  await expect(input(page)).toBeFocused()
  await float(page).getByRole('combobox', { name: 'Model' }).click()
  await page.getByRole('option', { name: /Sonnet/ }).first().click()
  await input(page).fill('Plan the spring campaign\nStart with last year’s numbers.')
  await input(page).press('Enter')
  await expect(page).toHaveURL(/#\/tasks$/)
  await expect(input(page)).toHaveText('')
  await expect(board(page).getByText('Plan the spring campaign')).toBeVisible()
  // heading 의 「진행 중인 작업」에 그 대화가 뜬다
  await page.getByTestId('live-work').click()
  await expect(page.getByTestId('live-work-list').getByText('Plan the spring campaign')).toBeVisible()
  await page.keyboard.press('Escape')
  await page.getByText('Task created: Plan the spring campaign').click()
  await expect(page).toHaveURL(/#\/rooms\?task=/)
  const room = page.locator('[data-screen="rooms"]')
  await expect(room.getByText('Start with last year’s numbers.').first()).toBeVisible()
  await expect(float(page).getByRole('combobox', { name: 'Model' })).toContainText('Sonnet')
  await expect(target(page)).toContainText('Plan the spring campaign')
})

test('Enter sends, Shift+Enter breaks the line, an empty input and Enter while composing Korean do not send', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  await input(page).click()
  await page.keyboard.press('Enter')
  await expect(page.getByText(/^Task created/)).toHaveCount(0)
  await input(page).fill('첫 줄')
  await input(page).press('Shift+Enter')
  await page.keyboard.type('둘째 줄')
  await expect.poll(() => blocks(page)).toEqual(['첫 줄', '둘째 줄'])
  await input(page).evaluate((el) => el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true, isComposing: true })))
  await expect.poll(() => blocks(page)).toEqual(['첫 줄', '둘째 줄'])
  await expect(page.getByText(/^Task created/)).toHaveCount(0)
  await input(page).press('Enter')
  await expect(page.getByText('Task created: 첫 줄')).toBeVisible()
})

test('the text area grows upward with what is written and scrolls past its limit; the bottom edge stays', async ({ page }) => {
  await page.goto(`${APP}/#/explorer`)
  const empty = await box(page)
  await input(page).fill(['one', 'two', 'three', 'four', 'five'].join('\n'))
  const five = await box(page)
  expect(five[1]! + five[3]!).toBe(empty[1]! + empty[3]!)
  expect(five[3]!).toBeGreaterThan(empty[3]!)
  await input(page).fill(Array.from({ length: 40 }, (_, i) => `line ${i}`).join('\n'))
  const many = await box(page)
  expect(many[1]! + many[3]!).toBe(empty[1]! + empty[3]!)
  expect((await input(page).boundingBox())!.height).toBe(200)
  expect(await input(page).evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true)
  await input(page).fill('')
  expect(await box(page)).toEqual(empty)
})

test('⌘Enter makes the task and opens its room', async ({ page }) => {
  await page.goto(`${APP}/#/explorer`)
  await input(page).fill('Open this one right away')
  await input(page).press('Meta+Enter')
  await expect(page).toHaveURL(/#\/rooms\?task=/)
  await expect(page.locator('[data-screen="rooms"]').getByText('Open this one right away').first()).toBeVisible()
})

test('Today: the task shows up in today’s tasks and there is no input at the top', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  await expect(today(page).getByTestId('today-todo').getByRole('button').first()).toBeVisible()
  await expect(today(page).locator('input[type="text"], textarea, [data-rich-input]')).toHaveCount(0)
  await expect(today(page).getByTestId('new-task')).toHaveCount(0)
  await page.keyboard.press('n')
  await expect(input(page)).toBeFocused()
  await input(page).fill('Call the agency about Q1 rates')
  await input(page).press('Enter')
  await expect(page).toHaveURL(/#\/today$/)
  await expect(today(page).getByTestId('today-todo')).toContainText('Call the agency about Q1 rates')
  await expect(page.getByText('Task created: Call the agency about Q1 rates')).toBeVisible()
})

test('Explorer: the task goes into the folder that is open', async ({ page }) => {
  await page.goto(`${APP}/#/explorer?key=FP-acme-web`)
  const screen = page.locator('[data-screen="explorer"]')
  await expect(input(page)).toHaveAttribute('aria-placeholder', /“web”/)
  await expect(float(page).getByTestId('task-project')).toHaveText('web')
  await input(page).fill('Tidy the sign-in copy')
  await input(page).press('Enter')
  const made = screen.locator('[data-entry-type="task"]', { hasText: 'Tidy the sign-in copy' })
  await expect(made).toBeVisible()
  await expect(made).toHaveAttribute('aria-pressed', 'true')
  await expect(page).toHaveURL(/#\/explorer\?key=FP-acme-web$/)
})

test('Chatting: with no room picked the input makes a new task and its room opens in place', async ({ page }) => {
  await page.goto(`${APP}/#/rooms`)
  await expect(page.getByText('Pick a room')).toHaveCount(0)
  await expect(page.locator('[data-screen="rooms"]').getByText('Write below and send')).toBeVisible()
  await expect(page.getByTestId('room-new-task')).toHaveClass(/bg-selected/)
  await expect(target(page)).toHaveText('New task')
  await input(page).fill('Ask the agency for the Q1 rates')
  await input(page).press('Enter')
  await expect(page).toHaveURL(/#\/rooms\?task=/)
  await expect(page.locator('[data-tour="rooms-list"]').getByText('Ask the agency for the Q1 rates')).toBeVisible()
  await expect(target(page)).toContainText('Ask the agency for the Q1 rates')
  await expect(page.locator('[data-screen="rooms"] textarea, [data-screen="rooms"] [data-rich-input]')).toHaveCount(0)
})

test('Chatting: in a room the same input talks to that room; N, + and the target switch it to a new task and back', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  await expect(target(page)).toContainText('Automate ad billing report')
  // 방 안에 박힌 입력칸은 없다: 입력칸은 화면에 하나
  await expect(page.locator('[data-screen="rooms"] textarea, [data-screen="rooms"] [data-rich-input]')).toHaveCount(0)
  await expect(float(page).locator('[data-task-fields]')).toHaveCount(0)
  await input(page).fill('How far along is the query?')
  await input(page).press('Enter')
  await expect(page.locator('[data-screen="rooms"]').getByText('How far along is the query?')).toBeVisible()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001$/)

  await page.locator('[data-screen="rooms"] [data-screen-head]').click({ position: { x: 300, y: 20 } })
  await page.keyboard.press('n')
  await expect(page).toHaveURL(/#\/rooms$/)
  await expect(target(page)).toHaveText('New task')
  await expect(input(page)).toBeFocused()
  await expect(float(page).locator('[data-task-fields]')).toBeVisible()

  // 보낼 곳 메뉴에서 방을 고르면 그 방으로 돌아간다
  await target(page).click()
  await page.getByTestId('float-targets').getByRole('menuitemradio', { name: /clean up daily aggregation query/ }).click()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001$/)
  await target(page).click()
  await page.getByTestId('float-targets').getByRole('menuitemradio', { name: 'New task' }).click()
  await expect(page).toHaveURL(/#\/rooms$/)
  await expect(input(page)).toBeFocused()

  await page.goto(`${APP}/#/rooms?task=%23T1006`)
  await page.getByTestId('room-new-task').click()
  await expect(page).toHaveURL(/#\/rooms$/)
  await expect(input(page)).toBeFocused()
})

test('Free chats: an open chat is written to with the same input, and N writes a new task over it without closing the chat', async ({ page }) => {
  await page.goto(`${APP}/#/chats?session=S3003`)
  const chats = page.locator('[data-screen="chats"]')
  await expect(target(page)).toContainText('Billing SQL question')
  await expect(chats.locator('textarea, [data-rich-input]')).toHaveCount(0)
  await input(page).fill('And per creative?')
  await input(page).press('Enter')
  await expect(chats.getByText('And per creative?')).toBeVisible()

  await input(page).fill('half written for this chat')
  await target(page).click()
  await page.getByTestId('float-targets').getByRole('menuitemradio', { name: 'New task' }).click()
  await expect(target(page)).toHaveText('New task')
  await expect(input(page)).toBeFocused()
  await expect(input(page)).toHaveText('')
  await expect(page).toHaveURL(/#\/chats\?session=S3003$/)
  await page.keyboard.press('Escape')
  await expect(target(page)).toContainText('Billing SQL question')
  await expect(input(page)).toHaveText('half written for this chat')

  await target(page).click()
  await page.getByTestId('float-targets').getByRole('menuitemradio', { name: 'New task' }).click()
  await input(page).fill('Add an index for the per-creative query')
  await input(page).press('Enter')
  await expect(page.getByText('Task created: Add an index for the per-creative query')).toBeVisible()
  await expect(page).toHaveURL(/#\/chats\?session=S3003$/)
  await expect(target(page)).toContainText('Billing SQL question')
})

test('an open Run is where the one input sends; its task chat can be picked instead', async ({ page }) => {
  const rooms = page.locator('[data-screen="rooms"]')
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  await expect(target(page)).toHaveText('Run B')
  await expect(rooms.locator('textarea, [data-rich-input]')).toHaveCount(0)
  await expect(float(page).getByRole('combobox', { name: 'Model' })).toHaveCount(0)
  await float(page).locator('input[type="file"]').setInputFiles({ name: 'limits.csv', mimeType: 'text/csv', buffer: Buffer.from('a,b') })
  await input(page).fill('List all advertisers')
  await input(page).press('Enter')
  const said = rooms.getByText('List all advertisers')
  await expect(said).toHaveCount(1)
  await expect(rooms.getByRole('button', { name: /limits\.csv/ })).toBeVisible()
  await expect(page).toHaveURL(/run=R4002/)

  await target(page).click()
  await page.getByTestId('float-targets').getByRole('menuitemradio', { name: /Automate ad billing report/ }).click()
  await expect(target(page)).toContainText('Automate ad billing report')
  await expect(page).toHaveURL(/run=R4002/)
  await input(page).fill('How is Run B going?')
  await rooms.getByRole('tab', { name: 'Run A' }).click()
  await expect(target(page)).toHaveText('Run A')
  await expect(input(page)).toHaveText('')

  // 미리 보기를 보는 중에도 그 Run 에 보낸다
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await expect(page.getByTestId('preview-frame')).toBeVisible()
  await expect(target(page)).toHaveText('Run A')
  await input(page).fill('Use the big number')
  await input(page).press('Enter')
  await expect(rooms.getByText('Use the big number')).toBeVisible()
  await rooms.getByTestId('back-runs').click()
  await expect(target(page)).toContainText('Campaign dashboard mockup')
})

test('what is being typed stays when you go to another tab, to Settings and back', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  await input(page).fill('half written task')
  await float(page).getByTestId('task-due').click()
  await page.getByRole('button', { name: 'Today' }).last().click()
  await page.getByRole('radiogroup', { name: 'Views' }).getByRole('radio', { name: 'Explorer' }).click()
  await expect(input(page)).toHaveText('half written task')
  await page.keyboard.press('Meta+,')
  await expect(float(page)).toHaveCount(0)
  await page.keyboard.press('Escape')
  await page.getByRole('radiogroup', { name: 'Views' }).getByRole('radio', { name: 'Chatting' }).click()
  await expect(input(page)).toHaveText('half written task')
  await expect(float(page).getByTestId('task-due')).toHaveText('Due today')
  // 방의 글은 방마다 따로 남는다
  await page.goto(`${APP}/#/tasks`)
  await input(page).fill('for the new task')
  await page.getByTestId('nav-back').waitFor()
  await page.evaluate(() => (location.hash = '#/rooms?task=%23T1001'))
  await expect(target(page)).toContainText('Automate ad billing report')
  await expect(input(page)).toHaveText('')
  await input(page).fill('for this room')
  await page.getByTestId('room-new-task').click()
  await expect(input(page)).toHaveText('for the new task')
})

test('a similar task is still warned about, above the text', async ({ page }) => {
  await page.goto(`${APP}/#/explorer`)
  const before = await box(page)
  await input(page).fill('Automate ad billing report')
  await expect(float(page).getByRole('button', { name: /Automate ad billing report/ })).toBeVisible()
  const warned = await box(page)
  expect(warned[1]! + warned[3]!).toBe(before[1]! + before[3]!)
  expect(warned[3]!).toBeGreaterThan(before[3]!)
})

test('with no model signed in the input says so, links to the model settings and only makes the task', async ({ page }) => {
  await page.goto(`${APP}/?seed=nomodel#/tasks`)
  const note = float(page).getByTestId('float-no-model')
  await expect(note).toContainText('No model is signed in')
  await input(page).fill('Only a task this time')
  await input(page).press('Enter')
  await expect(board(page).getByText('Only a task this time')).toBeVisible()
  await page.getByText('Task created: Only a task this time').click()
  await expect(page).toHaveURL(/#\/rooms\?task=/)
  await expect(page.locator('[data-screen="rooms"]').getByText('about this task here', { exact: false })).toBeVisible()
  await expect(note).toContainText('This chat’s model isn’t signed in')
  await note.getByRole('button', { name: 'Model settings' }).click()
  await expect(page).toHaveURL(/#\/settings\?tab=models$/)
})

test('other screens: N brings the same input up, Escape puts it away, sending keeps you there', async ({ page }) => {
  await page.goto(`${APP}/#/mail`)
  await expect(float(page)).toHaveCount(0)
  await page.keyboard.press('n')
  await expect(input(page)).toBeFocused()
  await expect(float(page).locator('[data-task-fields]').getByRole('button')).toHaveCount(3)
  await input(page).fill('Written on mail')
  await page.keyboard.press('Escape')
  await expect(float(page)).toHaveCount(0)
  await expect(page).toHaveURL(/#\/mail$/)
  await page.keyboard.press('n')
  await expect(input(page)).toHaveText('Written on mail')
  await input(page).press('Enter')
  await expect(page.getByText('Task created: Written on mail')).toBeVisible()
  await expect(float(page)).toHaveCount(0)
  await expect(page).toHaveURL(/#\/mail$/)

  // 설정에서는 Esc 가 입력만 닫고, 한 번 더 눌러야 설정에서 나간다
  await page.goto(`${APP}/#/plugins`)
  await page.goto(`${APP}/#/settings?tab=models`)
  await page.keyboard.press('n')
  await expect(input(page)).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(float(page)).toHaveCount(0)
  await expect(page).toHaveURL(/#\/settings\?tab=models$/)
  await page.keyboard.press('Escape')
  await expect(page).toHaveURL(/#\/plugins$/)

  await page.goto(`${APP}/#/graph`)
  await page.keyboard.press('n')
  await input(page).fill('Open this one from the graph')
  await input(page).press('Meta+Enter')
  await expect(page).toHaveURL(/#\/rooms\?task=/)
})

test('the last card, the last row and the last message are not hidden behind the floating input', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  await page.locator('[data-tasks-bar]').getByRole('radio', { name: 'List' }).click()
  const last = board(page).locator('[draggable="true"]').last()
  await expect(last).toBeAttached()
  await last.scrollIntoViewIfNeeded()
  await page.mouse.move(700, 400)
  await page.mouse.wheel(0, 5000)
  const top = (await box(page))[1]!
  const frame = (await page.locator('[data-screen="tasks"] iframe').boundingBox())!
  await expect.poll(async () => { const b = await last.boundingBox(); return b ? b.y + b.height : 9999 }).toBeLessThanOrEqual(top)
  expect(frame.y + frame.height).toBeGreaterThan(top)

  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  const allow = page.locator('[data-approval]').getByRole('button', { name: 'Allow' })
  await expect(allow).toBeVisible()
  const a = (await allow.boundingBox())!
  expect(a.y + a.height).toBeLessThanOrEqual((await box(page))[1]!)
})

test('a toast does not cover the floating input', async ({ page }) => {
  await page.goto(`${APP}/#/explorer`)
  await input(page).fill('Check where the toast lands')
  await input(page).press('Enter')
  const toast = page.getByText('Task created: Check where the toast lands')
  await expect(toast).toBeVisible()
  const top = (await box(page))[1]!
  await expect.poll(async () => { const t = await toast.boundingBox(); return t ? t.y + t.height : 9999 }).toBeLessThanOrEqual(top)
})
