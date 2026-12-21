// 앱 안 문서의 그림. 평소에는 표시할 요소가 보이는지만 보고, `DOCS_SHOOT=1` 이면 고정 자료 화면을 찍어 그림과 표시 자리(JSON)를 덮어쓴다.
import { expect, test, type Locator, type Page } from '@playwright/test'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const APP = 'http://127.0.0.1:4803'
const SHOOT = process.env.DOCS_SHOOT === '1'
const DOCS = fileURLToPath(new URL('../../../../docs/', import.meta.url))
const SIZE = { width: 1280, height: 800 }
const MAX_BYTES = 500_000

const LABELS = {
  en: { side: 'Side navigation', tabs: 'Tabs', status: 'Work · AI usage · notifications', actions: 'Search · Combine tasks', input: 'Task and chat input', attach: 'Attach files', model: 'Model · effort', send: 'Send', filters: 'Count and filters', views: 'Views', add: 'Add a task here', badge: 'Waiting for you', composer: 'Write a task', turn: 'My turn', todo: "Today's tasks", agenda: 'Schedule', path: 'Path', view: 'Icons or list', project: 'New project', folder: 'Project folder', archive: 'Archive', place: 'Where the work happens', run: 'New run', fields: 'Assignee · due date · project', approval: 'Approval card', toTask: 'Make a task', made: 'Tasks made from this page', install: 'Install', command: 'Command to run yourself', connect: 'Connect', rules: 'What becomes a task', autoTabs: 'Three tabs', schedule: 'New schedule' },
  ko: { side: 'side navigation', tabs: '탭', status: '작업 · AI 사용량 · 알림', actions: '검색 · 할 일 합치기', input: '할 일 · 대화 입력', attach: '파일 붙이기', model: '모델 · 노력', send: '보내기', filters: '개수와 거르기', views: '보기 전환', add: '이 칸에 할 일 적기', badge: '내 답을 기다림', composer: '할 일 적기', turn: '내 차례', todo: '오늘 할 일', agenda: '일정', path: '경로', view: '아이콘 | 목록', project: '새 프로젝트', folder: '프로젝트 폴더', archive: '보관함', place: '일할 곳', run: '새 Run', fields: '담당자 · 기한 · 프로젝트', approval: '승인 카드', toTask: '할 일로', made: '이 페이지에서 만든 할 일', install: '설치하기', command: '직접 돌릴 명령', connect: '연결', rules: '할 일이 되는 것', autoTabs: '탭 셋', schedule: '새 반복 실행' },
  ja: { side: 'サイドナビゲーション', tabs: 'タブ', status: '作業 · AI 使用量 · 通知', actions: '検索 · タスクを統合', input: 'タスクと会話の入力', attach: 'ファイルを添付', model: 'モデル · 推論の強さ', send: '送信', filters: '件数とフィルター', views: 'ビュー切り替え', add: 'この列にタスクを追加', badge: '回答待ち', composer: 'タスクを書く', turn: '自分の番', todo: '今日のタスク', agenda: '予定', path: 'パス', view: 'アイコン | リスト', project: '新規プロジェクト', folder: 'プロジェクトのフォルダ', archive: 'アーカイブ', place: '作業場所', run: '新しい Run', fields: '担当者 · 期限 · プロジェクト', approval: '承認カード', toTask: 'タスクにする', made: 'このページから作ったタスク', install: 'インストールする', command: '自分で実行するコマンド', connect: '接続', rules: 'タスクになるもの', autoTabs: '3 つのタブ', schedule: '新しい定期実行' },
} as const
type Lang = keyof typeof LABELS
type Label = keyof (typeof LABELS)['en']

interface Mark {
  at: (page: Page) => Locator
  kind: 'press' | 'look'
  label: Label
}

const board = (page: Page) => page.frameLocator('[data-screen="tasks"] iframe')
const today = (page: Page) => page.frameLocator('[data-screen="today"] iframe')
const explorer = (page: Page) => page.locator('[data-screen="explorer"]')
const room = (page: Page) => page.locator('[data-screen="rooms"]')
const float = (page: Page) => page.locator('[data-float] [data-float-composer]')
const auto = (page: Page) => page.frameLocator('[data-screen="trigger"] iframe')
const guide = (page: Page) => page.getByTestId('tasks-guide')
const note = (page: Page) => page.frameLocator('[data-screen="note"] iframe')

