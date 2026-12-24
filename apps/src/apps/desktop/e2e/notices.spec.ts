import { expect, test } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'

test('the bell counts unread notices; opening one goes to its screen and reads it', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  const bell = page.getByTestId('notices')
  await expect(page.getByTestId('notices-unread')).toHaveText('5')
  await bell.click()
  const list = page.getByTestId('notices-list')
  await expect(list.locator('[data-notice]')).toHaveCount(6)
  await expect(list.locator('[data-read="false"]')).toHaveCount(5)
  await expect(list.locator('[data-notice="approval"]')).toContainText('Asking to start a new Run')
  await list.locator('[data-notice="mail"]').click()
  await expect(page).toHaveURL(/#\/mail$/)
  await expect(list).toBeHidden()
  await expect(page.getByTestId('notices-unread')).toHaveText('4')
})

test('a new CLI version is told in the bell and updated on Models while the work in progress keeps going', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  await page.getByTestId('notices').click()
  const told = page.getByTestId('notices-list').locator('[data-notice="system"]')
  await expect(told).toHaveText(/Claude Code 2\.1\.355 is out\. Update it in Settings → Models\./)
  await told.click()
  await expect(page).toHaveURL(/#\/settings\?tab=models$/)

  const claude = page.locator('[data-cli-version="claude"]')
  await expect(claude).toContainText('2.1.354 · Version 2.1.355 is out. Chats and runs in progress keep going when you update.')
  await expect(claude).toContainText('Official installer')
  await expect(claude.locator('code')).toHaveText('claude update')
  await claude.getByRole('button', { name: 'Update' }).click()
  await expect(claude).toContainText('Updating. Chats and runs in progress keep going.')
  await expect(claude.getByRole('button', { name: 'Update' })).toBeDisabled()
  await expect(page.getByText('Updated Claude Code to 2.1.355.')).toBeVisible()
  await expect(claude).toContainText('2.1.355 · Up to date.')
  await expect(claude).toHaveAttribute('data-behind', 'false')

  const agy = page.locator('[data-cli-version="agy"]')
  await expect(agy).toContainText('1.6.2 · Up to date.')
  await expect(agy).toContainText('Homebrew')
  await expect(agy.locator('code')).toHaveCount(0)
  await agy.getByRole('button', { name: 'Check for updates' }).click()
  await expect(page.getByText('Antigravity is already up to date.')).toBeVisible()

  const codex = page.locator('[data-cli-version="codex"]')
  await expect(codex.locator('code')).toHaveText('npm install -g --prefix /opt/homebrew @openai/codex@latest')
  await codex.getByRole('button', { name: 'Update' }).click()
  await expect(page.getByText('Could not update Codex: npm error code ETIMEDOUT')).toBeVisible()
  await expect(codex).toContainText('0.178.0 · Version 0.179.0 is out.')
  await expect(page.locator('[data-cli-version="grok"]')).toHaveCount(0)
})

test('an update that needs the administrator password runs in a terminal on the row, which closes once the new version is in', async ({ page }) => {
  await page.goto(`${APP}/?cli=apt#/settings?tab=models`)
  const claude = page.locator('[data-cli-version="claude"]')
  await expect(claude).toContainText('Updating needs your administrator password.')
  await expect(claude.locator('code')).toHaveText('sudo apt update && sudo apt install --only-upgrade claude-code')
  const start = claude.getByRole('button', { name: 'Update in terminal' })
  await start.click()
  await expect(claude.getByTestId('terminal')).toContainText('sudo apt update')
  await claude.getByRole('button', { name: 'Close' }).click()
  await expect(claude.getByTestId('terminal')).toHaveCount(0)
  await expect(start).toBeEnabled()

  await page.reload()
  await start.click()
  await expect(claude.getByTestId('terminal')).toContainText('[sudo] password')
  await expect(claude).toContainText('2.1.355 · Up to date.', { timeout: 10_000 })
  await expect(claude.getByTestId('terminal')).toHaveCount(0)
})

test('a notification from tting opens in the browser and is read, and the screen stays', async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as unknown as { opened: string[]; open: (url: string) => null }
    w.opened = []
    w.open = (url) => (w.opened.push(url), null)
  })
  await page.goto(`${APP}/#/today`)
  await page.getByTestId('notices').click()
  const row = page.getByTestId('notices-list').locator('[data-notice="tting"]')
  await expect(row).toContainText('Weekly Release Briefing — The workflow finished.')
  await expect(row).toContainText('From tting')
  await row.click()
  expect(await page.evaluate(() => (window as unknown as { opened: string[] }).opened)).toEqual(['https://app.tting.ai/notifications'])
  await expect(page).toHaveURL(/#\/today$/)
  await expect(page.getByTestId('notices-unread')).toHaveText('4')
})

