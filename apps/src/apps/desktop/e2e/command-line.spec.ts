// 설정 → 명령줄: 실행 버튼 · 콘솔 로그 · 터미널 (고정 자료 모드의 가짜 CLI 와 가짜 셸)
import { expect, test, type Page } from '@playwright/test'
import { readFileSync } from 'node:fs'

const APP = 'http://127.0.0.1:4803'
const open = async (page: Page) => {
  await page.goto(`${APP}/#/settings?tab=tools`)
  await expect(page.getByTestId('run-status')).toBeVisible()
}
const dock = (page: Page) => page.getByTestId('tools-dock')
const tab = (page: Page, name: string) => dock(page).getByRole('tab', { name })
const log = (page: Page) => page.getByRole('log', { name: 'Command output' })
const entry = (page: Page, n: number) => log(page).locator('[data-stream-entry]').nth(n)
const line = (page: Page) => page.getByTestId('cli-line')
const rows = (page: Page) => page.getByTestId('terminal').locator('.xterm-rows')
const openTerminal = async (page: Page) => {
  await tab(page, 'Terminal').click()
  await expect(rows(page)).toContainText('acme ~ %')
}

test('Run starts a tting-task-manager command and its lines, time and exit code pile up in the console log', async ({ page }) => {
  await open(page)
  await expect(tab(page, 'Console log')).toHaveAttribute('aria-selected', 'true')
  await expect(log(page)).toContainText('Output appears here')
  await page.getByTestId('run-status').click()
  await expect(entry(page, 0)).toContainText('"app-server"')
  await expect(entry(page, 0).locator('[data-stream-status]')).toHaveText('Finished · exit code 0')
  await page.getByTestId('run-doctor').click()
  await expect(entry(page, 1).locator('[data-stream-status]')).toHaveText('Finished · exit code 1')
  await expect(entry(page, 1)).toContainText('tting-task-manager doctor')
  await expect(entry(page, 1)).toContainText(/\d\d:\d\d/)
  await expect(entry(page, 0)).toContainText('tting-task-manager health')
  await page.getByTestId('cli-clear').click()
  await expect(log(page).locator('[data-stream-entry]')).toHaveCount(0)
})

test('a running command can be stopped, and keeps running while another screen is open', async ({ page }) => {
  await open(page)
  await line(page).fill('tting-task-manager mcp')
  await line(page).press('Enter')
  await expect(page.getByTestId('cli-stop')).toBeVisible()
  await expect(page.getByTestId('run-sync')).toBeDisabled()
  await expect(page.getByTestId('cli-clear')).toBeDisabled()
  await page.getByTestId('settings-back').click()
  await page.keyboard.press('Meta+,')
  await page.locator('[data-menu="tools"]').click()
  await expect(entry(page, 0).getByRole('status', { name: 'Running' })).toBeVisible()
  await page.getByTestId('cli-stop').click()
  await expect(entry(page, 0).locator('[data-stream-status]')).toHaveText('Cancelled')
  await expect(page.getByTestId('cli-stop')).toHaveCount(0)
})

test('a command with a blank goes to the input with the blank selected and is not run', async ({ page }) => {
  await open(page)
  await page.getByTestId('run-work_handoff').click()
  const selected = () => line(page).evaluate((el: HTMLInputElement) => el.value.slice(el.selectionStart!, el.selectionEnd!))
  await expect(line(page)).toBeFocused()
  expect(await selected()).toBe('<id>')
  await page.keyboard.type('T1001')
  await page.keyboard.press('Enter')
  expect(await selected()).toBe('<model>')
  await expect(log(page).locator('[data-stream-entry]')).toHaveCount(0)
  await page.keyboard.type('m1')
  await page.keyboard.press('Enter')
  await expect(entry(page, 0)).toContainText(`tting-task-manager work handoff '{"target":"T1001","model":"m1"}'`)
})

test('a command that cannot be undone asks first', async ({ page }) => {
  await open(page)
  await line(page).fill('kg rebuild')
  await expect(dock(page).getByText('Needs confirm')).toBeVisible()
  await line(page).press('Enter')
  const ask = page.getByRole('alertdialog')
  await expect(ask).toContainText('kg rebuild')
  await ask.getByRole('button', { name: 'Cancel' }).click()
  await expect(log(page).locator('[data-stream-entry]')).toHaveCount(0)
  await page.getByTestId('cli-run').click()
  await ask.getByRole('button', { name: 'Run' }).click()
  await expect(entry(page, 0).locator('[data-stream-status]')).toHaveText('Finished · exit code 0')
})

