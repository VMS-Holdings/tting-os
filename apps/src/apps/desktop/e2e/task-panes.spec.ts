// 할 일 방의 칸: Run 과 결과물을 나란히 두고, 할 일마다 배치를 기억한다 (TNG-5553)
import { expect, test, type Locator, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const pane = (page: Page, id: string) => page.locator(`[data-pane="${id}"]`)
const panes = (page: Page) => page.locator('[data-pane]')

test.beforeEach(async ({ page }) => page.setViewportSize({ width: 1600, height: 960 }))

const box = async (page: Page, id: string) => (await pane(page, id).boundingBox())!

/** 끌 수 있는 것을 잡아 칸의 (fx, fy) 자리에 놓는다. 놓기 직전의 모습을 `during` 이 본다 */
async function dragTo(page: Page, from: Locator, to: string, fx: number, fy: number, during?: () => Promise<void>) {
  const a = (await from.boundingBox())!
  const b = await box(page, to)
  await page.mouse.move(a.x + Math.min(a.width / 2, 40), a.y + a.height / 2)
  await page.mouse.down()
  await page.mouse.move(a.x + Math.min(a.width / 2, 40) + 12, a.y + a.height / 2 + 10, { steps: 4 })
  await expect(page.getByTestId('pane-drop').first()).toBeVisible()
  await page.mouse.move(b.x + b.width * fx, b.y + b.height * fy, { steps: 8 })
  await during?.()
  await page.mouse.up()
}

test('two Runs of one task sit side by side, each with its own input', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4001`)
  await expect(pane(page, 'run:R4001')).toBeVisible()
  await page.getByTestId('pane-split').click()
  await page.getByRole('menuitem', { name: 'Run B' }).click()
  await expect(panes(page)).toHaveCount(2)
  await expect(pane(page, 'run:R4002')).toHaveAttribute('data-selected', '')
  await expect(page).toHaveURL(/run=R4002/)
  await expect(page.getByTestId('task-composer')).toBeVisible()
})

test('a task room takes as many panes as I open', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await expect(pane(page, 'run:R4003')).toBeVisible()
  for (let n = 2; n <= 6; n++) {
    await page.locator('[data-pane="run:R4003"]').getByTestId('pane-split').click()
    await page.getByRole('menuitem').first().click()
    await expect(panes(page)).toHaveCount(n)
  }
  await expect(pane(page, 'run:R4003')).toHaveCount(1)
})

test('an arrangement kept only on this screen moves to the server', async ({ page }) => {
  await page.addInitScript(() => {
    if (!sessionStorage.getItem('seeded')) localStorage.setItem('tting-task-manager.task-panes', JSON.stringify([['#T1001', { split: 'row', sizes: [0.5, 0.5], panes: [{ open: 'run:R4001' }, { open: 'run:R4002' }] }]]))
    sessionStorage.setItem('seeded', '1')
  })
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  await expect(panes(page)).toHaveCount(2)
  expect(await page.evaluate(() => localStorage.getItem('tting-task-manager.task-panes'))).toBeNull()
  await page.reload()
  await expect(panes(page)).toHaveCount(2)
})

test('the arrangement of a task is back after a reload, and one pane at a time returns to it', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await expect(pane(page, 'run:R4003')).toBeVisible()
  await page.getByTestId('pane-split').click()
  await page.getByRole('menuitem', { name: /Outputs/ }).click()
  await expect(panes(page)).toHaveCount(2)
  await page.getByTestId('pane-solo').click()
  await expect(page.locator('[data-pane]:visible')).toHaveCount(1)
  await page.getByTestId('pane-solo').click()
  await expect(page.locator('[data-pane]:visible')).toHaveCount(2)
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  await expect(pane(page, 'run:R4002')).toBeVisible()
  await expect(panes(page)).toHaveCount(1)
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await expect(panes(page)).toHaveCount(2)
  await expect.poll(() => page.evaluate(() => sessionStorage.getItem('layout:#T1002'))).toContain('run:R4003')
  await page.reload()
  await expect(panes(page)).toHaveCount(2)
})

test('a Run tab in one pane selects the pane where that Run is already open', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4001`)
  await page.getByTestId('pane-split').click()
  await page.getByRole('menuitem', { name: 'Run B' }).click()
  await pane(page, 'run:R4001').getByRole('tab', { name: 'Run A' }).click()
  await expect(pane(page, 'run:R4001')).toHaveAttribute('data-selected', '')
  await pane(page, 'run:R4001').getByRole('tab', { name: 'Run B' }).click()
  await expect(pane(page, 'run:R4002')).toHaveAttribute('data-selected', '')
  await expect(page).toHaveURL(/run=R4002/)
  await expect(panes(page)).toHaveCount(2)
})

