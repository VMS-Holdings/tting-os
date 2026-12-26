// 바깥 플러그인 화면: 플러그인이 제목 줄을 스스로 그리는 자리와, 만든 파일을 다운로드 폴더에 저장하는 메시지
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const SAVED = '/Users/ana/Downloads/발주서 (2).xlsx'
type Fake = { calls: { method: string; args: unknown }[]; revealed: unknown[] }
type Frame = { got: { kind: string; seq?: string }[]; save: (seq: string, extra: object) => void }

/** 데스크톱 메인 대신 답한다. 칸 주소는 Windows 모양(http)이라야 시험이 플러그인 문서를 대신 줄 수 있다 */
async function open(page: Page, header: 'app' | 'own') {
  await page.route('http://tting-task-manager-plugin.shop.localhost/**', (r) =>
    r.fulfill({
      contentType: 'text/html',
      body: `<!doctype html><p>shop</p><script>
        window.got = []
        addEventListener('message', (e) => { window.got.push(e.data) })
        window.save = (seq, extra) => { parent.postMessage({ kind: 'save_file', seq, ...extra }, '*'); return null }
      </script>`,
    }),
  )
  await page.addInitScript(
    ({ header, saved }) => {
      if (window !== window.top) return
      const fake: Fake = { calls: [], revealed: [] }
      const info = { id: 'shop', name: 'Shop', entry: 'index.html', version: '0.1.0', dev: false, lang: 'en', dir: 'ltr', locale_messages: {}, header }
      const settings = { platform: 'windows-x64', telemetry: { usage: false }, assistant: { call: false } }
      const answer = (method: string, args: { file?: string }) => {
        if (method === 'plugins.frame') return { ok: true, value: info }
        if (method === 'settings.get') return { ok: true, value: settings }
        if (method === 'plugins.save_file' && args.file?.endsWith('.xlsx')) return { ok: true, value: { path: saved, name: saved.split('/').pop() } }
        return { ok: false, error: { code: 'not_found', message: 'offline' } }
      }
      const invoke = async (cmd: string, a: { method: string; args: { file?: string }; path?: string }) => {
        if (cmd === 'watchdog_state') return 'healthy'
        if (cmd === 'reveal_path') fake.revealed.push(a.path)
        if (cmd !== 'tting_task_manager_call') return null
        fake.calls.push({ method: a.method, args: a.args })
        return answer(a.method, a.args)
      }
      const metadata = { currentWindow: { label: 'main' }, currentWebview: { windowLabel: 'main', label: 'main' } }
      Object.assign(window, { fake, __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} }, __TAURI_INTERNALS__: { metadata, invoke, transformCallback: () => 1, unregisterCallback: () => {} } })
    },
    { header, saved: SAVED },
  )
  await page.goto(`${APP}/#/plugin?key=shop`)
  const screen = page.locator('[data-screen="plugin"]')
  await expect(screen.frameLocator('iframe').getByText('shop')).toBeVisible()
  return screen
}

test('a plugin that owns its header gets the whole screen', async ({ page }) => {
  const screen = await open(page, 'own')
  await expect(screen.locator('[data-screen-frame]')).toHaveCount(1)
  await expect(screen.locator('[data-screen-head]')).toHaveCount(0)
  const [all, frame] = [await screen.boundingBox(), await screen.locator('iframe').boundingBox()]
  expect(frame).toEqual(all)
})

test('the app draws the title row for other plugins', async ({ page }) => {
  const screen = await open(page, 'app')
  await expect(screen.locator('[data-screen-head]').getByRole('heading', { name: 'Shop' })).toBeVisible()
  expect((await screen.locator('iframe').boundingBox())!.y).toBeGreaterThan((await screen.boundingBox())!.y)
})

test('a file the plugin made is saved, and only the person sees where', async ({ page }) => {
  await open(page, 'own')
  const frame = page.frames().find((f) => f.url().includes('shop.localhost'))!
  const save = (seq: string, extra: object) =>
    frame.evaluate(([s, x]) => (window as unknown as Frame).save(s as string, x as object), [seq, extra] as const)
  const answer = async (seq: string) => {
    const read = () => frame.evaluate((s) => (window as unknown as Frame).got.find((m) => m.kind === 'result' && m.seq === s) ?? null, seq)
    await expect.poll(read).not.toBeNull()
    return read()
  }

  await save('s1', { id: 'other', file: 'tmp/export/발주서.xlsx' })
  expect(await answer('s1')).toEqual({ kind: 'result', seq: 's1', ok: true, value: { name: '발주서 (2).xlsx' } })
  const calls = await page.evaluate(() => (window as unknown as { fake: Fake }).fake.calls.filter((c) => c.method === 'plugins.save_file'))
  expect(calls).toEqual([{ method: 'plugins.save_file', args: { id: 'shop', file: 'tmp/export/발주서.xlsx' } }])

  const toast = page.locator('[data-sonner-toast]').filter({ hasText: 'Saved' })
  await expect(toast).toContainText('발주서 (2).xlsx')
  await toast.getByRole('button', { name: 'Show in file manager' }).click()
  await expect.poll(() => page.evaluate(() => (window as unknown as { fake: Fake }).fake.revealed)).toEqual([SAVED])

  await save('s2', { file: '../../config.yml' })
  expect(await answer('s2')).toMatchObject({ seq: 's2', ok: false, error: { code: 'not_found' } })
  await expect(page.locator('[data-sonner-toast]').filter({ hasText: 'Saved' })).toHaveCount(0)
})