test('mark all read clears the count, and the settings link opens Notifications', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  await page.getByTestId('notices').click()
  await page.getByTestId('notices-read-all').click()
  await expect(page.getByTestId('notices-unread')).toHaveCount(0)
  await expect(page.getByTestId('notices-list').locator('[data-read="false"]')).toHaveCount(0)
  await expect(page.getByTestId('notices-read-all')).toBeDisabled()
  await page.getByTestId('notices-list').getByRole('button', { name: 'Notification settings' }).click()
  await expect(page).toHaveURL(/#\/settings\?tab=notifications/)
  await expect(page.getByRole('heading', { name: 'Notifications' })).toBeVisible()
})

test('each kind has an app, an OS and a tting switch, and quiet hours unlock their times', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=notifications`)
  const rows = page.locator('[data-notice-kind]')
  await expect(rows).toHaveCount(8)
  const mailOs = page.getByRole('switch', { name: 'Mail drafts · macOS notification' })
  await expect(mailOs).not.toBeChecked()
  await expect(page.getByRole('switch', { name: 'Mail drafts · In the app' })).toBeChecked()
  await mailOs.click()
  await expect(mailOs).toBeChecked()

  const toTting = page.getByRole('switch', { name: /· tting notification$/ })
  await expect(toTting).toHaveCount(7)
  await expect(page.getByRole('switch', { name: 'Results to review · tting notification' })).toBeChecked()
  const ask = page.getByRole('switch', { name: 'Questions · tting notification' })
  await expect(ask).not.toBeChecked()
  await ask.click()
  await expect(ask).toBeChecked()
  const words = page.getByRole('switch', { name: 'Also send notification text to tting' })
  await expect(words).not.toBeChecked()
  await words.click()
  await expect(words).toBeChecked()

  const from = page.getByLabel('From', { exact: true })
  await expect(from).toBeDisabled()
  await expect(from).toHaveValue('21:00')
  await page.locator('#quiet-hours').click()
  await expect(from).toBeEnabled()
  await expect(page.getByLabel('Until')).toHaveValue('08:00')
})

test('a clicked macOS notification opens the same screen as its row in the bell', async ({ page }) => {
  // 데스크톱 메인 대신: 이벤트 듣기와 RPC 만 흉내 낸다
  await page.addInitScript(() => {
    const w = window as unknown as Record<string, unknown>
    const heard: Record<string, number> = {}
    const calls: { method: string; args: unknown }[] = []
    const callbacks: Record<number, (e: unknown) => void> = {}
    let next = 1
    w.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: 'main' }, currentWebview: { windowLabel: 'main', label: 'main' } },
      transformCallback: (f: (e: unknown) => void) => ((callbacks[next] = f), next++),
      unregisterCallback: () => {},
      invoke: async (cmd: string, args: { event: string; handler: number; method: string; args: unknown }) => {
        if (cmd === 'plugin:event|listen') return (heard[args.event] = args.handler)
        if (cmd === 'watchdog_state') return 'healthy'
        if (cmd !== 'tting_task_manager_call') return null
        calls.push({ method: args.method, args: args.args })
        return { ok: false, error: { code: 'unavailable', message: 'offline' } }
      },
    }
    w.clickNotification = (payload: unknown) => callbacks[heard['tting-task-manager://route'] ?? -1]?.({ event: 'tting-task-manager://route', id: 1, payload })
    w.calls = calls
    w.heard = heard
  })
  await page.goto(`${APP}/#/today`)
  await page.waitForFunction(() => 'tting-task-manager://route' in (window as unknown as { heard: object }).heard)
  await page.evaluate(() =>
    (window as unknown as { clickNotification: (p: unknown) => void }).clickNotification({ id: 'N2', route: { screen: 'rooms', task: '#T1001', run: 'R4002' } }),
  )
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001&run=R4002$/)
  const read = await page.evaluate(() => (window as unknown as { calls: { method: string; args: unknown }[] }).calls.filter((c) => c.method === 'notices.read'))
  expect(read).toEqual([{ method: 'notices.read', args: { id: 'N2' } }])
})
