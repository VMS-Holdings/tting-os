import { expect, type Page, test } from '@playwright/test'

const APP = 'http://127.0.0.1:4803/#'
const WINDOWS = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0'
const LINUX = 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15'
const MAC_KEYS = /[⌘⌥⇧⌃⌫]/

const shown = (page: Page) => page.locator('body').innerText()

for (const [os, userAgent] of [['Windows', WINDOWS], ['Linux', LINUX]] as const) {
  test.describe(os, () => {
    test.use({ userAgent })

    test('names the keys the way its keyboard does', async ({ page }) => {
      await page.goto(`${APP}/tasks`)
      await expect(page.locator('[data-tour=search] kbd')).toHaveText('Ctrl+K')
      await expect(page.getByText('Ctrl+↵')).toBeVisible()
      for (const [name, keys] of [['Help', 'Ctrl+/'], ['Settings', 'Ctrl+,']] as const) {
        await page.getByRole('button', { name }).first().hover()
        await expect(page.getByText(keys, { exact: true })).toBeVisible()
      }
      expect(await shown(page)).not.toMatch(MAC_KEYS)

      await page.goto(`${APP}/help`)
      await expect(page.locator('li', { hasText: 'Archive' }).locator('kbd')).toHaveText(['Ctrl', 'Backspace'])
      await expect(page.locator('li', { hasText: 'Press twice to call the AI assistant' }).locator('kbd')).toHaveText(['Ctrl'])
      await page.goto(`${APP}/help?tab=docs&doc=getting-started`)
      await expect(page.locator('article code', { hasText: 'Ctrl+K' }).first()).toBeVisible()
      await expect(page.locator('article code', { hasText: 'Ctrl+Alt+Space' })).toBeVisible()
      await expect(page.locator('article')).not.toContainText(MAC_KEYS)

      await page.goto(`${APP}/settings?tab=appearance`)
      await expect(page.getByText('Ctrl++ / Ctrl+- / Ctrl+0 also work.', { exact: false })).toBeVisible()
    })
  })
}

test('Mac keeps its symbols', async ({ page }) => {
  await page.goto(`${APP}/tasks`)
  await expect(page.locator('[data-tour=search] kbd')).toHaveText('⌘K')
  await expect(page.getByText('⌘↵')).toBeVisible()
  await page.goto(`${APP}/help?tab=docs&doc=getting-started`)
  await expect(page.locator('article code', { hasText: '⌥Space' })).toBeVisible()
})
