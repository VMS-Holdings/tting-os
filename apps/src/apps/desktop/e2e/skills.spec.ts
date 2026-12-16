// 스킬 화면: 디렉토리별 묶음과 안 쓴 순 · 탭 · 거르기 · 상세 · 보관함에 저장 · 넣기와 빼기 · 모델 평가 · 다시 읽기.
import { expect, test, type Locator, type Page } from '@playwright/test'

const APP = 'http://127.0.0.1:4803'
const screen = (page: Page) => page.locator('[data-screen="skills"]')
const open = async (page: Page, hash = 'skills', query = '') => {
  await page.goto(`${APP}/${query}#/${hash}`)
  await expect(screen(page).locator('[data-screen-head]')).toBeVisible()
}
const tab = (page: Page, id: 'skills' | 'mcp' | 'library') => page.getByTestId(`skills-tab-${id}`)
const group = (page: Page, dir: string) => screen(page).locator(`[data-group="${dir}"]`)
const row = (page: Page, key: string) => screen(page).locator(`[data-skill="${key}"]`)
const detail = (page: Page) => page.getByTestId('skills-detail')
const names = (rows: Locator) => rows.evaluateAll((els) => els.map((e) => e.getAttribute('data-skill') ?? e.getAttribute('data-mcp') ?? e.getAttribute('data-library')))
const marks = (scope: Locator) => scope.locator('[data-agent]').evaluateAll((els) => els.map((e) => e.getAttribute('data-agent')))

const CLAUDE = '~/.claude/skills'
const SHARED = '~/.agents/skills'
const DESIGN = '~/.claude/plugins/cache/acme-marketplace/design/1.4.0/skills'

test('the sidebar opens Skills under Plugins, grouped by folder with the least used first', async ({ page }) => {
  await page.goto(`${APP}/#/today`)
  await page.getByTestId('nav-skills').click()
  await expect(page).toHaveURL(/#\/skills$/)
  await expect(page.getByTestId('nav-skills')).toHaveAttribute('aria-current', 'page')
  await expect(screen(page).locator('[data-screen-head] h1')).toHaveText('Skills')
  await expect(page.getByTestId('skills-scan')).toHaveText(/^Records read · /)
  await expect(tab(page, 'skills')).toHaveText('Skills19')
  await expect(page.locator('[data-render-error]')).toHaveCount(0)

  const dirs = await screen(page).locator('[data-group]').evaluateAll((els) => els.map((e) => e.getAttribute('data-group')))
  // 묶음은 맨 앞 줄로 선다: 쓴 적 없는 스킬이 든 묶음이 먼저(많은 묶음부터), 두 번 쓴 스킬 하나뿐인 묶음은 그 뒤
  expect(dirs).toEqual([CLAUDE, SHARED, DESIGN, '~/.claude/plugins/synced/acct-7f3a21/engineering/skills', '~/.gemini/antigravity-cli/builtin/skills', '~/.gemini/config/skills', '~/Workspace/acme-web/.claude/skills', ''])
  await expect(screen(page).locator('[data-skill]').first()).toHaveAttribute('data-skill', 'claude:changelog-draft')
  await expect(page.getByTestId('skills-review')).toHaveText('6 never used · 4 not used for 30 days')
  expect(await names(group(page, CLAUDE).locator('[data-skill]'))).toEqual(['claude:changelog-draft', 'claude:spreadsheet-cleanup', 'claude:db-migration', 'claude:pr-review', 'claude:release-notes'])

  const head = group(page, DESIGN).getByRole('button').first()
  await expect(head).toContainText('Plugin design')
  await expect(head.locator('[data-group-counts]')).toHaveText('3 skills · 1 never used')
  expect(await marks(head)).toEqual(['claude'])
  await expect(group(page, SHARED).getByRole('button').first()).toContainText('Shared folder')
  await expect(group(page, '').getByRole('button').first()).toContainText('In records only')

  await expect(row(page, 'claude:changelog-draft').locator('[data-use="never"]')).toHaveText('Never used')
  await expect(row(page, 'claude:db-migration').locator('[data-use="stale"]')).toContainText('Not used for 30 days')
  await expect(row(page, 'claude:release-notes')).toContainText('In library')
  await expect(row(page, 'claude:engineering:incident-response')).toContainText('Off')
  await expect(row(page, 'agy:code-search')).toContainText('—')
})

test('a long folder path is cut in the middle and never pushes the agent marks out', async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 700 })
  await open(page)
  const head = group(page, DESIGN).getByRole('button').first()
  const fits = await head.evaluate((el) => {
    const box = el.getBoundingClientRect()
    return [...el.querySelectorAll('[data-agent], [data-group-counts]')].every((x) => x.getBoundingClientRect().right <= box.right + 1) && el.scrollWidth <= el.clientWidth + 1
  })
  expect(fits).toBe(true)
  await expect(head.locator('[data-dir]')).toHaveAttribute('title', DESIGN)
  await expect(head.locator('[data-dir] span').last()).toHaveText('1.4.0/skills')
  expect(await head.locator('[data-place]').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true)
  expect(await screen(page).evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true)
})

