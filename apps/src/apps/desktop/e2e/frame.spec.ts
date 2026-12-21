// 화면 틀: 제목 줄의 자리와 높이, 본문이 시작하는 자리가 모든 화면에서 같고, 공통 단추는 할 일을 보는 화면에만 같은 자리에 있다.
import { expect, test, type Locator, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const FRAMED = new Set(['today', 'note', 'people', 'trigger', 'graph'])
const GROUPS = {
  // 할 일을 보는 화면. 공통 단추(검색 · 할 일 합치기)가 있고 입력이 늘 떠 있다
  task: ['tasks', 'rooms', 'rooms?task=%23T1001', 'explorer', 'explorer?key=FP-acme-web', 'explorer?tab=archive', 'today'],
  // 그 화면의 단추만 있다
  other: [
    'note', 'mail', 'people', 'trigger', 'trigger?tab=scheduler', 'graph', 'work', 'chats', 'chats?session=S3003',
    'plugins', 'market', 'plugin?key=hello', 'help', 'help?tab=docs', 'settings', 'settings?tab=models', 'settings?tab=skills', 'settings?tab=skills&doc=usage',
  ],
}
const COMMON = ['Search', 'Combine tasks']

/** 칸(iframe) 화면은 그리는 사이 잠깐 상자가 없을 수 있다. 상자가 잡힐 때까지 다시 잰다 */
async function boxOf(l: Locator) {
  let b: Awaited<ReturnType<Locator['boundingBox']>> = null
  await expect.poll(async () => (b = await l.boundingBox()) !== null).toBe(true)
  return b!
}

async function measure(page: Page, hash: string) {
  const name = hash.split('?')[0]!
  const scope = FRAMED.has(name) ? page.frameLocator(`[data-screen="${name}"] iframe`) : page.locator(`[data-screen="${name}"]`)
  const head = scope.locator('[data-screen-head]').first()
  await expect(head, hash).toBeVisible()
  const h = await boxOf(head)
  const common = []
  if (GROUPS.task.includes(hash))
    for (const at of ['[data-tour="search"]', '[data-testid="merge-tasks"]']) {
      const b = await boxOf(scope.locator(`[data-shell-actions] ${at}`).first())
      common.push([b.x, b.y, b.width, b.height])
    }
  const body = await boxOf(scope.locator('[data-screen-body]').first())
  // 줄 밖으로 넘치는 것도, 탭 · 거르기 자리 안에서 잘려 안 보이는 것도 없다
  const fits = await head.evaluate((el) => el.scrollHeight <= el.clientHeight + 1 && [el, ...el.querySelectorAll('[data-screen-lead]')].every((x) => x.scrollWidth <= x.clientWidth + 1))
  return { head: [h.x, h.y, h.width, h.height], common, body: body.y, fits }
}

for (const theme of ['light', 'dark'])
  for (const width of [1024, 1280, 1440])
    test(`the title row sits at the same place with the same height on every screen (${theme}, ${width})`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 })
      let frame: unknown = null
      for (const screens of Object.values(GROUPS)) {
        let first: Awaited<ReturnType<typeof measure>> | null = null
        for (const hash of screens) {
          await page.goto(`${APP}/?theme=${theme}#/${hash}`)
          const m = await measure(page, hash)
          expect(m.fits, `${hash} overflows its title row`).toBe(true)
          expect(m.head[3], hash).toBe(56)
          if (!first) first = m
          else expect(m, hash).toEqual(first)
          frame ??= [m.head, m.body]
          expect([m.head, m.body], hash).toEqual(frame)
        }
      }
    })

test('the common buttons are only on the screens that show tasks, and N works on all of them', async ({ page }) => {
  for (const [group, screens] of Object.entries(GROUPS))
    for (const hash of screens) {
      await page.goto(`${APP}/#/${hash}`)
      const name = hash.split('?')[0]!
      const scope = FRAMED.has(name) ? page.frameLocator(`[data-screen="${name}"] iframe`) : page.locator(`[data-screen="${name}"]`)
      const buttons = scope.locator('[data-shell-actions]').getByRole('button')
      await expect(scope.locator('[data-screen-head]').first(), hash).toBeVisible()
      await expect(buttons, hash).toHaveCount(group === 'task' ? COMMON.length : 0)
      expect(await buttons.evaluateAll((els) => els.map((e) => e.getAttribute('aria-label'))), hash).toEqual(group === 'task' ? COMMON : [])
      await page.keyboard.press('n')
      await expect(page.locator('[data-float] [data-float-composer] [data-rich-input]'), hash).toBeFocused()
    }
})

