import * as React from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import { Markdown } from '../src/components/markdown'

const KO = '/Users/jin/.tting/workspace/out/자금조달계획서_조용진.pdf'
const html = (md: string, on = true) =>
  renderToStaticMarkup(on ? <Markdown onFile={() => {}} fileTitle={(p) => `Open ${p}`}>{md}</Markdown> : <Markdown>{md}</Markdown>)
const attr = (s: string) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;')

describe('Markdown onFile', () => {
  it('인라인 코드 속 한글 경로가 파일 링크가 되고 코드 모양은 남는다', () => {
    const out = html(`저장: \`${KO}\``)
    expect(out).toContain(`data-file-link="${KO}"`)
    expect(out).toContain(`title="Open ${KO}"`)
    expect(out).toMatch(/<a [^>]*data-file-link[^>]*><code[^>]*>\/Users\/jin\/.tting\/workspace\/out\/자금조달계획서_조용진.pdf<\/code><\/a>/)
  })

  it('글 속 경로는 :줄 을 보이되 경로에서 떼고, 조사는 링크 밖에 둔다', () => {
    const out = html('쿼리는 /Users/jin/out/billing.sql:12에 있어요')
    expect(out).toContain('data-file-link="/Users/jin/out/billing.sql"')
    expect(out).toContain('>/Users/jin/out/billing.sql:12</a>에 있어요')
  })

  it('file:// 링크와 꺾쇠 경로 링크의 공백 · 한글을 푼다', () => {
    expect(html('[표](<file:///Users/jin/My%20Files/%EB%B3%B4%EA%B3%A0.xlsx>)')).toContain(`data-file-link="/Users/jin/My Files/보고.xlsx"`)
    expect(html('[표](</Users/jin/My Files/보고.xlsx:3>)')).toContain(`data-file-link="/Users/jin/My Files/보고.xlsx"`)
  })

  it('http 링크 · 링크 안의 코드는 그대로다 (a 안에 a 가 없다)', () => {
    const out = html(`[\`${KO}\`](https://example.com/x.pdf) and https://example.com/a/b.pdf`)
    expect(out).not.toContain('data-file-link')
    expect(out).toContain('href="https://example.com/x.pdf"')
    // GFM 이 맨 주소도 링크로 만든다: 둘 다 https 이고 a 안에 a 가 없다
    expect(out.match(/<a [^>]*href="([^"]*)"/g)?.map((a) => a.replace(/.*href="/, '').replace(/"$/, ''))).toEqual(['https://example.com/x.pdf', 'https://example.com/a/b.pdf'])
    expect(out).not.toMatch(/<a [^>]*>(?:(?!<\/a>).)*<a /)
  })

  it('코드 블록 속 경로는 링크가 아니다', () => {
    expect(html(`\`\`\`\ncat ${KO}\n\`\`\``)).not.toContain('data-file-link')
  })

  it('onFile 을 주지 않은 화면은 예전과 같다', () => {
    const md = `\`${KO}\` [f](<file:///tmp/a.pdf>) /tmp/x/a.pdf`
    const out = html(md, false)
    expect(out).not.toContain('data-file-link')
    expect(out).not.toContain('file:')
  })

  it('href 는 한글 · 공백을 인코딩한 file URL', () => {
    expect(html('`/Users/jin/a b/보고.pdf`')).toContain(`href="${attr('file:///Users/jin/a%20b/%EB%B3%B4%EA%B3%A0.pdf')}"`)
  })

  it('findFile 이 답한 상대 경로만 링크가 되고, 풍선 도움말은 전체 경로다', () => {
    const asked: string[] = []
    const find = (p: string) => (asked.push(p), p === 'src/gone.ts' ? undefined : `/w/${p}`)
    const md = '`src/app.ts:42` · src/b.ts에 · [설정](config/a.yml#L7) · src/gone.ts · [홈](docs/) · and/or\n\n```\nsrc/in-block.ts\n```'
    const at = (findFile?: typeof find) => renderToStaticMarkup(<Markdown onFile={() => {}} fileTitle={(p) => `Open ${p}`} findFile={findFile}>{md}</Markdown>)
    const out = at(find)
    expect(out.match(/data-file-link="[^"]*"/g)).toEqual(['data-file-link="/w/src/app.ts"', 'data-file-link="/w/src/b.ts"', 'data-file-link="/w/config/a.yml"'])
    expect(out).toContain('title="Open /w/src/app.ts"')
    expect(out).toContain('href="file:///w/src/app.ts"')
    expect([...new Set(asked)].sort()).toEqual(['config/a.yml', 'src/app.ts', 'src/b.ts', 'src/gone.ts'])
    expect(at()).not.toContain('data-file-link')
  })

  it('Windows 의 절대 경로로 답해도 경로를 잃지 않는다', () => {
    const out = renderToStaticMarkup(<Markdown onFile={() => {}} findFile={() => 'C:\\w\\src\\app.ts'}>{'`src/app.ts`'}</Markdown>)
    expect(out).toContain('data-file-link="C:\\w\\src\\app.ts"')
  })
})
