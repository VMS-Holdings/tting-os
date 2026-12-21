// 검색(⌘K): 할 일 · 대화 말고도 폴더 · 사람 · 메일 · 자동화 · 플러그인을 찾고, 누르면 그 화면의 그 항목으로 간다.
import { expect, test, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const frame = (page: Page, screen: string) => page.locator(`[data-screen="${screen}"]`).frameLocator('iframe')

/** 찾아서 그 묶음의 첫 결과를 누른다 */
async function pick(page: Page, q: string, group: string, title: string) {
  await page.keyboard.press('Meta+k')
  // 누른 결과가 그 화면에서 또 창(메일 보기 등)을 열 수 있어 검색 창만 집는다
  const dialog = page.getByRole('dialog').filter({ has: page.getByRole('combobox') })
  await dialog.getByRole('combobox').fill(q)
  const hits = dialog.getByRole('group', { name: new RegExp(`^${group} · \\d+$`) })
  await hits.getByRole('option').filter({ hasText: title }).first().click()
  await expect(dialog).toHaveCount(0)
}

test.beforeEach(async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  await expect(page.getByTestId('nav-today')).toBeVisible()
})

test('a folder and a project open in Explorer', async ({ page }) => {
  await pick(page, 'launch', 'Explorer', 'Q1 launch')
  await expect(page).toHaveURL(/#\/explorer\?key=F-launch$/)
  await expect(page.locator('[data-screen="explorer"] [data-screen-head]')).toContainText('Q1 launch')
  await pick(page, 'ads-billing', 'Explorer', 'ads-billing')
  await expect(page.locator('[data-screen="explorer"] [data-screen-head]')).toContainText('ads-billing')
})

test('folders of another workspace are not found', async ({ page }) => {
  await page.keyboard.press('Meta+k')
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('combobox').fill('launch')
  await expect(dialog.getByRole('option').filter({ hasText: 'Q1 launch' })).toHaveCount(1)
  await page.keyboard.press('Escape')
  await page.getByTestId('workspace-picker').click()
  await page.getByRole('menuitemradio', { name: 'side' }).click()
  await page.keyboard.press('Meta+k')
  await dialog.getByRole('combobox').fill('launch')
  await expect(dialog.getByRole('status')).toHaveCount(0)
  await expect(dialog.getByRole('option').filter({ hasText: 'Q1 launch' })).toHaveCount(0)
})

test('a person is picked on the People screen, and picking another still works', async ({ page }) => {
  await pick(page, 'carter', 'People', 'Sam Carter')
  await expect(page).toHaveURL(/#\/people\?key=sam$/)
  const people = frame(page, 'people')
  await expect(people.locator('[data-row="sam"]')).toContainText('@sam')
  await expect(people.locator('[data-row="sam"]')).toBeInViewport()
  await people.getByRole('rowheader', { name: /Mike Jensen/ }).click()
  await expect(people.locator('[data-row="minho"]')).toBeVisible()
  await pick(page, 'carter', 'People', 'Sam Carter')
  await expect(people.locator('[data-row="sam"]')).toBeVisible()
})

test('a mail is found by its sender and opens', async ({ page }) => {
  await pick(page, 'mina park', 'Mail', 'Quote for the Q1 rollout')
  await expect(page).toHaveURL(/#\/mail\?key=rm-1&tab=received$/)
  await expect(page.getByRole('dialog', { name: 'Quote for the Q1 rollout' })).toContainText('Could you send the quote')
})

test('a watch, a schedule and a scheduled prompt land on their own row', async ({ page }) => {
  const auto = frame(page, 'trigger')
  for (const [q, title, tab, id] of [
    ['SEC-88', '', 'watch', 'W5004'],
    ['billing check', 'Morning billing check', 'scheduler', 'SC601'],
    ['ad copy', 'Ad copy ideas', 'scheduler', 'J703'],
  ] as const) {
    await pick(page, q, 'Automations', title)
    await expect(page).toHaveURL(new RegExp(`#/trigger\\?ref=${id}&tab=${tab}$`))
    await expect(auto.locator(`[data-row="${id}"]`)).toBeInViewport()
    await expect(auto.locator(`[data-row="${id}"].bg-selected`)).toHaveCount(1)
  }
})

test('a plugin opens its page, installed or not', async ({ page }) => {
  await pick(page, 'daily', 'Plugins', 'Daily')
  await expect(page).toHaveURL(/#\/plugins\?key=daily_article$/)
})

test('Explorer in the go-to list has a folder sign, not the plugin one', async ({ page }) => {
  await page.keyboard.press('Meta+k')
  const row = (name: string) => page.getByRole('dialog').getByRole('option', { name, exact: false }).first()
  await page.getByRole('dialog').getByRole('combobox').fill('explorer')
  await expect(row('Explorer').locator('svg.lucide-folder')).toHaveCount(1)
  await page.getByRole('dialog').getByRole('combobox').fill('plugins')
  await expect(row('Plugins').locator('svg.lucide-puzzle')).toHaveCount(1)
})
