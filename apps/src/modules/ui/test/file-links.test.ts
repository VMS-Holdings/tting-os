import { describe, expect, it } from 'vitest'
import { fileUrl, parseFileRef, splitFileRefs, type FileRef } from '../src/lib/file-links'

const KO = '/Users/jin/.tting/workspace/out/자금조달계획서_조용진.pdf'

/** 글을 나눈 결과에서 링크만 */
const refs = (text: string) => splitFileRefs(text).filter((s): s is { text: string; ref: FileRef } => typeof s !== 'string')

// pairwise: source × prefix × name × suffix × trailing (16 묶음)
describe('parseFileRef / splitFileRefs — pairwise', () => {
  it('inline_code · absolute · ascii · none', () => {
    expect(parseFileRef('/Users/jin/src/app.ts', 'code')).toEqual({ path: '/Users/jin/src/app.ts' })
  })
  it('inline_code · tilde · korean · line · punctuation (마침표는 코드 밖)', () => {
    expect(parseFileRef('~/문서/보고서.pdf:12', 'code')).toEqual({ path: '~/문서/보고서.pdf', line: 12 })
  })
  it('inline_code · relative · with_space · line_col', () => {
    expect(parseFileRef('src/my app.ts:3:7', 'code')).toBeNull()
  })
  it('plain_text · absolute · korean · line_col · none', () => {
    expect(refs(`열기: ${KO}:4:2`)).toEqual([{ text: `${KO}:4:2`, ref: { path: KO, line: 4, col: 2 } }])
  })
  it('plain_text · tilde · with_space · none · punctuation — 띄어쓰기 앞에서 끊겨 파일이 아니다', () => {
    expect(refs('see ~/My Docs/a.pdf, ok')).toEqual([])
  })
  it('plain_text · relative · ascii · line · korean_particle', () => {
    expect(refs('src/app.ts:42에 있어요')).toEqual([])
  })
  it('md_link_path · absolute · with_space · line (micromark 가 퍼센트 인코딩한 href)', () => {
    expect(parseFileRef('/Users/jin/My%20Files/a%20b.pdf:3', 'href')).toEqual({ path: '/Users/jin/My Files/a b.pdf', line: 3 })
  })
  it('md_link_path · tilde · ascii · line_col', () => {
    expect(parseFileRef('~/notes/plan.md:10:2', 'href')).toEqual({ path: '~/notes/plan.md', line: 10, col: 2 })
  })
  it('md_link_path · relative · korean — 상대 경로 링크는 그대로 (파일이 아니다)', () => {
    expect(parseFileRef('docs/%EC%84%A4%EA%B3%84.md', 'href')).toBeNull()
  })
  it('md_link_file_url · absolute · ascii', () => {
    expect(parseFileRef('file:///Users/jin/out/report.pdf', 'href')).toEqual({ path: '/Users/jin/out/report.pdf' })
  })
  it('md_link_file_url · korean · line (localhost 호스트)', () => {
    const url = `file://localhost${KO.split('/').map(encodeURIComponent).join('/')}:8`
    expect(parseFileRef(url, 'href')).toEqual({ path: KO, line: 8 })
  })
  it('md_link_file_url · relative · with_space', () => {
    expect(parseFileRef('file:my%20file.pdf', 'href')).toBeNull()
  })
  it('md_link_http · absolute-looking path — http 는 파일이 아니다', () => {
    expect(parseFileRef('https://example.com/Users/a.pdf', 'href')).toBeNull()
  })
  it('md_link_http · korean · line', () => {
    expect(parseFileRef('http://example.com/%EB%B3%B4%EA%B3%A0%EC%84%9C.pdf:3', 'href')).toBeNull()
  })
  it('md_link_http in plain text — URL 의 경로 부분을 파일로 잡지 않는다', () => {
    expect(refs('docs: https://example.com/a/b.pdf, done')).toEqual([])
  })
  it('md_link_file_url · tilde — file:// 에는 ~ 가 오지 않는다', () => {
    expect(parseFileRef('file://~/a.pdf', 'href')).toBeNull()
  })
})