/** `docs` 는 이 그림을 쓰는 문서. `loaded` 는 자료가 다 그려졌을 때 보이는 것 (자리표가 남은 채 찍지 않는다) */
const SHOTS: { name: string; docs: string[]; seed?: string; hash: string; before?: (page: Page) => Promise<void>; loaded: (page: Page) => Locator[]; marks: Mark[] }[] = [
  {
    name: 'setup',
    docs: ['before-you-start'],
    seed: 'nocli',
    hash: 'today',
    loaded: (p) => [p.locator('[data-cli="claude"]'), p.locator('[data-cli="agy"]')],
    marks: [
      { at: (p) => p.locator('[data-cli="claude"] button').first(), kind: 'press', label: 'install' },
      { at: (p) => p.locator('[data-cli="claude"] code').locator('..'), kind: 'look', label: 'command' },
    ],
  },
  {
    name: 'services',
    docs: ['get-tasks'],
    seed: 'empty',
    hash: 'tasks',
    loaded: (p) => [guide(p).locator('[data-service="linear"]'), guide(p).locator('[data-service="kakaotalk"]')],
    marks: [
      { at: (p) => guide(p).locator('[data-service="linear"] button'), kind: 'press', label: 'connect' },
      { at: (p) => guide(p).locator('[data-service="notion"]'), kind: 'look', label: 'rules' },
    ],
  },
  {
    name: 'schedules',
    docs: ['automation'],
    hash: 'trigger?tab=scheduler',
    loaded: (p) => [auto(p).getByTestId('new-schedule'), auto(p).locator('[data-row]').first(), p.getByTestId('usage-rings'), p.getByTestId('notices-unread')],
    marks: [
      { at: (p) => auto(p).getByRole('tablist').first(), kind: 'look', label: 'autoTabs' },
      { at: (p) => auto(p).getByTestId('new-schedule'), kind: 'press', label: 'schedule' },
    ],
  },
  {
    name: 'layout',
    docs: ['getting-started'],
    hash: 'tasks',
    loaded: (p) => [board(p).getByText('Conversion pixel fires twice'), board(p).getByText('Mike Jensen').first(), p.getByTestId('usage-rings'), p.getByTestId('notices-unread')],
    marks: [
      { at: (p) => p.locator('[data-tour="side-nav"]'), kind: 'look', label: 'side' },
      { at: (p) => p.locator('[data-tour="views"]'), kind: 'look', label: 'tabs' },
      { at: (p) => p.locator('[data-tour="heading-status"]'), kind: 'look', label: 'status' },
      { at: (p) => p.locator('[data-screen="tasks"] [data-shell-actions]'), kind: 'press', label: 'actions' },
      { at: (p) => float(p), kind: 'look', label: 'input' },
    ],
  },
  {
    name: 'input',
    docs: ['first-task'],
    hash: 'tasks',
    before: async (p) => {
      await float(p).locator('[data-rich-input]').fill('Compare the Q1 rates from the two agencies')
      await float(p).locator('input[type="file"]').setInputFiles([
        { name: 'rate-card.png', mimeType: 'image/png', buffer: readFileSync(new URL('../src-tauri/icons/128x128.png', import.meta.url)) },
        { name: 'q1-rates.xlsx', mimeType: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', buffer: Buffer.alloc(88_064) },
      ])
    },
    loaded: (p) => [float(p).locator('[data-file-chip] img'), float(p).getByText('q1-rates.xlsx'), board(p).getByText('Conversion pixel fires twice'), p.getByTestId('usage-rings'), p.getByTestId('notices-unread')],
    marks: [
      { at: (p) => float(p).getByTestId('float-attach'), kind: 'look', label: 'attach' },
      { at: (p) => float(p).locator('[data-model-effort]'), kind: 'look', label: 'model' },
      { at: (p) => float(p).locator('[data-task-fields]'), kind: 'look', label: 'fields' },
      { at: (p) => float(p).locator('button').last(), kind: 'press', label: 'send' },
    ],
  },
  {
    name: 'today',
    docs: ['today-and-tasks'],
    hash: 'today',
    loaded: (p) => [today(p).locator('[data-turn]').first(), today(p).getByTestId('today-todo').getByRole('button').first(), today(p).getByTestId('today-agenda').locator('time').first(), p.getByTestId('usage-rings'), p.getByTestId('notices-unread')],
    marks: [
      { at: (p) => float(p), kind: 'press', label: 'composer' },
      { at: (p) => today(p).getByTestId('my-turn'), kind: 'look', label: 'turn' },
      { at: (p) => today(p).getByTestId('today-todo'), kind: 'look', label: 'todo' },
      { at: (p) => today(p).getByTestId('today-agenda'), kind: 'look', label: 'agenda' },
    ],
  },
  {
    name: 'tasks',
    docs: ['today-and-tasks'],
    hash: 'tasks',
    loaded: (p) => [board(p).getByText('Conversion pixel fires twice'), board(p).getByText('Mike Jensen').first(), p.getByTestId('usage-rings'), p.getByTestId('notices-unread')],
    marks: [
      { at: (p) => p.locator('[data-tasks-bar] [data-screen-head] > div').first(), kind: 'look', label: 'filters' },
      { at: (p) => p.locator('[data-tour="tasks-views"]'), kind: 'look', label: 'views' },
      { at: (p) => board(p).locator('[data-live="approval"]').first(), kind: 'look', label: 'badge' },
      { at: (p) => board(p).getByTestId('column-add').first(), kind: 'press', label: 'add' },
    ],
  },
  {
    name: 'explorer',
    docs: ['explorer'],
    hash: 'explorer',
    loaded: (p) => [explorer(p).locator('[data-entry="folder:FP-acme-web"]'), explorer(p).locator('[data-entry="sys:archive"]').getByText(/\d/), p.getByTestId('usage-rings'), p.getByTestId('notices-unread')],
    marks: [
      { at: (p) => explorer(p).locator('header nav'), kind: 'look', label: 'path' },
      { at: (p) => explorer(p).locator('header [role="radiogroup"]'), kind: 'look', label: 'view' },
      { at: (p) => explorer(p).getByTestId('new-project'), kind: 'press', label: 'project' },
      { at: (p) => explorer(p).locator('[data-entry="folder:FP-acme-web"]'), kind: 'look', label: 'folder' },
      { at: (p) => explorer(p).locator('[data-entry="sys:archive"]'), kind: 'look', label: 'archive' },
    ],
  },
  {
    name: 'place',
    docs: ['explorer'],
    hash: 'rooms?task=%23T1001',
    loaded: (p) => [room(p).getByTestId('work-place').first(), room(p).locator('[data-approval]'), p.getByTestId('usage-rings'), p.getByTestId('notices-unread')],
    marks: [
      { at: (p) => room(p).getByTestId('work-place').first(), kind: 'look', label: 'place' },
      { at: (p) => room(p).getByTestId('new-run'), kind: 'press', label: 'run' },
    ],
  },
  {
    name: 'room',
    docs: ['first-task', 'task-room'],
    hash: 'rooms?task=%23T1001',
    loaded: (p) => [room(p).locator('[data-approval] dd').first(), p.getByTestId('usage-rings'), p.getByTestId('notices-unread')],
    marks: [
      { at: (p) => room(p).locator('[data-task-fields]'), kind: 'press', label: 'fields' },
      { at: (p) => room(p).locator('[data-approval]'), kind: 'look', label: 'approval' },
    ],
  },
  {
    name: 'note',
    docs: ['today-and-tasks'],
    hash: 'note?key=meetings%2Fagency-call',
    loaded: (p) => [note(p).locator('[data-rich-input]').first(), note(p).getByTestId('note-made-tasks'), p.getByTestId('usage-rings'), p.getByTestId('notices-unread')],
    marks: [
      { at: (p) => note(p).getByTestId('note-to-task-open'), kind: 'press', label: 'toTask' },
      { at: (p) => note(p).getByTestId('note-made-tasks'), kind: 'look', label: 'made' },
    ],
  },
]

for (const lang of Object.keys(LABELS) as Lang[])
  for (const shot of SHOTS)
    test(`guide picture: ${shot.name} (${lang})`, async ({ page }) => {
      await page.setViewportSize(SIZE)
      await page.goto(`${APP}/?lang=${lang}&theme=light${shot.seed ? `&seed=${shot.seed}` : ''}#/${shot.hash}`)
      await expect(page.locator('html')).toHaveAttribute('lang', lang)
      await shot.before?.(page)
      for (const el of shot.loaded(page)) await expect(el).toBeVisible()
      const marks = []
      for (const m of shot.marks) {
        const el = m.at(page)
        await expect(el, m.label).toBeVisible()
        const b = (await el.boundingBox())!
        // 화면 아래로 넘치는 묶음은 보이는 데까지만 표시한다
        marks.push({ box: [b.x, b.y, b.width, Math.min(b.height, SIZE.height - b.y)].map(Math.round), kind: m.kind, label: LABELS[lang][m.label] })
      }
      expect(marks.filter((m) => m.kind === 'press')).toHaveLength(1)
      if (!SHOOT) return
      const png = await page.screenshot({ scale: 'css' })
      expect(png.length).toBeLessThan(MAX_BYTES)
      for (const doc of shot.docs) {
        const out = `${DOCS}${doc}/shots/`
        mkdirSync(out, { recursive: true })
        writeFileSync(`${out}${shot.name}.${lang}.png`, png)
        writeFileSync(`${out}${shot.name}.${lang}.json`, `${JSON.stringify({ ...SIZE, marks }, null, 2)}\n`)
      }
    })
