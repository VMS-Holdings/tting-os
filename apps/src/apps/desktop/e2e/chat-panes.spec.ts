// 일반 대화의 칸: 옆에 열기 · 끌어 자리 바꾸기 · 하나만 보기 · 주제마다 기억하는 배치 · 만든 파일 · 끊긴 답 (TNG-5553)
import { expect, test, type Locator, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803/?seed=topics'
const pane = (page: Page, id: string) => page.locator(`[data-pane="${id}"]`)
const panes = (page: Page) => page.locator('[data-pane]')
const box = async (page: Page, id: string) => (await pane(page, id).boundingBox())!

async function openChat(page: Page, id: string) {
  await page.setViewportSize({ width: 1600, height: 960 })
  await page.goto(`${APP}#/chats?session=${id}`)
  await expect(pane(page, `chat:${id}`)).toBeVisible()
}

async function beside(page: Page, name: string) {
  await page.locator('[data-selected] [data-testid="pane-split"]').or(page.getByTestId('pane-split')).first().click()
  await page.getByRole('menuitem', { name }).click()
}

/** 칸 머리를 끌어 다른 칸의 (fx, fy) 자리에 놓는다 */
async function dragPane(page: Page, from: string, to: string, fx: number, fy: number) {
  const a = (await pane(page, from).locator('[data-pane-head]').boundingBox())!
  const b = await box(page, to)
  await page.mouse.move(a.x + 60, a.y + 12)
  await page.mouse.down()
  await page.mouse.move(a.x + 80, a.y + 30, { steps: 4 })
  await expect(page.getByTestId('pane-drop').first()).toBeVisible()
  await page.mouse.move(b.x + b.width * fx, b.y + b.height * fy, { steps: 8 })
  await page.mouse.up()
}

/** 끌 수 있는 것을 잡아 칸의 (fx, fy) 자리에 놓는다 */
async function dragTo(page: Page, from: Locator, to: string, fx: number, fy: number, during?: () => Promise<void>) {
  await from.scrollIntoViewIfNeeded()
  const a = (await from.boundingBox())!
  const b = await box(page, to)
  await page.mouse.move(a.x + 40, a.y + a.height / 2)
  await page.mouse.down()
  await page.mouse.move(a.x + 52, a.y + a.height / 2 + 10, { steps: 4 })
  await expect(page.getByTestId('pane-drop').first()).toBeVisible()
  await page.mouse.move(b.x + b.width * fx, b.y + b.height * fy, { steps: 8 })
  await during?.()
  await page.mouse.up()
}

test('two chats of one topic stay on screen together and the selected one takes the input', async ({ page }) => {
  await openChat(page, 'S3003')
  await expect(page.getByTestId('pane-solo')).toHaveCount(0)
  await beside(page, 'Neo4j index question')
  await expect(panes(page)).toHaveCount(2)
  await expect(pane(page, 'chat:S3006')).toHaveAttribute('data-selected', '')
  await expect(page.getByTestId('pane-composer')).toHaveCount(1)
  await expect(pane(page, 'chat:S3006').getByTestId('pane-composer')).toBeVisible()
  await pane(page, 'chat:S3003').getByText('I split it into two jobs').click()
  await expect(pane(page, 'chat:S3003')).toHaveAttribute('data-selected', '')
  await expect(pane(page, 'chat:S3003').getByTestId('pane-composer')).toBeVisible()
  await expect(page).toHaveURL(/session=S3003/)
})

test('a pane moves by its header: the middle swaps two panes, an edge inserts it there', async ({ page }) => {
  await openChat(page, 'S3003')
  await beside(page, 'Neo4j index question')
  await expect(panes(page)).toHaveCount(2)
  expect((await box(page, 'chat:S3003')).x).toBeLessThan((await box(page, 'chat:S3006')).x)
  await dragPane(page, 'chat:S3006', 'chat:S3003', 0.5, 0.5)
  await expect.poll(async () => (await box(page, 'chat:S3006')).x < (await box(page, 'chat:S3003')).x).toBe(true)
  await dragPane(page, 'chat:S3006', 'chat:S3003', 0.5, 0.95)
  await expect.poll(async () => (await box(page, 'chat:S3006')).y > (await box(page, 'chat:S3003')).y + 200).toBe(true)
})

test('one pane at a time and back keeps the arrangement', async ({ page }) => {
  await openChat(page, 'S3003')
  await beside(page, 'Neo4j index question')
  const before = await box(page, 'chat:S3006')
  await page.getByTestId('pane-solo').click()
  await expect(pane(page, 'chat:S3006')).toBeVisible()
  await expect(pane(page, 'chat:S3003')).toBeHidden()
  await page.getByTestId('pane-solo').click()
  await expect(pane(page, 'chat:S3003')).toBeVisible()
  expect(await box(page, 'chat:S3006')).toEqual(before)
  await pane(page, 'chat:S3006').getByTestId('pane-close').click()
  await expect(panes(page)).toHaveCount(1)
})

test('a topic remembers its panes while a chat without a topic does not', async ({ page }) => {
  await openChat(page, 'S3003')
  await beside(page, 'Neo4j index question')
  await expect(panes(page)).toHaveCount(2)
  const list = page.locator('[data-tour="rooms-list"]')
  await list.getByRole('button', { name: /Refund policy wording/ }).click()
  await expect(panes(page)).toHaveCount(1)
  await list.getByRole('button', { name: /Impression|Neo4j index question/ }).first().click()
  await expect(panes(page)).toHaveCount(2)
})

test('files the chat made open beside it: Markdown is laid out, code has line numbers, HTML runs in a sealed frame', async ({ page }) => {
  await openChat(page, 'S3003')
  await page.getByTestId('output-card').filter({ hasText: 'report.md' }).getByRole('button').click()
  const files = page.getByTestId('files-pane')
  await expect(files).toBeVisible()
  await expect(files.getByTestId('file-doc')).toContainText('Dropping duplicates cuts last week')
  await expect(files.getByTestId('file-tab')).toHaveCount(4)
  await files.getByRole('tab', { name: /dedupe\.py/ }).click()
  await expect(files.getByTestId('file-code')).toContainText('SELECT DISTINCT ON')
  await files.getByRole('tab', { name: /report\.html/ }).click()
  const frame = files.locator('iframe')
  await expect(frame).toHaveCount(1)
  expect(await frame.getAttribute('sandbox')).not.toContain('allow-same-origin')
  const inside = files.frameLocator('iframe').locator('#n')
  await expect(inside).toHaveText('39.63 M rows')
  await files.getByRole('button', { name: 'Turn on scripts' }).click()
  await expect(inside).toHaveText('39.63 M rows, 3.8% less')
  expect(await frame.getAttribute('sandbox')).toBe('allow-scripts')
})

test('a cut-off answer keeps what was written and can be asked again or left as it is', async ({ page }) => {
  await openChat(page, 'S3006')
  const card = page.getByTestId('interrupted-card')
  await expect(card).toBeVisible()
  await expect(page.getByText('About 40 seconds for 1,284 nodes and', { exact: true })).toBeVisible()
  await card.getByRole('button', { name: 'Leave it' }).click()
  await expect(card).toHaveCount(0)
  await expect(page.getByText('About 40 seconds for 1,284 nodes and', { exact: true })).toBeVisible()

  // 새로 고치면 고정 자료가 처음으로 돌아온다
  await page.reload()
  await page.getByTestId('interrupted-card').getByRole('button', { name: 'Get the answer again' }).click()
  await expect(page.getByTestId('interrupted-card')).toHaveCount(0)
  await expect(page.getByText(/Only the vector index takes 6 seconds/)).toBeVisible()
})

test('work handed to another chat shows in a card and opens beside, for reading only', async ({ page }) => {
  await openChat(page, 'S3003')
  const cards = page.getByTestId('delegate-card')
  await expect(cards).toHaveCount(1)
  await expect(cards).toContainText('Index candidates')
  await expect(cards).toContainText('Query cost')
  await cards.getByRole('button', { name: 'Open beside' }).first().click()
  await expect(pane(page, 'chat:S3010')).toBeVisible()
  await expect(pane(page, 'chat:S3010').getByTestId('pane-composer')).toHaveCount(0)
})

test('opening something beside ends showing only one, and deleting a chat closes only its pane', async ({ page }) => {
  await openChat(page, 'S3003')
  await beside(page, 'Neo4j index question')
  await pane(page, 'chat:S3003').getByText('I split it into two jobs').click()
  await page.getByTestId('pane-solo').click()
  await expect(pane(page, 'chat:S3006')).toBeHidden()
  await page.getByTestId('output-card').filter({ hasText: 'dedupe.py' }).getByRole('button').click()
  await expect(page.getByTestId('files-pane')).toBeVisible()
  await expect(pane(page, 'chat:S3006')).toBeVisible()

  await pane(page, 'chat:S3006').getByRole('button', { name: 'Menu', exact: true }).click()
  await page.getByRole('menuitem', { name: 'Delete' }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Delete' }).click()
  await expect(pane(page, 'chat:S3006')).toHaveCount(0)
  await expect(pane(page, 'chat:S3003')).toBeVisible()
  await expect(page.getByTestId('files-pane')).toBeVisible()
})

test('a new chat opened beside keeps the other panes as they are', async ({ page }) => {
  await openChat(page, 'S3003')
  await beside(page, 'Neo4j index question')
  await pane(page, 'chat:S3003').evaluate((el) => el.setAttribute('data-kept', ''))
  await beside(page, 'New chat')
  await expect(panes(page)).toHaveCount(3)
  await expect(pane(page, 'chat:S3003')).toHaveAttribute('data-kept', '')
})

test('a file card dragged to an edge opens the files pane there, on that file', async ({ page }) => {
  await openChat(page, 'S3003')
  await dragTo(page, pane(page, 'chat:S3003').getByTestId('output-card').filter({ hasText: 'report.html' }), 'chat:S3003', 0.92, 0.4)
  await expect(panes(page)).toHaveCount(2)
  const files = page.getByTestId('files-pane')
  await expect(files.getByRole('tab', { name: /report\.html/ })).toHaveAttribute('aria-selected', 'true')
  expect((await box(page, 'chat:S3003')).x).toBeLessThan((await box(page, 'files:S3003')).x)
  // 말하던 대화는 그대로 고른 채다
  await expect(page).toHaveURL(/session=S3003/)
})

test('a handed-off job dragged from its card opens beside the chat', async ({ page }) => {
  await openChat(page, 'S3003')
  await dragTo(page, page.getByTestId('delegate-card').locator('[data-pane-drag]').filter({ hasText: 'Index candidates' }), 'chat:S3003', 0.08, 0.5)
  await expect(panes(page)).toHaveCount(2)
  expect((await box(page, 'chat:S3010')).x).toBeLessThan((await box(page, 'chat:S3003')).x)
})

test('a chat dragged in from another topic moves to the topic on screen and opens where it is dropped', async ({ page }) => {
  await openChat(page, 'S3003')
  const list = page.locator('[data-tour="rooms-list"]')
  await dragTo(page, list.getByRole('button', { name: /Refund policy wording/ }), 'chat:S3003', 0.5, 0.92, async () => {
    await expect(page.locator('[data-zone="bottom"]')).toContainText('Place here')
    await expect(page.locator('[data-zone="bottom"]')).toContainText('Moves to the topic “Ad DB cleanup”')
  })
  await expect(panes(page)).toHaveCount(2)
  await expect(pane(page, 'chat:S3014')).toHaveAttribute('data-selected', '')
  // 목록에서도 그 주제로 옮겨졌고, 칸은 그 주제의 배치로 남는다
  await expect(list.locator('[data-topic="TP1"]').getByRole('button', { name: /Refund policy wording/ })).toBeVisible()
  await expect(list.locator('[data-topic=""]')).toHaveCount(0)
  await list.getByRole('button', { name: /Plan names/ }).click()
  await expect(panes(page)).toHaveCount(1)
  await list.getByRole('button', { name: /Billing SQL question/ }).click()
  await expect(panes(page)).toHaveCount(2)
  await expect(pane(page, 'chat:S3014')).toBeVisible()
})

test('a file card dropped on the middle of a chat pane opens the files there and keeps the other chats', async ({ page }) => {
  await openChat(page, 'S3003')
  await beside(page, 'Neo4j index question')
  await expect(pane(page, 'chat:S3006')).toHaveAttribute('data-selected', '')
  // 고른 대화의 칸 가운데에 놓는다: 그 칸이 파일 칸이 되고, 남은 대화가 골라진다
  await dragTo(page, pane(page, 'chat:S3003').getByTestId('output-card').filter({ hasText: 'report.md' }), 'chat:S3006', 0.5, 0.5, async () => {
    await expect(page.locator('[data-zone="center"]')).toHaveText('Open here')
  })
  await expect(pane(page, 'files:S3003')).toBeVisible()
  await expect(pane(page, 'chat:S3003')).toBeVisible()
  await expect(pane(page, 'chat:S3006')).toHaveCount(0)
  await expect(pane(page, 'chat:S3003')).toHaveAttribute('data-selected', '')
  await expect(page).toHaveURL(/session=S3003/)

  // 대화 칸이 하나뿐이면 그 가운데에 놓아도 대화가 닫히지 않는다
  await page.getByTestId('files-pane').getByTestId('pane-close').click()
  await expect(panes(page)).toHaveCount(1)
  await dragTo(page, pane(page, 'chat:S3003').getByTestId('output-card').filter({ hasText: 'report.md' }), 'chat:S3003', 0.5, 0.5)
  await expect(panes(page)).toHaveCount(1)
  await expect(pane(page, 'chat:S3003')).toBeVisible()
})
