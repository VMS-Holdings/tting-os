// 답하는 중에 끝내려 할 때 묻는 창 (src-tauri quit.rs 가 이벤트로 연다)
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const EVENT = 'tting-task-manager://quit'
type Fake = { heard: Record<string, number>; answers: unknown[]; ask: (n: number) => void }

async function askToQuit(page: Page, jobs: number) {
  await page.addInitScript((event) => {
    const callbacks: Record<number, (e: unknown) => void> = {}
    const fake: Fake = { heard: {}, answers: [], ask: (n) => callbacks[fake.heard[event] ?? -1]?.({ event, id: 1, payload: n }) }
    let next = 1
    const invoke = async (cmd: string, args: { event: string; handler: number; quit?: boolean }) => {
      if (cmd === 'plugin:event|listen') return (fake.heard[args.event] = args.handler)
      if (cmd === 'watchdog_state') return 'healthy'
      if (cmd === 'quit_answer') fake.answers.push(args.quit)
      return cmd === 'tting_task_manager_call' ? { ok: false, error: { code: 'unavailable', message: 'offline' } } : null
    }
    const transformCallback = (f: (e: unknown) => void) => ((callbacks[next] = f), next++)
    const metadata = { currentWindow: { label: 'main' }, currentWebview: { windowLabel: 'main', label: 'main' } }
    Object.assign(window, { fake, __TAURI_INTERNALS__: { metadata, invoke, transformCallback, unregisterCallback: () => {} } })
  }, EVENT)
  await page.goto(`${APP}/#/today`)
  await page.waitForFunction((event) => event in (window as unknown as { fake: Fake }).fake.heard, EVENT)
  await page.evaluate((n) => (window as unknown as { fake: Fake }).fake.ask(n), jobs)
}
const answers = (page: Page) => page.evaluate(() => (window as unknown as { fake: Fake }).fake.answers)

test('quitting while answers are being written asks first, and Enter keeps the app in the tray', async ({ page }) => {
  await askToQuit(page, 2)
  const dialog = page.getByRole('dialog', { name: '2 jobs are still working' })
  await expect(dialog).toBeVisible()
  await expect(dialog.getByRole('button', { name: 'Keep in tray' })).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(dialog).toBeHidden()
  expect(await answers(page)).toEqual([false])
})

test('choosing Quit quits, and closing the question does nothing', async ({ page }) => {
  await askToQuit(page, 1)
  const dialog = page.getByRole('dialog', { name: '1 job is still working' })
  await expect(dialog.getByRole('button', { name: 'Keep in tray' })).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
  expect(await answers(page)).toEqual([])
  await page.evaluate(() => (window as unknown as { fake: Fake }).fake.ask(1))
  await dialog.getByRole('button', { name: 'Quit', exact: true }).click()
  await expect(dialog).toBeHidden()
  expect(await answers(page)).toEqual([true])
})
