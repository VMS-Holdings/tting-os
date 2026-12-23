import { expect, type Page, test } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'

const tasks = (page: Page) => page.getByTestId('nav-tasks')
const chats = (page: Page) => page.getByTestId('nav-chats')
const count = (page: Page, id: 'nav-tasks' | 'nav-chats' | 'nav-note' | 'nav-mail') => page.getByTestId(id).locator('[data-count]')

// seed=side: 할 일은 승인 대기 · 질문 대기 · 답 옴 · 작업 중 하나씩, 일반 대화는 작업 중 하나 · 답 옴 하나
test('the side navigation counts unfinished tasks and free chats like the lists do, and spins while one is working', async ({ page }) => {
  await page.goto(`${APP}/?seed=side#/note`)
  await expect(count(page, 'nav-tasks')).toHaveText('4')
  await expect(count(page, 'nav-tasks')).toHaveAttribute('data-count', 'mine')
  await expect(tasks(page).getByRole('status')).toHaveAccessibleName('Working')
  await expect(tasks(page)).toHaveAccessibleName('Task, 4 unfinished, working')
  await expect(count(page, 'nav-chats')).toHaveText('2')
  await expect(count(page, 'nav-chats')).toHaveAttribute('data-count', 'mine')
  await expect(chats(page).getByRole('status')).toHaveAccessibleName('Working')
  await expect(chats(page)).toHaveAccessibleName('Free chats, 2 unfinished, working')
  // 노트 · 메일의 수와 같은 자리 · 크기다
  const [mine, note] = await Promise.all([count(page, 'nav-tasks').boundingBox(), count(page, 'nav-note').boundingBox()])
  expect(mine!.height).toBe(note!.height)
  expect(Math.round(mine!.x + mine!.width)).toBe(Math.round(note!.x + note!.width))

  // 목록에서 표시가 붙은 줄 수와 같다
  await page.goto(`${APP}/?seed=side#/rooms`)
  await expect(page.locator('[data-screen="rooms"] [data-live]:visible')).toHaveCount(4)
})

test('opening the room of an unread answer takes it off the count, and a row with only working items is quiet', async ({ page }) => {
  await page.goto(`${APP}/?seed=side#/note`)
  await expect(count(page, 'nav-chats')).toHaveText('2')
  // 답이 와 있는 일반 대화를 연다: 「답 옴」이 사라지고 답하는 대화 하나가 남는다
  await page.goto(`${APP}/?seed=side#/chats?session=S3006`)
  await expect(count(page, 'nav-chats')).toHaveText('1')
  await expect(count(page, 'nav-chats')).toHaveAttribute('data-count', 'quiet')
  await expect(chats(page)).toHaveAccessibleName('Free chats, 1 unfinished, working')
  // 답이 와 있는 할 일 방을 연다
  await expect(count(page, 'nav-tasks')).toHaveText('4')
  await page.goto(`${APP}/?seed=side#/rooms?task=%23T1004`)
  await expect(count(page, 'nav-tasks')).toHaveText('3')
  await expect(count(page, 'nav-tasks')).toHaveAttribute('data-count', 'mine')
})

test('a folded side navigation keeps a dot: accent for my turn, faint and pulsing when things only work', async ({ page }) => {
  await page.goto(`${APP}/?seed=side#/chats?session=S3006`)
  await expect(count(page, 'nav-chats')).toHaveText('1')
  await page.getByTestId('nav-rail').click()
  await expect(page.locator('[data-count]')).toHaveCount(0)
  await expect(tasks(page).locator('span.bg-accent')).toHaveCount(2)
  await expect(tasks(page).locator('span.animate-ping')).toHaveCount(1)
  await expect(chats(page).locator('span.bg-ink3')).toHaveCount(2)
  await expect(chats(page).locator('span.animate-ping')).toHaveCount(1)
  await expect(tasks(page)).toHaveAccessibleName('Task, 4 unfinished, working')
  // 아무것도 없는 줄에는 점이 없다
  await expect(page.getByTestId('nav-people').locator('span.rounded-full')).toHaveCount(0)
  await page.getByTestId('nav-rail').click()
  await expect(count(page, 'nav-tasks')).toHaveText('4')
})

test('a Run that works under a more urgent mark still spins, and with nothing unfinished there is no mark at all', async ({ page }) => {
  // 기본 자료: 할 일 셋이 승인 · 질문 · 답 옴을 기다린다. 승인을 기다리는 할 일의 다른 Run 이 돌고 있다. 일반 대화에는 아무것도 없다
  await page.goto(`${APP}/#/note`)
  await expect(count(page, 'nav-tasks')).toHaveText('3')
  await expect(tasks(page).getByRole('status')).toHaveAccessibleName('Working')
  await expect(tasks(page)).toHaveAccessibleName('Task, 3 unfinished, working')
  await expect(count(page, 'nav-chats')).toHaveCount(0)
  await expect(chats(page).getByRole('status')).toHaveCount(0)
  await expect(chats(page)).toHaveAccessibleName('Free chats')

  await page.goto(`${APP}/?seed=empty#/note`)
  await expect(page.getByTestId('nav-tasks')).toBeVisible()
  await expect(count(page, 'nav-tasks')).toHaveCount(0)
  await expect(count(page, 'nav-chats')).toHaveCount(0)
  await expect(page.locator('[data-tour="side-nav"]').getByRole('status')).toHaveCount(0)
})

test('a free chat that is answering shows a quiet count and a spinner, and both go when the answer ends in the open room', async ({ page }) => {
  await page.goto(`${APP}/#/chats?session=S3003`)
  await expect(count(page, 'nav-chats')).toHaveCount(0)
  const seen: string[] = []
  await page.exposeFunction('sawCount', (v: string) => void seen.push(v))
  await page.evaluate(() => {
    const row = document.querySelector('[data-testid="nav-chats"]')!
    new MutationObserver(() => (window as unknown as { sawCount: (v: string) => void }).sawCount(row.querySelector('[data-count]')?.getAttribute('data-count') ?? 'none')).observe(row, { childList: true, subtree: true, attributes: true })
  })
  const input = page.locator('[data-float] [data-float-composer] [data-rich-input]')
  await input.fill('How do I dedupe impressions?')
  await input.press('Enter')
  // 답하는 동안은 도는 표시와 옅은 수, 끝나면 보고 있는 방이라 바로 사라진다
  await expect(count(page, 'nav-chats')).toHaveAttribute('data-count', 'quiet')
  await expect(chats(page).getByRole('status')).toHaveCount(1)
  await expect(count(page, 'nav-chats')).toHaveCount(0, { timeout: 15_000 })
  await expect(chats(page).getByRole('status')).toHaveCount(0)
  expect(seen).not.toContain('mine')
})
