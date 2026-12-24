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
  const wiki = page.locator('[data-connection]', { hasText: 'Design wiki' })
  await expect(wiki).toBeVisible()
  // 읽기 · 쓰기 권한을 함께 받아 쓰기가 켜진 채로 시작한다
  await expect(wiki.getByRole('switch')).toBeChecked()
})

test('a new connection starts as a Task MCP with writing on, unless a box is cleared', async ({ page }) => {
  const dialog = await open(page, 'linear', 'Connect Linear')
  const task = dialog.getByRole('checkbox', { name: 'Show as tasks' })
  const write = dialog.getByRole('checkbox', { name: 'Allow writing' })
  await expect(task).toBeChecked()
  await expect(write).toBeChecked()
  await dialog.getByLabel('Connection name').fill('Both on')
  await dialog.getByRole('button', { name: 'Sign in with browser' }).click()
  const both = page.locator('[data-connection]', { hasText: 'Both on' })
  await expect(both).toContainText('Task MCP')
  await expect(both.getByRole('switch')).toBeChecked()

  await service(page, 'linear').getByRole('button').click()
  await task.click()
  await write.click()
  await dialog.getByLabel('Connection name').fill('Both off')
  await dialog.getByRole('button', { name: 'Sign in with browser' }).click()
  const none = page.locator('[data-connection]', { hasText: 'Both off' })
  await expect(none).toBeVisible()
  await expect(none).not.toContainText('Task MCP')
  await expect(none.getByRole('switch')).not.toBeChecked()
})

