// 화면이 고칠 수 있는 설정 키(settings 크레이트 EDITABLE)가 모두 화면에 있는가 (Settings, 그리고 플러그인 · 마켓플레이스처럼 그 설정을 옮겨 둔 화면).
//   node scripts/check-settings.mjs
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const apps = fileURLToPath(new URL('..', import.meta.url))
const rust = readFileSync(join(apps, 'src/modules/settings/src/lib.rs'), 'utf8')
const editable = [...rust.matchAll(/Editable::new\(\s*"([^"]+)"/g)].map((m) => m[1])
const secrets = [...(rust.match(/SETTABLE_SECRETS[^=]*=\s*&\[([\s\S]*?)\];/)?.[1] ?? '').matchAll(/"([^"]+)"/g)].map((m) => m[1])

let ui = ''
function walk(d) {
  for (const n of readdirSync(d)) {
    const p = join(d, n)
    if (statSync(p).isDirectory()) walk(p)
    else if (/\.tsx?$/.test(n)) ui += readFileSync(p, 'utf8') + '\n'
  }
}
walk(join(apps, 'src/apps/desktop/src/screens'))

const missing = []
for (const path of editable) if (!ui.includes(`'${path}'`)) missing.push(`setting ${path}`)
for (const key of secrets) {
  const [kind, id] = key.split('/')
  // providers/<id>/api_key 는 AgentsPage 의 PROVIDERS 목록으로 그린다
  const shown = ui.includes(`'${key}'`) || (kind === 'providers' && ui.includes(`id: '${id}'`))
  if (!shown) missing.push(`secret ${key}`)
}
if (missing.length) {
  for (const m of missing) console.error(`error 화면에 없음: ${m}`)
  process.exit(1)
}
console.log(`settings:check ok — ${editable.length} settings, ${secrets.length} secrets`)
