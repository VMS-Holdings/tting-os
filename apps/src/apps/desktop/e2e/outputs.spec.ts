// 결과물 미리 보기: Run 작업대의 「Outputs」, 할 일의 결과물 칸, 종류별 코멘트(HTML 요소 · 문서 줄 · PDF 영역 · 그림 글 넣기), 모아 보내기와 입력칸 칩 (TNG-5484)
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const rooms = (page: Page) => page.locator('[data-screen="rooms"]')
const comments = (page: Page) => page.getByTestId('output-comments')
const item = (page: Page, n: number) => comments(page).locator(`[data-comment="${n}"]`)

// 결과물 칸이 쓸 만한 창 크기 (좁은 창은 「크게」로 넓힌다)
test.use({ viewport: { width: 1600, height: 1000 } })

async function drag(page: Page, x0: number, y0: number, x1: number, y1: number) {
  await page.mouse.move(x0, y0)
  await page.mouse.down()
  await page.mouse.move(x1, y1, { steps: 6 })
  await page.mouse.up()
}

test('a Run with outputs opens on them; clicking an HTML element adds a comment, and sending marks it sent to that Run', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await expect(rooms(page).getByRole('radio', { name: 'Outputs 3' })).toHaveAttribute('aria-checked', 'true')
  await expect(page.getByTestId('output-tab')).toHaveCount(3)
  await expect(item(page, 1)).toContainText('Addressed')
  await expect(item(page, 1)).toContainText('Set the number to 40px')
  // 코멘트 표시 규칙이 결과물 페이지의 같은 이름 CSS 변수를 덮지 않는다
  const own = await page.frameLocator('[data-testid="preview-frame"]').locator('html').evaluate((el) => getComputedStyle(el).getPropertyValue('--accent').trim())
  expect(own).toBe('#0a7f5a')
  // iframe 위에 판이 얹혀 있다: 요소의 자리를 마우스로 누른다
  const big = (await page.frameLocator('[data-testid="preview-frame"]').locator('[data-anchor="cpa-card"] .big').boundingBox())!
  await page.mouse.click(big.x + big.width / 2, big.y + big.height / 2)
  await page.getByTestId('comment-body').fill('Same size as the conversion card')
  await page.getByTestId('add-comment').click()
  await expect(item(page, 3)).toContainText('#cpa-card')
  await expect(item(page, 3)).toContainText('Draft')
  await page.getByTestId('send-comments').click()
  await expect(page.getByText('Sent 2 comments')).toBeVisible()
  await expect(item(page, 3)).toContainText('Sent · Run A')
  await expect(item(page, 3)).toContainText('Addressed', { timeout: 10_000 })
  await rooms(page).getByRole('radio', { name: 'Transcript' }).click()
  await expect(rooms(page).getByTestId('sent-comments').last()).toContainText('Same size as the conversion card')
})

test('an output is taken off the list from its pane and comes back with undo', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await expect(page.getByTestId('output-tab')).toHaveCount(3)
  await page.getByTestId('output-take-down').click()
  await expect(page.getByTestId('output-tab')).toHaveCount(2)
  await expect(page.getByText('Removed from outputs. The file is still on disk')).toBeVisible()
  await page.getByRole('button', { name: 'Undo (z)' }).click()
  await expect(page.getByTestId('output-tab')).toHaveCount(3)
})

