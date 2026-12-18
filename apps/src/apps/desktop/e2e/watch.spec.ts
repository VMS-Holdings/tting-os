import { expect, test } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'

test('picking a task fills the watch address with its source link, and a typed address is kept', async ({ page }) => {
  await page.goto(`${APP}/#/trigger`)
  const frame = page.frameLocator('[data-screen="trigger"] iframe')
  await frame.getByRole('button', { name: 'Add watch' }).click()
  const dialog = frame.getByRole('dialog', { name: 'Add watch' })
  const url = dialog.getByLabel('URL', { exact: true })
  const add = dialog.getByRole('button', { name: 'Add', exact: true })
  const pick = async (name: RegExp) => {
    await dialog.getByRole('combobox', { name: 'Task' }).click()
    await frame.getByRole('option', { name }).click()
  }

  await pick(/Conversion pixel fires twice/)
  await expect(url).toHaveValue('https://github.com/acme/web/pull/1882')
  // 원문 주소가 없는 할 일: 앞서 채운 주소를 비우고 직접 적게 둔다
  await pick(/Campaign dashboard mockup/)
  await expect(url).toHaveValue('')
  await expect(add).toBeDisabled()
  // 직접 적은 주소는 다른 할 일을 골라도 그대로다
  await url.fill('https://example.com/thread/7')
  await pick(/Conversion pixel fires twice/)
  await expect(url).toHaveValue('https://example.com/thread/7')

  await url.fill('')
  await pick(/Automate ad billing report/)
  await expect(url).toHaveValue('https://linear.app/acme/issue/ADS-412')
  await add.click()
  await expect(dialog).toHaveCount(0)
  await expect(frame.locator('[data-row]', { hasText: 'Automate ad billing report' })).toContainText('#T1001 · Linear')
})