test('the secret stays masked, is used once and never shows in the log', async ({ page }) => {
  await open(page)
  const secret = page.getByTestId('cli-secret')
  await expect(secret).toHaveAttribute('type', 'password')
  await secret.fill('hunter22')
  // 명령 모음에서 돌린 것에는 넘기지 않는다
  await page.getByTestId('run-backup').click()
  await expect(entry(page, 0).locator('[data-stream-status]')).toHaveText('Finished · exit code 0')
  await expect(entry(page, 0)).not.toContainText('stdin received')
  await expect(secret).toHaveValue('hunter22')
  await line(page).fill('tting-task-manager paths')
  await page.getByTestId('cli-run').click()
  await expect(entry(page, 1)).toContainText('stdin received 8 chars')
  await expect(secret).toHaveValue('')
  await expect(page.locator('body')).not.toContainText('hunter22')
  await expect(entry(page, 1).locator('[data-stream-status]')).toHaveText('Finished · exit code 0')
  await line(page).fill("tting-task-manager call 'x")
  await line(page).press('Enter')
  await expect(page.getByText('A quote is not closed.')).toBeVisible()
})

test('a flood of lines is cut to the last 5,000', async ({ page }) => {
  await open(page)
  await line(page).fill(`call fixture.lines '{"n":6000}'`)
  await line(page).press('Enter')
  await expect(log(page)).toContainText('line 6000')
  await expect(log(page)).toContainText('Older output was cleared.')
  expect(await log(page).locator('[data-stream]').count()).toBe(5000)
  const bottom = await log(page).evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight)
  expect(bottom).toBeLessThan(2)
})

test('a command of another program opens the terminal and runs there', async ({ page }) => {
  await open(page)
  await page.getByTestId('run-connect_http').click()
  await expect(tab(page, 'Terminal')).toHaveAttribute('aria-selected', 'true')
  await expect(rows(page)).toContainText('Added MCP server tting-task-manager-connect')
  await page.getByTestId('run-status').click()
  await expect(tab(page, 'Console log')).toHaveAttribute('aria-selected', 'true')
  await page.getByTestId('run-connect_stdio').click()
  await expect(rows(page)).toContainText('-- tting-task-manager mcp')
  // 다른 프로그램이 앞에 있으면 그 안에 치지 않는다
  await page.keyboard.type('cat')
  await page.keyboard.press('Enter')
  await page.getByTestId('run-connect_http').click()
  await expect(page.getByText('Another command is running in the terminal.')).toBeVisible()
})

test('the terminal takes typing, Korean, copy and paste, and app shortcuts stay out of it', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: async (s: string) => void ((window as unknown as { copied: string }).copied = s) } })
  })
  await open(page)
  await openTerminal(page)
  await page.keyboard.type('echo n1z2')
  await page.keyboard.press('Enter')
  await expect(rows(page)).toContainText('n1z2')
  await page.keyboard.press('Escape')
  await page.keyboard.press('Control+k')
  await expect(page).toHaveURL(/tab=tools$/)
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await page.keyboard.press('Control+c')

  // 조합 이벤트를 내는 입력기: 조합이 끝난 글자만 한 번 들어간다
  await page.keyboard.type('echo ')
  const input = page.getByTestId('terminal').locator('textarea')
  for (const [part, whole] of [['ㅎ', '하', '한'], ['ㄱ', '그', '글']].map((s) => [s, s.at(-1)!] as const)) {
    await input.evaluate(
      async (el: HTMLTextAreaElement, { part, whole }) => {
        const before = el.value
        el.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }))
        for (const p of part) {
          el.dispatchEvent(new KeyboardEvent('keydown', { keyCode: 229, bubbles: true, isComposing: true }))
          el.value = before + p
          el.dispatchEvent(new CompositionEvent('compositionupdate', { data: p, bubbles: true }))
          await new Promise((r) => setTimeout(r, 5))
        }
        el.dispatchEvent(new CompositionEvent('compositionend', { data: whole, bubbles: true }))
        await new Promise((r) => setTimeout(r, 20))
      },
      { part, whole },
    )
  }
  await page.keyboard.press('Enter')
  await expect(rows(page)).toContainText('echo 한글')
  const row = rows(page).locator('> div', { hasText: /^한글\s*$/ })
  await expect(row).toHaveCount(1)
  // 한글 한 자는 두 칸이다: 뒤따르는 글자가 같은 자리에 온다
  for (const s of ['한글|', 'n1z2|']) {
    await page.keyboard.insertText(`echo ${s}`)
    await page.keyboard.press('Enter')
  }
  const barX = (text: string) =>
    rows(page)
      .locator('> div', { hasText: new RegExp(`^${text}\\|\\s*$`) })
      .evaluate((el) => {
        const last = el.lastChild!.firstChild!
        const r = document.createRange()
        r.setStart(last, last.textContent!.indexOf('|'))
        r.setEnd(last, last.textContent!.indexOf('|') + 1)
        return r.getBoundingClientRect().x
      })
  expect(Math.abs((await barX('한글')) - (await barX('n1z2')))).toBeLessThan(1)

  const word = (await row.boundingBox())!
  await page.mouse.dblclick(word.x + 8, word.y + word.height / 2)
  await page.keyboard.press('Meta+c')
  await expect.poll(() => page.evaluate(() => (window as unknown as { copied?: string }).copied)).toBe('한글')
  await input.evaluate((el) => {
    const data = new DataTransfer()
    data.setData('text/plain', 'echo pasted')
    const e = new ClipboardEvent('paste', { bubbles: true, cancelable: true })
    Object.defineProperty(e, 'clipboardData', { value: data })
    el.dispatchEvent(e)
  })
  await page.keyboard.press('Enter')
  await expect(rows(page).locator('> div', { hasText: /^pasted\s*$/ })).toHaveCount(1)
})