test('dragging over text in an HTML output picks a quote; the wheel scrolls the page under the glass', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  const frame = page.frameLocator('[data-testid="preview-frame"]')
  const h = (await frame.locator('h1').first().boundingBox())!
  await drag(page, h.x + 1, h.y + h.height / 2, h.x + h.width - 1, h.y + h.height / 2)
  await expect(comments(page)).toContainText('“Campaign performance”')
  await page.getByTestId('comment-body').fill('Shorter title')
  await page.getByTestId('add-comment').click()
  await expect(item(page, 3)).toContainText('Campaign performance')
  await page.mouse.move(h.x + 10, h.y + 10)
  // 휠은 판에서 끝난다: 셸까지 넘어가면 WKWebView 가 앱 화면 전체를 함께 민다
  await page.evaluate(() => window.addEventListener('wheel', (e) => document.documentElement.setAttribute('data-wheel-left', String(!e.defaultPrevented)), { once: true }))
  // 굴릴 때 iframe 창의 scrollBy 는 쓰지 않는다: 확대 · 축소한 WKWebView 가 그렇게 굴린 곳을 그리지 않아 칸이 위부터 빈다 (#338)
  await page.evaluate(() => {
    const w = document.querySelector<HTMLIFrameElement>('[data-testid="preview-frame"]')!.contentWindow!
    w.scrollBy = () => document.documentElement.setAttribute('data-scroll-by', 'true')
  })
  await page.mouse.wheel(0, 200)
  await expect.poll(() => page.evaluate(() => document.querySelector<HTMLIFrameElement>('[data-testid="preview-frame"]')!.contentWindow!.scrollY)).toBeGreaterThan(0)
  await expect(page.locator('html')).toHaveAttribute('data-wheel-left', 'false')
  expect(await page.evaluate(() => document.documentElement.hasAttribute('data-scroll-by'))).toBe(false)
})

test('the scrollbar of an HTML output can be grabbed and dragged: the glass leaves its strip uncovered', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  const frame = page.getByTestId('preview-frame')
  await expect(page.frameLocator('[data-testid="preview-frame"]').locator('h1').first()).toBeVisible()
  const view = () =>
    frame.evaluate((f: HTMLIFrameElement) => {
      const [w, v] = [f.contentWindow!, f.contentDocument!.scrollingElement!]
      return { bar: w.innerWidth - v.clientWidth, y: w.scrollY, range: v.scrollHeight - v.clientHeight }
    })
  const { bar, range } = await view()
  test.skip(bar === 0, 'scrollbars that take no room have no strip to grab')
  expect(range).toBeGreaterThan(0)
  const f = (await frame.boundingBox())!
  const x = f.x + f.width - 1 - bar / 2
  await page.mouse.move(f.x + f.width / 2, f.y + f.height / 2)
  await drag(page, x, f.y + 12, x, f.y + f.height - 12)
  await expect.poll(async () => (await view()).y).toBeGreaterThan(0)
  await expect(page.getByTestId('comment-body')).toHaveCount(0)
})

// 스크롤 막대가 자리를 차지하지 않는 경우(내용 위에 겹쳐 뜨는 막대)를 어느 러너에서나 만든다: 굵기 0 인 막대
const FLOATING_BAR = 'html::-webkit-scrollbar{width:0;height:0}'

/** 미리보기 문서에 규칙을 넣고, 판이 자리를 다시 재게 한다(마우스가 들어올 때 잰다) */
async function restyle(page: Page, css: string) {
  await page.getByTestId('preview-frame').evaluate(async (f: HTMLIFrameElement, css) => {
    const d = f.contentDocument!
    d.head.appendChild(Object.assign(d.createElement('style'), { textContent: css }))
    // 이미 그려진 막대는 새 규칙을 따르지 않는다: 막대를 없앴다 다시 만들게 한다
    const frames = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))
    d.documentElement.style.setProperty('overflow', 'hidden', 'important')
    await frames()
    d.documentElement.style.removeProperty('overflow')
    await frames()
  }, css)
  const f = (await page.getByTestId('preview-frame').boundingBox())!
  await page.mouse.move(f.x - 40, f.y - 40)
  await page.mouse.move(f.x + f.width / 2, f.y + f.height / 2)
}

const edges = (page: Page) =>
  page.evaluate(() => {
    const [f, g] = [document.querySelector<HTMLIFrameElement>('[data-testid="preview-frame"]')!, document.querySelector<HTMLElement>('[data-testid="preview-glass"]')!]
    const [fr, gr, v] = [f.getBoundingClientRect(), g.getBoundingClientRect(), f.contentDocument!.scrollingElement!]
    const lanes = [...f.contentDocument!.querySelectorAll('[data-tting-task-manager-lane]')].map((l) => l.getAttribute('data-tting-task-manager-lane'))
    return { right: fr.right - gr.right, bottom: fr.bottom - gr.bottom, bar: f.contentWindow!.innerWidth - v.clientWidth, tall: v.scrollHeight > v.clientHeight, wide: v.scrollWidth > v.clientWidth, lanes: lanes.sort() }
  })

