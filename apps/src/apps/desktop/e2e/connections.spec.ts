import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const service = (page: Page, id: string) => page.locator(`[data-service="${id}"]`)
const open = async (page: Page, id: string, name: string) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  await service(page, id).getByRole('button').click()
  return page.getByRole('dialog', { name })
}

test('a service is connected by signing in with the browser, with no keys to paste', async ({ page }) => {
  const dialog = await open(page, 'notion', 'Connect Notion')
  await expect(dialog.getByRole('textbox')).toHaveCount(2)
  await expect(dialog).not.toContainText(/client|api key|token/i)
  await dialog.getByLabel('Connection name').fill('Design wiki')
  await dialog.getByRole('button', { name: 'Sign in with browser' }).click()
  await expect(page.getByText('Finish signing in in your browser.')).toBeVisible()
  await expect(page.locator('[data-connection]', { hasText: 'Design wiki' })).toBeVisible()
})

test('GitHub shows a code to enter in the browser and closes it when the sign-in is done', async ({ page }) => {
  const dialog = await open(page, 'github', 'Connect GitHub')
  await dialog.getByRole('button', { name: 'Sign in with browser' }).click()
  const code = page.getByRole('dialog', { name: 'Enter this code' })
  await expect(code).toContainText('WDJB-MJH7')
  await expect(code.getByRole('button', { name: 'Open page' })).toBeVisible()
  await expect(code).toHaveCount(0)
  await expect(page.locator('[data-connection]', { hasText: 'GitHub' })).toBeVisible()
})

test('services that do not take a browser sign-in yet have nothing to press', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  for (const id of ['slack', 'figma', 'microsoft']) {
    await expect(service(page, id)).toContainText('Browser sign-in is not supported yet')
    await expect(service(page, id).getByRole('button')).toHaveCount(0)
  }
})

test('mail and calendar are listed by service and product, and each one takes more accounts', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  await expect(service(page, 'google.mail')).toContainText('Google Gmail')
  await expect(service(page, 'google.calendar')).toContainText('Google Calendar')
  await expect(service(page, 'naver.calendar')).toContainText('Naver Calendar')
  const naver = service(page, 'naver.mail')
  await expect(naver).toContainText('Naver Email2alex · imap.naver.com, shop · imap.naver.com')

  await naver.getByRole('button', { name: 'Add account' }).click()
  const dialog = page.getByRole('dialog', { name: 'Connect Naver Email' })
  await dialog.getByLabel('Email address').fill('team@naver.com')
  await dialog.getByLabel('Password').fill('not-a-real-password')
  await dialog.getByRole('button', { name: 'Check & save' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(naver).toContainText('Naver Email3')
  await expect(page.locator('[data-connection]', { hasText: 'Naver Email' })).toHaveCount(3)
  await expect(naver.getByRole('button', { name: 'Add account' })).toBeEnabled()
})

test('mail fills in the servers from the address', async ({ page }) => {
  const dialog = await open(page, 'mail', 'Connect Email')
  const incoming = dialog.getByLabel('Incoming server (IMAP)')
  const outgoing = dialog.getByLabel('Outgoing server (SMTP)')
  const address = dialog.getByLabel('Email address')
  await expect(incoming).toHaveValue('')

  await address.fill('alex@naver.com')
  await expect(dialog.getByRole('combobox', { name: 'Mail service' })).toHaveText('Naver Email')
  await expect(incoming).toHaveValue('imap.naver.com:993')
  await expect(outgoing).toHaveValue('smtp.naver.com:465')

  await address.fill('alex@acme.test')
  await address.blur()
  await expect(dialog.getByRole('combobox', { name: 'Mail service' })).toHaveText('Other mail server')
  await expect(incoming).toHaveValue('')

  await dialog.getByRole('combobox', { name: 'Mail service' }).click()
  await page.getByRole('option', { name: 'iCloud Mail' }).click()
  await expect(outgoing).toHaveValue('smtp.mail.me.com:587')
  await expect(dialog).toContainText('Create an app password')
  await expect(dialog.getByRole('button', { name: 'Check & save' })).toBeDisabled()
  await dialog.getByLabel('Password').fill('not-a-real-password')
  await dialog.getByRole('button', { name: 'Check & save' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(page.locator('[data-connection]', { hasText: 'iCloud Mail' })).toContainText('imap.mail.me.com:993')
})

test('changing a mail password keeps the address and servers', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  await page.locator('[data-connection="naver_app_password"]').getByRole('button', { name: 'Menu' }).click()
  await page.getByRole('menuitem', { name: 'Change…' }).click()
  const dialog = page.getByRole('dialog', { name: 'Connect Naver Email' })
  await expect(dialog.getByLabel('Email address')).toHaveValue('alex')
  await expect(dialog.getByLabel('Incoming server (IMAP)')).toHaveValue('imap.naver.com:993')
  await expect(dialog.getByRole('combobox')).toHaveCount(0)
})

test('the MCP servers of each CLI are listed, folded at first, and open in detail', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  const cli = (id: string) => page.locator(`[data-cli-mcp="${id}"]`)
  await expect(page.locator('[data-cli-mcp]')).toHaveCount(2)
  await expect(cli('agy')).toContainText('notion · playwright')
  await expect(page.locator('[data-mcp]')).toHaveCount(0)
  const head = cli('claude').getByRole('button', { name: /^Claude/ })
  await head.click()
  // 기록에만 남은 sentry 는 연결된 것이 아니고, 꺼 둔 것은 맨 뒤에 온다
  await expect(cli('claude').locator('[data-mcp]')).toHaveText([/^claude\.ai Linear.*mcp\.linear\.app/, /^github/, /^db-readonly.*Off/])
  // 플러그인이 넣은 서버는 플러그인별로 접혀 있다
  const design = cli('claude').locator('[data-cli-plugin="design"]')
  await expect(design).toContainText('2 · Sign-in needed 1')
  await design.getByRole('button', { name: /^Plugin design/ }).click()
  await expect(design.locator('[data-mcp]')).toHaveText([/^Figma(?!.*Sign-in)/, /^Slack.*Sign-in needed/])
  await cli('claude').locator('[data-mcp="claude:claude_ai_Linear"]').click()
  await expect(page.getByTestId('skills-detail')).toContainText('claude.ai Linear')
  await page.getByTestId('nav-back').click()
  await expect(head).toHaveAttribute('aria-expanded', 'true')
})