test('views a plugin adds to a screen are switched inside its title row, at the same place as Board and List on Task', async ({ page }) => {
  const right = async (hash: string) => {
    const name = hash.split('?')[0]!
    const scope = page.frameLocator(`[data-screen="${name}"] iframe`)
    const b = (await scope.locator('[data-screen-head] [data-slot-views]').boundingBox())!
    return b
  }
  const plain = async (hash: string) => (await page.goto(`${APP}/#/${hash}`), measure(page, hash))
  for (const hash of ['today', 'note', 'people', 'graph', 'trigger']) {
    const before = await plain(hash)
    await page.goto(`${APP}/?seed=views#/${hash}`)
    const scope = page.frameLocator(`[data-screen="${hash}"] iframe`)
    const views = scope.locator('[data-screen-head] [data-slot-views]')
    await expect(views.getByRole('radio'), hash).toHaveCount(2)
    const { fits, ...m } = await measure(page, hash)
    expect(fits, hash).toBe(true)
    const { fits: _, ...same } = before
    expect(m, `${hash}: the switch moves nothing`).toEqual(same)
    const b = await right(hash)
    expect(b.y).toBeGreaterThan(m.head[1]!)
    expect(b.y + b.height).toBeLessThan(m.head[1]! + m.head[3]!)
    // 본문 아래에 따로 줄을 두지 않는다
    expect(await page.locator(`[data-screen="${hash}"]`).locator('[data-slot-views]').count()).toBe(0)

    // 플러그인 보기를 고르면 셸이 같은 자리에 제목 줄을 그린다
    await views.getByRole('radio', { name: 'Hello view' }).click()
    const shell = page.locator(`[data-screen="${hash}"]`)
    await expect(shell.locator('[data-screen-head] [data-slot-views]').getByRole('radio', { name: 'Hello view' })).toBeChecked()
    const head = (await shell.locator('[data-screen-head]').boundingBox())!
    expect([head.x, head.y, head.width, head.height], hash).toEqual(m.head)
    await shell.locator('[data-slot-views]').getByRole('radio').first().click()
    await expect(scope.locator('[data-screen-head]')).toBeVisible()
  }
  // 원래 보기를 바꾸려는 플러그인은 전환 옆 메뉴에서 고른다
  await page.goto(`${APP}/?seed=views#/people`)
  const people = page.frameLocator('[data-screen="people"] iframe')
  await people.getByTestId('view-chooser').click()
  await people.getByRole('menuitemradio', { name: /Hello people/ }).click()
  await expect(page.locator('[data-screen="people"] [data-slot-views]').getByRole('radio', { name: 'Hello people' })).toBeVisible()
})

