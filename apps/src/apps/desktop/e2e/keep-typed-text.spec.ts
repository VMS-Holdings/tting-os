import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'

async function open(page: Page, hash: string) {
  await page.goto(`${APP}/#/${hash}`)
}

test('a message draft stays when a run is opened and closed', async ({ page }) => {
  await open(page, 'rooms?task=%23T1001')
  const chat = page.locator('[data-float-composer] [data-rich-input]')
  await chat.fill('not sent yet')
  await page.getByRole('button', { name: /^Run B/ }).click()
  await expect(page.getByTestId('back-runs')).toBeVisible()
  await expect(chat).toHaveText('')
  await chat.fill('for the run')
  await page.getByTestId('back-runs').click()
  await expect(chat).toHaveText('not sent yet')
  await page.getByRole('button', { name: /^Run B/ }).click()
  await expect(chat).toHaveText('for the run')
})

test('a message and a run answer being typed survive a trip to Settings', async ({ page }) => {
  await open(page, 'rooms?task=%23T1001&run=R4002')
  const chat = page.locator('[data-float-composer] [data-rich-input]')
  const answer = page.getByPlaceholder(/answer/i).first()
  const target = page.getByTestId('float-target')
  await expect(target).toHaveText('Run B')
  await target.click()
  await page.getByTestId('float-targets').getByRole('menuitemradio', { name: /Automate ad billing report/ }).click()
  await chat.fill('half written message')
  await answer.fill('top 5 only')
  await page.keyboard.press('Meta+,')
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible()
  await expect(chat).toBeHidden()
  await page.keyboard.press('Escape')
  await expect(target).toContainText('Automate ad billing report')
  await expect(chat).toHaveText('half written message')
  await expect(answer).toHaveValue('top 5 only')
})

async function newPage(page: Page, name: string) {
  const note = page.frameLocator('[data-screen="note"] iframe')
  const body = note.locator('main [data-rich-input]')
  await expect(body).not.toHaveText('')
  const before = (await body.textContent()) ?? ''
  const old = await note.getByRole('tree').locator('[aria-current="page"]').getAttribute('data-note-page')
  await note.getByRole('button', { name: 'New page' }).first().click()
  await note.getByRole('tree').locator('xpath=..').getByRole('textbox').fill(name)
  return { note, body, before, old }
}

test('typing on after Enter lands in the new page body', async ({ page }) => {
  await open(page, 'note')
  const { note, body, before, old } = await newPage(page, 'Standup')
  await page.keyboard.press('Enter')
  await page.keyboard.type('first line right away')
  await expect(body).toHaveText('first line right away')
  await expect(note.locator('[data-note-page="standup"][aria-current="page"]')).toBeVisible()
  await expect(note.getByText(/^Saved/)).toBeVisible()
  await note.locator(`[data-note-page="${old}"]`).click()
  await expect(body).toHaveText(before)
  await note.locator('[data-note-page="standup"]').click()
  await expect(body).toHaveText('first line right away')
})

test('clicking the old body instead of Enter never writes into the old page', async ({ page }) => {
  await open(page, 'note')
  const { note, body, before, old } = await newPage(page, 'Retro')
  await body.click()
  await page.keyboard.type('belongs to retro')
  await expect(body).toHaveText('belongs to retro')
  await note.locator(`[data-note-page="${old}"]`).click()
  await expect(body).toHaveText(before)
  await note.locator('[data-note-page="retro"]').click()
  await expect(body).toHaveText('belongs to retro')
})

test('leaving before the page exists still saves what was typed into it', async ({ page }) => {
  await open(page, 'note')
  const { note, body, before, old } = await newPage(page, 'Quick')
  await page.keyboard.press('Enter')
  await page.keyboard.insertText('typed while creating')
  await note.locator(`[data-note-page="${old}"]`).click()
  await expect(body).toHaveText(before)
  await note.locator('[data-note-page="quick"]').click()
  await expect(body).toHaveText('typed while creating')
})
