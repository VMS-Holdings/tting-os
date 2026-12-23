// 화면 이름: 탭 · 사이드바 항목 · 화면 제목이 같은 말이다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const open = (page: Page, lang: string, hash: string) => page.goto(`${APP}/?lang=${lang}#/${hash}`)
const tab = (page: Page) => page.locator('[data-tour="views"] [role=radio][aria-checked=true]')
const title = (page: Page, screen: string) => page.locator(`[data-screen="${screen}"] [data-screen-head] h1`)

test('the Task and Chatting tabs open screens titled the same', async ({ page }) => {
  await open(page, 'en', 'tasks')
  await expect(tab(page)).toHaveText('Task')
  await expect(title(page, 'tasks')).toHaveText('Task')
  // 이름 뒤에 안 끝난 것의 수가 붙는다
  await expect(page.getByTestId('nav-tasks').locator('.truncate')).toHaveText('Task')
  await open(page, 'en', 'rooms')
  await expect(tab(page)).toHaveText('Chatting')
  await expect(title(page, 'rooms')).toHaveText('Chatting')
})

test('in French the Extensions group holds an item named Plugins', async ({ page }) => {
  await open(page, 'fr', 'plugins')
  await expect(page.getByTestId('nav-extensions')).toHaveText('Extensions')
  await expect(page.getByTestId('nav-plugins')).toHaveText('Plugins')
  await expect(title(page, 'plugins')).toHaveText('Plugins')
  await expect(page.locator('[data-tour="settings"]')).toContainText('Réglages')
  await open(page, 'fr', 'settings')
  await expect(title(page, 'settings')).toHaveText('Réglages')
})

test('in Simplified Chinese the top sidebar item is 今天', async ({ page }) => {
  await open(page, 'zh-Hans', 'today')
  await expect(page.getByTestId('nav-today')).toHaveText('今天')
})

test('Japanese and Chinese text wraps between any two characters, Korean only at spaces', async ({ page }) => {
  for (const [lang, wrap] of [['ja', 'normal'], ['zh-Hans', 'normal'], ['ko', 'keep-all']] as const) {
    await open(page, lang, 'today')
    await page.reload()
    await expect(page.locator('body')).toHaveCSS('word-break', wrap)
  }
})