test('with a scrollbar that floats over the page, the right edge of an HTML output is kept free for it: a press there starts no comment, next to it elements are still picked (#346)', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await expect(page.frameLocator('[data-testid="preview-frame"]').locator('h1').first()).toBeVisible()
  await restyle(page, FLOATING_BAR)
  // 판이 오른쪽 끝 16px(+ 테두리 1px)을 덮지 않고, 그 띠의 페이지 내용은 덮개가 가린다
  await expect.poll(async () => (await edges(page)).right).toBe(17)
  const e = await edges(page)
  expect(e).toMatchObject({ bar: 0, tall: true })
  expect(e.lanes).toContain('y')
  expect(e.bottom).toBe(e.wide ? 17 : 0)
  const f = (await page.getByTestId('preview-frame').boundingBox())!
  const card = (await page.frameLocator('[data-testid="preview-frame"]').locator('[data-anchor="cpa-card"]').boundingBox())!
  const y = card.y + card.height / 2
  // 띠에서 누르면 페이지도 판도 받지 않는다: 코멘트 입력이 열리지 않고 문서는 그대로다
  await page.mouse.click(f.x + f.width - 1 - 8, y)
  await expect(page.getByTestId('comment-body')).toHaveCount(0)
  await drag(page, f.x + f.width - 1 - 8, y, f.x + f.width - 1 - 8, y + 80)
  await expect(page.getByTestId('comment-body')).toHaveCount(0)
  expect(await page.getByTestId('preview-frame').evaluate((f: HTMLIFrameElement) => [f.contentDocument!.URL, f.contentWindow!.getSelection()!.toString()])).toEqual(['about:srcdoc', ''])
  // 띠 바로 옆은 전처럼 고른다
  await page.mouse.click(card.x + card.width / 2, y)
  await expect(page.getByTestId('comment-body')).toBeVisible()
})

test('an HTML output that fits its pane keeps the whole glass: no strip is kept where no scrollbar can show (#346)', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await expect(page.frameLocator('[data-testid="preview-frame"]').locator('h1').first()).toBeVisible()
  await restyle(page, FLOATING_BAR)
  await expect.poll(async () => (await edges(page)).right).toBe(17)
  // 넘치지 않게 줄인다: 제목만 남긴다
  await restyle(page, 'body>*:not(h1){display:none!important}body{width:auto!important;min-width:0!important}')
  await expect.poll(async () => await edges(page)).toMatchObject({ right: 0, bottom: 0, tall: false, wide: false, lanes: [] })
  // 넘치는데 막대를 아예 그리지 않는 문서도 비우지 않는다
  await restyle(page, 'body>*:not(h1){display:block!important}html{overflow:hidden}')
  await expect.poll(async () => await edges(page)).toMatchObject({ right: 0, bottom: 0, tall: true, lanes: [] })
})

/** 그 자리의 그림에서 어두운 점(밝기 96 아래)의 비율 */
async function darkShare(page: Page, clip: { x: number; y: number; width: number; height: number }) {
  const png = (await page.screenshot({ clip })).toString('base64')
  return page.evaluate(async (b64) => {
    const img = await createImageBitmap(await (await fetch(`data:image/png;base64,${b64}`)).blob())
    const c = document.createElement('canvas')
    c.width = img.width
    c.height = img.height
    const g = c.getContext('2d')!
    g.drawImage(img, 0, 0)
    const d = g.getImageData(0, 0, c.width, c.height).data
    let dark = 0
    for (let i = 0; i < d.length; i += 4) if ((d[i]! + d[i + 1]! + d[i + 2]!) / 3 < 96) dark++
    return dark / (d.length / 4)
  }, png)
}

