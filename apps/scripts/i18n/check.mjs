// i18n 검사. CI 에서 돈다. 실패하면 머지할 수 없다.
//   node scripts/i18n/check.mjs
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parse, TYPE } from '@formatjs/icu-messageformat-parser'

const apps = fileURLToPath(new URL('../..', import.meta.url))
const root = join(apps, 'locales')
const { base, required } = JSON.parse(readFileSync(join(root, 'languages.json'), 'utf8'))
const untranslated = new Set(JSON.parse(readFileSync(join(root, '_untranslated.json'), 'utf8')).keys)
const errors = []
const warnings = []

const PLURAL_NEEDS = { ja: ['other'], 'zh-Hans': ['other'], ko: ['other'], en: ['one', 'other'] }
const needs = (lang) => PLURAL_NEEDS[lang] ?? ['one', 'other']

function load(lang) {
  const dir = join(root, lang)
  const out = new Map()
  let files = []
  try {
    files = readdirSync(dir).filter((f) => f.endsWith('.json')).sort()
  } catch {
    errors.push(`${lang}: folder missing`)
    return { files, out }
  }
  for (const f of files) {
    const ns = f.replace(/\.json$/, '')
    const obj = JSON.parse(readFileSync(join(dir, f), 'utf8'))
    for (const [k, v] of Object.entries(obj)) out.set(`${ns}.${k}`, v)
  }
  return { files, out }
}

function args(ast, acc = new Set(), plurals = []) {
  for (const el of ast) {
    if (el.type === TYPE.argument || el.type === TYPE.number || el.type === TYPE.date || el.type === TYPE.time) acc.add(el.value)
    if (el.type === TYPE.plural || el.type === TYPE.select) {
      acc.add(el.value)
      if (el.type === TYPE.plural) plurals.push(Object.keys(el.options).filter((k) => !k.startsWith('=')))
      for (const o of Object.values(el.options)) args(o.value, acc, plurals)
    }
    if (el.type === TYPE.tag) args(el.children, acc, plurals)
  }
  return { acc, plurals }
}

const baseSet = load(base)
for (const lang of required) {
  const { files, out } = load(lang)
  // 1. 같은 파일 이름
  if (files.join() !== baseSet.files.join()) errors.push(`${lang}: files differ from ${base} (${files.join(', ')})`)
  // 2. 같은 키
  for (const k of baseSet.out.keys()) if (!out.has(k)) errors.push(`${lang}: missing ${k}`)
  for (const k of out.keys()) if (!baseSet.out.has(k)) errors.push(`${lang}: extra ${k}`)
  let same = 0
  for (const [k, v] of out) {
    // 3. 빈 값
    if (typeof v !== 'string' || !v.trim()) {
      errors.push(`${lang}: empty ${k}`)
      continue
    }
    // 4. 파싱 · 자리표 · 복수 범주
    let ast
    try {
      ast = parse(v, { ignoreTag: true })
    } catch (e) {
      errors.push(`${lang}: ${k}: ${e.message}`)
      continue
    }
    const enV = baseSet.out.get(k)
    if (typeof enV === 'string') {
      const a = [...args(ast).acc].sort().join()
      const b = [...args(parse(enV, { ignoreTag: true })).acc].sort().join()
      if (a !== b) errors.push(`${lang}: ${k}: placeholders {${a}} ≠ ${base} {${b}}`)
      if (lang !== base && v === enV && !untranslated.has(k)) same++
    }
    for (const cats of args(ast).plurals) for (const need of needs(lang)) if (!cats.includes(need)) errors.push(`${lang}: ${k}: plural needs '${need}'`)
  }
  // 6. en 과 같은 값은 5% 이하
  if (lang !== base && out.size && same / out.size > 0.05) errors.push(`${lang}: ${same}/${out.size} values identical to ${base} (> 5%) — translate or add to _untranslated.json`)
}

