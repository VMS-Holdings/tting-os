// 설정을 열면 side navigation 이 설정 메뉴로 바뀌고, 나가면 앱 메뉴가 돌아온다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const open = (page: Page, hash: string, query = '') => page.goto(`${APP}/${query}#/${hash}`)
const appNav = (page: Page) => page.getByRole('navigation', { name: 'Main navigation' })
const settingsNav = (page: Page) => page.getByRole('navigation', { name: 'Settings' })
const item = (page: Page, id: string) => settingsNav(page).locator(`[data-menu="${id}"]`)
const MENUS = ['Account', 'Remote', 'Appearance', 'Notifications', 'AI assistant', 'General', 'Workspace', 'Models', 'Roles & areas', 'Skills', 'Prompt/Skill test', 'Service status', 'Connections', 'Import & export', 'Command line', 'Diagnostics', 'Advanced']

test('opening Settings replaces the app menu with the settings menu in the same frame', async ({ page }) => {
  await open(page, 'mail')
  const frame = await appNav(page).boundingBox()
  const first = await appNav(page).getByTestId('nav-today').boundingBox()
  await appNav(page).getByRole('button', { name: 'Settings' }).click()
  await expect(appNav(page)).toHaveCount(0)
  await expect(page.getByTestId('workspace-picker')).toBeHidden()
  await expect(settingsNav(page).getByRole('button')).toHaveText([/^Back to app/, ...MENUS])
  expect(await settingsNav(page).boundingBox()).toEqual(frame)
  expect(await page.getByTestId('settings-back').boundingBox()).toEqual(first)
  expect((await settingsNav(page).getByRole('textbox').boundingBox())!.y).toBeLessThan((await item(page, 'account').boundingBox())!.y)
  // 화면 자리에는 고른 메뉴의 내용만 있다
  await expect(page.locator('[data-screen="settings"]').getByRole('navigation')).toHaveCount(0)
  await expect(page.locator('[data-screen="settings"]').getByRole('heading', { name: 'Appearance', level: 1 })).toBeVisible()
  await expect(item(page, 'appearance')).toHaveAttribute('aria-current', 'page')
})