test('a folder folds, and stays folded after leaving the screen and reloading', async ({ page }) => {
  await open(page)
  const head = group(page, CLAUDE).getByRole('button').first()
  await expect(group(page, CLAUDE).locator('[data-skill]')).toHaveCount(5)
  await expect(head).toHaveAttribute('aria-expanded', 'true')
  await head.click()
  await expect(head).toHaveAttribute('aria-expanded', 'false')
  await expect(group(page, CLAUDE).locator('[data-skill]')).toHaveCount(0)
  await expect(head.locator('[data-group-counts]')).toHaveText('5 skills · 2 never used')
  await page.getByTestId('nav-plugins').click()
  await page.getByTestId('nav-skills').click()
  await expect(head).toHaveAttribute('aria-expanded', 'false')
  await page.reload()
  await expect(group(page, CLAUDE).getByRole('button').first()).toHaveAttribute('aria-expanded', 'false')
  await group(page, CLAUDE).getByRole('button').first().click()
  await expect(group(page, CLAUDE).locator('[data-skill]')).toHaveCount(5)
})

test('search, the agent chips, the never-used toggle and the sort narrow and reorder the folders', async ({ page }) => {
  await open(page)
  const bar = page.getByTestId('skills-toolbar')
  const rows = screen(page).locator('[data-skill]')
  await expect(rows).toHaveCount(19)
  await expect(bar.locator('[data-agent-filter="codex"]')).toBeDisabled()
  await expect(bar.locator('[data-agent-filter="codex"]')).toContainText('not installed')

  await bar.getByRole('textbox').fill('code-')
  await expect(rows).toHaveCount(2)
  expect(await names(rows)).toEqual(['claude:engineering:code-review', 'agy:code-search'])
  await bar.getByRole('textbox').fill('nothing like this')
  await expect(screen(page).getByText('Nothing matches')).toBeVisible()
  await screen(page).getByRole('button', { name: 'Clear filters' }).click()
  await expect(rows).toHaveCount(19)

  await bar.locator('[data-agent-filter="agy"]').click()
  await expect(rows).toHaveCount(6)
  await expect(page.getByTestId('skills-review')).toHaveText('2 never used · 1 not used for 30 days')
  await page.getByTestId('skills-unused').click()
  await expect(rows).toHaveCount(2)
  expect(await names(rows)).toEqual(['agy:commit-message', 'agy:image-gen'])
  await expect(page.getByTestId('skills-review')).toHaveText('2 never used · 0 not used for 30 days')
  await bar.getByRole('button', { name: /^All/ }).click()
  await expect(rows).toHaveCount(6)
  await page.getByTestId('skills-unused').click()

  await bar.getByRole('combobox', { name: 'Sort' }).click()
  await page.getByRole('option', { name: 'Most used' }).click()
  await expect(screen(page).locator('[data-group]').first()).toHaveAttribute('data-group', CLAUDE)
  expect((await names(group(page, CLAUDE).locator('[data-skill]')))[0]).toBe('claude:release-notes')
  await bar.getByRole('combobox', { name: 'Sort' }).click()
  await page.getByRole('option', { name: 'Lowest quality' }).click()
  await expect(rows.first()).toHaveAttribute('data-skill', 'claude:spreadsheet-cleanup')
})

