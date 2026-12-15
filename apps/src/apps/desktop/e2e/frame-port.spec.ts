import { expect, test } from '@playwright/test'

const SHELL = 'http://127.0.0.1:4801/shell.html?plugin=4802'

test('ES module frames (cross- and same-origin) reach the shell over their own port', async ({ page }) => {
  await page.goto(SHELL)
  for (const name of ['a', 'b', 'same']) {
    const frame = page.frameLocator(`iframe[data-name="${name}"]`)
    await expect(frame.locator('#out')).toHaveText(`${name}:ping`)
  }
})

test('records where WebKit puts the source of a tail-call postMessage', async ({ page }, info) => {
  await page.goto(SHELL)
  await page.waitForFunction(() => Object.keys((window as unknown as { legacy: object }).legacy).length === 2)
  const seen = await page.evaluate(() => (window as unknown as { legacy: Record<string, string> }).legacy)
  info.annotations.push({ type: 'legacy-source', description: JSON.stringify(seen) })
  expect(Object.values(seen).every((s) => s === 'frame' || s === 'shell')).toBe(true)
})
