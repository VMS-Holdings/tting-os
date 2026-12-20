// 빠른 대화: 작은 창(#/quick)의 대화가 일반 대화에 남는가 · 설정 → 일반에서 전역 단축키 바꾸기
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const open = (page: Page, hash: string, query = '') => page.goto(`${APP}/${query}#/${hash}`)
const panel = (page: Page) => page.getByTestId('quick-panel')
const row = (page: Page) => page.getByTestId('quick-chat')

test('a quick chat stays in Free chats and opens there', async ({ page }) => {
  await page.setViewportSize({ width: 480, height: 560 })
  await open(page, 'quick')
  const input = panel(page).getByRole('textbox', { name: 'Ask anything' })
  await expect(input).toBeFocused()
  await expect(panel(page).getByText('Chats you start here stay in Free chats.')).toBeVisible()
  await expect(panel(page).getByRole('button', { name: 'Open in app' })).toHaveCount(0)
  await panel(page).getByRole('button', { name: 'Close' }).hover()
  await expect(page.getByRole('tooltip')).toHaveText('CloseEsc')

  await input.fill('What is the UTC cutoff?')
  await input.press('Enter')
  await expect(panel(page).getByText('What is the UTC cutoff?')).toBeVisible()
  await expect(panel(page).getByRole('button', { name: 'Send' })).toBeVisible()
  await expect(input).toHaveText('')
  await expect(panel(page).getByRole('button', { name: 'Close' })).toBeVisible()

  await page.setViewportSize({ width: 1280, height: 800 })
  await panel(page).getByRole('button', { name: 'Open in app' }).click()
  await expect(page).toHaveURL(/#\/chats\?session=S/)
  const chats = page.locator('[data-screen="chats"]')
  await expect(chats.getByRole('heading', { name: 'What is the UTC cutoff?' })).toBeVisible()
  await expect(chats.locator('[data-tour="rooms-list"] .bg-selected')).toContainText('What is the UTC cutoff?')
})

/** 데스크톱 셸 대신 명령을 적어 두는 가짜. 대화는 하나만 안다 */
async function fakeShell(page: Page) {
  await page.addInitScript(() => {
    const calls: [string, unknown][] = []
    const values: Record<string, unknown> = {
      'chat.create': { id: 'S1' },
      'chat.send': null,
      'chat.messages': { items: [{ session_id: 'S1', seq: 1, role: 'user', text: 'Hello', meta: {}, at: '2026-12-16T00:00:00Z' }] },
      'chat.room': { id: 'S1', busy: false, approvals: [] },
      'workspaces.list': { items: [{ name: 'acme', projects: [] }] },
    }
    const invoke = async (cmd: string, args: { method?: string } = {}) => {
      calls.push([cmd, args])
      if (cmd !== 'tting_task_manager_call') return null
      const m = args.method ?? ''
      return m in values ? { ok: true, value: values[m] } : { ok: false, error: { code: 'not_found', message: m } }
    }
    Object.assign(window, { shellCalls: calls, __TAURI_INTERNALS__: { invoke, transformCallback: () => 0 } })
  })
}
const shellCalls = (page: Page, cmd: string) => page.evaluate((c) => (window as unknown as { shellCalls: [string, unknown][] }).shellCalls.filter(([n]) => n === c).map(([, a]) => a), cmd)

test('Close and Esc hide the window, and Open in app hands the chat over', async ({ page }) => {
  await fakeShell(page)
  await open(page, 'quick')
  await panel(page).getByRole('button', { name: 'Close' }).click()
  await expect.poll(() => shellCalls(page, 'quick_hide')).toHaveLength(1)
  await page.keyboard.press('Escape')
  await expect.poll(() => shellCalls(page, 'quick_hide')).toHaveLength(2)

  await panel(page).getByRole('textbox', { name: 'Ask anything' }).fill('Hello')
  await page.keyboard.press('Enter')
  await panel(page).getByRole('button', { name: 'Open in app' }).click()
  await expect.poll(() => shellCalls(page, 'quick_open_app')).toEqual([{ session: 'S1' }])
  await expect(page).toHaveURL(/#\/quick$/)
  await expect(panel(page).getByRole('button', { name: 'Open in app' })).toHaveCount(0)
})

test('New chat clears the quick chat panel', async ({ page }) => {
  await open(page, 'quick')
  await panel(page).getByRole('textbox', { name: 'Ask anything' }).fill('First')
  await page.keyboard.press('Enter')
  await expect(panel(page).getByText('First', { exact: true })).toBeVisible()
  await panel(page).getByRole('button', { name: 'New chat' }).click()
  await expect(panel(page).getByText('First', { exact: true })).toHaveCount(0)
  await expect(panel(page).getByRole('textbox', { name: 'Ask anything' })).toBeFocused()
})

test('Settings changes the quick chat shortcut by pressing it', async ({ page }) => {
  await open(page, 'settings?tab=general')
  const keys = row(page).getByTestId('quick-chat-keys')
  const change = row(page).getByRole('button', { name: 'Change the quick chat shortcut' })
  await expect(keys).toHaveText('⌥Space')
  await expect(change).toHaveText('Change')
  await expect(row(page)).toContainText('On macOS another app can use the same shortcut, and then both open.')
  await change.click()
  await expect(keys).toHaveText('Press the new shortcut')
  await page.keyboard.press('k')
  await expect(keys).toHaveText('Press the new shortcut')
  await page.keyboard.press('Escape')
  await expect(keys).toHaveText('⌥Space')
  await change.click()
  await row(page).getByRole('button', { name: 'Cancel' }).click()
  await expect(keys).toHaveText('⌥Space')

  await change.click()
  await page.keyboard.press('Control+Alt+Space')
  await expect(keys).toHaveText('⌃⌥Space')
})

test('Help lists the shortcut from settings, and drops it when it is off', async ({ page }) => {
  await open(page, 'settings?tab=general')
  await row(page).getByRole('button', { name: 'Change the quick chat shortcut' }).click()
  await page.keyboard.press('Meta+Shift+J')
  await page.keyboard.press('Meta+/')
  const line = page.locator('[data-screen="help"] li').filter({ hasText: 'Quick chat panel' })
  await expect(line.locator('kbd')).toHaveText(['⇧', '⌘', 'J'])
  await page.keyboard.press('Meta+,')
  await page.getByRole('button', { name: 'General' }).click()
  await row(page).getByRole('switch').click()
  await expect(row(page).getByRole('button')).toHaveCount(0)
  await page.keyboard.press('Meta+/')
  await expect(line).toHaveCount(0)
})

test('a shortcut another app holds is reported until a free one is picked', async ({ page }) => {
  await open(page, 'settings?tab=general', '?hotkey=Alt%2BSpace')
  await expect(row(page).getByRole('alert')).toHaveText('⌥ Space could not be set. Another app may be using it — pick a different shortcut.')
  await row(page).getByRole('button', { name: 'Change the quick chat shortcut' }).click()
  await page.keyboard.press('Control+Alt+k')
  await expect(row(page).getByTestId('quick-chat-keys')).toHaveText('⌃⌥K')
  await expect(row(page).getByRole('alert')).toHaveCount(0)
})
