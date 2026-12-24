// 할 일 방의 할 일 칸: 제목과 설명을 그 자리에서 읽고 쓰고, 나머지는 아래에 이어지고, 할 일 대화를 숨긴다
import { expect, test, type Locator, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const room = (page: Page) => page.locator('[data-screen="rooms"]')
const head = (page: Page) => room(page).locator('[data-task-head]')
const desc = (page: Page) => head(page).getByTestId('task-desc')
const editor = (page: Page) => head(page).getByRole('textbox', { name: 'Description' })
const composer = (page: Page) => room(page).getByTestId('task-composer')
const actions = (page: Page) => room(page).locator('[data-task-actions]')
const part = (page: Page, name: RegExp) => head(page).getByRole('region', { name })
const title = (page: Page) => head(page).getByTestId('task-title')
const titleBox = (page: Page) => head(page).getByRole('textbox', { name: 'Title' })
const open = (page: Page, ref: string, more = '', search = '') => page.goto(`${APP}/${search}#/rooms?task=%23${ref}${more}`)
/** 앱을 다시 읽지 않고 옮긴다 (고정 자료는 페이지 안에 산다) */
const visit = (page: Page, hash: string) => page.evaluate((h) => void (location.hash = `#/${h}`), hash)
const box = async (l: Locator) => (await l.boundingBox())!
const save = (page: Page) => head(page).getByRole('button', { name: 'Save' })
const cancel = (page: Page) => head(page).getByRole('button', { name: 'Cancel' })
const count = async (page: Page) => Number(/\d+/.exec(await part(page, /^Activity/).getByRole('heading').innerText())![0])
const bottom = async (l: Locator) => ((b) => b.y + b.height)(await box(l))
const LONG = Array.from({ length: 60 }, (_, n) => `Line ${n + 1} of the plan`).join('\n\n')

test.beforeEach(async ({ page }) => page.setViewportSize({ width: 1440, height: 900 }))

/** 긴 글은 한 번에 넣는다 */
async function write(page: Page, text: string) {
  await desc(page).click()
  await expect(editor(page)).toBeFocused()
  await editor(page).press('Meta+a')
  await editor(page).fill(text)
}

test.describe('the description', () => {
  test('sits in the task pane with no popover, and is written in place and still there after coming back', async ({ page }) => {
    await open(page, 'T1001')
    await expect(desc(page)).toContainText('Run the daily ad billing aggregation')
    await expect(desc(page).locator('li')).toHaveText(['Cutoff: midnight UTC', 'Apply the duplicate-impression dedupe rule'])
    await expect(actions(page).getByRole('button', { name: 'Details' })).toHaveCount(0)

    await desc(page).click()
    await expect(editor(page)).toBeFocused()
    await editor(page).press('Meta+a')
    await page.keyboard.type('# Goal')
    await page.keyboard.press('Enter')
    await page.keyboard.type('Count the boundary hour once.')
    await save(page).click()
    await expect(editor(page)).toHaveCount(0)
    await expect(save(page)).toHaveCount(0)
    await expect(desc(page).locator('h1')).toHaveText('Goal')

    await visit(page, 'rooms?task=%23T1002')
    await expect(head(page)).toContainText('Campaign dashboard mockup')
    await visit(page, 'rooms?task=%23T1001')
    await expect(desc(page)).toContainText('Count the boundary hour once.')
    await expect(desc(page)).not.toContainText('Run the daily ad billing aggregation')
  })

  test('an empty one asks for text, a click starts writing and ⌘Enter saves', async ({ page }) => {
    await open(page, 'T1002')
    await expect(desc(page)).toHaveText('Write a description')
    await desc(page).click()
    await expect(editor(page)).toBeFocused()
    await page.keyboard.type('Two card layouts')
    await page.keyboard.press('Meta+Enter')
    await expect(editor(page)).toHaveCount(0)
    await expect(desc(page)).toHaveText('Two card layouts')
  })

  test('Esc and Cancel put the old text back', async ({ page }) => {
    await open(page, 'T1001')
    const before = await count(page)
    for (const end of [() => page.keyboard.press('Escape'), () => cancel(page).click()]) {
      await write(page, 'thrown away')
      await end()
      await expect(editor(page)).toHaveCount(0)
      await expect(desc(page)).toContainText('Run the daily ad billing aggregation')
    }
    expect(await count(page)).toBe(before)
  })

  test('leaving the box never saves: the text waits for Save, through other rooms', async ({ page }) => {
    await open(page, 'T1001')
    const before = await count(page)
    await write(page, 'half written')
    await part(page, /^Activity/).getByRole('heading').click()
    await composer(page).locator('[data-rich-input]').click()
    await page.waitForTimeout(400)
    await expect(editor(page)).toHaveText('half written')
    await visit(page, 'rooms?task=%23T1002')
    await expect(desc(page)).toHaveText('Write a description')
    await visit(page, 'rooms?task=%23T1001')
    await expect(editor(page)).toHaveText('half written')
    // 아직 아무것도 저장하지 않았다
    expect(await count(page)).toBe(before)
    await save(page).click()
    await expect(desc(page)).toHaveText('half written')
    await expect.poll(() => count(page)).toBe(before + 1)
  })

  test('with nothing changed, leaving closes the box, and the button I pressed still works', async ({ page }) => {
    await open(page, 'T1002')
    const before = await count(page)
    await desc(page).click()
    await expect(editor(page)).toBeFocused()
    // 사람이 누르는 만큼 눌러 둔다: 그사이 칸이 닫히며 단추가 움직이면 누름이 빗나간다
    await actions(page).getByRole('button', { name: 'Edit' }).click({ delay: 200 })
    await expect(page.getByRole('dialog')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(editor(page)).toHaveCount(0)
    expect(await count(page)).toBe(before)
  })

  test('opens from the keyboard too', async ({ page }) => {
    await open(page, 'T1001')
    await desc(page).focus()
    await page.keyboard.press('Enter')
    await expect(editor(page)).toBeFocused()
    await page.keyboard.press('Escape')
    await expect(desc(page)).toBeFocused()
  })

  test('a link in it opens the link instead of the editor', async ({ page, context }) => {
    await context.route('https://example.com/**', (r) => r.fulfill({ body: 'ok' }))
    await open(page, 'T1002')
    await write(page, 'See [the brief](https://example.com/brief) first')
    await page.keyboard.press('Meta+Enter')
    const popup = page.waitForEvent('popup')
    await desc(page).getByRole('link', { name: 'the brief' }).click()
    await expect(await popup).toHaveURL('https://example.com/brief')
    await expect(editor(page)).toHaveCount(0)
  })

  test('what I write in place stays when the tidying behind it ends', async ({ page }) => {
    await page.goto(`${APP}/?tidy=ok#/explorer`)
    const input = page.locator('[data-float] [data-rich-input]')
    await input.fill('Check the invoices')
    await input.press('Meta+Enter')
    await expect(head(page).locator('[data-tidy="waiting"]')).toBeVisible()
    await write(page, 'My own words')
    await expect(head(page).getByRole('heading', { name: 'Tidied title' })).toBeVisible({ timeout: 10_000 })
    await expect(editor(page)).toHaveText('My own words')
    await page.keyboard.press('Meta+Enter')
    await expect(desc(page)).toHaveText('My own words')
    await expect(head(page).getByRole('heading', { name: 'Tidied title' })).toBeVisible()
  })

  test('the click decides where the cursor goes, even far down a long text', async ({ page }) => {
    await open(page, 'T1002')
    await write(page, LONG)
    await page.keyboard.press('Meta+Enter')
    const line = desc(page).getByText('Line 30 of the plan')
    await line.scrollIntoViewIfNeeded()
    await line.click()
    await expect(editor(page)).toBeFocused()
    await expect(editor(page).getByText('Line 30 of the plan')).toBeInViewport()
    await page.keyboard.type('HERE')
    await expect(editor(page).locator('p', { hasText: 'HERE' })).toContainText('of the plan')
    await expect(editor(page).locator('p', { hasText: 'HERE' })).toContainText('Line 30')
  })
})

test.describe('size', () => {
  test('a long description grows to a limit and scrolls inside, read or written', async ({ page }) => {
    await open(page, 'T1002')
    const scroller = head(page).getByTestId('task-head-scroll')
    const short = (await box(head(page))).height
    const check = async () => {
      const h = (await box(head(page))).height
      expect(h).toBeGreaterThan(short)
      expect(h).toBeLessThanOrEqual(361)
      expect(await scroller.evaluate((e) => e.scrollHeight - e.clientHeight)).toBeGreaterThan(400)
      // 스크롤되는 칸은 하나다
      expect(await head(page).evaluate((e) => [e, ...e.querySelectorAll('*')].filter((x) => /auto|scroll/.test(getComputedStyle(x).overflowY) && x.scrollHeight > x.clientHeight + 1).length)).toBe(1)
      await expect(composer(page)).toBeInViewport({ ratio: 1 })
      await expect(head(page).getByRole('heading', { name: /Campaign dashboard mockup/ })).toBeInViewport({ ratio: 1 })
      await expect(actions(page)).toBeInViewport({ ratio: 1 })
    }
    await write(page, LONG)
    await expect.poll(async () => (await box(head(page))).height).toBeGreaterThan(350)
    await check()
    // 저장과 취소는 길게 쓰는 동안에도 늘 보인다
    await expect(save(page)).toBeInViewport({ ratio: 1 })
    await expect(cancel(page)).toBeInViewport({ ratio: 1 })
    await page.keyboard.press('Meta+Enter')
    await expect(editor(page)).toHaveCount(0)
    await check()
    await scroller.evaluate((e) => e.scrollTo(0, e.scrollHeight))
    await expect(part(page, /^Activity/)).toBeInViewport()
    // 동작 줄은 스크롤해도 남아 있다
    await check()
  })

  test('the boundary still drags, and the size I chose is back after a reload', async ({ page }) => {
    await open(page, 'T1001')
    const line = room(page).locator('[data-separator][aria-orientation="horizontal"]')
    const at = await box(line)
    await page.mouse.move(at.x + at.width / 2, at.y)
    await page.mouse.down()
    await page.mouse.move(at.x + at.width / 2, at.y + 90, { steps: 6 })
    await page.mouse.up()
    const want = (await box(head(page))).height
    expect(want).toBeGreaterThan(at.y - (await box(head(page))).y + 60)
    await page.reload()
    await expect(desc(page)).toBeVisible()
    await expect.poll(async () => Math.abs((await box(head(page))).height - want)).toBeLessThan(3)
    // 두 번 누르면 글에 맞는 크기로 돌아간다
    await line.dblclick()
    await expect.poll(async () => (await box(head(page))).height).toBeLessThan(want - 50)
  })

  test('next to an open Run, in the narrowest pane, every part and action can be reached', async ({ page }) => {
    await open(page, 'T1001', '&run=R4002')
    const line = room(page).locator('[data-separator][aria-orientation="vertical"]').nth(1)
    const at = await box(line)
    await page.mouse.move(at.x, at.y + 300)
    await page.mouse.down()
    await page.mouse.move(at.x - 400, at.y + 300, { steps: 8 })
    await page.mouse.up()
    await expect.poll(async () => Math.round((await box(head(page))).width)).toBeLessThanOrEqual(281)
    const pane = await box(head(page))
    for (const b of await actions(page).getByRole('button').all()) await expect(b).toBeInViewport({ ratio: 1 })
    expect(await head(page).evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0)
    for (const name of [/^Activity/, /^Comments/, /^References/]) {
      await part(page, name).getByRole('heading').scrollIntoViewIfNeeded()
      await expect(part(page, name).getByRole('heading')).toBeInViewport()
      const b = await box(part(page, name))
      expect(b.x + b.width).toBeLessThanOrEqual(pane.x + pane.width + 1)
    }
    await desc(page).scrollIntoViewIfNeeded()
    await expect(composer(page)).toBeInViewport({ ratio: 1 })
    await desc(page).click()
    await expect(editor(page)).toBeFocused()
    for (const button of [save(page), cancel(page)]) {
      const b = await box(button)
      expect(b.x).toBeGreaterThanOrEqual(pane.x)
      expect(b.x + b.width).toBeLessThanOrEqual(pane.x + pane.width)
    }
    await cancel(page).click()
    await expect(editor(page)).toHaveCount(0)
  })
})

for (const lang of ['en', 'fr'])
  test(`in the narrowest pane the hidden-chat bar shows the news and the button side by side (${lang})`, async ({ page }) => {
    await open(page, 'T1001', '&run=R4002', `?lang=${lang}`)
    await room(page).getByTestId('chat-hide').click()
    const line = room(page).locator('[data-separator][aria-orientation="vertical"]').nth(1)
    const at = await box(line)
    await page.mouse.move(at.x, at.y + 300)
    await page.mouse.down()
    await page.mouse.move(at.x - 400, at.y + 300, { steps: 8 })
    await page.mouse.up()
    await expect.poll(async () => Math.round((await box(head(page))).width)).toBeLessThanOrEqual(281)
    const [bar, badge, button] = [await box(room(page).getByTestId('chat-bar')), await box(room(page).getByTestId('chat-bar').locator('[data-live="approval"]')), await box(room(page).getByTestId('chat-show'))]
    expect(badge.x).toBeGreaterThanOrEqual(bar.x)
    expect(badge.x + badge.width).toBeLessThanOrEqual(button.x)
    expect(button.x + button.width).toBeLessThanOrEqual(bar.x + bar.width)
    // 가로로는 스크롤되지 않는다
    expect(await head(page).getByTestId('task-head-scroll').evaluate((e) => getComputedStyle(e).overflowX)).toBe('hidden')
    await room(page).getByTestId('chat-show').click()
    await expect(composer(page)).toBeVisible()
  })

test('the other parts follow the description in one scroll, and empty ones are left out', async ({ page }) => {
  await open(page, 'T1001')
  await expect(head(page).getByRole('tab')).toHaveCount(0)
  await expect(head(page).getByRole('region')).toHaveCount(3)
  await expect(part(page, /^References/)).toContainText('linear')
  await expect(part(page, /^Comments/)).toContainText('Confirm with finance')
  await expect(part(page, /^Activity/)).toContainText('Folders')
  // 동작 줄은 「일할 곳」 아래, 설명 위에 있다
  expect(await bottom(actions(page))).toBeLessThanOrEqual((await box(desc(page))).y)
  expect((await box(actions(page))).y).toBeGreaterThan((await box(head(page).locator('[data-task-fields]'))).y)
  // 아래에 더 있다는 것이 스크롤하기 전에도 보인다
  await expect(part(page, /^References/).getByRole('heading')).toBeInViewport({ ratio: 1 })
  await part(page, /^Activity/).scrollIntoViewIfNeeded()
  await expect(actions(page)).toBeInViewport({ ratio: 1 })
})

test.describe('the title', () => {
  const list = (page: Page) => room(page).locator('[data-tour="rooms-list"]')

  test('is written in place with Enter, and the list shows the new one too', async ({ page }) => {
    await open(page, 'T1002')
    await title(page).click()
    await expect(titleBox(page)).toBeFocused()
    await page.keyboard.type('Dashboard cards')
    await page.keyboard.press('Enter')
    await expect(titleBox(page)).toHaveCount(0)
    await expect(head(page).getByRole('heading', { name: 'Dashboard cards' })).toBeVisible()
    await expect(list(page).getByRole('button', { name: /Dashboard cards/ })).toBeVisible()
    await expect(title(page)).toBeFocused()
  })

  test('Esc and Cancel put it back, an empty one is not saved, and leaving keeps what I wrote', async ({ page }) => {
    await open(page, 'T1002')
    for (const end of [() => page.keyboard.press('Escape'), () => cancel(page).click()]) {
      await title(page).click()
      await titleBox(page).fill('thrown away')
      await end()
      await expect(title(page)).toHaveText(/Campaign dashboard mockup/)
    }
    await title(page).click()
    await titleBox(page).fill('  ')
    await expect(save(page)).toBeDisabled()
    await page.keyboard.press('Enter')
    await expect(titleBox(page)).toBeVisible()
    await titleBox(page).fill('half written')
    await composer(page).locator('[data-rich-input]').click()
    await visit(page, 'rooms?task=%23T1001')
    await expect(title(page)).toHaveText(/Automate ad billing/)
    await visit(page, 'rooms?task=%23T1002')
    await expect(titleBox(page)).toHaveValue('half written')
    await save(page).click()
    await expect(title(page)).toHaveText('half written')
  })

  test('with nothing changed, leaving closes it, and the button I pressed still works', async ({ page }) => {
    await open(page, 'T1002')
    await title(page).click()
    await actions(page).getByRole('button', { name: 'Edit' }).click({ delay: 200 })
    await expect(page.getByRole('dialog')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(titleBox(page)).toHaveCount(0)
  })
})

test.describe('hiding the task chat', () => {
  test('hides the record and the input together, gives the room to the task, and stays per task after a reload', async ({ page }) => {
    await open(page, 'T1002')
    const before = (await box(head(page))).height
    await composer(page).locator('[data-rich-input]').fill('not sent yet')
    await room(page).getByRole('button', { name: 'Hide chat' }).click()
    await expect(composer(page)).toBeHidden()
    await expect(room(page).getByText('Which direction is the conversion rate card mockup going?')).toBeHidden()
    await expect.poll(async () => (await box(head(page))).height).toBeGreaterThan(before + 200)
    await expect(room(page).getByRole('button', { name: 'Show chat' })).toBeInViewport({ ratio: 1 })
    // 설명이 남은 자리를 다 쓴다: 빈 곳을 눌러도 쓸 수 있다
    expect((await box(desc(page))).height).toBeGreaterThan(400)
    await desc(page).click({ position: { x: 200, y: 380 } })
    await expect(editor(page)).toBeFocused()
    expect((await box(editor(page))).height).toBeGreaterThan(400)
    await page.keyboard.press('Escape')

    await page.reload()
    await expect(room(page).getByRole('button', { name: 'Show chat' })).toBeVisible()
    await expect(composer(page)).toBeHidden()
    // 다른 할 일은 그대로 보인다
    await visit(page, 'rooms?task=%23T1001')
    await expect(composer(page)).toBeVisible()
    await visit(page, 'rooms?task=%23T1002')
    await expect(composer(page)).toBeHidden()

    await room(page).getByRole('button', { name: 'Show chat' }).click()
    await expect(composer(page)).toBeVisible()
    await expect(room(page).getByText('Which direction is the conversion rate card mockup going?')).toBeVisible()
    await page.reload()
    await expect(composer(page)).toBeVisible()
  })

  test('the text being written stays, and a long description scrolls in the whole pane', async ({ page }) => {
    await open(page, 'T1002')
    await composer(page).locator('[data-rich-input]').fill('not sent yet')
    await write(page, LONG)
    await room(page).getByRole('button', { name: 'Hide chat' }).click()
    await expect(editor(page)).toContainText('Line 60 of the plan')
    await save(page).click()
    await expect(desc(page)).toContainText('Line 60 of the plan')
    const bar = room(page).getByTestId('chat-show')
    await expect(bar).toBeInViewport({ ratio: 1 })
    await expect(actions(page)).toBeInViewport({ ratio: 1 })
    expect(await bottom(actions(page))).toBeLessThanOrEqual((await box(bar)).y)
    expect(await head(page).getByTestId('task-head-scroll').evaluate((e) => e.scrollHeight - e.clientHeight)).toBeGreaterThan(200)
    await room(page).getByRole('button', { name: 'Show chat' }).click()
    await expect(composer(page).locator('[data-rich-input]')).toHaveText('not sent yet')
  })

  test('a reply that comes while it is hidden stays unread until I show the chat', async ({ page }) => {
    await open(page, 'T1004')
    const row = room(page).locator('[data-tour="rooms-list"]').getByRole('button', { name: /#T1004/ })
    // 열어 둔 방의 답은 읽은 것이다
    await expect(row).toBeVisible()
    await expect(row.locator('[data-live]')).toHaveCount(0)
    await composer(page).locator('[data-rich-input]').fill('Which one is better?')
    await page.keyboard.press('Enter')
    await room(page).getByRole('button', { name: 'Hide chat' }).click()
    const bar = room(page).getByTestId('chat-bar')
    await expect(bar.locator('[data-live="working"]')).toBeVisible()
    await expect(bar.locator('[data-live="answered"]')).toHaveText('New reply', { timeout: 20_000 })
    await expect(row.locator('[data-live="answered"]')).toBeVisible()
    await room(page).getByRole('button', { name: 'Show chat' }).click()
    await expect(room(page).getByText('A live Run is already working on the same topic')).toBeVisible()
    await expect(row.locator('[data-live]')).toHaveCount(0)
    // 보고 있으니 읽은 것이다
    await room(page).getByRole('button', { name: 'Hide chat' }).click()
    await expect(bar).toBeVisible()
    await expect(bar.locator('[data-live]')).toHaveCount(0)
  })

  test('an approval waiting in it is told on the button, and an address to a message shows the chat again', async ({ page }) => {
    await open(page, 'T1001')
    await expect(room(page).locator('[data-approval]')).toBeVisible()
    await room(page).getByRole('button', { name: 'Hide chat' }).click()
    await expect(room(page).getByTestId('chat-bar').locator('[data-live="approval"]')).toHaveText('Needs approval')
    await visit(page, 'rooms?task=%23T1001&session=S3001&seq=1')
    await expect(composer(page)).toBeVisible()
    await expect(room(page).getByText('Where are we on the billing report automation?')).toBeInViewport()
    // 그 주소에서도 다시 숨길 수 있다
    await room(page).getByRole('button', { name: 'Hide chat' }).click()
    await expect(composer(page)).toBeHidden()
  })
})

test('Work status shares the pane: the description is written and the chat hidden there too', async ({ page }) => {
  await page.goto(`${APP}/?seed=topics#/work`)
  await page.locator('[data-work]').filter({ hasText: 'Conversion pixel fires twice' }).first().click()
  const detail = page.locator('[data-panel]#detail')
  await expect(detail.getByTestId('task-desc')).toHaveText('Write a description')
  await detail.getByTestId('task-desc').click()
  await page.keyboard.type('Fires on back navigation')
  await page.keyboard.press('Meta+Enter')
  await expect(detail.getByTestId('task-desc')).toHaveText('Fires on back navigation')
  await detail.getByRole('button', { name: 'Hide chat' }).click()
  await expect(detail.getByTestId('task-composer')).toBeHidden()
  await expect(detail.getByTestId('work-open')).toBeVisible()
  await detail.getByTestId('work-open').click()
  await expect(desc(page)).toHaveText('Fires on back navigation')
  await expect(room(page).getByRole('button', { name: 'Show chat' })).toBeVisible()
})

for (const theme of ['light', 'dark'])
  test(`the writing box and the hidden-chat bar read well in the ${theme} theme`, async ({ page }) => {
    await open(page, 'T1001', '', `?theme=${theme}`)
    await desc(page).click()
    await expect(editor(page)).toBeFocused()
    const [ink, ground] = await editor(page).evaluate((e) => {
      const s = getComputedStyle(e)
      return [s.color, s.backgroundColor]
    })
    expect(ink).not.toBe(ground)
    await page.keyboard.press('Escape')
    await room(page).getByRole('button', { name: 'Hide chat' }).click()
    await expect(room(page).getByTestId('chat-bar')).toHaveCSS('height', '40px')
  })