test('Korean typed with the macOS input method reaches the shell whole', async ({ page }) => {
  await open(page)
  await openTerminal(page)
  const input = page.getByTestId('terminal').locator('textarea')
  /** WKWebView 에서 두벌식이 내는 순서: 글자를 먼저 고치고 keydown(229) 이 뒤따른다 */
  const ime = (edits: string[][]) =>
    input.evaluate(async (el: HTMLTextAreaElement, edits) => {
      for (const [type, data, last] of edits) {
        el.value = (type === 'insertText' ? el.value : el.value.slice(0, -1)) + data
        el.dispatchEvent(new InputEvent('input', { inputType: type, data, bubbles: true, composed: true }))
        if (!last) el.dispatchEvent(new KeyboardEvent('keydown', { keyCode: 229, key: data, bubbles: true, cancelable: true }))
        await new Promise((r) => setTimeout(r, 5))
      }
    }, edits)
  const put = (s: string) => ['insertText', s]
  const fix = (s: string) => ['insertReplacementText', s]
  const end = (s: string) => ['insertReplacementText', s, 'last']
  const typed = page.getByTestId('terminal').locator('.composition-view')

  await page.keyboard.type('echo ')
  await ime([put('ㅇ'), fix('아'), fix('안'), end('안'), put('ㄴ'), fix('녀'), fix('녕')])
  await expect(rows(page)).toContainText('echo 안')
  await expect(typed).toBeVisible()
  await expect(typed).toHaveText('녕')
  const cursor = rows(page).locator('.xterm-cursor')
  await expect.poll(async () => Math.abs((await typed.boundingBox())!.x - (await cursor.boundingBox())!.x)).toBeLessThan(1)
  await page.keyboard.press('Enter')
  await expect(rows(page).locator('> div', { hasText: /^안녕\s*$/ })).toHaveCount(1)
  await expect(typed).toBeHidden()

  await page.keyboard.type('echo ')
  await ime([put('ㅎ'), fix('하'), fix('핫'), end('하'), put('세'), fix('셍'), end('세'), put('요'), put('.')])
  await page.keyboard.press('Enter')
  await expect(rows(page).locator('> div', { hasText: /^하세요\.\s*$/ })).toHaveCount(1)

  // 다른 곳을 눌러도 마지막 음절이 남는다
  await page.keyboard.type('echo ')
  await ime([put('ㄲ'), fix('끄'), fix('끝')])
  await page.getByText('Health of both servers').click()
  await expect(rows(page)).toContainText('echo 끝')
  await page.getByTestId('terminal').click()
  await page.keyboard.press('Enter')
  await expect(rows(page).locator('> div', { hasText: /^끝\s*$/ })).toHaveCount(1)
})

