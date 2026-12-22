// 처음 켰을 때: AI CLI 준비 화면(설치 → 로그인 → 시작) · 준비 없이 둘러보기의 띠 · 할 일이 없을 때 서비스를 연결하는 안내.
import { expect, type Page, test } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const cli = (page: Page, id: 'claude' | 'agy') => page.locator(`[data-cli="${id}"]`)
const guide = (page: Page) => page.locator('[data-screen="tasks"]').getByTestId('tasks-guide')

test('with no AI CLI the app asks for one first, installs it, signs in and then starts the tutorial', async ({ page }) => {
  await page.goto(`${APP}/?seed=nocli&tour=0#/today`)
  const setup = page.getByTestId('cli-setup')
  await expect(setup).toContainText('Without either, it doesn’t work')
  await expect(page.locator('[data-tour-overlay]')).toHaveCount(0)
  await expect(cli(page, 'claude')).toHaveAttribute('data-phase', 'missing')
  await expect(cli(page, 'claude')).toContainText('curl -fsSL https://claude.ai/install.sh | bash')
  // 앱을 가린 동안에는 화면 단축키가 듣지 않는다
  await page.keyboard.press('2')
  await expect(page).toHaveURL(/#\/today$/)

  await cli(page, 'claude').getByRole('button', { name: 'Install', exact: true }).click()
  await expect(cli(page, 'claude')).toHaveAttribute('data-phase', 'installing')
  await expect(cli(page, 'agy').getByRole('button', { name: 'Install', exact: true })).toBeDisabled()
  await expect(cli(page, 'claude')).toHaveAttribute('data-phase', 'login')
  await cli(page, 'claude').getByRole('button', { name: 'Sign in with your browser' }).click()
  await expect(cli(page, 'claude')).toContainText('Waiting for you to sign in')
  await expect(cli(page, 'claude')).toHaveAttribute('data-phase', 'ready')
  await expect(setup.getByRole('button', { name: 'Look around first' })).toHaveCount(0)
  await setup.getByRole('button', { name: 'Get started' }).click()
  await expect(setup).toHaveCount(0)
  await expect(page.getByRole('dialog').getByText('1 / 6')).toBeVisible()
  await expect(page.getByText('Claude Code or Antigravity isn’t installed', { exact: false })).toHaveCount(0)
})

test('looking around without a CLI keeps a strip on every screen, and the way back from the strip, Today and the input', async ({ page }) => {
  await page.goto(`${APP}/?seed=nocli#/tasks`)
  await page.getByRole('button', { name: 'Look around first' }).click()
  const strip = page.getByText('Claude Code or Antigravity isn’t installed', { exact: false })
  await expect(strip).toBeVisible()
  await expect(page.locator('[data-float]').getByRole('button', { name: 'Set up an AI CLI' })).toBeVisible()
  // 설정에서 열면 설정을 닫고 준비 화면을 연다
  await page.keyboard.press('Meta+Comma')
  await expect(page).toHaveURL(/#\/settings/)
  await expect(strip).toBeVisible()
  await page.getByRole('button', { name: 'Set up', exact: true }).click()
  await expect(page.getByTestId('cli-setup')).toBeVisible()
  await page.getByRole('button', { name: 'Look around first' }).click()
  await expect(page).toHaveURL(/#\/tasks$/)

  await page.keyboard.press('1')
  const step = page.frameLocator('[data-screen="today"] iframe').locator('[data-step="model"]')
  await expect(step).toContainText('Neither Claude Code nor Antigravity is on this computer')
  await step.getByRole('button', { name: 'Set up' }).click()
  await expect(page.getByTestId('cli-setup')).toBeVisible()
})

test('with only the desktop app the card, the strip and Today say the CLI is still needed, and installing goes the same way', async ({ page }) => {
  await page.goto(`${APP}/?seed=desktop#/today`)
  await expect(cli(page, 'claude')).toHaveAttribute('data-desktop', 'true')
  await expect(cli(page, 'claude')).toContainText('CLI not installed')
  await expect(cli(page, 'claude')).toContainText('You have the Claude desktop app, but tting-task-manager works through Claude Code')
  await expect(cli(page, 'claude')).toContainText('curl -fsSL https://claude.ai/install.sh | bash')
  await expect(cli(page, 'agy')).not.toHaveAttribute('data-desktop')
  await expect(cli(page, 'agy')).toContainText('Not installed')

  await page.getByRole('button', { name: 'Look around first' }).click()
  await expect(page.getByText('The Claude desktop app is installed, but Claude Code isn’t, so nothing runs', { exact: false })).toBeVisible()
  const step = page.frameLocator('[data-screen="today"] iframe').locator('[data-step="model"]')
  await expect(step).toContainText('The Claude desktop app is on this computer, but Claude Code isn’t')
  await step.getByRole('button', { name: 'Set up' }).click()

  await cli(page, 'claude').getByRole('button', { name: 'Install', exact: true }).click()
  await expect(cli(page, 'claude')).toHaveAttribute('data-phase', 'login')
  await expect(cli(page, 'claude')).not.toContainText('You have the Claude desktop app')
})

test('a CLI that is installed but signed out only asks for the sign-in', async ({ page }) => {
  await page.goto(`${APP}/?seed=nomodel#/today`)
  await expect(cli(page, 'claude')).toHaveAttribute('data-phase', 'login')
  await cli(page, 'claude').getByRole('button', { name: 'Sign in with your browser' }).click()
  await cli(page, 'claude').getByRole('button', { name: 'Cancel' }).click()
  await expect(cli(page, 'claude').getByRole('button', { name: 'Sign in with your browser' })).toBeVisible()
  await page.getByRole('button', { name: 'Look around first' }).click()
  await expect(page.getByText('Claude Code isn’t signed in, so nothing runs', { exact: false })).toBeVisible()
})

test('with no tasks the Task screen connects services in place and says how far reading has come', async ({ page }) => {
  await page.goto(`${APP}/?seed=empty#/tasks`)
  await expect(guide(page)).toHaveAttribute('data-state', 'connect')
  await expect(guide(page).locator('[data-service]')).toHaveCount(10)
  await expect(guide(page).locator('[data-service]').first()).toContainText('Linear')
  await guide(page).locator('[data-service="linear"]').getByRole('button', { name: 'Connect' }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByRole('checkbox', { name: 'Show as tasks' })).toBeChecked()
  await dialog.getByRole('button', { name: 'Sign in with browser' }).click()
  await expect(page).toHaveURL(/#\/tasks$/)
  await expect(guide(page)).toHaveAttribute('data-state', 'reading')
  const linear = guide(page).locator('[data-task-mcp]').first()
  await expect(linear).toContainText('Linear')
  await expect(guide(page).locator('[data-service="linear"]')).toHaveCount(0)

  // Notion 도 링크를 묻지 않고 바로 읽는다
  await guide(page).locator('[data-service="notion"]').getByRole('button', { name: 'Connect' }).click()
  await dialog.getByRole('button', { name: 'Sign in with browser' }).click()
  await expect(guide(page).locator('[data-task-mcp]', { hasText: 'Notion' })).toContainText('Reading')
  await expect(guide(page).getByRole('button', { name: 'Add file links' })).toHaveCount(0)

  await guide(page).getByRole('button', { name: 'Guide: bring in your tasks' }).click()
  await expect(page).toHaveURL(/#\/help\?doc=get-tasks&tab=docs$/)
})

test('writing the first task swaps the guide for the board', async ({ page }) => {
  await page.goto(`${APP}/?seed=empty#/tasks`)
  await guide(page).getByRole('button', { name: 'Write your first task' }).click()
  const input = page.locator('[data-float] [data-float-composer] [data-rich-input]')
  await expect(input).toBeFocused()
  await input.fill('Draft the launch plan')
  await page.keyboard.press('Enter')
  await expect(guide(page)).toHaveCount(0)
  await expect(page.frameLocator('[data-screen="tasks"] iframe').getByText('Draft the launch plan')).toBeVisible()
})

for (const lang of ['en', 'ja', 'fr'])
  test(`no service name is cut in the guide in the narrowest window (${lang})`, async ({ page }) => {
    await page.setViewportSize({ width: 960, height: 620 })
    await page.goto(`${APP}/?seed=empty&lang=${lang}#/tasks`)
    await expect(guide(page).locator('[data-service="teams"]')).toBeVisible()
    expect(await guide(page).locator('[data-service] label').evaluateAll((els) => els.filter((e) => e.scrollWidth > e.clientWidth).map((e) => e.textContent))).toEqual([])
  })