// 5. 코드가 쓰는 키가 en 에 있다 · 아무도 안 쓰는 키는 경고
//    t('…') 호출 말고도 삼항 · 배열 · Record 안의 키 리터럴, Rust json! 의 키, 매니페스트 "$t:<key>" 를 쓰는 것으로 본다
//    Rust 의 server.* 리터럴 · plugins.notice* · keyed("…") · notice(.., "…") 는 en 에 없으면 오류다
const used = new Set()
const mentioned = new Set()
const dynamic = []
const namespaces = baseSet.files.map((f) => f.replace(/\.json$/, '')).join('|')
const literal = new RegExp(`['"\`]((?:${namespaces})\\.[a-z0-9_.]+)['"\`]`, 'g')
function walk(dir) {
  for (const name of readdirSync(dir)) {
    if (name === 'node_modules' || name === 'dist' || name === 'target' || name === 'gen' || name.startsWith('.')) continue
    const p = join(dir, name)
    if (statSync(p).isDirectory()) walk(p)
    else if (name === 'plugin.json' && p.startsWith(join(apps, 'src/plugins'))) {
      for (const m of readFileSync(p, 'utf8').matchAll(/"\$t:([a-z0-9_]+\.[a-z0-9_.]+)"/g)) used.add(m[1])
    } else if (/\.(tsx?|rs)$/.test(name)) {
      const text = readFileSync(p, 'utf8')
      for (const m of text.matchAll(/\bt\(\s*'([a-z0-9_]+\.[a-z0-9_.]+)'/g)) used.add(m[1])
      for (const m of text.matchAll(/\bt\(\s*"([a-z0-9_]+\.[a-z0-9_.]+)"/g)) used.add(m[1])
      for (const m of text.matchAll(/\b(?:with_key|t)\(\s*\(?\s*"([a-z0-9_]+\.[a-z0-9_.]+)"/g)) used.add(m[1])
      if (name.endsWith('.rs') && !p.includes('/tests/')) {
        const code = text.split('#[cfg(test)]')[0]
        for (const m of code.matchAll(/"(server\.[a-z0-9_]+\.[a-z0-9_.]+)"/g)) used.add(m[1])
        for (const m of code.matchAll(/"(plugins\.notice[a-z0-9_]*)"/g)) used.add(m[1])
        for (const m of code.matchAll(/format!\("((?:[a-z0-9_]+\.)+)\{/g)) dynamic.push(m[1])
        for (const m of code.matchAll(/\b(?:keyed|notice)\(\s*(?:[A-Za-z_:]+\s*,\s*)?"([a-z0-9_]+\.[a-z0-9_.]+)"/g)) used.add(m[1])
      }
      for (const m of text.matchAll(literal)) mentioned.add(m[1])
      for (const m of text.matchAll(/`([a-z0-9_]+\.[a-z0-9_.]*)\$\{/g)) dynamic.push(m[1])
    }
  }
}
walk(join(apps, 'src'))
for (const k of used) if (!baseSet.out.has(k)) errors.push(`code uses missing key ${k}`)
for (const k of baseSet.out.keys()) {
  if (!used.has(k) && !mentioned.has(k) && !dynamic.some((p) => k.startsWith(p))) warnings.push(`unused key ${k}`)
}

// 7. 화면 코드의 글자 리터럴 (JSX 글자 · aria-label="…" · placeholder="…")
function walkUi(dir) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name)
    if (statSync(p).isDirectory()) walkUi(p)
    else if (name.endsWith('.tsx')) {
      const text = readFileSync(p, 'utf8')
      for (const m of text.matchAll(/(?<![=\-\s])>([^<>{}()=&|\n]*\p{L}[^<>{}()=&|\n]*)</gu)) {
        if (m[1].trim()) errors.push(`${relative(apps, p)}: literal UI text "${m[1].trim()}" — use t()`)
      }
      for (const m of text.matchAll(/\b(aria-label|placeholder|title|label)="([^"]*\p{L}[^"]*)"/gu)) {
        errors.push(`${relative(apps, p)}: literal ${m[1]}="${m[2]}" — use t()`)
      }
    }
  }
}
walkUi(join(apps, 'src/apps/desktop/src'))

for (const w of warnings) console.warn(`warn  ${w}`)
if (errors.length) {
  for (const e of errors) console.error(`error ${e}`)
  console.error(`\ni18n:check failed (${errors.length})`)
  process.exit(1)
}
console.log(`i18n:check ok — ${required.length} languages × ${baseSet.out.size} keys (${relative(apps, root)})`)