test('going back to the Run list ends showing only one, so the room list is there again', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4001`)
  await expect(pane(page, 'run:R4001')).toBeVisible()
  await page.getByTestId('pane-solo').click()
  await expect(page.locator('[data-tour="rooms-list"]')).toBeHidden()
  await page.getByTestId('back-runs').click()
  await expect(page.locator('[data-tour="rooms-list"]')).toBeVisible()
  await expect(page.getByTestId('pane-solo')).toHaveCount(0)
})

test('a Run card dragged to an edge of the Run list opens that Run on that side', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  await expect(pane(page, 'list')).toBeVisible()
  await expect(panes(page)).toHaveCount(1)
  const card = pane(page, 'list').getByRole('button', { name: /Run B/ })
  await dragTo(page, card, 'list', 0.9, 0.5, async () => {
    // 끌려 가는 카드에 무엇을 끄는지 적혀 있고, 놓을 자리가 그려진다
    await expect(page.locator('[data-pane-ghost]')).toContainText('Run B')
    await expect(page.locator('[data-zone="right"]')).toHaveText('Place here')
  })
  await expect(panes(page)).toHaveCount(2)
  await expect(page).toHaveURL(/run=R4002/)
  expect((await box(page, 'list')).x).toBeLessThan((await box(page, 'run:R4002')).x)
  await expect(pane(page, 'run:R4002')).toHaveAttribute('data-selected', '')
  await expect(page.locator('[data-pane-ghost]')).toHaveCount(0)
})

test('a Run tab torn off to an edge opens that Run beside, and a click on a tab still switches in place', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4001`)
  await expect(pane(page, 'run:R4001')).toBeVisible()
  await dragTo(page, pane(page, 'run:R4001').getByRole('tab', { name: 'Run B' }), 'run:R4001', 0.92, 0.5)
  await expect(panes(page)).toHaveCount(2)
  // 떼어 낸 Run 이 옆에 열리고, 끌기 시작한 칸은 보던 Run 그대로다
  await expect(pane(page, 'run:R4001')).toBeVisible()
  expect((await box(page, 'run:R4001')).x).toBeLessThan((await box(page, 'run:R4002')).x)

  // 제목 줄을 끌어 가운데에 놓으면 자리가 바뀌고, 끄는 동안 떠난 자리가 흐려진다
  const head = (await pane(page, 'run:R4002').locator('[data-pane-head]').boundingBox())!
  const to = await box(page, 'run:R4001')
  await page.mouse.move(head.x + head.width - 150, head.y + head.height / 2)
  await page.mouse.down()
  await page.mouse.move(head.x + head.width - 140, head.y + head.height / 2 + 12, { steps: 4 })
  await expect(pane(page, 'run:R4002').getByTestId('pane-leaving')).toBeVisible()
  await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 8 })
  await expect(page.locator('[data-zone="center"]')).toHaveText('Swap places')
  await page.mouse.up()
  await expect.poll(async () => (await box(page, 'run:R4002')).x < (await box(page, 'run:R4001')).x).toBe(true)

  // 칸이 하나일 때 탭을 누르면 그 칸에서 바뀐다
  await pane(page, 'run:R4002').getByTestId('pane-close').click()
  await expect(panes(page)).toHaveCount(1)
  await pane(page, 'run:R4001').getByRole('tab', { name: 'Run B' }).click()
  await expect(pane(page, 'run:R4002')).toBeVisible()
  await expect(panes(page)).toHaveCount(1)
})

