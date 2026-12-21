// 대화 칸의 스크롤: 맨 아래를 보면 따라가고, 위로 올려 읽으면 새 줄이 와도 그 자리를 지킨다. WebKit 은 스크롤 앵커를 하지 않는다
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
/** 서버는 최근 200줄만 준다: 그보다 길면 새 줄이 올 때마다 맨 앞줄이 빠진다 */
const LONG = { steps: 208, answers: 26 }
const SHORT = { steps: 72, answers: 9 }
const PANES = [
  { name: 'Run', url: '#/rooms?task=%23T1001&run=R4001', session: 'S3101' },
  { name: 'task chat', url: '#/rooms?task=%23T1001', session: 'S3001' },
  { name: 'general chat', url: '#/chats?session=S3003', session: 'S3003' },
]

const work = (page: Page, detail: { session: string; steps?: number; answers?: number; text?: string }) =>
  page.evaluate((d) => void window.dispatchEvent(new CustomEvent('tting-task-manager-fixture:work', { detail: d })), detail)
const viewport = (page: Page) => page.locator('[data-radix-scroll-area-viewport]').filter({ has: page.getByRole('button', { name: /step \d+/ }) }).last()
const gap = (page: Page) => viewport(page).evaluate((v) => Math.round(v.scrollHeight - v.scrollTop - v.clientHeight))
const lastStep = (page: Page) => viewport(page).getByRole('button', { name: /step \d+/ }).last().innerText()

async function open(page: Page, pane: (typeof PANES)[number], lines: { steps: number; answers: number }) {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto(`${APP}/${pane.url}`)
  await expect(page.locator('[data-radix-scroll-area-viewport]').first()).toBeVisible()
  await work(page, { session: pane.session, ...lines })
  await expect(viewport(page)).toBeVisible()
  await expect.poll(() => gap(page)).toBeLessThanOrEqual(1)
}

/** 새 줄이 화면에 그려질 때까지 기다린 뒤 두 프레임을 더 준다 (늦게 오는 scroll 이벤트까지) */
async function one(page: Page, session: string, more: { steps?: number; answers?: number }) {
  const before = await viewport(page).evaluate((v) => v.textContent)
  await work(page, { session, ...more })
  await expect.poll(() => viewport(page).evaluate((v) => v.textContent)).not.toBe(before)
  await page.waitForTimeout(150)
}

/** 휠로 위로 올리고, 지금 보이는 단계 하나를 고른다 */
async function readUp(page: Page) {
  const box = (await viewport(page).boundingBox())!
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  for (let i = 0; i < 4; i++) await page.mouse.wheel(0, -250)
  await expect.poll(() => gap(page)).toBeGreaterThan(600)
  await page.waitForTimeout(200)
  const label = await viewport(page).evaluate((v) => {
    const top = v.getBoundingClientRect().top
    return [...v.querySelectorAll('button')].find((b) => /step \d+/.test(b.textContent!) && b.getBoundingClientRect().top > top + 80)!.textContent!.match(/step \d+/)![0]
  })
  const row = viewport(page).getByRole('button', { name: new RegExp(`${label}$`) })
  return async () => (await row.boundingBox())!.y
}

for (const pane of PANES) {
  test(`${pane.name}: the bottom stays in view while a long chat keeps working`, async ({ page }) => {
    await open(page, pane, LONG)
    for (let i = 0; i < 10; i++) {
      await one(page, pane.session, i % 4 === 3 ? { answers: 1 } : { steps: 1 })
      expect(await gap(page), `after line ${i + 1}`).toBeLessThanOrEqual(1)
    }
  })

  for (const [size, lines] of [['long', LONG], ['short', SHORT]] as const)
    test(`${pane.name}: the line being read stays put while a ${size} chat keeps working`, async ({ page }) => {
      await open(page, pane, lines)
      const y = await readUp(page)
      const at = await y()
      for (let i = 0; i < 10; i++) {
        await one(page, pane.session, i % 4 === 3 ? { answers: 1 } : { steps: 1 })
        expect(Math.abs((await y()) - at), `after line ${i + 1}`).toBeLessThanOrEqual(1)
      }
      await work(page, { session: pane.session, text: 'Writing the answer now' })
      await expect(viewport(page)).toContainText('Writing the answer now')
      expect(Math.abs((await y()) - at), 'while an answer is written').toBeLessThanOrEqual(1)
    })
}

test('content above that folds or grows does not move the line being read', async ({ page }) => {
  await open(page, PANES[0]!, LONG)
  const y = await readUp(page)
  const at = await y()
  const above = (h: string) => viewport(page).evaluate((v, height) => void ((v.querySelector('button')!.parentElement as HTMLElement).style.height = height), h)
  // scrollTop 은 정수라 1px 까지는 못 맞춘다. 소수로 여러 번 바뀌어도 그 오차가 쌓이지 않아야 한다
  for (let i = 1; i <= 20; i++) {
    await above(`${24 + i * 7.3}px`)
    await page.waitForTimeout(40)
  }
  expect(Math.abs((await y()) - at)).toBeLessThanOrEqual(1)
  await above('')
  await page.waitForTimeout(100)
  expect(Math.abs((await y()) - at)).toBeLessThanOrEqual(1)
})

test('sending a message goes back to the bottom, and scrolling down follows again', async ({ page }) => {
  await open(page, PANES[0]!, LONG)
  await readUp(page)
  await page.getByTestId('run-composer').locator('[data-rich-input]').click()
  await page.keyboard.type('Check the weekly totals too')
  await page.keyboard.press('Enter')
  await expect(page.getByText('Check the weekly totals too', { exact: true })).toBeInViewport()
  await expect.poll(() => gap(page)).toBeLessThanOrEqual(1)

  await readUp(page)
  await page.mouse.wheel(0, 9000)
  await expect.poll(() => gap(page)).toBeLessThanOrEqual(1)
  const last = await lastStep(page)
  await one(page, 'S3101', { steps: 1 })
  expect(await lastStep(page)).not.toBe(last)
  expect(await gap(page)).toBeLessThanOrEqual(1)
})