test('in the dark theme, the quote picked in an HTML output stays readable instead of being blacked out', async ({ page }) => {
  await page.goto(`${APP}/?theme=dark#/rooms?task=%23T1002&run=R4003`)
  const frame = page.frameLocator('[data-testid="preview-frame"]')
  const h = (await frame.locator('h1').first().boundingBox())!
  const before = await darkShare(page, h)
  await drag(page, h.x + 1, h.y + h.height / 2, h.x + h.width - 1, h.y + h.height / 2)
  await expect(comments(page)).toContainText('“Campaign performance”')
  await expect.poll(() => frame.locator('html').evaluate(() => [...(CSS.highlights?.keys() ?? [])])).toContain('preview-draft')
  // 표시 색이 페이지 글자를 덮지 않는다: 어두운 점은 글자뿐이라 고르기 전과 비슷하다
  expect(await darkShare(page, h)).toBeLessThan(before + 0.1)
})

test('an HTML output with no styling of its own gets a readable page, and every HTML output is told the app theme', async ({ page }) => {
  const frame = page.frameLocator('[data-testid="preview-frame"]')
  const look = () =>
    frame.locator('body').evaluate((el) => {
      const [body, root, cell] = [getComputedStyle(el), getComputedStyle(el.ownerDocument.documentElement), getComputedStyle(el.querySelector('td')!)]
      return { font: body.fontFamily, width: body.maxWidth, ink: body.color, ground: root.backgroundColor, line: cell.borderTopWidth, theme: el.ownerDocument.documentElement.dataset.theme }
    })
  await page.goto(`${APP}/#/rooms?task=%23T1016`)
  await rooms(page).getByTestId('task-outputs').click()
  const light = await look()
  expect(light.font).toContain('-apple-system')
  expect(light).toMatchObject({ width: '820px', line: '1px', theme: 'light' })
  await page.goto(`${APP}/?theme=dark#/rooms?task=%23T1016`)
  await rooms(page).getByTestId('task-outputs').click()
  const dark = await look()
  expect(dark.theme).toBe('dark')
  expect([dark.ink, dark.ground]).not.toEqual([light.ink, light.ground])
  // 스스로 꾸민 결과물은 모양을 건드리지 않고 테마만 알린다
  await page.goto(`${APP}/?theme=dark#/rooms?task=%23T1002&run=R4003`)
  await expect(frame.locator('html')).toHaveAttribute('data-theme', 'dark')
  expect(await frame.locator('body').evaluate((el) => getComputedStyle(el).maxWidth)).not.toBe('820px')
})

test('a quote dragged across table cells in an HTML output is marked, and is not flagged as changed once sent', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  const frame = page.frameLocator('[data-testid="preview-frame"]')
  const first = frame.locator('td', { hasText: 'Winter sale retargeting' })
  await first.scrollIntoViewIfNeeded()
  const a = (await first.boundingBox())!
  const b = (await frame.locator('td', { hasText: '1,204' }).boundingBox())!
  await drag(page, a.x + 9, a.y + a.height / 2, b.x + b.width / 2, b.y + b.height / 2)
  await expect(comments(page)).toContainText('“Winter sale retargeting 1,204”')
  // 고른 글에는 칸 사이 공백이 있고 문서의 글자 마디에는 없다: 그래도 그 자리를 찾아 칠한다
  await expect.poll(() => frame.locator('html').evaluate(() => [...(CSS.highlights?.get('preview-draft') ?? [])].map(String).join('|'))).toMatch(/Winter sale retargeting\s*1,204/)
  await page.getByTestId('comment-body').fill('Round to the nearest hundred')
  await page.getByTestId('add-comment').click()
  await page.getByTestId('send-comments').click()
  await expect(item(page, 3)).toContainText('Sent · Run A')
  await expect(item(page, 3)).not.toContainText('Text changed')
})

