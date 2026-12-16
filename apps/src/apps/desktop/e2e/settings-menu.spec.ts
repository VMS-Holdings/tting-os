import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Main navigation' })
const tabs = (page: Page) => page.getByRole('radiogroup', { name: 'Views' }).getByRole('radio')
const menu = (page: Page) => page.getByRole('navigation', { name: 'Settings' })

test('Settings has no Plugins, Marketplace or Batch menu, and the two renamed menus say what they hold', async ({ page }) => {
  await page.goto(`${APP}/#/settings`)
  await expect(menu(page).locator('[data-menu]')).toHaveText(['Account', 'Appearance', 'Notifications', 'General', 'Workspace', 'API keys', 'Models', 'Roles & areas', 'Vaults', 'Connections', 'Command line', 'Diagnostics', 'Advanced'])
  await menu(page).locator('[data-menu="agents"]').click()
  await expect(page.getByRole('heading', { name: 'API keys', level: 1 })).toBeVisible()
  await expect(page.getByText('Keys for Anthropic, OpenAI and Google models.', { exact: false })).toBeVisible()
  await menu(page).locator('[data-menu="tools"]').hover()
  await expect(page.getByRole('tooltip')).toContainText('Run tting-os commands here')
  await menu(page).locator('[data-menu="tools"]').click()
  await expect(page.getByRole('heading', { name: 'Command line', level: 1 })).toBeVisible()
})

test('old settings addresses land where the settings moved', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=plugins`)
  await expect(page).toHaveURL(/#\/plugins$/)
  await page.goto(`${APP}/#/settings?tab=marketplace`)
  await expect(page).toHaveURL(/#\/market$/)
  await page.goto(`${APP}/#/settings?tab=batch`)
  await expect(page).toHaveURL(/#\/trigger\?tab=scheduler$/)
  await page.keyboard.press('Meta+k')
  await page.keyboard.type('batch')
  await page.getByRole('dialog').getByRole('option', { name: 'Scheduler' }).click()
  await expect(page).toHaveURL(/#\/trigger\?tab=scheduler$/)
})

test('plugin settings live on the Plugins screen', async ({ page }) => {
  await page.goto(`${APP}/#/plugins`)
  await page.getByTestId('plugin-source-settings').click()
  await page.getByRole('combobox', { name: 'Release channel' }).click()
  await page.getByRole('option', { name: 'Beta' }).click()
  await expect(page.getByRole('combobox', { name: 'Release channel' })).toHaveText(/Beta/)
  await page.keyboard.press('Escape')

  await page.locator('[data-plugin="hello"]').click()
  const settings = page.getByTestId('plugin-settings')
  await expect(settings.getByText('Greeting', { exact: true })).toBeVisible()
  await settings.getByRole('switch', { name: 'Shout' }).click()
  await expect(settings.getByRole('switch', { name: 'Shout' })).toBeChecked()
})

test('running in tting is switched on the Marketplace screen', async ({ page }) => {
  await page.goto(`${APP}/#/market`)
  await page.getByTestId('market-run-settings').click()
  const toggle = page.getByRole('switch', { name: 'Run in tting' })
  await expect(toggle).toBeChecked()
  await toggle.click()
  await expect(toggle).not.toBeChecked()
  await page.keyboard.press('Escape')
  await page.getByText('Weekly Release Briefing').first().click()
  await expect(page.getByText('Running in tting is turned off.')).toBeVisible()
  await page.getByTestId('cloud-runs-on').click()
  await expect(page.getByText('Running in tting is turned off.')).toHaveCount(0)
})

test('Automations holds what the Batch menu had: scheduled prompts, runs for many tasks and system loops', async ({ page }) => {
  await page.goto(`${APP}/#/trigger?tab=scheduler`)
  const frame = page.frameLocator('[data-screen="trigger"] iframe')
  await expect(frame.getByRole('heading', { name: 'Scheduled runs' })).toBeVisible()
  await expect(frame.getByRole('heading', { name: 'Scheduled prompts' })).toBeVisible()
  await expect(frame.getByText('Morning briefing')).toBeVisible()
  await frame.getByTestId('bulk-open').click()
  await expect(frame.getByRole('dialog', { name: 'Start runs on many tasks' })).toBeVisible()
  await page.keyboard.press('Escape')
  await frame.getByRole('tab', { name: 'System loops' }).click()
  await expect(page).toHaveURL(/#\/trigger\?tab=loops$/)
  const loop = frame.locator('[data-loop="collect"]')
  await expect(loop).toBeVisible()
  await loop.getByRole('switch').first().click()
  await expect(page.locator('[data-render-error]')).toHaveCount(0)
})

test('Settings and Help have no heading tabs, and the tabs come back with the Task screen', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  for (const [name, key] of [['Settings', 'Meta+,'], ['Help', 'Meta+/']] as const) {
    await expect(tabs(page)).toHaveCount(3)
    await page.keyboard.press(key)
    await expect(sidebar(page).getByRole('button', { name })).toHaveAttribute('aria-current', 'page')
    await expect(tabs(page)).toHaveCount(0)
    await page.getByTestId('nav-back').click()
  }
  await expect(tabs(page).filter({ hasText: 'Task' })).toBeChecked()
})

test('Vaults says which issues give no knowledge, one word at a time', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=vaults`)
  const row = page.getByTestId('skip-issues')
  await expect(row.getByRole('listitem')).toHaveText(['atlas'])
  await row.getByRole('textbox', { name: 'Issues to skip' }).fill('billing')
  await page.keyboard.press('Enter')
  await expect(row.getByRole('listitem')).toHaveText(['atlas', 'billing'])
  await expect(row.getByRole('textbox')).toHaveValue('')
  await row.getByRole('button', { name: 'Stop skipping atlas' }).click()
  await expect(row.getByRole('listitem')).toHaveText(['billing'])
})

test('models come from each CLI: Antigravity can be picked, earlier Claude versions come last', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=models`)
  const listed = page.locator('[data-models-row="agy"]')
  await expect(listed).toContainText('4 models')
  await expect(listed).toContainText('Gemini 4 Neon (High)')
  await listed.getByRole('button', { name: 'Refresh' }).click()
  await expect(listed).toContainText('4 models · Just now')

  const role = page.getByRole('combobox', { name: 'Conversation' })
  await role.click()
  const options = page.getByRole('option')
  await expect(options).toHaveText(['Claude Opus 5.5', 'Claude Sonnet 5.5', 'Claude Haiku 5.5', 'Gemini 4 Neon (High)', 'Gemini 4 Neon (Low)', 'Gemini 4 Flash', 'Claude Opus 5.5 (High)', 'Claude Opus 5'])
  await expect(page.getByRole('group', { name: 'Antigravity' }).getByRole('option')).toHaveCount(4)
  await options.filter({ hasText: 'Gemini 4 Neon (High)' }).click()
  await expect(role).toHaveText('Gemini 4 Neon (High)')
})