describe('splitFileRefs — 글 속 경로', () => {
  it('한글 조사와 마침표를 떼고 경로만 잡는다', () => {
    expect(splitFileRefs(`파일은 ${KO}에 저장했어요.`)).toEqual(['파일은 ', { text: KO, ref: { path: KO } }, '에 저장했어요.'])
    expect(splitFileRefs(`Saved to ${KO}.`)).toEqual(['Saved to ', { text: KO, ref: { path: KO } }, '.'])
  })
  it('이스케이프되어 글자로 남은 백틱 안의 경로 (입력창이 \\` 로 보낸 글)', () => {
    expect(splitFileRefs(`저장 위치: \`${KO}\`\``)).toEqual(['저장 위치: `', { text: KO, ref: { path: KO } }, '``'])
  })
  it('괄호 · 따옴표 안의 경로', () => {
    expect(refs('(see /tmp/out/a.csv)')).toEqual([{ text: '/tmp/out/a.csv', ref: { path: '/tmp/out/a.csv' } }])
    expect(refs('“/tmp/out/b.csv”')).toEqual([{ text: '/tmp/out/b.csv', ref: { path: '/tmp/out/b.csv' } }])
  })
  it('확장자 없는 경로 · 한 마디 경로 · and/or 는 링크가 아니다', () => {
    expect(refs('run /today or /api/v1/users and/or a/b.pdf')).toEqual([])
  })
  it('끝이 / 인 두 마디 이상 폴더는 링크', () => {
    expect(refs('in /Users/jin/out/ now')).toEqual([{ text: '/Users/jin/out/', ref: { path: '/Users/jin/out/' } }])
  })
  it('경로가 없으면 글 하나', () => {
    expect(splitFileRefs('no paths here')).toEqual(['no paths here'])
    expect(splitFileRefs('')).toEqual([])
  })
})

describe('parseFileRef — code', () => {
  it('공백 있는 절대 경로', () => {
    expect(parseFileRef('/Users/jin/My Files/rates Q1.xlsx', 'code')).toEqual({ path: '/Users/jin/My Files/rates Q1.xlsx' })
  })
  it('앞뒤 공백은 지운다', () => {
    expect(parseFileRef('  /etc/hosts  ', 'code')).toEqual({ path: '/etc/hosts' })
  })
  it('~/ 한 마디도 링크', () => {
    expect(parseFileRef('~/Downloads', 'code')).toEqual({ path: '~/Downloads' })
  })
  it('코드 · 명령 · 글롭 · 한 마디 · 여러 줄은 링크가 아니다', () => {
    for (const s of ['DISTINCT ON', '(advertiser_id, user_key)', '/today', '/src/**/*.ts', 'ls /tmp/a.txt', '/a/b\n/c/d', '$HOME/a.txt', '~user/a.txt', '/', '~/', '//server/share/a.pdf'])
      expect(parseFileRef(s, 'code'), s).toBeNull()
  })
  it('code 는 퍼센트 글자를 풀지 않는다 (글자 그대로의 경로)', () => {
    expect(parseFileRef('/tmp/100%20.txt', 'code')).toEqual({ path: '/tmp/100%20.txt' })
  })
})

describe('fileUrl', () => {
  it('한글 · 공백을 인코딩하고 / 는 남긴다', () => {
    expect(fileUrl('/Users/jin/My Files/보고서.pdf')).toBe('file:///Users/jin/My%20Files/%EB%B3%B4%EA%B3%A0%EC%84%9C.pdf')
  })
  it('~/ 는 file URL 로 만들 수 없다', () => {
    expect(fileUrl('~/a.pdf')).toBeUndefined()
  })
})

// ── 속성 시험 (고정 씨앗의 무작위 입력) ──