test('a picture takes a region and text typed right on it; each becomes a comment', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await page.getByTestId('output-tab').filter({ hasText: 'daily-conversions' }).click()
  const img = page.getByTestId('output-image').locator('img')
  await expect(img).toBeVisible()
  const b = (await img.boundingBox())!
  await drag(page, b.x + b.width * 0.03, b.y + b.height * 0.2, b.x + b.width * 0.12, b.y + b.height * 0.8)
  await page.getByTestId('comment-body').fill('Add a y-axis title')
  await page.getByTestId('add-comment').click()
  await expect(item(page, 3)).toContainText('Region')
  await page.getByRole('radio', { name: 'Add text' }).click()
  await page.mouse.click(b.x + b.width * 0.4, b.y + b.height * 0.3)
  await page.getByRole('textbox', { name: 'Text to put on the picture' }).fill('Draw the weekend average')
  await page.keyboard.press('Enter')
  await expect(item(page, 4)).toContainText('Text on picture')
  await expect(page.getByTestId('output-image').locator('[data-mark="c4"]')).toContainText('Draw the weekend average')
})

test('a PDF draws its pages; the Region tool comments on a box of a page', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await page.getByTestId('output-tab').filter({ hasText: 'pdf' }).click()
  const first = page.getByTestId('output-pdf').locator('[data-page="1"]')
  await expect(first.locator('canvas')).toBeVisible()
  await expect(page.getByTestId('output-pdf').locator('[data-page="2"]')).toBeAttached()
  await page.getByRole('radio', { name: 'Region' }).click()
  const b = (await first.boundingBox())!
  await drag(page, b.x + b.width * 0.1, b.y + b.height * 0.3, b.x + b.width * 0.9, b.y + b.height * 0.45)
  await page.getByTestId('comment-body').fill('Name the tokens in this table')
  await page.getByTestId('add-comment').click()
  await expect(item(page, 3)).toContainText('p1 Region')
})

test('the task’s Outputs button opens every output; a document line takes a comment; Larger folds the side panes', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002`)
  await rooms(page).getByTestId('task-outputs').click()
  await expect(page.getByTestId('outputs-pane')).toBeVisible()
  await expect(page.getByTestId('output-tab')).toHaveCount(4)
  await page.getByTestId('output-tab').filter({ hasText: 'cvr-card-notes.md' }).click()
  await page.getByTestId('output-doc').getByText('Option A for the top row of the dashboard').click()
  await page.getByTestId('comment-body').fill('Mark B as a candidate')
  await page.getByTestId('add-comment').click()
  await expect(item(page, 3)).toContainText(/L\d+/)
  const list = rooms(page).locator('[data-testid="list"]')
  await expect(list).toBeVisible()
  await page.getByTestId('output-wide').click()
  await expect(list).toBeHidden()
  await expect(rooms(page).locator('[data-task-head]')).toBeHidden()
  await expect(page.getByTestId('output-doc')).toContainText('decision notes')
  await page.getByTestId('output-wide').click()
  await expect(list).toBeVisible()
})

test('the task chat shows a card for the document it wrote, and its input attaches unsent comments', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002`)
  const card = rooms(page).getByTestId('output-card')
  await expect(card).toContainText('cvr-card-notes.md')
  const input = page.getByTestId('task-composer')
  const chip = input.getByTestId('comment-chip')
  await expect(chip).toContainText('1 unsent comment · attach')
  await chip.getByRole('button', { pressed: false }).click()
  await expect(chip).toContainText('1 comment attached')
  await input.locator('[data-rich-input]').fill('Fix these please')
  await input.locator('[data-rich-input]').press('Enter')
  const sent = rooms(page).getByTestId('sent-comments')
  await expect(sent).toContainText('c2')
  await expect(rooms(page).getByText('Fix these please')).toBeVisible()
  await expect(input.getByTestId('comment-chip')).toHaveCount(0)
  await card.getByRole('button', { name: 'Preview' }).click()
  await expect(page.getByTestId('outputs-pane')).toBeVisible()
  await expect(page.getByTestId('output-doc')).toContainText('decision notes')
})
