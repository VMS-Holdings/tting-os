#!/usr/bin/env node
// 토큰 규칙 정적 검사.
// - 원시 hex / rgb() / hsl() 는 tokens.css 밖에서 금지
// - Tailwind 기본 팔레트(gray-500 등) · 기본 글자 크기(text-sm 등) · px 글자 크기 금지
// - ink3 는 글자 색으로 금지 (text-ink3)
// - 앱 화면(apps/desktop)은 임의 px 값 · style={{}} 금지 (theme.css 의 크기 이름을 쓴다)
// - 앱 화면은 머리 줄을 따로 그리지 않는다. 화면 틀은 ScreenFrame(parts/screen.tsx 의 Screen) 하나로만 잡는다
// - 할 일 · 대화 입력은 셸이 한 번만 띄운다(shell/FloatInput.tsx). 대화 탭 작업대의 칸 아래 입력(screens/rooms/RoomComposer.tsx)과 AI 비서의 말풍선(shell/Assistant.tsx)만 예외다. 화면은 떠 있는 입력도, 아래쪽 입력 띠도 그리지 않는다
// - 앱 화면은 칸 머리(높이 + 아래 테두리)도 따로 그리지 않는다. PaneHead 로만 그린다
// - 할 일 줄은 parts/task.tsx 의 TaskRow 로만 그린다. 다른 곳에서 ListRow 에 상태 아이콘을 얹지 않는다
// 쓰기: node check-tokens.mjs [dir ...]  (기본: src/modules/ui/src src/apps/desktop/src)
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../../..')
const args = process.argv.slice(2)
const dirs = (args.length ? args.map((a) => resolve(process.cwd(), a)) : ['modules/ui/src', 'apps/desktop/src'].map((d) => join(root, d)))

const ALLOW_FILES = new Set(['tokens.css'])
const PALETTE =
  'slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose|black|white'
const UTIL = 'text|bg|border|ring|fill|stroke|from|via|to|outline|decoration|divide|shadow|accent|caret|placeholder|border-[trblxy]'

const rules = [
  { name: '원시 hex 색', re: /(?<![\w&/-])#(?:[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})\b(?![\w-])/g, skipLine: (l) => /^\s*(\/\/|\*|\/\*)/.test(l) },
  { name: 'rgb()/hsl() 색', re: /\b(?:rgba?|hsla?|oklch|oklab)\(\s*[\d.]/g },
  { name: 'Tailwind 기본 팔레트', re: new RegExp(`(?<![\\w-])(?:${UTIL})-(?:${PALETTE})(?:-\\d{2,3})?(?:\\/\\d+)?(?![\\w-])`, 'g') },
  { name: '기본 글자 크기 (title/heading/body/sub/meta/min 만)', re: /(?<![\w-])text-(?:xs|sm|base|lg|xl|[2-9]xl)(?![\w-])/g },
  { name: 'px 글자 크기', re: /(?<![\w-])text-\[\d+(?:\.\d+)?px\]/g },
  { name: 'ink3 글자 금지', re: /(?<![\w-])(?:text|placeholder)-ink3(?![\w-])/g },
  { name: '화면의 임의 px 값', re: /\[[^\]\s]*\d+px[^\]\s]*\]/g, appOnly: true },
  { name: '화면의 style={{}}', re: /style=\{\{/g, appOnly: true },
  { name: '화면 머리 줄은 Screen 부품으로만', re: /<header\b|\bPageHeader\b|<Toolbar\b/g, appOnly: true, skipFile: (f) => f.endsWith('/shell/Heading.tsx') || f.includes('/fixtures/') },
  { name: '떠 있는 입력은 셸만 그린다', re: /\bFloatDock\b|\bFloatComposer\b|(?<![\w-])(?:max-w-float|bottom-float-gap)(?![\w-])/g, appOnly: true, skipFile: (f) => f.endsWith('/shell/FloatInput.tsx') || f.endsWith('/shell/Assistant.tsx') || f.endsWith('/screens/rooms/RoomComposer.tsx') },
  { name: '대화 입력칸은 떠 있는 입력 하나로만 (빠른 대화 창 예외)', re: /import \{[^}]*\bComposer\b[^}]*\} from '@tting-task-manager\/ui'/g, appOnly: true, skipFile: (f) => f.endsWith('/shell/QuickPanel.tsx') },
  { name: '화면 아래에 붙은 띠', re: /(?<![\w-])(?:absolute|fixed|sticky)(?= )[^"'`]* (?:bottom-0|inset-x-\S+ bottom-\S+|bottom-\S+ inset-x-\S+)(?![\w-])/g, appOnly: true },
  { name: '칸 머리는 PaneHead 부품으로만', re: /(["'`])(?=(?:(?!\1).)*(?<![\w-])h-(?:9|1[0-2])(?![\w-]))(?=(?:(?!\1).)*(?<![\w-])border-[by](?![\w-]))(?:(?!\1).)*\1/g, appOnly: true },
  { name: '할 일 줄은 TaskRow 부품으로만', re: /leading=\{\s*<StatusIcon/g, appOnly: true, skipFile: (f) => f.endsWith('/parts/task.tsx') },
]
const isApp = (f) => f.includes('/apps/desktop/src/')

const exts = /\.(tsx?|css|mjs)$/
const files = []
const walk = (d) => {
  for (const name of readdirSync(d)) {
    if (name === 'node_modules' || name === 'dist') continue
    const p = join(d, name)
    const s = statSync(p)
    if (s.isDirectory()) walk(p)
    // 규칙은 `/` 로 경로를 맞춘다 (Windows 는 `\`)
    else if (exts.test(name) && !ALLOW_FILES.has(name) && !/\.test\./.test(name)) files.push(p.replaceAll('\\', '/'))
  }
}
for (const d of dirs) {
  try {
    walk(d)
  } catch {
    // 없는 폴더는 건너뛴다
  }
}

const problems = []
for (const f of files) {
  const lines = readFileSync(f, 'utf8').split('\n')
  lines.forEach((line, i) => {
    if (line.includes('tokens-ok')) return // 의도된 예외 표시
    for (const r of rules) {
      if (r.appOnly && !isApp(f)) continue
      if (r.skipFile?.(f)) continue
      if (r.skipLine?.(line)) continue
      r.re.lastIndex = 0
      let m
      while ((m = r.re.exec(line))) problems.push(`${relative(root, f)}:${i + 1}: ${r.name}: ${m[0]}`)
    }
  })
}

if (problems.length) {
  console.error(`토큰 규칙 위반 ${problems.length}건:\n` + problems.join('\n'))
  process.exit(1)
}
console.log(`토큰 규칙 통과 (${files.length}개 파일)`)
