// 플러그인 · Marketplace: 목록의 표지, 상세의 소개, 설치한 뒤의 온보딩.
import { expect, test, type Locator, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const screen = (page: Page, name: string) => page.locator(`[data-screen="${name}"]`)
const card = (page: Page, id: string) => page.locator(`[data-screen="plugins"] [data-plugin="${id}"]`)
const heads = (at: Locator) => at.locator('h3').allTextContents()
const drawn = (img: Locator) => expect.poll(() => img.evaluate((e: HTMLImageElement) => e.complete && e.naturalWidth > 0)).toBe(true)

for (const scheme of ['light', 'dark'] as const) {
  test(`plugin cards show the ${scheme} cover and stand in one list`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme })
    await page.goto(`${APP}/#/plugins`)
    for (const id of ['daily_article', 'hello']) {
      const cover = card(page, id).locator('img')
      await drawn(cover)
      expect(decodeURIComponent((await cover.getAttribute('src'))!)).toContain(`${id} · cover-${scheme}`)
    }
    await expect(screen(page, 'plugins').getByRole('heading', { name: /Productivity|Developer|Other/ })).toHaveCount(0)
  })
}

test('before installing, the plugin page goes from its screens to how it works', async ({ page }) => {
  await page.goto(`${APP}/#/plugins`)
  await card(page, 'daily_article').click()
  await expect(page).toHaveURL(/#\/plugins\?key=daily_article$/)
  const at = screen(page, 'plugins')
  await expect(at.getByRole('heading', { name: 'Daily Article' })).toBeVisible()
  await expect(at.getByRole('tab')).toHaveCount(0)
  expect(await heads(at)).toEqual(['Why it helps', 'How to use it', 'How it works', 'Information'])

  const shots = at.getByRole('group', { name: 'Screens' })
  await drawn(shots.locator('img').first())
  await shots.getByRole('button', { name: 'Read', exact: true }).click()
  await expect(shots.getByText('A summary and a short read.')).toBeVisible()
  await shots.getByRole('button', { name: 'View larger' }).click()
  const large = page.getByRole('dialog', { name: 'Read' })
  await drawn(large.locator('img'))
  await page.keyboard.press('ArrowRight')
  await expect(page.getByRole('dialog', { name: 'Video' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toHaveCount(0)

  await at.getByRole('button', { name: 'Plugins', exact: true }).click()
  await expect(page).toHaveURL(/#\/plugins$/)
})

test('installing from the list opens the onboarding, and it stays there', async ({ page }) => {
  await page.goto(`${APP}/#/plugins`)
  await card(page, 'daily_article').getByTestId('plugin-install').click()
  await page.getByTestId('plugin-consent-accept').click()
  await expect(page).toHaveURL(/#\/plugins\?key=daily_article$/)
  const at = screen(page, 'plugins')
  const onboarding = at.getByTestId('plugin-onboarding')
  await expect(onboarding.getByRole('listitem')).toHaveCount(3)
  await expect(onboarding.getByRole('listitem').first()).toContainText('Add a blog')
  await drawn(onboarding.locator('img').first())
  await expect(at.getByRole('tab')).toHaveText(['Onboarding', 'About', 'Changes', 'Settings'])

  await at.getByRole('tab', { name: 'About' }).click()
  expect(await heads(at)).toEqual(['Why it helps', 'How it works', "What's inside", 'Information'])

  await at.getByRole('button', { name: 'Plugins', exact: true }).click()
  await expect(card(page, 'daily_article').getByRole('switch')).toBeChecked()
  await card(page, 'daily_article').click()
  await expect(onboarding).toBeVisible()
  await at.getByRole('button', { name: 'Open', exact: true }).click()
  await expect(page).toHaveURL(/#\/plugin\?key=daily_article$/)
})

test('Marketplace items show their pictures, the price and how they work', async ({ page }) => {
  await page.goto(`${APP}/#/market`)
  const at = screen(page, 'market')
  await drawn(at.locator('[data-sku]').first().locator('img').first())
  await expect(at.locator('[data-sku]', { hasText: 'Competitor Price Watch' }).first()).toContainText('50% off')

  await at.locator('[data-sku]', { hasText: 'Weekly Release Briefing' }).first().click()
  await expect(at.getByRole('group', { name: 'Product images' }).getByRole('button', { name: /^\d$/ })).toHaveCount(3)
  expect((await heads(at)).slice(0, 1)).toEqual(['How it works'])
  await expect(at.getByText('2 more')).toBeVisible()
  await expect(at.getByText('Collect releases')).toBeVisible()
  await expect(at.getByText('About 1 min a run')).toBeVisible()

  await at.getByRole('button', { name: 'Marketplace', exact: true }).click()
  await at.locator('[data-sku]', { hasText: 'Year-End Tax Helper' }).first().click()
  await expect(at.getByRole('group', { name: 'Product images' }).getByRole('button', { name: 'View larger' })).toHaveCount(3)
  await expect(at.getByText('What should I do before December 31?')).toBeVisible()
})

test('an item without a picture shows its name instead', async ({ page }) => {
  await page.goto(`${APP}/#/market`)
  const at = screen(page, 'market')
  const tile = at.locator('[data-sku]', { hasText: 'Meeting Notes Formatter' }).first()
  await expect(tile.locator('img')).toHaveCount(0)
  await expect(tile.getByText('Meeting Notes Formatter')).toHaveCount(2)
  await tile.click()
  await expect(at.getByRole('heading', { name: 'Meeting Notes Formatter' }).first()).toBeVisible()
})

test('a new plugin version is told, shows every change since the version in use, and updates only when pressed', async ({ page }) => {
  await page.goto(`${APP}/?seed=plugin-update#/plugins`)
  const at = screen(page, 'plugins')
  await expect(card(page, 'daily_article').getByText('Update available')).toBeVisible()
  await expect(card(page, 'hello').getByText('Update available')).toHaveCount(0)

  await page.getByRole('button', { name: /^Notifications/ }).click()
  await page.getByText('Daily Article 0.3.2 is out. See what changed.').click()
  await expect(page).toHaveURL(/#\/plugins\?key=daily_article&tab=changes$/)
  await expect(at.getByRole('tab', { name: 'Changes' })).toHaveAttribute('aria-selected', 'true')
  await expect(at.getByText('Version 0.3.2 is out')).toBeVisible()
  const changes = at.getByTestId('plugin-changes')
  await expect(changes.getByRole('heading')).toHaveText(['0.4.0', '0.3.2', '0.3.1', '0.3.0', '0.2.2', '0.1.0'])
  const row = (v: string) => changes.locator(`[data-version="${v}"]`)
  for (const v of ['0.3.2', '0.3.1', '0.3.0']) await expect(row(v).getByText('New', { exact: true })).toBeVisible()
  await expect(row('0.4.0').getByText('Needs app 9.0.0+')).toBeVisible()
  await expect(row('0.4.0').getByText('New', { exact: true })).toHaveCount(0)
  await expect(row('0.2.2').getByText('In use')).toBeVisible()
  await expect(row('0.1.0')).toContainText('No changes were written for this version.')

  const update = at.getByTestId('plugin-update')
  await update.click()
  await expect(update).toHaveText('Retry')
  await expect(at.getByRole('alert')).toContainText('Could not update. Could not download')
  await expect(row('0.2.2').getByText('In use')).toBeVisible()

  await update.click()
  await page.getByTestId('plugin-consent-accept').click()
  await expect(update).toHaveCount(0)
  await expect(row('0.3.2').getByText('In use')).toBeVisible()
  await expect(changes.getByText('New', { exact: true })).toHaveCount(0)
})

test('the changes open from the update notice on the plugin page, and an installed plugin always has them', async ({ page }) => {
  await page.goto(`${APP}/?seed=plugin-update#/plugins?key=daily_article`)
  const at = screen(page, 'plugins')
  await expect(at.getByTestId('plugin-onboarding')).toBeVisible()
  const see = at.getByRole('status').getByRole('button', { name: 'Changes' })
  await see.click()
  await expect(at.getByTestId('plugin-changes')).toBeVisible()
  await expect(see).toHaveCount(0)

  await page.goto(`${APP}/?seed=plugin-update#/plugins?key=hello&tab=changes`)
  await expect(at.getByTestId('plugin-changes').getByRole('heading')).toHaveText(['0.1.1', '0.1.0'])
  await expect(at.getByTestId('plugin-update')).toHaveCount(0)
})
