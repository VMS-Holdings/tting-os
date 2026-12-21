import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const ask = (page: Page) => page.getByRole('alertdialog', { name: 'Share how you use the app?' })
const share = (page: Page) => page.getByRole('switch', { name: 'Share usage' })
const toGeneral = (page: Page) => page.evaluate(() => (window.location.hash = '#/settings?tab=general'))

test('the first start asks before anything else, and only an answer closes it', async ({ page }) => {
  await page.goto(`${APP}/?usage=ask&tour=0#/today`)
  await expect(ask(page)).toBeVisible()
  await expect(ask(page)).toContainText('Google Analytics')
  await expect(ask(page)).toContainText('What is never sent')
  await expect(page.getByText('Gather tasks, hand them over, answer')).toHaveCount(0)
  await page.keyboard.press('Escape')
  await page.mouse.click(5, 5)
  await expect(ask(page)).toBeVisible()
  await ask(page).getByRole('button', { name: 'Keep private' }).click()
  await expect(ask(page)).toHaveCount(0)
  await expect(page.getByText('Gather tasks, hand them over, answer')).toBeVisible()
})

test('the answer shows in Settings, where it can be changed', async ({ page }) => {
  await page.goto(`${APP}/?usage=ask#/today`)
  await ask(page).getByRole('button', { name: 'Share', exact: true }).click()
  await expect(ask(page)).toHaveCount(0)
  await toGeneral(page)
  await expect(share(page)).toBeChecked()
  await share(page).click()
  await expect(share(page)).not.toBeChecked()
})

test('someone who has answered is not asked again', async ({ page }) => {
  await page.goto(`${APP}/#/settings?tab=general`)
  await expect(share(page)).not.toBeChecked()
  await expect(ask(page)).toHaveCount(0)
})
