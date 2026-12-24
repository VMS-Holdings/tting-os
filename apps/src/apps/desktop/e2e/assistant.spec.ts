// AI 비서: Ctrl 만 빠르게 두 번 누르면 content 왼쪽 아래에 나와 글로 받는다. 마이크 단추는 보이스 모드다. 나눈 말은 일반 대화에 남는다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const open = (page: Page, hash: string) => page.goto(`${APP}/#/${hash}`)
const twice = async (page: Page) => (await page.keyboard.press('Control'), await page.keyboard.press('Control'))
const assistant = (page: Page) => page.getByTestId('assistant')
/** 러너가 느리면 두 누름 사이가 두 번으로 세는 400ms 를 넘긴다. 나올 때까지 다시 누른다 */
const summon = (page: Page) => expect(async () => (await twice(page), await expect(assistant(page)).toBeVisible({ timeout: 1500 }))).toPass({ timeout: 40_000 })
const row = (page: Page) => page.getByTestId('nav-assistant')
const float = (page: Page) => page.locator('[data-float] [data-float-composer]')
const today = (page: Page) => page.frameLocator('[data-screen="today"] iframe')
const voice = (page: Page) => page.getByTestId('assistant-voice')
/** 브라우저에는 마이크가 없어 들은 것을 넣어 준다 */
const hear = (page: Page, detail: Record<string, unknown>) => page.evaluate((d) => void window.dispatchEvent(new CustomEvent('tting-task-manager-voice', { detail: d })), detail)

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 840 })
})

