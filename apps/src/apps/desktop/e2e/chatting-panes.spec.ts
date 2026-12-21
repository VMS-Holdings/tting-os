// 대화 탭 작업대: 떠 있는 입력 대신 할 일 대화와 Run 이 저마다 칸 아래 입력을 갖고, 세 경계(방 목록 | 작업대, 할 일 | Run, 할 일 정보 / 할 일 대화)를 끌어 크기를 바꾼다.
import { expect, test, type Locator, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const rooms = (page: Page) => page.locator('[data-screen="rooms"]')
const taskInput = (page: Page) => page.getByTestId('task-composer')
const runInput = (page: Page) => page.getByTestId('run-composer')
// 새로 고친 직후처럼 아직 그려지지 않았으면 -1 을 준다. `expect.poll` 안에서 던지면 다시 재지 않고 바로 떨어진다
const width = async (l: Locator) => Math.round((await l.boundingBox())?.width ?? -1)
const height = async (l: Locator) => Math.round((await l.boundingBox())?.height ?? -1)
const top = async (l: Locator) => Math.round((await l.boundingBox())?.y ?? -1)

/** 손잡이 가운데를 잡고 dx · dy 만큼 끈다 */
async function drag(page: Page, handle: Locator, dx: number, dy: number) {
  const b = (await handle.boundingBox())!
  const [x, y] = [b.x + b.width / 2, b.y + b.height / 2]
  await page.mouse.move(x, y)
  await page.mouse.down()
  await page.mouse.move(x + dx, y + dy, { steps: 6 })
  await page.mouse.up()
}

test('in a task room the floating input is gone; the task chat and the open Run each have their own input', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  await expect(page.locator('[data-float-composer]')).toHaveCount(2)
  await expect(page.getByTestId('float-target')).toHaveCount(0)
  for (const box of [taskInput(page), runInput(page)]) {
    await expect(box.locator('[data-rich-input]')).toBeVisible()
    await expect(box.getByTestId('float-attach')).toBeVisible()
    await expect(box.getByRole('combobox', { name: 'Model' })).toBeVisible()
    await expect(box.getByRole('combobox', { name: 'Effort' })).toBeVisible()
  }
  await expect(runInput(page).getByRole('combobox', { name: 'Model' })).toContainText('Sonnet 5.5')
  // 할 일 대화 입력은 할 일 대화 칸 안, Run 입력은 Run 칸 안에 있다
  const chat = (await rooms(page).getByText('Task Chat', { exact: true }).boundingBox())!
  const task = (await taskInput(page).boundingBox())!
  const run = (await runInput(page).boundingBox())!
  expect(task.x).toBeLessThan(run.x)
  expect(Math.abs(task.x - chat.x)).toBeLessThan(24)
})

test('each input sends to its own place and keeps its own draft', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  const task = taskInput(page).locator('[data-rich-input]')
  const run = runInput(page).locator('[data-rich-input]')
  await run.fill('half written for Run B')
  await task.fill('How far along is the query?')
  await task.press('Enter')
  await expect(task).toHaveText('')
  await expect(rooms(page).getByText('How far along is the query?')).toBeVisible()
  await expect(run).toHaveText('half written for Run B')

  await rooms(page).getByRole('tab', { name: 'Run A' }).click()
  await expect(run).toHaveText('')
  await rooms(page).getByRole('tab', { name: 'Run B' }).click()
  await expect(run).toHaveText('half written for Run B')
})

test('the Run input sends a follow-up with a picked file and a pasted screenshot', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  const box = runInput(page)
  await box.locator('input[type="file"]').setInputFiles({ name: 'limits.csv', mimeType: 'text/csv', buffer: Buffer.from('a,b') })
  await box.locator('[data-rich-input]').evaluate((el) => {
    const d = new DataTransfer()
    d.items.add(new File([new Uint8Array([137, 80, 78, 71])], 'image.png', { type: 'image/png' }))
    const e = new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true })
    if (!e.clipboardData?.files.length) Object.defineProperty(e, 'clipboardData', { value: d })
    el.dispatchEvent(e)
  })
  await expect(box.locator('[data-file-chip]')).toHaveCount(2)
  await expect(box.getByText('Clipboard', { exact: false })).toBeVisible()
  await box.locator('[data-rich-input]').fill('List all advertisers')
  await box.locator('[data-rich-input]').press('Enter')
  await expect(box.locator('[data-file-chip]')).toHaveCount(0)
  await expect(rooms(page).getByText('List all advertisers')).toHaveCount(1)
  await expect(rooms(page).getByRole('button', { name: /limits\.csv/ })).toBeVisible()
  await expect(page).toHaveURL(/run=R4002/)
})

