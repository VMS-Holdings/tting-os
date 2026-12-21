// 떠 있는 입력에 파일 붙이기: 고르기 · 끌어 놓기 · 붙여넣기, 보낸 뒤 메시지와 할 일에서 보기 · 지우기.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const float = (page: Page) => page.locator('[data-float] [data-float-composer]')
const input = (page: Page) => float(page).locator('[data-rich-input]')
const chips = (page: Page) => float(page).locator('[data-file-chip]')
const box = async (page: Page) => (await float(page).boundingBox())!
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64')

const shot = { name: 'screen.png', mimeType: 'image/png', buffer: PNG }
const sheet = { name: 'q1-rates.xlsx', mimeType: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', buffer: Buffer.alloc(88_064) }
const movie = { name: 'walkthrough.mov', mimeType: 'video/quicktime', buffer: Buffer.alloc(13 * 1024 * 1024) }

const pick = (page: Page, files: { name: string; mimeType: string; buffer: Buffer }[]) => float(page).locator('input[type="file"]').setInputFiles(files)

/** 클립보드 · 끌기 이벤트를 흉내 낸다 */
const transfer = (page: Page, type: 'paste' | 'drop' | 'dragover', files: { name: string; mime: string; data?: string }[], text = '') =>
  input(page).evaluate(
    (el, [type, files, text]) => {
      const d = new DataTransfer()
      for (const f of files) d.items.add(new File([Uint8Array.from(atob(f.data ?? 'eA=='), (c) => c.charCodeAt(0))], f.name, { type: f.mime }))
      if (text) d.setData('text/plain', text)
      const e = type === 'paste' ? new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: d }) : new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: d })
      if (e instanceof ClipboardEvent && !e.clipboardData?.files.length && files.length) Object.defineProperty(e, 'clipboardData', { value: d })
      el.dispatchEvent(e)
      return e.defaultPrevented
    },
    [type, files, text] as const,
  )

test('picked files show above the text, the input only grows upward, and each can be removed', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  await expect(input(page)).toBeVisible()
  const before = await box(page)
  await pick(page, [shot, sheet, movie])
  await expect(chips(page)).toHaveCount(3)
  await expect(chips(page).nth(0).locator('img')).toBeVisible()
  await expect(chips(page).nth(1)).toContainText('q1-rates.xlsx')
  await expect(chips(page).nth(1)).toContainText('86 KB')
  await expect(chips(page).nth(2)).toHaveAttribute('data-file-chip', 'video')
  await expect(chips(page).nth(2)).toContainText('13.0 MB')
  const after = await box(page)
  expect([after.x, after.width, after.y + after.height]).toEqual([before.x, before.width, before.y + before.height])
  expect(after.y).toBeLessThan(before.y)
  await float(page).getByRole('button', { name: 'Remove q1-rates.xlsx' }).click()
  await expect(chips(page)).toHaveCount(2)
  // 탭을 오가고 설정에 다녀와도 남는다
  await page.getByRole('radiogroup', { name: 'Views' }).getByRole('radio', { name: 'Explorer' }).click()
  await expect(chips(page)).toHaveCount(2)
  await page.keyboard.press('Meta+,')
  // 설정이 뜨기 전에 누른 Escape 는 설정을 닫지 못한다
  await expect(page.locator('[data-screen="settings"]')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.locator('[data-screen="settings"]')).toBeHidden()
  await expect(chips(page)).toHaveCount(2)
})

test('many files stay inside the input and scroll there', async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 620 })
  await page.goto(`${APP}/#/explorer`)
  await pick(page, Array.from({ length: 24 }, (_, i) => ({ ...sheet, name: `rates-${i}.xlsx`, buffer: Buffer.alloc(2048) })))
  await expect(chips(page)).toHaveCount(24)
  const b = await box(page)
  expect(b.y).toBeGreaterThan(96)
  expect(await float(page).locator('[data-float-files]').evaluate((el) => el.scrollHeight > el.clientHeight && el.scrollWidth <= el.clientWidth)).toBe(true)
})

