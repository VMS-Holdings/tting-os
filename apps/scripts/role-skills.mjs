// 스킬 묶음(catalog/<분야>/<스킬>/)을 apps/skills/role-skills/<스킬>/ 로 가져온다. 묶음에서 빠진 스킬은 지운다.
//   node scripts/role-skills.mjs <묶음 폴더>
// 모델이 스킬을 고를 때 읽는 description 은 영어로 이 레포에 두고, 다시 가져와도 그대로 남긴다.
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { basename, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const SKIP = new Set(['evals', '__pycache__', 'node_modules', '.DS_Store'])
const source = process.argv[2]
if (!source || !existsSync(join(source, 'catalog'))) {
  console.error('usage: node scripts/role-skills.mjs <folder with catalog/>')
  process.exit(1)
}

const target = fileURLToPath(new URL('../skills/role-skills', import.meta.url))
const dirs = (d) => readdirSync(d).filter((n) => !n.startsWith('.') && statSync(join(d, n)).isDirectory())
const found = new Map()
for (const category of dirs(join(source, 'catalog'))) {
  for (const name of dirs(join(source, 'catalog', category))) {
    const dir = join(source, 'catalog', category, name)
    if (existsSync(join(dir, 'SKILL.md'))) found.set(name, dir)
  }
}

function split(text) {
  const m = /^---\n([\s\S]*?)\n---\n?/.exec(text)
  return { head: m?.[1] ?? '', body: m ? text.slice(m[0].length) : text }
}
const description = (file) =>
  existsSync(file) ? /^description:\s*(.+)$/m.exec(split(readFileSync(file, 'utf8')).head)?.[1] : undefined

mkdirSync(target, { recursive: true })
const missing = []
for (const [name, dir] of found) {
  const dest = join(target, name)
  const kept = description(join(dest, 'SKILL.md'))
  rmSync(dest, { recursive: true, force: true })
  cpSync(dir, dest, { recursive: true, filter: (p) => !SKIP.has(basename(p)) })
  const { body } = split(readFileSync(join(dir, 'SKILL.md'), 'utf8'))
  writeFileSync(join(dest, 'SKILL.md'), `---\nname: ${name}\ndescription: ${kept ?? 'TODO'}\n---\n${body}`)
  if (!kept) missing.push(name)
}
for (const name of dirs(target)) if (!found.has(name)) rmSync(join(target, name), { recursive: true })

console.log(`${found.size} skills -> ${target}`)
if (missing.length) {
  console.error(`write an English description for: ${missing.join(', ')}`)
  process.exit(1)
}