test('Notion starts on and reads without asking for a link, and a calendar has no task box', async ({ page }) => {
  const dialog = await open(page, 'notion', 'Connect Notion')
  await dialog.getByLabel('Connection name').fill('Design wiki')
  await dialog.getByRole('button', { name: 'Sign in with browser' }).click()
  const wiki = page.locator('[data-task-mcp]', { hasText: 'Design wiki' })
  await expect(wiki.getByRole('switch')).toBeChecked()
  await expect(wiki).toContainText('Reading')
  await expect(wiki.getByRole('button', { name: 'Add file links' })).toHaveCount(0)

  await service(page, 'naver.calendar').getByRole('button').click()
  const calendar = page.getByRole('dialog', { name: 'Connect Naver Calendar' })
  await expect(calendar.getByRole('checkbox')).toHaveCount(1)
  await expect(calendar.getByRole('checkbox', { name: 'Edit calendar' })).toBeChecked()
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

test('a service that does not take a browser sign-in yet has nothing to press', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  await expect(service(page, 'microsoft')).toContainText('Browser sign-in is not supported yet')
  await expect(service(page, 'microsoft').getByRole('button')).toHaveCount(0)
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

  // 이미 있는 계정은 줄을 더하지 않고 그 연결의 로그인만 새로 한다
  await naver.getByRole('button', { name: 'Add account' }).click()
  await dialog.getByLabel('Email address').fill('team@naver.com')
  await dialog.getByLabel('Password').fill('not-a-real-password')
  await dialog.getByRole('button', { name: 'Check & save' }).click()
  await expect(page.getByText('Naver Email was already connected, so only the sign-in was renewed: team@naver.com')).toBeVisible()
  await expect(page.locator('[data-connection]', { hasText: 'Naver Email' })).toHaveCount(3)
})

test('Naver mail and calendar ask for the email address, and another CalDAV server asks for a username', async ({ page }) => {
  for (const [id, name] of [
    ['naver.mail', 'Connect Naver Email'],
    ['naver.calendar', 'Connect Naver Calendar'],
  ] as const) {
    const dialog = await open(page, id, name)
    await expect(dialog.getByLabel('Email address')).toHaveAttribute('placeholder', 'name@naver.com')
    await page.keyboard.press('Escape')
  }
  const other = await open(page, 'caldav.calendar', 'Connect Other CalDAV server')
  await expect(other.getByLabel('Username')).toBeVisible()
  await expect(other.getByLabel('Email address')).toHaveCount(0)
})

test('Naver mail and calendar say where in Naver ID the app password is made, and other services keep the shared step', async ({ page }) => {
  const NAVER = 'In Naver ID, open “Security”, then “Manage 2-Step Verification”. Generate a password under “Application Password” and enter it below.'
  const SHARED = 'Create an app password and enter it below.'
  // 바깥 페이지는 열지 않고 주소만 적어 둔다
  await page.addInitScript(() => {
    const w = window as unknown as { opened: string[] }
    w.opened = []
    window.open = (url) => (w.opened.push(String(url)), null)
  })
  for (const [id, name] of [
    ['naver.mail', 'Connect Naver Email'],
    ['naver.calendar', 'Connect Naver Calendar'],
  ] as const) {
    const dialog = await open(page, id, name)
    const last = dialog.getByRole('listitem').last()
    await expect(last).toContainText(NAVER)
    await expect(dialog).not.toContainText(SHARED)
    await last.getByRole('button').click()
    expect(await page.evaluate(() => (window as unknown as { opened: string[] }).opened.at(-1))).toBe('https://nid.naver.com/user2/help/myInfoV2?m=viewSecurity')
    await page.keyboard.press('Escape')
  }

  // 메일 창에서 주소로 서비스를 바꾸면 안내도 그 서비스의 것으로 바뀐다
  const mail = await open(page, 'mail', 'Connect Email')
  const address = mail.getByLabel('Email address')
  await address.fill('alex@naver.com')
  await expect(mail.getByRole('listitem').last()).toContainText(NAVER)
  await address.fill('alex@gmail.com')
  await expect(mail.getByRole('listitem').last()).toContainText(SHARED)
  await expect(mail).not.toContainText('Naver ID')
})

test('Google Calendar shows where its secret address is', async ({ page }) => {
  const dialog = await open(page, 'google.calendar', 'Connect Google Calendar')
  await expect(dialog.getByRole('listitem')).toHaveCount(2)
  const shot = dialog.getByRole('img', { name: /Secret address in iCal format/ })
  await expect(shot).toBeVisible()
  expect(await shot.evaluate((i: HTMLImageElement) => i.naturalWidth)).toBeGreaterThan(0)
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
  const icloud = page.locator('[data-connection]', { hasText: 'iCloud Mail' })
  await expect(icloud).toContainText('imap.mail.me.com:993')
  await expect(icloud.getByRole('switch', { name: 'Send mail' })).toBeChecked()
})

test('changing a mail password keeps the address and servers', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  await page.locator('[data-connection="naver_app_password"]').getByRole('button', { name: 'Menu' }).click()
  await page.getByRole('menuitem', { name: 'Change…' }).click()
  const dialog = page.getByRole('dialog', { name: 'Connect Naver Email' })
  await expect(dialog.getByLabel('Email address')).toHaveValue('alex')
  await expect(dialog.getByLabel('Incoming server (IMAP)')).toHaveValue('imap.naver.com:993')
  await expect(dialog.getByRole('combobox')).toHaveCount(0)
  await expect(dialog.getByRole('checkbox')).toHaveCount(0)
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
  // CLI 가 불러오지 않는 서버는 맨 뒤에 흐리게, 로그인 단추 없이
  await expect(design.locator('[data-mcp]')).toHaveText([/^Slack.*Sign-in needed/, /^Figma.*Not loaded by the CLI(?!.*Sign)/])
  await cli('claude').locator('[data-mcp="claude:claude_ai_Linear"]').click()
  await expect(page.getByTestId('skills-detail')).toContainText('claude.ai Linear')
  await page.getByTestId('nav-back').click()
  await expect(head).toHaveAttribute('aria-expanded', 'true')
})