test('a Run that is open alone splits when its own tab or title bar is dropped on an edge, and the Runs list takes the rest', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4001`)
  await expect(pane(page, 'run:R4001')).toBeVisible()
  await expect(panes(page)).toHaveCount(1)
  // 제 탭을 오른쪽 가장자리에 놓으면 Run 이 오른쪽으로 가고 왼쪽에 Run 목록이 열린다
  await dragTo(page, pane(page, 'run:R4001').getByRole('tab', { name: 'Run A' }), 'run:R4001', 0.92, 0.5, async () => {
    await expect(page.locator('[data-zone="right"]')).toContainText('Place here')
    await expect(page.locator('[data-zone="right"]')).toContainText('The Runs list opens in the other half')
  })
  await expect(panes(page)).toHaveCount(2)
  expect((await box(page, 'list')).x).toBeLessThan((await box(page, 'run:R4001')).x)
  await expect(pane(page, 'run:R4001')).toHaveAttribute('data-selected', '')
  await expect(page).toHaveURL(/run=R4001/)
  // Run 목록이 이미 열려 있으면 제 칸에는 놓을 자리가 없다
  const tab = (await pane(page, 'run:R4001').getByRole('tab', { name: 'Run A' }).boundingBox())!
  const own = await box(page, 'run:R4001')
  await page.mouse.move(tab.x + 10, tab.y + 8)
  await page.mouse.down()
  await page.mouse.move(own.x + own.width * 0.9, own.y + own.height / 2, { steps: 8 })
  await expect(pane(page, 'run:R4001').getByTestId('pane-drop')).toHaveCount(0)
  await page.mouse.up()
  await expect(panes(page)).toHaveCount(2)

  // 제목 줄의 빈 곳을 잡아 왼쪽 가장자리에 놓으면 Run 이 왼쪽으로 간다
  await pane(page, 'list').getByTestId('pane-close').click()
  await expect(panes(page)).toHaveCount(1)
  const head = (await pane(page, 'run:R4001').locator('[data-pane-head]').first().boundingBox())!
  const to = await box(page, 'run:R4001')
  const [hx, hy] = [head.x + head.width * 0.55, head.y + head.height / 2]
  // 잡았다가 그 자리에 놓은 것은 나누기가 아니다
  await page.mouse.move(hx, hy)
  await page.mouse.down()
  await page.mouse.move(hx + 20, hy + 14, { steps: 4 })
  await expect(pane(page, 'run:R4001').getByTestId('pane-leaving')).toBeVisible()
  await expect(page.locator('[data-zone]')).toHaveCount(0)
  await page.mouse.up()
  await expect(panes(page)).toHaveCount(1)
  await page.mouse.move(hx, hy)
  await page.mouse.down()
  await page.mouse.move(hx + 20, hy + 14, { steps: 4 })
  await page.mouse.move(to.x + to.width * 0.08, to.y + to.height / 2, { steps: 8 })
  await expect(page.locator('[data-zone="left"]')).toBeVisible()
  // 가운데에는 놓을 자리가 없다
  await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 4 })
  await expect(page.locator('[data-zone]')).toHaveCount(0)
  await page.mouse.move(to.x + to.width * 0.08, to.y + to.height / 2, { steps: 4 })
  await page.mouse.up()
  await expect(panes(page)).toHaveCount(2)
  expect((await box(page, 'run:R4001')).x).toBeLessThan((await box(page, 'list')).x)
  await expect(page.locator('[data-pane-ghost]')).toHaveCount(0)
  // 나눈 배치는 할 일에 남는다
  await expect.poll(() => page.evaluate(() => sessionStorage.getItem('layout:#T1001') ?? '')).toMatch(/run:R4001.*list/)
  await page.reload()
  await expect(panes(page)).toHaveCount(2)
})

test('a task with a single Run splits the same way, top and bottom too', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await expect(pane(page, 'run:R4003')).toBeVisible()
  await expect(panes(page)).toHaveCount(1)
  await dragTo(page, pane(page, 'run:R4003').getByRole('tab', { name: 'Run A' }), 'run:R4003', 0.5, 0.92)
  await expect(panes(page)).toHaveCount(2)
  expect((await box(page, 'list')).y).toBeLessThan((await box(page, 'run:R4003')).y)
  await expect(page).toHaveURL(/run=R4003/)
})

test('an output card dragged out of the task chat opens that output where it is dropped, and its tabs tear off too', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await expect(pane(page, 'run:R4003')).toBeVisible()
  const card = page.getByTestId('output-card').filter({ hasText: 'cvr-card-notes.md' }).first()
  await dragTo(page, card, 'run:R4003', 0.5, 0.92)
  await expect(panes(page)).toHaveCount(2)
  await expect(page).toHaveURL(/out=PV4/)
  expect((await box(page, 'out:PV4')).y).toBeGreaterThan((await box(page, 'run:R4003')).y + 200)
  // 결과물 탭을 떼어 옆에 놓으면 두 결과물을 나란히 본다
  const tab = pane(page, 'out:PV4').getByTestId('output-tab').filter({ hasText: 'preview.html' })
  await dragTo(page, tab, 'out:PV4', 0.92, 0.5)
  await expect(panes(page)).toHaveCount(3)
  await expect(pane(page, 'out:PV4')).toBeVisible()
  // 끌어 놓아 만든 배치도 할 일에 남는다
  await expect.poll(() => page.evaluate(() => (sessionStorage.getItem('layout:#T1002') ?? '').split('out:').length - 1)).toBe(2)
  await page.reload()
  await expect(panes(page)).toHaveCount(3)
})

test('what belongs to another task is not taken: a drag that ends outside the panes changes nothing', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4001`)
  await expect(pane(page, 'run:R4001')).toBeVisible()
  const tab = pane(page, 'run:R4001').getByRole('tab', { name: 'Run B' })
  const a = (await tab.boundingBox())!
  await page.mouse.move(a.x + 10, a.y + 8)
  await page.mouse.down()
  await page.mouse.move(a.x + 20, a.y + 20, { steps: 4 })
  await expect(page.getByTestId('pane-drop').first()).toBeVisible()
  await page.mouse.move(300, 500, { steps: 8 })
  await page.mouse.up()
  await expect(page.getByTestId('pane-drop')).toHaveCount(0)
  await expect(page.locator('[data-pane-ghost]')).toHaveCount(0)
  await expect(panes(page)).toHaveCount(1)
  await expect(pane(page, 'run:R4001')).toBeVisible()
})