test('the Run model is changed from its input, to any engine', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  const picker = runInput(page).getByRole('combobox', { name: 'Model' })
  await picker.click()
  const other = page.getByRole('option', { name: 'Gemini 4 Neon' })
  await expect(other).toBeEnabled()
  await other.click()
  await expect(page.getByText('Run model changed to Gemini 4 Neon (High)')).toBeVisible()
  await expect(picker).toHaveText('Gemini 4 Neon')
  await expect(runInput(page).getByRole('combobox', { name: 'Effort' })).toHaveText('High')
  await expect(rooms(page).getByText('Gemini 4 Neon (High)').first()).toBeVisible()
  await rooms(page).getByRole('tab', { name: 'Run A' }).click()
  await expect(picker).toContainText('Opus 5.5')
})

test('effort is picked next to the model, from what that model takes', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  const model = runInput(page).getByRole('combobox', { name: 'Model' })
  const effort = runInput(page).getByRole('combobox', { name: 'Effort' })
  const pick = async (box: Locator, name: string) => {
    await box.click()
    await page.getByRole('option', { name, exact: true }).click()
  }
  // 정하지 않으면 Run 의 역할 · 영역에 정해 둔 노력이다
  await expect(effort).toHaveText('Default (High)')
  await pick(effort, 'Extra high')
  await expect(page.getByText('Run model changed to Claude Sonnet 5.5 (Extra high)')).toBeVisible()
  await expect(model).toHaveText('Claude Sonnet 5.5')
  await expect(effort).toHaveText('Extra high')
  // 모델을 바꿔도 그 모델에 있는 노력이면 그대로, 없으면 기본으로
  await pick(model, 'Claude Opus 5.5')
  await expect(effort).toHaveText('Extra high')
  await pick(model, 'Claude Haiku 5.5')
  await expect(effort).toHaveText('Default (High)')
  await pick(model, 'Claude Opus 5')
  await expect(effort).toHaveText('Default')
  await expect(effort).toBeDisabled()
  // 할 일 대화의 것은 그대로다
  await expect(taskInput(page).getByRole('combobox', { name: 'Effort' })).toHaveText('Default (Medium)')
})

test('while a preview is shown the Run input still sends to that Run', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await expect(page.getByTestId('preview-frame')).toBeVisible()
  await runInput(page).locator('[data-rich-input]').fill('Use the big number')
  await runInput(page).locator('[data-rich-input]').press('Enter')
  await expect(rooms(page).getByText('Use the big number')).toBeVisible()
  await rooms(page).getByTestId('back-runs').click()
  await expect(runInput(page)).toHaveCount(0)
  await expect(taskInput(page)).toBeVisible()
})

test('the three borders can be dragged and the sizes stay after a reload', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  const list = page.locator('[data-tour="rooms-list"]')
  const head = rooms(page).getByText('Task Chat', { exact: true })
  const bars = rooms(page).getByRole('separator', { name: 'Resize' })
  // Run 이 열린 틀로 바뀐 뒤에 잰다
  await expect(runInput(page)).toBeVisible()
  await expect(bars).toHaveCount(3)
  // 칸 사이 세로선 둘(방 목록 | 작업대, 할 일 | Run)과 할 일 정보 아래 가로선 하나
  const columns = bars.and(page.locator('[aria-orientation="vertical"]'))
  const row = bars.and(page.locator('[aria-orientation="horizontal"]'))
  await expect(columns).toHaveCount(2)

  const l0 = await width(list)
  await drag(page, columns.nth(0), 80, 0)
  await expect.poll(() => width(list)).toBe(l0 + 80)

  const t0 = await width(taskInput(page))
  await drag(page, columns.nth(1), -60, 0)
  await expect.poll(() => width(taskInput(page))).toBe(t0 - 60)

  const y0 = await top(head)
  await drag(page, row, 0, 40)
  await expect.poll(() => top(head)).toBe(y0 + 40)

  await page.reload()
  await expect.poll(() => width(list)).toBe(l0 + 80)
  await expect.poll(() => width(taskInput(page))).toBe(t0 - 60)
  await expect.poll(() => top(head)).toBe(y0 + 40)
  expect(await height(list)).toBeGreaterThan(400)
})

test('the room list keeps to its limits when dragged far', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  const list = page.locator('[data-tour="rooms-list"]')
  const bar = rooms(page).getByRole('separator', { name: 'Resize' }).first()
  await drag(page, bar, -400, 0)
  await expect.poll(() => width(list)).toBe(200)
  await drag(page, bar, 600, 0)
  await expect.poll(() => width(list)).toBe(640)
})
