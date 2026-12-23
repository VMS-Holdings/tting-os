// Run 의 결과 카드: 새 결과는 기록 끝에 펼쳐 있고, 다시 시키면 나온 자리에 한 줄로 접힌다 (TNG-5582)
import { expect, type Locator, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const result = (page: Page) => page.getByTestId('run-result')
const past = (page: Page) => page.getByTestId('past-result')
const ask = async (page: Page, text: string) => {
  await page.getByTestId('run-composer').locator('[data-rich-input]').click()
  await page.keyboard.type(text)
  await page.keyboard.press('Enter')
}

test.beforeEach(async ({ page }) => page.setViewportSize({ width: 1440, height: 900 }))

test('a result folds into one line where it came out once the Run works again', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  await expect(result(page)).toContainText('Billing report Slack message')
  await expect(result(page)).toContainText('impressions 1,204,331')
  await expect(result(page)).not.toContainText('still need to confirm')
  await expect(page.getByRole('button', { name: 'Answer' })).toBeVisible()
  await expect(past(page)).toHaveCount(0)

  await ask(page, 'Add the channel name')
  const line = past(page).getByRole('button')
  await expect(line).toHaveText(/^Earlier result.*Billing report Slack message.*\d\d:\d\d$/)
  await expect(result(page)).toHaveCount(0)
  const said = page.getByText('Add the channel name', { exact: true })
  await expect(said).toBeVisible()
  expect((await past(page).boundingBox())!.y).toBeLessThan((await said.boundingBox())!.y)

  await line.click()
  await expect(result(page)).toContainText('impressions 1,204,331')
  await expect(past(page)).toContainText('Should the report list only the top 5 advertisers')
  await expect(page.getByRole('button', { name: 'Answer' })).toHaveCount(0)
})

test('a summary is drawn as Markdown and its first line names the folded result', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await page.getByText('Transcript', { exact: true }).click()
  await expect(result(page).locator('strong')).toHaveText('two versions')
  await ask(page, 'Use the second one')
  await expect(past(page).getByRole('button')).toContainText('Made two versions of the conversion rate card.')
})

const ASKS = `${APP}/?seed=asks`
const answers = (page: Page) => page.getByPlaceholder('Type your answer')
const sendAnswers = (page: Page) => page.getByRole('button', { name: /^Send answers/ })
/** 내가 보낸 답 말풍선 */
const sent = (page: Page) => page.locator('[data-pane^="run:"] p').filter({ hasText: /Q1: / })
const top = async (l: Locator) => (await l.boundingBox())!.y

test('several questions are answered together in one message', async ({ page }) => {
  await page.goto(`${ASKS}#/rooms?task=%23T1001&run=R4002`)
  await expect(answers(page)).toHaveCount(3)
  await expect(sendAnswers(page)).toHaveCount(1)
  await expect(sendAnswers(page)).toBeDisabled()

  // Enter 는 다음 빈칸으로 갈 뿐 일부만 보내지 않는다
  await answers(page).nth(0).fill('All of them')
  await page.keyboard.press('Enter')
  await expect(answers(page).nth(1)).toBeFocused()
  await page.keyboard.type('#growth')
  await page.keyboard.press('Enter')
  await expect(answers(page).nth(2)).toBeFocused()
  await expect(sent(page)).toHaveCount(0)
  await expect(answers(page).nth(0)).toHaveValue('All of them')

  await page.keyboard.type('Weekdays only')
  await page.keyboard.press('Enter')
  await expect(sent(page)).toHaveCount(1)
  await expect(sent(page)).toHaveText('Q1: All of them\nQ2: #growth\nQ3: Weekdays only')
  await expect(answers(page)).toHaveCount(0)
  await expect(past(page)).toBeVisible()
})

test('answering only some questions tells the Run which ones were left', async ({ page }) => {
  await page.goto(`${ASKS}#/rooms?task=%23T1001&run=R4002`)
  await answers(page).nth(1).fill('#growth')
  await expect(page.getByText('Questions left blank are sent as not answered.')).toBeVisible()
  await sendAnswers(page).click()
  await expect(sent(page)).toHaveCount(1)
  await expect(sent(page)).toHaveText('Q1: (not answered)\nQ2: #growth\nQ3: (not answered)')
})