test('the shell lives on across tabs and screens, and opens again after it ends', async ({ page }) => {
  await open(page)
  await openTerminal(page)
  await page.keyboard.type('echo kept')
  await page.keyboard.press('Enter')
  await expect(rows(page)).toContainText('kept')
  await tab(page, 'Console log').click()
  await expect(page.getByTestId('terminal')).toHaveCount(0)
  await tab(page, 'Terminal').click()
  await expect(rows(page)).toContainText('kept')
  await page.getByTestId('settings-back').click()
  await page.keyboard.press('Meta+,')
  await page.locator('[data-menu="tools"]').click()
  await expect(tab(page, 'Terminal')).toHaveAttribute('aria-selected', 'true')
  await expect(rows(page)).toContainText('kept')
  await page.getByTestId('terminal').click()
  await page.keyboard.type('exit 3')
  await page.keyboard.press('Enter')
  await expect(dock(page).getByText('The shell ended · exit code 3')).toBeVisible()
  await page.getByTestId('term-reopen').click()
  await expect(rows(page)).not.toContainText('kept')
  await expect(rows(page)).toContainText('acme ~ %')
  await page.keyboard.type('echo again')
  await page.keyboard.press('Enter')
  await expect(rows(page).locator('> div', { hasText: /^again\s*$/ })).toHaveCount(1)
  await page.getByTestId('term-close').click()
  await expect(page.getByTestId('term-reopen')).toBeVisible()
})

test('the panel never covers the list, and its height can be dragged or folded', async ({ page }) => {
  for (const width of [1280, 960]) {
    await page.setViewportSize({ width, height: 720 })
    await page.goto(`${APP}/#/settings?tab=general`)
    const body = (id: string) => page.locator('[data-screen="settings"]').getByRole('heading', { level: 1, name: id })
    const general = (await body('General').boundingBox())!
    await page.locator('[data-menu="tools"]').click()
    const tools = (await body('Command line').boundingBox())!
    expect([tools.x, tools.y]).toEqual([general.x, general.y])
    const last = page.getByTestId('run-backup')
    await last.scrollIntoViewIfNeeded()
    const [b, d] = [(await last.boundingBox())!, (await dock(page).boundingBox())!]
    expect(b.y + b.height).toBeLessThan(d.y)
    expect(Math.round(d.y + d.height)).toBe(720)
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width)
  }
  const height = async () => Math.round((await dock(page).boundingBox())!.height)
  await openTerminal(page)
  const size = async () => {
    await page.getByTestId('terminal').click()
    await page.keyboard.type('stty size')
    await page.keyboard.press('Enter')
    const texts = await rows(page).locator('> div').allTextContents()
    return Number(texts.map((s) => /^(\d+) \d+\s*$/.exec(s)?.[1]).filter(Boolean).at(-1))
  }
  await expect.poll(size).toBeGreaterThan(0)
  const [h0, r0] = [await height(), await size()]
  const bar = page.getByRole('separator', { name: 'Resize the panel' })
  const at = (await bar.boundingBox())!
  await page.mouse.move(at.x + 200, at.y)
  await page.mouse.down()
  await page.mouse.move(at.x + 200, at.y - 100, { steps: 5 })
  await page.mouse.up()
  await expect.poll(height).toBe(h0 + 100)
  await expect.poll(size).toBeGreaterThan(r0 + 4)
  await page.getByTestId('dock-toggle').click()
  await expect.poll(height).toBe(40)
  await expect(page.getByTestId('terminal').locator('textarea')).not.toBeFocused()
  await page.getByTestId('run-backup').click()
  await expect.poll(height).toBe(h0 + 100)
  await expect(entry(page, 0)).toContainText('tting-task-manager backup')
  // 접어 둔 것은 다시 열어도 접혀 있고, 명령을 돌리면 펴진다
  await page.getByTestId('dock-toggle').click()
  await expect.poll(height).toBe(40)
  await page.reload()
  await expect.poll(height).toBe(40)
  await page.getByTestId('run-work_inspect').click()
  await expect(line(page)).toBeFocused()
  expect(await height()).toBeGreaterThanOrEqual(160)
})

test('the terminal draws under the content security policy of the app', async ({ page }) => {
  const csp = (JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8')) as { app: { security: { csp: string } } }).app.security.csp
  await page.route(`${APP}/`, async (route) => {
    const r = await route.fetch()
    await route.fulfill({ response: r, headers: { ...r.headers(), 'content-security-policy': csp } })
  })
  await page.addInitScript(() => {
    const seen: string[] = ((window as unknown as { blocked: string[] }).blocked = [])
    document.addEventListener('securitypolicyviolation', (e) => seen.push(`${e.violatedDirective} ${e.blockedURI}`))
  })
  await open(page)
  await openTerminal(page)
  await page.keyboard.type('ls')
  await page.keyboard.press('Enter')
  const blue = rows(page).locator('span', { hasText: 'Documents' })
  await expect(blue).toHaveCSS('color', 'rgb(21, 93, 252)')
  expect(await page.evaluate(() => (window as unknown as { blocked: string[] }).blocked)).toEqual([])
})
