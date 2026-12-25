import { expect, test } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'

test('the heading counts my turn and work, lists the five most urgent, and opens the room of a row', async ({ page }) => {
  await page.goto(`${APP}/#/note`)
  const button = page.getByTestId('live-work')
  await expect(button).toHaveText('My turn 10Work 3')
  await button.click()
  const list = page.getByTestId('live-work-list')
  await expect(list.locator('[data-live]')).toHaveCount(5)
  await expect(list.getByText(/^Next · /)).toContainText('Weekly billing summary')
  // 내 차례가 먼저, 도는 일이 뒤
  await expect(list.locator('[data-live]').first()).toHaveAttribute('data-live', 'approval')
  await expect(list.locator('[data-live]').last()).toHaveAttribute('data-live', 'working')
  await expect(list.getByRole('button').filter({ has: page.locator('[data-live="working"]') }).first()).toContainText(/Scheduled job|Collection|Run/)
  await list.locator('[data-live="approval"]').click()
  await expect(page).toHaveURL(/#\/rooms\?task=%23T1001/)
  await expect(list).toBeHidden()
})

test('the automations button under the list opens the schedules', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  await page.getByTestId('live-work').click()
  await expect(page.getByTestId('live-work-list').locator('[data-live]')).toHaveCount(5)
  await page.getByTestId('live-work-list').getByRole('button', { name: 'Automations' }).click()
  await expect(page).toHaveURL(/#\/trigger\?tab=scheduler/)
})

test('a usage ring opens on hover, stays while the pointer is on the card, and closes when it leaves', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  const rings = page.getByTestId('usage-rings')
  await expect(rings.locator('[data-usage]')).toHaveCount(3)
  await expect(rings.locator('[data-usage="grok"]')).toHaveCount(0)
  const claude = rings.locator('[data-usage="claude"]')
  // 한도 셋(42 · 71 · 93) 가운데 가장 많이 쓴 둘만, 바깥이 가장 많이 쓴 것
  const drawn = claude.locator('svg circle[data-level]')
  await expect(drawn).toHaveCount(2)
  await expect(drawn.first()).toHaveAttribute('data-level', 'warn')
  await expect(drawn.last()).toHaveAttribute('data-level', 'normal')
  const card = page.getByTestId('usage-popover')
  await expect(card).toHaveCount(0)
  const now = Date.now()
  await claude.getByRole('button').first().hover()
  await expect(card).toBeVisible()
  // 다른 아이콘 단추처럼 이름표(툴팁)도 뜬다
  await expect(page.getByRole('tooltip')).toHaveText('Claude Code usage 93%')
  await expect(card).toContainText('Claude Code')
  await expect(card).toContainText('Primary account alex@acme.example')
  await expect(card.getByRole('progressbar')).toHaveCount(3)
  await expect(card.locator('[data-level="warn"]')).toHaveCount(1)
  await expect(card).toContainText('Today $3.10 · Chats 7 · Runs 4')
  // 읽은 지 30분 된 자료라 펼치면서 새로 읽는다: 읽은 시각이 지금으로 바뀐다
  const clock = (d: Date) => `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
  await expect(card.getByTestId('usage-as-of')).toHaveText(new RegExp(`^Usage as of (${clock(new Date(now))}|${clock(new Date(now + 60_000))})$`))
  await card.getByText('Opus weekly').hover()
  await page.waitForTimeout(300)
  await expect(card).toBeVisible()
  // 고리를 벗어나면 이름표는 바로 닫힌다 (옆 단추를 가리지 않는다)
  await expect(page.getByRole('tooltip')).toHaveCount(0)
  await page.mouse.move(300, 500)
  await expect(card).toHaveCount(0)
})

test('a usage ring opens on keyboard focus and Model settings is reachable with Tab', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  const claude = page.locator('[data-usage="claude"]')
  await claude.getByRole('button').first().focus()
  const card = page.getByTestId('usage-popover')
  await expect(card).toBeVisible()
  // WebKit 은 ⌥Tab 이어야 단추로 초점이 간다
  await page.keyboard.press('Alt+Tab')
  await expect(card.getByRole('button', { name: 'Model settings' })).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/#\/settings\?tab=models/)
  await expect(card).toHaveCount(0)
})

test('an update waiting for a restart sits right of the bell and restarts into the new version', async ({ page }) => {
  await page.goto(`${APP}/?update=ready#/tasks`)
  const pill = page.getByTestId('update')
  await expect(pill).toHaveText('Update')
  await expect(pill).toHaveAttribute('data-update', 'ready')
  const bell = (await page.getByTestId('notices').boundingBox())!
  const box = (await pill.boundingBox())!
  expect(box.x).toBeGreaterThanOrEqual(bell.x + bell.width)
  await pill.click()
  const card = page.getByTestId('update-card')
  await expect(card).toContainText('tting-task-manager 0.1.50 is ready. Restart to start using it.')
  await expect(card).toContainText('Current version 0.1.49')
  await expect(card.getByTestId('update-keeps')).toHaveText(/^\d+ answers? in progress keeps? going while the app restarts\.$/)
  await expect(card.getByTestId('update-interrupts')).toHaveText(/^\d+ tasks? in progress will be interrupted\.$/)
  await card.getByTestId('update-restart').click()
  await expect(pill).toHaveCount(0)
})

test('a download shows its percent, and a failed one is retried from the card', async ({ page }) => {
  await page.goto(`${APP}/?update=downloading#/today`)
  const pill = page.getByTestId('update')
  await expect(pill).toHaveText('Update 42%')
  await pill.click()
  const card = page.getByTestId('update-card')
  await expect(card).toContainText('Downloading tting-task-manager 0.1.50…')
  await expect(card.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '42')
  await expect(card.getByTestId('update-restart')).toHaveCount(0)

  await page.goto(`${APP}/?update=failed#/today`)
  await expect(pill).toHaveAttribute('data-update', 'failed')
  await pill.click()
  await expect(card).toContainText("Couldn't download tting-task-manager 0.1.50.")
  await expect(card).toContainText('connection reset')
  await card.getByTestId('update-retry').click()
  await expect(pill).toHaveAttribute('data-update', 'ready')
  await expect(card.getByTestId('update-restart')).toBeVisible()
})

test('there is no update button while the app is up to date', async ({ page }) => {
  await page.goto(`${APP}/#/tasks`)
  await expect(page.getByTestId('notices')).toBeVisible()
  await expect(page.getByTestId('update')).toHaveCount(0)
})

test('a failed check is reported under the heading only after it fails again', async ({ page }) => {
  await page.goto(`${APP}/?doctor=fail#/today`)
  const strip = page.getByText('1 check failed — Slack auth')
  await expect(page.getByTestId('notices')).toBeVisible()
  await expect(strip).toHaveCount(0)
  await expect(strip).toBeVisible()
  await page.getByRole('button', { name: 'Details' }).click()
  await expect(page).toHaveURL(/#\/settings\?tab=diagnostics/)
})