test('Back to app and Escape return to the screen that was open, with the app menu as it was', async ({ page }) => {
  for (const leave of [() => page.getByTestId('settings-back').click(), () => page.keyboard.press('Escape')]) {
    await open(page, 'explorer?key=FP-acme-web')
    await expect(appNav(page).getByRole('button', { name: 'Hello' })).toBeVisible()
    await page.keyboard.press('Meta+,')
    await item(page, 'models').click()
    await item(page, 'lab').click()
    await expect(page).toHaveURL(/#\/settings\?tab=lab$/)
    await leave()
    await expect(page).toHaveURL(/#\/explorer\?key=FP-acme-web$/)
    await expect(settingsNav(page)).toHaveCount(0)
    await expect(appNav(page).getByTestId('nav-tasks')).toHaveAttribute('aria-current', 'page')
    await expect(appNav(page).getByRole('button', { name: 'Hello' })).toBeVisible()
    await expect(page.getByTestId('workspace-picker')).toBeVisible()
  }
})

test('Escape closes an open menu or window first and leaves Settings only after that', async ({ page }) => {
  await open(page, 'mail')
  await open(page, 'settings?tab=workspace')
  await page.getByTestId('workspace-menu-acme').click()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('menu')).toHaveCount(0)
  await page.getByTestId('workspace-new').click()
  await expect(page.getByTestId('workspace-dialog')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByTestId('workspace-dialog')).toHaveCount(0)
  await expect(page).toHaveURL(/#\/settings\?tab=workspace$/)
  await page.keyboard.press('Escape')
  await expect(page).toHaveURL(/#\/mail$/)
})

test('the search field filters the settings menus by name and by what they hold', async ({ page }) => {
  await open(page, 'settings')
  const search = settingsNav(page).getByRole('textbox', { name: 'Search settings' })
  await search.fill('theme')
  await expect(settingsNav(page).locator('[data-menu]')).toHaveText(['Appearance'])
  await search.fill('mod')
  await item(page, 'models').click()
  await expect(page).toHaveURL(/#\/settings\?tab=models$/)
  await expect(search).toHaveValue('mod')
  await search.fill('zzz')
  await expect(settingsNav(page).locator('[data-menu]')).toHaveCount(0)
  await expect(settingsNav(page).getByText('No settings match “zzz”')).toBeVisible()
  await search.fill('')
  await expect(settingsNav(page).locator('[data-menu]')).toHaveText(MENUS)
})

test('an address or ⌘K opens one settings menu, and a page starts at its top', async ({ page }) => {
  await open(page, 'settings?tab=diagnostics')
  await expect(item(page, 'diagnostics')).toHaveAttribute('aria-current', 'page')
  await expect(page.getByRole('heading', { name: 'Diagnostics', level: 1 })).toBeVisible()
  await page.keyboard.press('Meta+k')
  await page.keyboard.type('settings model')
  await page.getByRole('dialog').getByRole('option', { name: 'Models' }).click()
  await expect(item(page, 'models')).toHaveAttribute('aria-current', 'page')
  await page.locator('[data-screen="settings"]').getByRole('button', { name: 'Refresh' }).last().scrollIntoViewIfNeeded()
  await expect(page.getByRole('heading', { name: 'Models', level: 1 })).not.toBeInViewport()
  await item(page, 'work').click()
  await expect(page.getByRole('heading', { name: 'Roles & areas', level: 1 })).toBeInViewport()
})

test('the settings menu works from the keyboard', async ({ page }) => {
  await open(page, 'mail')
  await appNav(page).getByRole('button', { name: 'Settings' }).focus()
  await page.keyboard.press('Enter')
  // WebKit 은 ⌥Tab 이어야 단추로 초점이 간다
  await page.keyboard.press('Alt+Tab')
  await expect(page.getByTestId('settings-back')).toBeFocused()
  await page.keyboard.press('Alt+Tab')
  await expect(settingsNav(page).getByRole('textbox')).toBeFocused()
  await page.keyboard.press('Alt+Tab')
  await expect(item(page, 'account')).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/#\/settings\?tab=account$/)
  await expect(item(page, 'account')).toBeFocused()
  await page.getByTestId('settings-back').focus()
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/#\/mail$/)
})

test('a tutorial step that points at the side navigation leaves Settings to show it', async ({ page }) => {
  for (const [step, title] of [[8, 'Side navigation'], [11, 'Settings'], [12, 'Help']] as const) {
    await open(page, 'settings?tab=models', `?tour=${step}`)
    await expect(page.getByRole('dialog').getByText(title, { exact: true })).toBeVisible()
    await expect(appNav(page)).toBeVisible()
    await expect(page.locator('[data-tour-overlay] .outline-accent')).toHaveCount(1)
  }
})

for (const lang of ['en', 'ja', 'zh-Hans', 'ko', 'es', 'fr', 'pt-BR'])
  test(`every settings menu fits the narrowest window without being cut (${lang})`, async ({ page }) => {
    await page.setViewportSize({ width: 960, height: 620 })
    await open(page, 'settings?tab=advanced', `?lang=${lang}`)
    await expect(page.locator('html')).toHaveAttribute('lang', lang)
    const nav = page.locator('nav', { has: page.getByTestId('settings-back') })
    await expect(nav.locator('[data-menu="advanced"]')).toBeInViewport({ ratio: 1 })
    expect(await nav.locator('button > span:not([aria-hidden])').evaluateAll((els) => els.filter((e) => e.scrollWidth > e.clientWidth).map((e) => e.textContent))).toEqual([])
    const spare = await nav.getByRole('textbox').evaluate((el: HTMLInputElement) => {
      const css = getComputedStyle(el)
      const text = document.createElement('canvas').getContext('2d')!
      text.font = css.font
      return el.clientWidth - parseFloat(css.paddingLeft) - parseFloat(css.paddingRight) - text.measureText(el.placeholder).width
    })
    expect(spare).toBeGreaterThanOrEqual(0)
  })