test('a CLI server that needs a sign-in or does not connect is fixed from its row, in the last section', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  await expect(page.getByRole('heading', { level: 2 }).last()).toHaveText('MCP connected to your CLIs')
  const cli = page.locator('[data-cli-mcp="claude"]')
  await cli.getByRole('button', { name: /^Claude/ }).click()
  await expect(cli.getByRole('button', { name: /^Claude/ })).toContainText('Not connected 1')

  const github = cli.locator('[data-mcp="claude:github"]')
  await expect(github.locator('[data-mcp-issue]')).toHaveText('Connection closed: github-mcp-server exited with code 1')
  await github.getByRole('button', { name: 'Reconnect' }).click()
  await expect(page.getByText('github is connected')).toBeVisible()
  await expect(github).not.toContainText('Not connected')
  await expect(github.locator('[data-mcp-issue]')).toHaveCount(0)

  const design = cli.locator('[data-cli-plugin="design"]')
  await design.getByRole('button', { name: /^Plugin design/ }).click()
  const slack = design.locator('[data-mcp="claude:plugin_design_slack"]')
  await slack.getByRole('button', { name: 'Sign in' }).click()
  await expect(slack).toContainText('Signing in in the browser')
  await expect(slack.getByRole('button', { name: 'Open browser' })).toBeVisible()
  await expect(page.getByText('Signed in to Slack')).toBeVisible()
  await expect(slack).not.toContainText('Sign-in needed')
  await expect(slack.getByRole('button', { name: 'Sign in' })).toHaveCount(0)
  // 줄 안의 단추는 서버 상세로 넘어가지 않는다
  await expect(page).toHaveURL(/tab=connections/)

  const check = cli.locator('[data-mcp-check="claude"]')
  await check.getByRole('button', { name: 'Check status' }).click()
  await expect(check).toContainText('Checking')
  await expect(check).toContainText('Checked')
})

test('a sign-in can be cancelled while the browser is open', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  const cli = page.locator('[data-cli-mcp="claude"]')
  await cli.getByRole('button', { name: /^Claude/ }).click()
  await cli.locator('[data-cli-plugin="design"]').getByRole('button', { name: /^Plugin design/ }).click()
  await cli.locator('[data-mcp="claude:plugin_design_slack"]').click()
  const detail = page.getByTestId('skills-detail')
  await detail.getByRole('button', { name: 'Sign in' }).click()
  await expect(detail).toContainText('Signing in in the browser')
  await detail.getByRole('button', { name: 'Cancel' }).click()
  await expect(detail.getByRole('button', { name: 'Sign in' })).toBeVisible()
  await expect(detail).toContainText('Sign-in needed')
})

test('a service whose browser sign-in is still open says so on its row, and the sign-in can be reopened or cancelled', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  const trello = service(page, 'trello')
  await expect(trello.getByRole('status', { name: 'Waiting for sign-in in your browser' })).toBeVisible()
  await expect(trello.getByRole('button', { name: 'Open browser again' })).toBeVisible()
  await expect(trello.getByRole('button', { name: 'Add account' })).toHaveCount(0)
  // 기다리는 것이 없는 서비스는 그대로다
  await expect(service(page, 'notion').getByRole('status')).toHaveCount(0)
  await expect(service(page, 'notion').getByRole('button', { name: 'Add account' })).toBeVisible()

  await trello.getByRole('button', { name: 'Cancel' }).click()
  await expect(trello.getByRole('status')).toHaveCount(0)
  await expect(trello.getByRole('button', { name: 'Add account' })).toBeVisible()
})