test('Explorer keeps its name in the title and the place in small letters beside it; a long path folds in the middle', async ({ page }) => {
  await page.goto(`${APP}/#/explorer?key=F-launch`)
  const head = page.locator('[data-screen="explorer"] [data-screen-head]')
  await expect(head.locator('h1')).toHaveText('Explorer')
  const path = head.getByRole('navigation', { name: 'Path' })
  await expect(path.getByRole('button')).toHaveText(['acme', 'web', 'Q1 launch'])
  const size = (l: ReturnType<Page['locator']>) => l.evaluate((el) => parseFloat(getComputedStyle(el).fontSize))
  await page.goto(`${APP}/#/mail`)
  const other = await size(page.locator('[data-screen="mail"] h1'))
  await page.goto(`${APP}/#/explorer?key=F-launch`)
  expect(await size(head.locator('h1'))).toBe(other)
  expect(await size(path.getByRole('button').first())).toBeLessThan(other - 4)
  await page.setViewportSize({ width: 700, height: 620 })
  await expect(path.getByRole('button')).toHaveText(['acme', '…', 'Q1 launch'])
  await expect(head.locator('h1')).toHaveText('Explorer')
  await path.getByRole('button', { name: 'Folders in between' }).click()
  await page.getByRole('menuitem', { name: 'web' }).click()
  await expect(page).toHaveURL(/#\/explorer\?key=FP-acme-web$/)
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

// 제목은 어느 화면 · 언어 · 폭에서도 잘리지 않는다: 설명과 단추의 글자를 먼저 줄인다. `views` 는 플러그인 보기 전환까지 있는 줄
test.describe('titles in every language', () => {
  test.describe.configure({ mode: 'parallel' })
  for (const lang of ['en', 'ja', 'zh-Hans', 'ko', 'es', 'fr', 'pt-BR'])
    test(`no screen title is cut at 960 and 1280 wide (${lang})`, async ({ page }) => {
      test.slow()
      for (const seed of ['', '&seed=views']) {
        await page.goto(`${APP}/?lang=${lang}${seed}#/today`)
        for (const hash of [...Object.values(GROUPS).flat(), 'trigger?tab=loops', 'mail?tab=received', 'plugins?key=hello']) {
          const name = hash.split('?')[0]!
          if (seed && !FRAMED.has(name)) continue
          await page.evaluate((h) => void (location.hash = `#/${h}`), hash)
          const scope = FRAMED.has(name) ? page.frameLocator(`[data-screen="${name}"] iframe`) : page.locator(`[data-screen="${name}"]`)
          const head = scope.locator('[data-screen-head]')
          await expect(head, hash).toBeVisible()
          for (const width of [960, 1280]) {
            await page.setViewportSize({ width, height: 620 })
            const cut = () => head.evaluate((el) => {
              const h = el.querySelector('h1')!
              return h.scrollWidth > h.clientWidth || el.scrollWidth > el.clientWidth ? `${h.textContent}: ${h.scrollWidth} > ${h.clientWidth}, row ${el.scrollWidth} / ${el.clientWidth}` : ''
            })
            await expect.poll(cut, `${hash} ${width}${seed}`).toBe('')
          }
        }
      }
    })
})

test('when the tabs do not fit, the labels of the screen’s own buttons go before the tabs do', async ({ page }) => {
  await page.setViewportSize({ width: 1200, height: 800 })
  await page.goto(`${APP}/?lang=fr#/trigger?tab=scheduler`)
  const head = page.frameLocator('[data-screen="trigger"] iframe').locator('[data-screen-head]')
  const add = head.getByTestId('new-schedule')
  await expect(add).toBeVisible()
  await expect(add.locator('span')).toBeHidden()
  await expect.poll(() => head.locator('[data-screen-lead]').evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0)
  // 자리가 넉넉하면 다시 글자가 보인다
  await page.setViewportSize({ width: 1900, height: 800 })
  await expect(add.locator('span')).toBeVisible()
})

test('a screen opened for the first time shows the title row place and a loading placeholder until it is drawn, never an empty screen', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  await expect(page.frameLocator('[data-screen="today"] iframe').locator('[data-screen-head] h1')).not.toHaveClass(/sr-only/)
  for (const name of ['note', 'people', 'trigger', 'graph']) {
    // 프레임마다 화면 자리에 보이는 것을 적는다: 셸이 그린 불러오는 틀 · 칸 위 덮개 · 칸 안 불러오는 틀(loading), 다 그린 화면(screen), 아무것도 없음(empty)
    const seen = await page.evaluate(
      (name) =>
        new Promise<string[]>((resolve) => {
          const seen: string[] = []
          const started = performance.now()
          location.hash = `#/${name}`
          const look = () => {
            const host = document.querySelector(`[data-screen="${name}"]`)
            const inside = host?.querySelector('iframe')?.contentDocument
            const what = !host
              ? 'before'
              : host.querySelector('[data-screen-loading]') || inside?.querySelector('[data-screen-loading]')
                ? 'loading'
                : inside?.querySelector('[data-screen-head]')
                  ? 'screen'
                  : 'empty'
            if (seen.at(-1) !== what) seen.push(what)
            if (what === 'screen' || performance.now() - started > 10_000) resolve(seen)
            else requestAnimationFrame(look)
          }
          look()
        }),
      name,
    )
    expect(seen.filter((s) => s !== 'before'), name).toEqual(['loading', 'screen'])
  }
  // 다 그린 화면에는 불러오는 틀이 남지 않는다
  await expect(page.locator('[data-screen-loading]')).toHaveCount(0)
  await expect(page.frameLocator('[data-screen="graph"] iframe').locator('[data-screen-head] h1')).toHaveText('Graph')
})
