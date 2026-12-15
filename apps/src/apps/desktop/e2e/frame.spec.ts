// 화면 틀: 제목 줄의 자리와 높이, 공통 단추의 자리, 본문이 시작하는 자리가 모든 화면에서 같다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const FRAMED = new Set(['today', 'note', 'people', 'trigger', 'graph'])
const SCREENS = ['tasks', 'rooms', 'rooms?task=%23T1001', 'chats', 'chats?session=S3003', 'explorer', 'explorer?key=FP-acme-web', 'explorer?tab=archive', 'today', 'note', 'mail', 'people', 'trigger', 'trigger?tab=scheduler', 'graph', 'plugins', 'market', 'plugin?key=hello', 'help', 'help?tab=docs', 'settings', 'settings?tab=models']

async function measure(page: Page, hash: string) {
  const name = hash.split('?')[0]!
  const scope = FRAMED.has(name) ? page.frameLocator(`[data-screen="${name}"] iframe`) : page.locator(`[data-screen="${name}"]`)
  const head = scope.locator('[data-screen-head]').first()
  await expect(head, hash).toBeVisible()
  await expect(scope.locator('[data-shell-actions]').first().getByRole('button').first(), hash).toBeVisible()
  const h = (await head.boundingBox())!
  const a = (await scope.locator('[data-shell-actions]').first().boundingBox())!
  const search = (await scope.locator('[data-shell-actions] [data-tour="search"]').first().boundingBox())!
  const merge = (await scope.locator('[data-shell-actions] [data-testid="merge-tasks"]').first().boundingBox())!
  const body = (await scope.locator('[data-screen-body]').first().boundingBox())!
  // 줄 밖으로 넘치는 것도, 탭 · 거르기 자리 안에서 잘려 안 보이는 것도 없다
  const fits = await head.evaluate((el) => el.scrollHeight <= el.clientHeight + 1 && [el, ...el.querySelectorAll('[data-screen-lead]')].every((x) => x.scrollWidth <= x.clientWidth + 1))
  return { head: [h.x, h.y, h.width, h.height], actions: [a.x + a.width, a.y, a.height], search: [search.x, search.y, search.width], merge: [merge.x, merge.y, merge.width], body: body.y, fits }
}

for (const theme of ['light', 'dark'])
  for (const width of [1024, 1280, 1440])
    test(`the title row sits at the same place with the same height on every screen (${theme}, ${width})`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 })
      let first: Awaited<ReturnType<typeof measure>> | null = null
      for (const hash of SCREENS) {
        await page.goto(`${APP}/?theme=${theme}#/${hash}`)
        const m = await measure(page, hash)
        expect(m.fits, `${hash} overflows its title row`).toBe(true)
        expect(m.head[3], hash).toBe(56)
        if (!first) first = m
        else expect({ ...m, fits: true }, hash).toEqual({ ...first, fits: true })
      }
    })

test('going between Task, Chatting and Explorer does not move the title row or its buttons', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  const tab = (name: string) => page.getByRole('radiogroup', { name: 'Views' }).getByRole('radio', { name, exact: true })
  const seen = []
  for (const [name, hash] of [['Task', 'tasks'], ['Chatting', 'rooms'], ['Explorer', 'explorer'], ['Task', 'tasks']] as const) {
    await tab(name).click()
    await expect(page).toHaveURL(new RegExp(`#/${hash}$`))
    seen.push(await measure(page, hash))
  }
  for (const m of seen) expect(m).toEqual(seen[0])
})

test('a long description or many filters are cut short, the row does not grow', async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 800 })
  for (const hash of ['plugins', 'market', 'trigger', 'tasks']) {
    await page.goto(`${APP}/?lang=fr#/${hash}`)
    await expect.poll(async () => (await measure(page, hash)).fits, hash).toBe(true)
    expect((await measure(page, hash)).head[3], hash).toBe(56)
  }
})
