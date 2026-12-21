// 할 일 방의 칸: Run 과 결과물을 나란히 두고, 할 일마다 배치를 기억한다 (TNG-5553)
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const pane = (page: Page, id: string) => page.locator(`[data-pane="${id}"]`)
const panes = (page: Page) => page.locator('[data-pane]')

test.beforeEach(async ({ page }) => page.setViewportSize({ width: 1600, height: 960 }))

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
  // 결과물은 누를 때마다 아직 안 연 것이 하나씩 열린다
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