test('the assistant and my profile are the last two rows of the side navigation', async ({ page }) => {
  await open(page, 'today')
  const rows = page.getByRole('navigation', { name: 'Main navigation' }).getByRole('button')
  await expect(rows.nth(-2)).toHaveAccessibleName('Tting, AI assistant')
  await expect(rows.nth(-1)).toHaveAccessibleName('Open the account of Alex Morgan')
  await rows.nth(-2).click()
  await expect(page).toHaveURL(/#\/settings\?tab=assistant/)
  await expect(page.locator('[data-screen="settings"]').getByRole('heading', { name: 'AI assistant' })).toBeVisible()
})

test('pressing Ctrl twice brings the assistant out ready for writing, and holding it or a shortcut does nothing', async ({ page }) => {
  await open(page, 'today')
  await expect(float(page)).toBeVisible()
  await summon(page)
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  await expect(assistant(page).getByRole('heading', { name: 'How can I help?' })).toBeVisible()
  await expect(assistant(page).locator('[data-rich-input]')).toBeFocused()
  await expect(float(page)).toBeHidden()

  const face = (await assistant(page).locator('svg[data-mood]').boundingBox())!
  const main = (await page.locator('main').boundingBox())!
  expect(face.x - main.x).toBeLessThan(40)
  expect(main.y + main.height - (face.y + face.height)).toBeLessThan(40)

  await page.keyboard.press('Escape')
  await expect(assistant(page)).toHaveCount(0)
  await expect(float(page)).toBeVisible()

  await page.keyboard.down('Control')
  await page.waitForTimeout(3300)
  await page.keyboard.up('Control')
  await expect(assistant(page)).toHaveCount(0)
  // Ctrl 사이에 다른 키가 끼면 세지 않는다
  await page.keyboard.press('Control')
  await page.keyboard.press('Shift')
  await page.keyboard.press('Control')
  // ⌘ 두 번은 Siri 의 것이다
  await page.keyboard.press('Meta')
  await page.keyboard.press('Meta')
  await page.waitForTimeout(300)
  await expect(assistant(page)).toHaveCount(0)
})

test('pressing twice while the app is in front but its window is not focused brings the same assistant out, and presses meant for the widget do not', async ({ page }) => {
  await open(page, 'today')
  await expect(float(page)).toBeVisible()
  /** 브라우저에는 데스크톱이 없어 데스크톱이 보낼 것을 넣어 준다 */
  const tap = (kind: 'hold' | 'app_hold') =>
    page.evaluate((kind) => {
      for (const on of ['down', 'up']) window.dispatchEvent(new CustomEvent('tting-task-manager-desk', { detail: { kind, on, ms: on === 'up' ? 90 : 0 } }))
    }, kind)
  await tap('hold')
  await tap('hold')
  await page.waitForTimeout(500)
  await expect(assistant(page)).toHaveCount(0)
  await tap('app_hold')
  await tap('app_hold')
  await expect(assistant(page)).toHaveCount(1)
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
})

test('the assistant leaves the app when the one on the desktop comes out', async ({ page }) => {
  await open(page, 'today')
  await expect(float(page)).toBeVisible()
  await summon(page)
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  await page.evaluate(() => window.dispatchEvent(new CustomEvent('tting-task-manager-desk', { detail: { kind: 'widget_out' } })))
  await expect(assistant(page)).toHaveCount(0)
  await expect(float(page)).toBeVisible()
  // 다시 부르면 나온다
  await summon(page)
  await expect(assistant(page)).toHaveCount(1)
})

test('pressing twice works while the focus is inside a view', async ({ page }) => {
  await open(page, 'today')
  await today(page).getByRole('heading', { name: 'My turn' }).click()
  await summon(page)
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
})

test('what I tell the assistant is a general chat', async ({ page }) => {
  await open(page, 'settings?tab=assistant')
  await page.getByTestId('assistant-try').click()
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  const input = assistant(page).locator('[data-rich-input]')
  await input.fill('Make a task to draft the weekly report')
  await input.press('Enter')
  await expect(assistant(page).getByText('Make a task to draft the weekly report')).toBeVisible()
  await expect(input).toHaveText('')

  await assistant(page).getByRole('button', { name: 'Open in Free chats' }).click()
  await expect(page).toHaveURL(/#\/chats\?session=S/)
  await expect(assistant(page)).toHaveCount(0)
  await expect(page.locator('[data-screen="chats"]').getByRole('heading', { name: 'Make a task to draft the weekly report' })).toBeVisible()
})

test('a picture pasted into the assistant goes with what I tell it, and can go alone', async ({ page }) => {
  await open(page, 'today')
  await expect(float(page)).toBeVisible()
  await summon(page)
  const input = assistant(page).locator('[data-rich-input]')
  // 보낸 말에 붙은 것은 세지 않는다
  const chips = assistant(page).locator('[data-file-chip]:not([data-testid="assistant-talk"] *)')
  const paste = () =>
    input.evaluate((el) => {
      const d = new DataTransfer()
      d.items.add(new File([new Uint8Array([137, 80, 78, 71])], 'image.png', { type: 'image/png' }))
      const e = new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: d })
      if (!e.clipboardData?.files.length) Object.defineProperty(e, 'clipboardData', { value: d })
      el.dispatchEvent(e)
      return e.defaultPrevented
    })
  expect(await paste()).toBe(true)
  await expect(chips).toHaveCount(1)
  await expect(chips).toContainText('Pasted image.png')
  // 닫았다 불러도 남고, 뺄 수 있다
  await page.keyboard.press('Escape')
  await expect(assistant(page)).toHaveCount(0)
  await summon(page)
  await expect(chips).toHaveCount(1)
  await input.fill('What is wrong in this screen?')
  await input.press('Enter')
  const talk = page.getByTestId('assistant-talk')
  await expect(talk.getByText('What is wrong in this screen?')).toBeVisible()
  await expect(talk.locator('[data-file-chip]')).toHaveCount(1)
  await expect(chips).toHaveCount(0)
  await expect(assistant(page).getByRole('button', { name: 'Stop' })).toHaveCount(0)

  await paste()
  await expect(chips).toHaveCount(1)
  await input.press('Enter')
  await expect(talk.locator('[data-file-chip]')).toHaveCount(2)
  await expect(chips).toHaveCount(0)
})