test('the MCP tab is one list with the least used server first, and a server opens its tools', async ({ page }) => {
  await open(page)
  await tab(page, 'mcp').click()
  await expect(page).toHaveURL(/#\/skills\?tab=mcp$/)
  const rows = screen(page).locator('[data-mcp]')
  await expect(rows).toHaveCount(7)
  expect(await names(rows)).toEqual(['claude:plugin_design_figma', 'agy:notion', 'claude:db-readonly', 'claude:sentry', 'agy:playwright', 'claude:github', 'claude:claude_ai_Linear'])
  const linear = screen(page).locator('[data-mcp="claude:claude_ai_Linear"]')
  await expect(linear).toContainText('claude.ai Linear')
  await expect(linear).toContainText('mcp.linear.app')
  await expect(linear.locator('[data-tool]')).toHaveCount(3)
  expect(await marks(linear)).toEqual(['claude'])
  await expect(screen(page).locator('[data-mcp="claude:sentry"]')).toContainText('In records only')
  await expect(page.getByTestId('skills-review')).toHaveText('2 never used · 1 not used for 30 days')

  await linear.click()
  await expect(page).toHaveURL(/#\/skills\?key=claude%3Aclaude_ai_Linear&tab=mcp$/)
  await expect(detail(page).getByRole('heading', { name: 'claude.ai Linear' })).toBeVisible()
  await expect(page.getByTestId('mcp-tools').locator('tbody tr')).toHaveCount(7)
  await expect(page.getByTestId('day-bars').locator('[data-day]')).toHaveCount(30)
  await page.getByTestId('skills-back').click()
  await expect(page).toHaveURL(/#\/skills\?tab=mcp$/)
  await expect(rows).toHaveCount(7)
})

test('a skill opens in place with its checks, and going back keeps the filter', async ({ page }) => {
  await open(page)
  await expect(row(page, 'claude:spreadsheet-cleanup')).toBeVisible()
  await page.getByTestId('skills-toolbar').getByRole('textbox').fill('spreadsheet')
  await row(page, 'claude:spreadsheet-cleanup').click()
  await expect(page).toHaveURL(/#\/skills\?key=claude%3Aspreadsheet-cleanup$/)
  await expect(detail(page).getByRole('heading', { name: 'spreadsheet-cleanup' })).toBeVisible()
  await expect(detail(page).locator('[data-use="never"]')).toHaveText('Never used')
  const checks = page.getByTestId('skill-checks').locator('li')
  await expect(checks).toHaveCount(7)
  await expect(page.getByTestId('skill-checks').locator('[data-ok="false"]')).toHaveCount(4)
  const check = (id: string) => page.getByTestId('skill-checks').locator(`[data-check="${id}"]`)
  await expect(check('body_size')).toContainText('Move long parts into separate files')
  await expect(check('body_size')).toContainText('812 lines')
  await expect(check('description_length')).toContainText('16 characters')
  await expect(check('links_resolve')).toContainText('references/template.md')
  await expect(check('name_matches')).toContainText('spreadsheet-cleanup')
  await page.getByTestId('skill-open-folder').click()
  await expect(page.getByText(/^Error/)).toHaveCount(0)
  await expect(page.getByTestId('skill-files').locator('li')).toHaveCount(9)
  await expect(page.getByTestId('skill-text')).toHaveCount(0)
  await page.getByTestId('skill-text-toggle').click()
  await expect(page.getByTestId('skill-text')).toContainText('name: spreadsheet-cleanup')

  await page.getByTestId('skills-back').click()
  await expect(page).toHaveURL(/#\/skills$/)
  await expect(page.getByTestId('skills-toolbar').getByRole('textbox')).toHaveValue('spreadsheet')
  await expect(screen(page).locator('[data-skill]')).toHaveCount(1)
})

test('rule-check values carry the units of the language, and a skill with no folder has no folder button', async ({ page }) => {
  await open(page, 'skills?key=claude%3Aspreadsheet-cleanup', '?lang=ko')
  const check = (id: string) => page.getByTestId('skill-checks').locator(`[data-check="${id}"]`)
  await expect(check('body_size')).toContainText('812줄')
  await expect(check('description_length')).toContainText('16자')
  await expect(page.getByTestId('skill-checks')).not.toContainText(/chars|lines/)
  await expect(page.getByTestId('skill-open-folder')).toHaveAccessibleName('폴더 열기')

  await open(page, 'skills?key=claude%3Alegacy-report')
  await expect(detail(page).getByRole('heading', { name: 'legacy-report' })).toBeVisible()
  await expect(page.getByTestId('skill-open-folder')).toHaveCount(0)
  await open(page, 'skills?tab=library&key=library%3Apr-review')
  await expect(page.getByTestId('skill-open-folder')).toBeVisible()
})

test('a used skill shows its numbers, the 30 days and the token split', async ({ page }) => {
  await open(page, 'skills?key=claude%3Arelease-notes')
  await expect(detail(page)).toContainText('42 calls')
  await expect(page.getByTestId('day-bars')).toHaveAttribute('aria-label', /42 calls in total/)
  await expect(page.getByTestId('day-bars').locator('[data-day]')).toHaveCount(30)
  await expect(detail(page).locator('[data-tokens]')).toHaveCount(4)
  await expect(detail(page).locator('[data-tokens="cache_write"]')).toContainText('868k')
  await expect(page.getByTestId('review-result')).toContainText('91')
  await expect(page.getByTestId('review-result')).toContainText('Claude Sonnet 5.5')
  await expect(page.getByTestId('review-result').locator('code')).toHaveText('references/template.md')
  await expect(page.getByTestId('skill-save')).toHaveCount(0)
})

test('Save to library keeps a skill, and asks before replacing a different one', async ({ page }) => {
  await open(page, 'skills?key=claude%3Adb-migration')
  await page.getByTestId('skill-save').click()
  await expect(page.getByText('Saved to the library: db-migration')).toBeVisible()
  await expect(detail(page)).toContainText('In library')
  await expect(page.getByTestId('skill-save')).toHaveCount(0)
  await expect(page.getByTestId('skill-take-out')).toBeVisible()
  await page.getByTestId('skills-back').click()
  await expect(tab(page, 'library')).toHaveText('Library4')
  await tab(page, 'library').click()
  await expect(screen(page).locator('[data-library="db-migration"] [data-install="claude"]')).toHaveAttribute('data-state', 'installed')

  await open(page, 'skills?key=claude%3Apr-review')
  await expect(detail(page)).toContainText('Differs from library')
  await page.getByTestId('skill-save').click()
  const ask = page.getByRole('alertdialog')
  await expect(ask).toContainText('The library already has pr-review')
  await ask.getByRole('button', { name: 'Replace' }).click()
  await expect(page.getByText('Saved to the library: pr-review')).toBeVisible()
  await expect(detail(page)).not.toContainText('Differs from library')
})

test('a library switch adds a skill to an agent and takes it out after asking', async ({ page }) => {
  await open(page, 'skills?tab=library')
  const rows = screen(page).locator('[data-library]')
  await expect(rows).toHaveCount(3)
  expect(await names(rows)).toEqual(['release-notes', 'pr-review', 'weekly-report'])
  const cell = (name: string, agent: string) => screen(page).locator(`[data-library="${name}"] [data-install="${agent}"]`)
  await expect(cell('weekly-report', 'codex')).toHaveAttribute('data-state', 'unavailable')
  await expect(cell('weekly-report', 'codex')).toHaveText('not installed')

  await cell('weekly-report', 'agy').getByRole('switch').click()
  await expect(page.getByText('Added to Antigravity: weekly-report')).toBeVisible()
  await expect(cell('weekly-report', 'agy').getByRole('switch')).toBeChecked()
  await expect(tab(page, 'skills')).toHaveText('Skills20')

  await cell('weekly-report', 'agy').getByRole('switch').click()
  const ask = page.getByRole('alertdialog')
  await expect(ask).toContainText('Take weekly-report out of Antigravity?')
  await expect(ask).toContainText('~/.tting/skill-library/.removed')
  await expect(ask).toContainText('not deleted')
  await ask.getByRole('button', { name: 'Cancel' }).click()
  await expect(cell('weekly-report', 'agy').getByRole('switch')).toBeChecked()
  await cell('weekly-report', 'agy').getByRole('switch').click()
  await ask.getByRole('button', { name: 'Take out' }).click()
  await expect(cell('weekly-report', 'agy').getByRole('switch')).not.toBeChecked()
  await expect(tab(page, 'skills')).toHaveText('Skills19')

  await expect(cell('pr-review', 'claude')).toContainText('Differs')
  await cell('pr-review', 'claude').getByRole('button', { name: 'Add again' }).click()
  await expect(ask).toContainText('Replace pr-review in Claude with the saved one?')
  await ask.getByRole('button', { name: 'Add again' }).click()
  await expect(cell('pr-review', 'claude')).toHaveAttribute('data-state', 'installed')

  await screen(page).locator('[data-library="weekly-report"]').getByTestId('library-delete').click()
  await expect(ask).toContainText('Remove weekly-report from the library?')
  await ask.getByRole('button', { name: 'Remove from library' }).click()
  await expect(rows).toHaveCount(2)
})

test('a saved skill opens the same detail with one switch per agent', async ({ page }) => {
  await open(page, 'skills?tab=library')
  await screen(page).locator('[data-library="pr-review"]').click()
  await expect(page).toHaveURL(/#\/skills\?key=library%3Apr-review&tab=library$/)
  await expect(detail(page).getByRole('heading', { name: 'pr-review' })).toBeVisible()
  await expect(page.getByTestId('library-installs').getByRole('switch')).toHaveCount(2)
  await expect(page.getByTestId('skill-checks').locator('li')).toHaveCount(7)
  await expect(page.getByTestId('day-bars')).toHaveCount(0)
  await page.getByTestId('skills-back').click()
  await expect(page).toHaveURL(/#\/skills\?tab=library$/)
})

test('a skill that is in the library can be taken out of its agent from the detail', async ({ page }) => {
  await open(page, 'skills?key=agy%3Arelease-notes')
  await page.getByTestId('skill-take-out').click()
  const ask = page.getByRole('alertdialog')
  await expect(ask).toContainText('Take release-notes out of Antigravity?')
  await ask.getByRole('button', { name: 'Take out' }).click()
  await expect(page).toHaveURL(/#\/skills$/)
  await expect(row(page, 'agy:release-notes')).toHaveCount(0)
  await expect(row(page, 'claude:release-notes')).toBeVisible()
  await tab(page, 'library').click()
  await expect(screen(page).locator('[data-library="release-notes"] [data-install="agy"]')).toHaveAttribute('data-state', 'absent')
})

test('Review runs the judge model: the button waits, the rest stays usable, then the result shows', async ({ page }) => {
  await open(page, 'skills?key=claude%3Aspreadsheet-cleanup')
  await expect(page.getByTestId('review-empty')).toContainText('Not reviewed yet')
  await page.getByTestId('review-run').click()
  await expect(page.getByTestId('review-run')).toBeDisabled()
  await expect(page.getByTestId('review-progress')).toContainText('Reviewing')
  await page.getByTestId('skill-text-toggle').click()
  await expect(page.getByTestId('skill-text')).toBeVisible()
  await expect(page.getByTestId('review-result')).toContainText('What to fix')
  await expect(page.getByText(/^Review done: spreadsheet-cleanup scored \d+$/)).toBeVisible()
  await expect(page.getByTestId('review-run')).toHaveText('Review again')

  await open(page, 'skills?key=claude%3Apr-review')
  await expect(detail(page)).toContainText('The skill changed after this review.')
  await page.getByTestId('review-run').click()
  await expect(detail(page).getByText('The skill changed after this review.')).toHaveCount(0)
})

test('Read again reads the records and shows when it was done', async ({ page }) => {
  await open(page)
  await page.getByTestId('skills-rescan').click()
  await expect(page.getByTestId('skills-scan')).toHaveText('Reading records…')
  await expect(page.getByTestId('skills-rescan')).toBeDisabled()
  await expect(page.getByTestId('skills-scan')).toHaveText('Records read · Just now')
  await expect(page.getByTestId('skills-rescan')).toBeEnabled()
})

test('the first read says so, and an empty library says how to fill it', async ({ page }) => {
  await open(page, 'skills', '?seed=empty')
  await expect(screen(page).getByText('Reading the records for the first time')).toBeVisible()
  await expect(page.getByTestId('skills-scan')).toHaveText('Reading records…')
  await tab(page, 'library').click()
  await expect(screen(page).getByText('Press “Save to library” on a skill in the Skills tab and it is kept here.')).toBeVisible()
})

test('one folder read by several agents is one line with every agent, split by agent in the detail', async ({ page }) => {
  await open(page, 'skills', '?seed=agents')
  await expect(group(page, SHARED).locator('[data-skill]')).toHaveCount(2)
  expect(await marks(group(page, SHARED).getByRole('button').first())).toEqual(['agy', 'codex', 'grok'])
  await expect(row(page, 'agy:api-contract-check')).toContainText('9 calls')
  expect(await marks(group(page, CLAUDE).getByRole('button').first())).toEqual(['claude', 'grok'])
  await expect(group(page, CLAUDE).locator('[data-skill]')).toHaveCount(5)
  await expect(page.getByTestId('skills-toolbar').locator('[data-agent-filter="grok"]')).toBeEnabled()

  await row(page, 'agy:api-contract-check').click()
  const agents = page.getByTestId('skill-agents').locator('[data-agent-row]')
  await expect(agents).toHaveCount(3)
  await expect(agents.nth(0)).toHaveAttribute('aria-current', 'true')
  await expect(agents.nth(2)).toContainText('Never used')
  await agents.nth(1).click()
  await expect(page).toHaveURL(/key=codex%3Aapi-contract-check/)
  await expect(page.getByTestId('skill-agents').locator('[data-agent-row="codex"]')).toHaveAttribute('aria-current', 'true')

  await open(page, 'skills?key=claude%3Apr-review', '?seed=agents')
  await expect(page.getByTestId('skill-agents').locator('[data-agent-row="grok"]')).toContainText('Claude compatibility')
})

test('a long list is drawn a hundred lines at a time', async ({ page }) => {
  await open(page, 'skills', '?seed=many')
  await expect(tab(page, 'skills')).toHaveText('Skills349')
  await expect(screen(page).locator('[data-skill]')).toHaveCount(100)
  await page.getByTestId('skills-more').click()
  await expect(screen(page).locator('[data-skill]')).toHaveCount(200)
  await expect(page.getByTestId('skills-more')).toHaveText('Show more (149 left)')

  // 상세를 보고 돌아와도 보던 자리가 남는다
  const list = screen(page).locator('[data-radix-scroll-area-viewport]').first()
  await list.evaluate((el) => void (el.scrollTop = 1200))
  await screen(page).locator('[data-skill]').nth(30).click()
  await expect(detail(page).locator('h2').first()).toBeVisible()
  await page.getByTestId('skills-back').click()
  await expect(screen(page).locator('[data-skill]')).toHaveCount(200)
  expect(await list.evaluate((el) => el.scrollTop)).toBe(1200)

  // 탭을 바꾸면 맨 위부터 본다
  await page.setViewportSize({ width: 1280, height: 420 })
  await tab(page, 'mcp').click()
  await expect(page.getByTestId('mcp-list')).toBeVisible()
  expect(await list.evaluate((el) => [el.scrollTop, el.scrollHeight > el.clientHeight])).toEqual([0, true])
})

test('nothing runs off the screen in a long language, dark or light', async ({ page }) => {
  for (const [lang, theme, width] of [['fr', 'dark', 1024], ['pt-BR', 'light', 1100], ['ja', 'dark', 1280], ['ko', 'light', 1440]] as const) {
    await page.setViewportSize({ width, height: 800 })
    for (const hash of ['skills', 'skills?tab=mcp', 'skills?tab=library', 'skills?key=claude%3Apr-review', 'skills?tab=mcp&key=claude%3Agithub']) {
      await open(page, hash, `?lang=${lang}&theme=${theme}`)
      await expect(screen(page).locator(hash.includes('key=') ? '[data-testid="skills-detail"] h2' : '[data-skill], [data-mcp], [data-library]').first()).toBeVisible()
      const over = await screen(page).evaluate((el) =>
        [...el.querySelectorAll('*')].filter((x) => !x.closest('[hidden]') && x.getBoundingClientRect().width > 0 && x.getBoundingClientRect().right > window.innerWidth + 1).length,
      )
      expect(over, `${lang} ${width} ${hash}`).toBe(0)
    }
  }
})