for (const [what, url] of [
  ['a result', `${APP}/#/rooms?task=%23T1001&run=R4002`],
  ['a Run that only asked', `${ASKS}#/rooms?task=%23T1002&run=R4003`],
] as const)
  test(`${what} stays above everything said after it and scrolls with it`, async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 700 })
    await page.goto(url)
    await expect(page.getByTestId('run-composer')).toBeVisible()
    const words = ['First follow-up', 'Second follow-up', 'Third follow-up']
    for (const [i, w] of words.entries()) {
      await ask(page, w)
      await expect(page.getByText(w, { exact: true })).toBeVisible()
      await expect(page.getByText('On it. I\'ll post the result again once the changes are done.')).toHaveCount(i + 1)
    }
    await expect(past(page)).toHaveCount(1)
    let above = await top(past(page))
    for (const w of words) {
      const y = await top(page.getByText(w, { exact: true }))
      expect(y).toBeGreaterThan(above)
      above = y
    }
    // 기록을 굴리면 말과 함께 움직인다
    const said = page.getByText(words[2]!, { exact: true })
    const gap = (await top(said)) - (await top(past(page)))
    const was = await top(past(page))
    const moved = await past(page).evaluate((el) => {
      const vp = el.closest<HTMLElement>('[data-radix-scroll-area-viewport]')!
      const from = vp.scrollTop
      vp.scrollTop = 0
      return from - vp.scrollTop
    })
    expect(moved).toBeGreaterThan(40)
    await expect.poll(async () => Math.round((await top(past(page))) - was)).toBe(Math.round(moved))
    expect(Math.abs((await top(said)) - (await top(past(page))) - gap)).toBeLessThan(2)
  })

test('an answer that ends stays on screen until its record is read, so the chat does not jump', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  await ask(page, 'One follow-up')
  // 흘러나온 글이 다 온 때부터 기록의 글로 바뀔 때까지 프레임마다 본다
  const seen = await page.evaluate(async (text) => {
    const lines = () => [...document.querySelectorAll('p')].filter((p) => p.textContent === text)
    const frame = () => new Promise((r) => requestAnimationFrame(r))
    const until = performance.now() + 20_000
    while (!lines().length && performance.now() < until) await frame()
    const flowed = lines()[0]
    const vp = flowed?.closest<HTMLElement>('[data-radix-scroll-area-viewport]')
    const heights = new Set<number>()
    let fewest = lines().length
    while (lines()[0] === flowed && vp && performance.now() < until) {
      await frame()
      fewest = Math.min(fewest, lines().length)
      heights.add(vp.scrollHeight)
    }
    return { fewest, recorded: lines().length === 1 && lines()[0] !== flowed, heights: [...heights] }
  }, 'On it. I\'ll post the result again once the changes are done.')
  expect(seen.fewest).toBe(1)
  expect(seen.recorded).toBe(true)
  expect(seen.heights).toHaveLength(1)
})

test('files a Run made stay where they were made once it works again', async ({ page }) => {
  await page.goto(`${ASKS}#/rooms?task=%23T1002&run=R4003`)
  await ask(page, 'One more thing')
  const said = page.getByText('One more thing', { exact: true })
  await expect(page.getByText('On it. I\'ll post the result again once the changes are done.')).toBeVisible()
  for (const name of ['cvr-card-spec.pdf', 'daily-conversions.svg'])
    expect(await top(page.locator('[data-pane^="run:"]').getByText(name))).toBeLessThan(await top(said))
})

test('a result older than the loaded transcript sits at its start, not at the bottom', async ({ page }) => {
  await page.goto(`${ASKS}#/rooms?task=%23T1001&run=R4001`)
  await expect(page.getByText('Backfilled day 120.')).toBeVisible()
  await expect(past(page)).toContainText('Merged the daily billing query.')
  await expect(past(page)).not.toBeInViewport()
  expect(await top(past(page))).toBeLessThan(await top(page.getByText(/^Backfilled day \d+\.$/).first()))
})