test('the assistant answers under its own name, and other chats keep the app name', async ({ page }) => {
  const chats = page.locator('[data-screen="chats"]')
  await open(page, 'today')
  await expect(float(page)).toBeVisible()
  await summon(page)
  const input = assistant(page).locator('[data-rich-input]')
  await input.fill('Make a task to draft the weekly report')
  await input.press('Enter')
  await expect(assistant(page).getByText('Tting', { exact: true })).toBeVisible()
  await expect(assistant(page).getByText('tting-task-manager', { exact: true })).toHaveCount(0)

  await assistant(page).getByRole('button', { name: 'Open in Free chats' }).click()
  await expect(chats.getByText('Tting', { exact: true })).toBeVisible()
  await expect(chats.getByText('tting-task-manager', { exact: true })).toHaveCount(0)

  await open(page, 'chats?session=S3003')
  await expect(chats.getByText('tting-task-manager', { exact: true }).first()).toBeVisible()
  await expect(chats.getByText('Tting', { exact: true })).toHaveCount(0)
})

test('reading back a long talk stays where I scrolled, and telling something new shows the end', async ({ page }) => {
  await open(page, 'today')
  await expect(float(page)).toBeVisible()
  await summon(page)
  const talk = page.getByTestId('assistant-talk')
  const fromEnd = () => talk.locator('[data-radix-scroll-area-viewport]').evaluate((el) => Math.round(el.scrollHeight - el.clientHeight - el.scrollTop))
  const answers = talk.getByText('Tting', { exact: true })
  let told = 0
  const say = async (text: string) => {
    await assistant(page).locator('[data-rich-input]').fill(text)
    await page.keyboard.press('Enter')
    await expect(talk.getByText(text)).toBeVisible()
    await expect(answers).toHaveCount(++told)
    await expect(assistant(page).getByRole('button', { name: 'Stop' })).toHaveCount(0)
  }
  for (const n of ['one', 'two', 'three']) await say(`Question ${n}`)
  await expect.poll(fromEnd).toBeLessThanOrEqual(1)

  await talk.hover()
  await page.mouse.wheel(0, -200)
  await expect.poll(fromEnd).toBeGreaterThan(100)
  await expect(talk.getByText('Question one')).toBeAttached()
  await say('Question four')
  await expect.poll(fromEnd).toBeLessThanOrEqual(1)

  // 답이 오는 동안 조금씩 올려 읽어도 그 자리에 있고, 지난 글은 다시 만들어지지 않는다
  const viewport = talk.locator('[data-radix-scroll-area-viewport]')
  await assistant(page).locator('[data-rich-input]').fill('Question five')
  await page.keyboard.press('Enter')
  await expect(talk.getByText('Question five')).toBeVisible()
  await expect.poll(fromEnd).toBeLessThanOrEqual(1)
  await talk.hover()
  for (let i = 0; i < 20; i++) (await page.mouse.wheel(0, -10), await page.waitForTimeout(20))
  await expect.poll(fromEnd).toBeGreaterThan(100)
  const reading = await viewport.evaluate((el) => el.scrollTop)
  const kept = await talk.getByText('Question one').elementHandle()
  await expect(assistant(page).getByRole('button', { name: 'Stop' })).toHaveCount(0)
  await page.waitForTimeout(300)
  expect(await viewport.evaluate((el) => el.scrollTop)).toBe(reading)
  expect(await kept!.evaluate((el) => el.isConnected)).toBe(true)
})

test('the name comes from Settings, and calling by key can be turned off', async ({ page }) => {
  await open(page, 'settings?tab=assistant')
  const settings = page.locator('[data-screen="settings"]')
  const name = settings.getByRole('textbox', { name: 'Name' })
  await expect(name).toBeEnabled()
  await name.fill('Dana')
  await name.blur()
  await expect(name).toBeEnabled()
  await page.getByRole('button', { name: 'Back to app' }).click()
  await expect(row(page)).toHaveAccessibleName('Dana, AI assistant')
  await summon(page)
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  await page.keyboard.press('Escape')

  await row(page).click()
  const call = settings.getByRole('switch', { name: 'Press twice to call' })
  await expect(call).toBeChecked()
  await expect(settings.getByText('Press Ctrl twice quickly on its own', { exact: false })).toBeVisible()
  await call.click()
  await expect(call).not.toBeChecked()
  await page.getByRole('button', { name: 'Back to app' }).click()
  await twice(page)
  await page.waitForTimeout(300)
  await expect(assistant(page)).toHaveCount(0)
})

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64')