test('a new task with files: the first message carries them and the task lists them', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  await pick(page, [shot, sheet])
  await input(page).fill('Check the Q1 rates')
  await input(page).press('Enter')
  await expect(chips(page)).toHaveCount(0)
  await page.getByText('Task created: Check the Q1 rates').click()
  const room = page.locator('[data-screen="rooms"]')
  const sent = room.getByTestId('sent-files').locator('[data-file-chip]')
  await expect(sent).toHaveCount(2)
  await expect(sent.nth(0).locator('img')).toBeVisible()
  // 그림이 아닌 것은 경로로 알렸다고 보인다
  await expect(sent.nth(0)).not.toContainText('sent as a file path')
  await expect(sent.nth(1)).toContainText('86 KB · sent as a file path')

  await room.getByTestId('files-button').click()
  const list = page.getByTestId('files-list')
  await expect(list.locator('[data-file-chip]')).toHaveCount(2)
  await list.getByRole('button', { name: 'Remove q1-rates.xlsx' }).click()
  await expect(page.getByRole('alertdialog')).toContainText('The app’s copy of “q1-rates.xlsx” is deleted')
  await page.getByRole('alertdialog').getByRole('button', { name: 'Delete' }).click()
  await expect(room.getByTestId('files-button')).toContainText('1')
  await expect(sent.nth(1)).toContainText('Deleted')
})

test('a message in an open room carries files, even with no text', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001`)
  const room = page.locator('[data-screen="rooms"]')
  const composer = page.getByTestId('task-composer')
  const send = composer.getByRole('button', { name: 'Send', exact: true })
  await expect(send).toBeDisabled()
  await composer.locator('input[type="file"]').setInputFiles([sheet])
  await expect(send).toBeEnabled()
  await composer.locator('[data-rich-input]').press('Enter')
  await expect(room.getByTestId('sent-files')).toContainText('q1-rates.xlsx')
  await expect(composer.locator('[data-file-chip]')).toHaveCount(0)
})

test('files only, with no text, make a task named after the file', async ({ page }) => {
  await page.goto(`${APP}/#/explorer`)
  await pick(page, [movie])
  await float(page).getByRole('button', { name: 'Send', exact: true }).click()
  await expect(page.getByText('Task created: walkthrough.mov')).toBeVisible()
})

test('a screenshot pasted from the clipboard is attached with a name; copied text stays text', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  await input(page).focus()
  expect(await transfer(page, 'paste', [{ name: 'image.png', mime: 'image/png', data: PNG.toString('base64') }])).toBe(true)
  await expect(chips(page)).toContainText('Pasted image.png')
  await expect(chips(page)).toContainText('Clipboard · 70 B')
  await expect(chips(page).locator('img')).toBeVisible()
  // 표를 복사하면 글과 그림이 함께 온다: 글로 붙는다
  await transfer(page, 'paste', [{ name: 'image.png', mime: 'image/png' }], 'Region\tRate')
  await expect(chips(page)).toHaveCount(1)
  await expect(input(page)).toHaveText('Region\tRate')
  // Finder 에서 복사한 파일은 이름이 글로도 온다
  expect(await transfer(page, 'paste', [{ name: 'brief.pdf', mime: 'application/pdf' }], 'brief.pdf')).toBe(true)
  await expect(chips(page)).toHaveCount(2)
})

test('files dragged over the input are offered a place and attached when dropped', async ({ page }) => {
  await page.goto(`${APP}/#/rooms`)
  await expect(input(page)).toBeVisible()
  await transfer(page, 'dragover', [{ name: 'notes.txt', mime: 'text/plain' }])
  await expect(float(page).getByText('Drop files here to attach them')).toBeVisible()
  await transfer(page, 'drop', [{ name: 'notes.txt', mime: 'text/plain' }, { name: 'song.mp3', mime: 'audio/mpeg' }])
  await expect(float(page).getByText('Drop files here to attach them')).toHaveCount(0)
  await expect(chips(page)).toHaveCount(2)
  await expect(chips(page).nth(1)).toHaveAttribute('data-file-chip', 'audio')
  // 받는 곳이 아닌 자리에 놓으면 아무 일도 없다 (웹뷰가 그 파일을 열지 않는다)
  const prevented = await page.locator('[data-screen="rooms"] [data-screen-head]').evaluate((el) => {
    const d = new DataTransfer()
    d.items.add(new File(['x'], 'x.txt'))
    const e = new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: d })
    el.dispatchEvent(e)
    return e.defaultPrevented
  })
  expect(prevented).toBe(true)
})

test('with no model signed in the files still go on the task', async ({ page }) => {
  await page.goto(`${APP}/?seed=nomodel#/tasks`)
  await page.getByRole('button', { name: 'Look around first' }).click()
  await pick(page, [sheet])
  await input(page).fill('Keep this sheet')
  await input(page).press('Meta+Enter')
  await expect(page.locator('[data-screen="rooms"]').getByTestId('files-button')).toContainText('1')
})