test('reconnecting waits on that connection row until the sign-in is done, apart from adding an account', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=connections`)
  const linear = page.locator('[data-connection="linear_browser"]')
  const waiting = linear.getByRole('status', { name: 'Waiting for sign-in in your browser' })
  await expect(linear).toContainText('Sign in again')
  await linear.getByRole('button', { name: 'Reconnect' }).click()
  await expect(waiting).toBeVisible()
  await expect(linear.getByRole('button', { name: 'Reconnect' })).toHaveCount(0)
  await expect(linear.getByRole('button', { name: 'Open browser again' })).toBeVisible()
  await expect(service(page, 'linear').getByRole('button', { name: 'Add account' })).toBeVisible()
  // 브라우저에서 마치면 기다리는 상태가 사라지고 연결이 살아난다
  await expect(waiting).toHaveCount(0)
  await expect(linear).not.toContainText('Sign in again')
  await expect(linear.getByRole('button', { name: 'Reconnect' })).toHaveCount(0)
})

test('the tting sign-in button shows progress until the browser opens, then the row waits until the sign-in ends', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=account`)
  await page.getByRole('button', { name: 'Sign out' }).click()
  const signIn = page.getByRole('button', { name: 'Sign in to tting' })
  const waiting = page.getByRole('status', { name: 'Waiting for sign-in in your browser' })

  await expect(page.getByText('Signed out', { exact: true })).toBeVisible()
  await signIn.click()
  await expect(page.locator('button:disabled', { hasText: 'Opening browser…' })).toBeVisible()
  await expect(waiting).toBeVisible()
  await expect(page.getByText('Signed out', { exact: true })).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Open browser again' })).toBeVisible()
  await page.getByRole('button', { name: 'Cancel' }).click()
  await expect(signIn).toBeEnabled()
  await expect(waiting).toHaveCount(0)

  // 다시 시작해 브라우저에서 마치면 기다리는 상태가 사라지고 로그인된다
  await signIn.click()
  await expect(waiting).toBeVisible()
  await expect(page.getByRole('button', { name: 'Sign out' })).toBeVisible()
  await expect(waiting).toHaveCount(0)
})

test('a sign-in that failed says why on its row and offers to try again, until the next try', async ({ page }) => {
  await page.goto(`${APP}/?seed=loginfail#/settings?tab=connections`)
  // 새 계정을 더하다 실패한 서비스 줄
  const notion = service(page, 'notion')
  await expect(notion.getByRole('alert')).toContainText('Could not tell who signed in to Notion.')
  await expect(notion.getByRole('button', { name: 'Add account' })).toHaveCount(0)
  // 다시 잇다 실패한 연결 줄
  const linear = page.locator('[data-connection="linear_browser"]')
  await expect(linear.getByRole('alert')).toContainText('Sign-in was not finished in the browser, so the app stopped waiting.')
  // 실패가 없는 줄은 그대로다
  await expect(service(page, 'trello').getByRole('alert')).toHaveCount(0)
  await expect(service(page, 'linear').getByRole('alert')).toHaveCount(0)
  await expect(service(page, 'linear').getByRole('button', { name: 'Add account' })).toBeVisible()

  // 다시 시도하면 지난 이유는 없고 그 줄이 기다린다
  await linear.getByRole('button', { name: 'Retry' }).click()
  await expect(linear.getByRole('status', { name: 'Waiting for sign-in in your browser' })).toBeVisible()
  await expect(linear.getByRole('alert')).toHaveCount(0)

  await notion.getByRole('button', { name: 'Retry' }).click()
  const dialog = page.getByRole('dialog', { name: 'Connect Notion' })
  await dialog.getByRole('button', { name: 'Sign in with browser' }).click()
  await expect(notion.getByRole('alert')).toHaveCount(0)
  await expect(notion.getByRole('button', { name: 'Retry' })).toHaveCount(0)
})

test('the task guide shows a failed sign-in on that service row', async ({ page }) => {
  await page.goto(`${APP}/?seed=guidefail#/tasks`)
  const guide = page.getByTestId('tasks-guide')
  await expect(guide).toBeVisible()
  const notion = guide.locator('[data-service="notion"]')
  await expect(notion.getByRole('alert')).toContainText('Could not tell who signed in to Notion.')
  await expect(notion.getByRole('button', { name: 'Retry' })).toBeVisible()
  await expect(guide.locator('[data-service="trello"]').getByRole('alert')).toHaveCount(0)
})