function rng(seed: number) {
  let s = seed >>> 0
  return () => {
    s = (s + 0x6d2b79f5) >>> 0
    let t = s
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}
const ALPHABET = ['a', 'Z', '0', '_', '-', '.', ' ', '자', '금', '조', '달', '%', '#', '(', ')', '+', '한', 'é', '&', '\'']
const EXT = ['pdf', 'md', 'ts', 'xlsx', 'png', 'tar.gz']
function genSegment(r: () => number): string {
  const n = 1 + Math.floor(r() * 8)
  let s = ''
  for (let i = 0; i < n; i++) s += ALPHABET[Math.floor(r() * ALPHABET.length)]
  // 마디가 공백 · 점만으로 되거나 앞뒤 공백이면 사람이 쓰는 경로가 아니다
  s = s.trim().replace(/^\.+$/, '')
  return s || 'x'
}
function genPath(r: () => number): string {
  const depth = 1 + Math.floor(r() * 4)
  const segs = Array.from({ length: depth }, () => genSegment(r))
  return `/${segs.join('/')}/${genSegment(r)}.${EXT[Math.floor(r() * EXT.length)]}`
}
const RUNS = 500

describe('properties', () => {
  it('round-trip: fileUrl → parseFileRef(href) 는 같은 경로를 돌려준다 (한글 · 공백 · % 포함)', () => {
    const r = rng(42)
    for (let i = 0; i < RUNS; i++) {
      const p = genPath(r)
      expect(parseFileRef(fileUrl(p)!, 'href'), p).toEqual({ path: p })
    }
  })

  it('round-trip: :line:col 을 붙여 읽으면 경로와 줄이 돌아온다', () => {
    const r = rng(7)
    for (let i = 0; i < RUNS; i++) {
      const p = genPath(r).replace(/ /g, '_')
      const line = 1 + Math.floor(r() * 999)
      const col = 1 + Math.floor(r() * 99)
      expect(parseFileRef(`${p}:${line}:${col}`, 'code')).toEqual({ path: p, line, col })
      expect(parseFileRef(`${p}:${line}`, 'code')).toEqual({ path: p, line })
    }
  })

  it('idempotence: 읽어 낸 경로를 다시 읽어도 같다', () => {
    const r = rng(9)
    for (let i = 0; i < RUNS; i++) {
      const p = genPath(r)
      const once = parseFileRef(`${p}:${1 + Math.floor(r() * 50)}`, 'code')!
      expect(parseFileRef(once.path, 'code')).toEqual({ path: once.path })
    }
  })

  it('invariant: 나눈 조각을 이으면 원래 글이고, 링크 경로는 / 나 ~/ 로 시작하고 :줄 로 끝나지 않는다', () => {
    const r = rng(1234)
    const words = ['파일은', '에', '저장했어요.', 'see', '(', ')', 'and/or', 'https://example.com/a/b.pdf', '/today', '.', ',', '~/a/b.md:3', '\n']
    for (let i = 0; i < RUNS; i++) {
      const parts: string[] = []
      const n = 1 + Math.floor(r() * 8)
      for (let j = 0; j < n; j++) parts.push(r() < 0.4 ? genPath(r).replace(/ /g, '') : words[Math.floor(r() * words.length)]!)
      const text = parts.join(r() < 0.5 ? ' ' : '')
      const out = splitFileRefs(text)
      expect(out.map((s) => (typeof s === 'string' ? s : s.text)).join(''), text).toBe(text)
      for (const s of out) {
        if (typeof s === 'string') continue
        expect(s.ref.path).toMatch(/^(\/|~\/)/)
        expect(s.ref.path).not.toMatch(/:\d+$/)
        expect(s.text.startsWith(s.ref.path)).toBe(true)
      }
    }
  })

  it('idempotence: 링크 조각의 글을 다시 나누면 그 링크 하나다', () => {
    const r = rng(99)
    for (let i = 0; i < RUNS; i++) {
      const p = genPath(r).replace(/ /g, '')
      for (const s of splitFileRefs(`see ${p}에 있어요`)) {
        if (typeof s === 'string') continue
        expect(splitFileRefs(s.text)).toEqual([s])
      }
    }
  })

  it('invariant: http(s) · mailto 주소는 무엇이든 파일이 아니다', () => {
    const r = rng(5)
    for (let i = 0; i < RUNS; i++) {
      const p = genPath(r)
      for (const scheme of ['http://h', 'https://h', 'mailto:a@b'])
        expect(parseFileRef(`${scheme}${encodeURI(p)}`, 'href')).toBeNull()
    }
  })
})
