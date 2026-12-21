import { expect, type Locator, type Page, test } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'

/** 마우스로 끌어 `to` 안의 자리(0~1)에 놓는다. `during` 은 놓기 바로 전에 본다 */
async function drag(page: Page, from: Locator, to: Locator, at = { x: 0.5, y: 0.5 }, during?: () => Promise<void>) {
  await expect(from).toBeVisible()
  await expect(to).toBeVisible()
  const [a, b] = [(await from.boundingBox())!, (await to.boundingBox())!]
  await page.mouse.move(a.x + a.width / 2, a.y + a.height / 2)
  await page.mouse.down()
  await page.mouse.move(a.x + a.width / 2 + 10, a.y + a.height / 2 + 10, { steps: 3 })
  await page.mouse.move(b.x + b.width * at.x, b.y + b.height * at.y, { steps: 8 })
  await during?.()
  await page.mouse.up()
}

test('Explorer: a tile dropped on empty space stays in that cell, and dropping it does not open it', async ({ page }) => {
  await page.goto(`${APP}/#/explorer`)
  const tile = page.locator('[data-entry="folder:F-reading"]')
  await expect(tile).toBeVisible()
  const area = page.locator('[data-tour="explorer"]')
  const cell = () => tile.evaluate((el) => `${el.style.gridColumnStart}/${el.style.gridRowStart}`)
  const before = await cell()
  await drag(page, tile, area, { x: 0.93, y: 0.6 }, async () => {
    await expect(page.locator('[data-pane-ghost]')).toContainText('Reading')
  })
  await expect.poll(cell).not.toBe(before)
  await expect(page.locator('[data-pane-ghost]')).toHaveCount(0)
  await expect(page).toHaveURL(/#\/explorer$/)
})

test('Explorer: in the list, a row goes to the place named in the path', async ({ page }) => {
  await page.goto(`${APP}/#/explorer?key=F-reading`)
  await page.goto(`${APP}/#/explorer`)
  const screen = page.locator('[data-screen="explorer"]')
  await screen.locator('[data-entry="task:T1004"]').dragTo(screen.locator('[data-entry="folder:F-reading"]'))
  await expect(screen.locator('[data-entry="task:T1004"]')).toHaveCount(0)
  await screen.locator('[data-entry="folder:F-reading"]').dblclick()
  await screen.getByRole('radio', { name: 'List' }).click()
  const top = screen.getByRole('navigation', { name: 'Path' }).getByRole('button', { name: 'acme' })
  await drag(page, screen.locator('[data-entry="task:T1004"]'), top, undefined, async () => {
    await expect(top).toHaveClass(/bg-accent-soft/)
  })
  await expect(screen.locator('[data-entry="task:T1004"]')).toHaveCount(0)
  await top.click()
  await expect(screen.locator('[data-entry="task:T1004"]')).toBeVisible()
})

test('Note: a page goes above another page, into it, and back to the top', async ({ page }) => {
  await page.goto(`${APP}/#/note`)
  const note = page.frameLocator('[data-screen="note"] iframe')
  const row = (path: string) => note.locator(`[data-note-page="${path}"]`)
  const order = () => note.locator('[data-note-page]').evaluateAll((els) => els.map((e) => (e as HTMLElement).dataset.notePage!).filter((p) => !p.includes('/')))
  await expect(row('roadmap')).toBeVisible()
  const [first, , third] = await order()
  await drag(page, row(third!), row(first!), { x: 0.5, y: 0.1 }, async () => {
    await expect(row(first!)).toHaveClass(/border-t-accent/)
  })
  await expect.poll(async () => (await order()).slice(0, 2)).toEqual([third, first])

  await drag(page, row(third!), row(first!), undefined, async () => {
    await expect(row(first!)).toHaveClass(/bg-accent-soft/)
  })
  await expect(row(`${first}/${third}`)).toBeVisible()
  await expect(row(third!)).toHaveCount(0)

  await drag(page, row(`${first}/${third}`), note.locator('[data-note-top]'))
  await expect(row(third!)).toBeVisible()
})
