// Run 의 결과 카드: 새 결과는 기록 끝에 펼쳐 있고, 다시 시키면 나온 자리에 한 줄로 접힌다 (TNG-5582)
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const result = (page: Page) => page.getByTestId('run-result')
const past = (page: Page) => page.getByTestId('past-result')
const ask = async (page: Page, text: string) => {
  await page.getByTestId('run-composer').locator('[data-rich-input]').click()
  await page.keyboard.type(text)
  await page.keyboard.press('Enter')
}

test.beforeEach(async ({ page }) => page.setViewportSize({ width: 1440, height: 900 }))

test('a result folds into one line where it came out once the Run works again', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1001&run=R4002`)
  await expect(result(page)).toContainText('Billing report Slack message')
  await expect(result(page)).toContainText('impressions 1,204,331')
  await expect(result(page)).not.toContainText('still need to confirm')
  await expect(page.getByRole('button', { name: 'Answer' })).toBeVisible()
  await expect(past(page)).toHaveCount(0)

  await ask(page, 'Add the channel name')
  const line = past(page).getByRole('button')
  await expect(line).toHaveText(/^Earlier result.*Billing report Slack message.*\d\d:\d\d$/)
  await expect(result(page)).toHaveCount(0)
  const said = page.getByText('Add the channel name', { exact: true })
  await expect(said).toBeVisible()
  expect((await past(page).boundingBox())!.y).toBeLessThan((await said.boundingBox())!.y)

  await line.click()
  await expect(result(page)).toContainText('impressions 1,204,331')
  await expect(past(page)).toContainText('Should the report list only the top 5 advertisers')
  await expect(page.getByRole('button', { name: 'Answer' })).toHaveCount(0)
})

test('a summary is drawn as Markdown and its first line names the folded result', async ({ page }) => {
  await page.goto(`${APP}/#/rooms?task=%23T1002&run=R4003`)
  await page.getByText('Transcript', { exact: true }).click()
  await expect(result(page).locator('strong')).toHaveText('two versions')
  await ask(page, 'Use the second one')
  await expect(past(page).getByRole('button')).toContainText('Made two versions of the conversion rate card.')
})