test('my own images go into the persona, and the character is made from it', async ({ page }) => {
  await open(page, 'settings?tab=assistant')
  const settings = page.locator('[data-screen="settings"]')
  const persona = settings.locator('section', { has: page.getByRole('heading', { name: 'persona', exact: true }) })
  const character = settings.locator('section', { has: page.getByRole('heading', { name: 'Character', exact: true }) })
  const tiles = character.locator('[data-mood-tile]')

  await expect(persona.getByTestId('assistant-drop')).toBeVisible()
  await expect(character.locator('input')).toHaveCount(0)
  await expect(tiles).toHaveText([/At rest\s*Default$/, /Called\s*Default$/, /Listening\s*Default$/, /Thinking\s*Default$/, /Speaking\s*Default$/])

  await persona.getByLabel('Images · videos').setInputFiles({ name: 'me.png', mimeType: 'image/png', buffer: PNG })
  await expect(persona.getByTestId('assistant-source')).toContainText('me.png')
  await persona.getByRole('textbox', { name: 'Look' }).fill('A small blue dog with a red collar')
  await persona.getByRole('button', { name: 'Make the character' }).click()
  await expect(persona.getByRole('button', { name: 'Make again' })).toBeVisible()
  await expect(tiles.locator('[data-made]')).toHaveCount(5)
  await expect(tiles.first()).toContainText('Made from the persona')
  await tiles.nth(4).click()
  await expect(tiles.nth(4)).toHaveAttribute('aria-pressed', 'true')

  await settings.getByTestId('assistant-try').click()
  await expect(assistant(page).getByTestId('assistant-look').locator('[data-made]')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(assistant(page)).toHaveCount(0)
  await expect(settings).toBeVisible()
  await page.getByRole('button', { name: 'Back to app' }).click()
  await expect(row(page).locator('[data-made]')).toBeVisible()

  await open(page, 'settings?tab=assistant')
  await persona.getByRole('button', { name: 'Remove me.png' }).click()
  await expect(persona.getByTestId('assistant-source')).toHaveCount(0)
})

test('the microphone button turns voice mode on, and the bars move only with my voice', async ({ page }) => {
  await open(page, 'today')
  await expect(float(page)).toBeVisible()
  await summon(page)
  await assistant(page).getByRole('button', { name: 'Voice mode' }).click()
  await expect(voice(page)).toHaveAttribute('data-phase', 'listening')
  await expect(voice(page).getByRole('heading', { name: 'Listening' })).toBeVisible()
  await expect(float(page)).toBeHidden()

  await today(page).getByRole('heading', { name: 'My turn' }).click()
  await expect(voice(page)).toHaveAttribute('data-phase', 'listening')

  const bars = page.getByTestId('assistant-voice-bars')
  const heights = () => bars.locator('rect').evaluateAll((all) => all.map((r) => r.getAttribute('height')))
  const still = await heights()
  expect(still).toHaveLength(16)
  await page.waitForTimeout(700)
  expect(await heights()).toEqual(still)

  await hear(page, { kind: 'speech', on: true })
  await hear(page, { kind: 'level', value: 0.8 })
  await expect(bars).toHaveAttribute('data-level', '0.80')
  expect(await heights()).not.toEqual(still)
  for (let i = 0; i < 16; i++) await hear(page, { kind: 'level', value: 0 })
  await expect(bars).toHaveAttribute('data-level', '0.00')
  expect(await heights()).toEqual(still)

  await hear(page, { kind: 'speech', on: false })
  await expect(voice(page).getByRole('heading', { name: 'Writing it down' })).toBeVisible()
  await hear(page, { kind: 'final', text: '' })
  await expect(voice(page).getByRole('heading', { name: 'Listening' })).toBeVisible()
  await expect(assistant(page).getByRole('button', { name: 'Stop' })).toHaveCount(0)
  await hear(page, { kind: 'final', text: 'Open the settings' })
  await expect(voice(page).getByText('Open the settings')).toHaveCount(1)
  await expect(page.getByTestId('assistant-voice-said')).toHaveText('What you say shows up here as text')

  await voice(page).getByRole('button', { name: 'Type instead' }).click()
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  await expect(assistant(page).getByText('Open the settings')).toBeVisible()
  await assistant(page).getByRole('button', { name: 'Voice mode' }).click()
  await expect(voice(page)).toHaveAttribute('data-phase', 'listening')
  await voice(page).getByRole('button', { name: 'End' }).click()
  await expect(assistant(page)).toHaveCount(0)
  await expect(float(page)).toBeVisible()

  await page.getByTestId('nav-assistant').click()
  await page.getByTestId('assistant-try').click()
  await assistant(page).getByRole('button', { name: 'Voice mode' }).click()
  await expect(voice(page)).toHaveAttribute('data-phase', 'listening')
  await hear(page, { kind: 'state', listening: false })
  await expect(assistant(page)).toHaveCount(0)
})

test('voice mode asks for the speech model once, and a broken microphone falls back to typing', async ({ page }) => {
  await page.goto(`${APP}/?voice=missing#/settings?tab=assistant`)
  const settings = page.locator('[data-screen="settings"]')
  await expect(settings.getByTestId('assistant-model-download')).toBeVisible()
  await settings.getByTestId('assistant-try').click()
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form', { timeout: 3000 })
  await assistant(page).getByRole('button', { name: 'Voice mode' }).click()
  await expect(voice(page)).toHaveAttribute('data-phase', 'model')
  await expect(voice(page).getByText('Voice mode needs a speech recognition model (548.3 MB).')).toBeVisible()
  await expect(page.getByTestId('assistant-voice-bars')).toHaveCount(0)
  await voice(page).getByRole('button', { name: 'Download speech recognition model' }).click()
  await expect(voice(page).getByText(/Downloading the speech recognition model… \d+%/)).toBeVisible()
  await expect(voice(page)).toHaveAttribute('data-phase', 'listening', { timeout: 4000 })
  await expect(settings.getByTestId('assistant-model')).toHaveText('Downloaded')

  await hear(page, { kind: 'error', key: 'voice.error.mic_lost' })
  await expect(voice(page)).toHaveAttribute('data-phase', 'failed')
  const lost = voice(page).getByText('The microphone was disconnected, so voice mode was turned off.')
  await expect(lost).toBeVisible()
  await voice(page).getByRole('button', { name: 'Retry' }).click()
  await expect(voice(page)).toHaveAttribute('data-phase', 'listening')
  await expect(lost).toHaveCount(0)
  await voice(page).getByRole('button', { name: 'Type instead' }).click()
  await expect(assistant(page).locator('[data-rich-input]')).toBeFocused()
})

test('with voice mode off in Settings, the assistant only takes writing', async ({ page }) => {
  await open(page, 'settings?tab=assistant')
  const settings = page.locator('[data-screen="settings"]')
  await expect(settings.getByText('Press the microphone button in the input to tell it by voice.')).toBeVisible()
  await settings.getByRole('switch', { name: 'Voice mode' }).click()
  await expect(settings.getByText('Speech recognition model')).toHaveCount(0)
  await page.getByRole('button', { name: 'Back to app' }).click()

  await summon(page)
  await expect(assistant(page)).toHaveAttribute('data-mode', 'form')
  await expect(assistant(page).getByRole('button', { name: 'Voice mode' })).toHaveCount(0)
})
