import { describe, expect, it } from 'vitest'
import { fileUrl, parseFileRef, splitFileRefs, type FileRef, type FileRefSource } from '../src/lib/file-links'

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

// ── 상대 경로: `find` 가 답한 것만 ──

/** 물어본 것은 모두 있다고 답한다 */
const FOUND = (p: string) => `/found/${p}`
const WIN = (p: string) => `C:\\w\\${p.replaceAll('/', '\\')}`

// pairwise: source × shape × find × suffix × lookalike (27 묶음). 기대값이 null 이면 글 그대로다
describe('상대 경로 — pairwise', () => {
  const cases: [FileRefSource, string, ((p: string) => string) | undefined, FileRef | null][] = [
    ['code', 'src/app.ts', FOUND, { path: '/found/src/app.ts' }],
    ['code', './example.com/a.html:3', undefined, null],
    ['code', '../src/app:3:7', WIN, null],
    ['code', '.github/v1.2#L42', undefined, null],
    ['code', '문서/@팀/설계.md:3:7', undefined, null],
    ['text', 'src/app:3', undefined, null],
    ['text', './src/app.ts#L42', WIN, null],
    ['text', '../example.com/a.html', undefined, null],
    ['text', '.cache/example.com/a.html:3:7', FOUND, { path: '/found/.cache/example.com/a.html', line: 3, col: 7 }],
    ['text', '문서/v1.2:3', WIN, null],
    ['href', 'example.com/a.html:3:7', WIN, null],
    ['href', './@acme/ui.css:3', FOUND, { path: '/found/./@acme/ui.css', line: 3 }],
    ['href', '../src/app.ts:3', undefined, null],
    ['href', '.github/CODEOWNERS', WIN, null],
    ['href', '%EB%AC%B8%EC%84%9C/%EC%84%A4%EA%B3%84#L42', FOUND, null],
    ['text', '../@acme/ui.css#L42', FOUND, null],
    ['href', './feat/v1.2', FOUND, null],
    ['code', 'example.com/a.html#L42', FOUND, null],
    ['code', './src/app.ts:3:7', FOUND, { path: '/found/./src/app.ts', line: 3, col: 7 }],
    ['code', '.github/workflows/ci.yml:3', FOUND, { path: '/found/.github/workflows/ci.yml', line: 3 }],
    ['code', '문서/설계.md', FOUND, { path: '/found/문서/설계.md' }],
    ['code', 'feat/v1.2:3:7', FOUND, null],
    ['code', '@acme/ui.css', WIN, null],
    ['code', './src/app', FOUND, null],
    ['code', '../feat/v1.2', FOUND, null],
    ['code', '.cache/@acme/ui.css', FOUND, { path: '/found/.cache/@acme/ui.css' }],
    ['code', '예시.com/보고서.html', FOUND, null],
  ]
  it.each(cases)('%s · %s', (from, raw, find, want) => {
    if (from === 'text') expect(splitFileRefs(`see ${raw} now`, find).filter((s) => typeof s !== 'string')).toEqual(want ? [{ text: raw, ref: want }] : [])
    else expect(parseFileRef(raw, from, find)).toEqual(want)
  })
})

describe('상대 경로 — 자세히', () => {
  it('찾지 못한 파일은 글 그대로다', () => {
    const only = (p: string) => (p === 'src/app.ts' ? '/w/src/app.ts' : undefined)
    expect(parseFileRef('src/gone.ts', 'code', only)).toBeNull()
    expect(splitFileRefs('src/gone.ts, src/app.ts', only)).toEqual(['src/gone.ts, ', { text: 'src/app.ts', ref: { path: '/w/src/app.ts' } }])
  })
  it('줄 번호 · 조사 · 문장부호 · 괄호를 뗀 경로로 묻는다', () => {
    const asked: string[] = []
    const find = (p: string) => (asked.push(p), FOUND(p))
    const ref = { path: '/found/src/app.ts', line: 42 }
    expect(splitFileRefs('수정한 src/app.ts:42에 있어요.', find)).toEqual(['수정한 ', { text: 'src/app.ts:42', ref }, '에 있어요.'])
    expect(splitFileRefs('(src/app.ts:42), ok', find)).toEqual(['(', { text: 'src/app.ts:42', ref }, '), ok'])
    expect(parseFileRef('src/app.ts#L42', 'href', find)).toEqual(ref)
    expect(asked).toEqual(['src/app.ts', 'src/app.ts', 'src/app.ts'])
  })
  it('마크다운 링크의 #L줄 은 줄 번호다 (절대 경로도)', () => {
    expect(parseFileRef('src/app.ts#L42-L51', 'href', FOUND)).toEqual({ path: '/found/src/app.ts', line: 42 })
    expect(parseFileRef('/w/a.ts#L3', 'href')).toEqual({ path: '/w/a.ts', line: 3 })
  })
  it('명령 · 할당 · 옵션 · 목록 · 주소 · 분수 · 한 마디 이름은 묻지도 않는다', () => {
    const never = (p: string): string => {
      throw new Error(`asked ${p}`)
    }
    for (const s of ['cat src/a.ts', 'OUT=dist/a.js', '--out=dist/a.js', '-o/dist/a.js', 'a/b.ts,c/d.ts', 'https://h/a.ts', 'localhost:3000/a.js', 'www.example.com/a.html', '3/4.5mm', 'app.ts', 'app.ts:42', 'src/**/*.ts', 'src//a.ts', 'src/', 'and/or', 'a@b.com/x.y'])
      expect(parseFileRef(s, 'code', never), s).toBeNull()
    const text = 'see https://example.com/a/b.pdf, localhost:3000/a.js and/or src/'
    expect(splitFileRefs(text, never)).toEqual([text])
  })
  it('절대 경로 · ~/ 는 묻지 않고 그대로다', () => {
    const never = (p: string): string => {
      throw new Error(`asked ${p}`)
    }
    expect(parseFileRef(KO, 'code', never)).toEqual({ path: KO })
    expect(parseFileRef('~/a.md:3', 'code', never)).toEqual({ path: '~/a.md', line: 3 })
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

  it('round-trip: 상대 경로로 적고 줄 번호를 붙여도 물은 경로는 적은 그대로다', () => {
    const r = rng(77)
    const seg = () => ['src', 'lib', '문서', 'a-b', 'x_1', '(group)', '[slug]', '.cfg'][Math.floor(r() * 8)]!
    for (let i = 0; i < RUNS; i++) {
      const up = Math.floor(r() * 4)
      const tail = [...Array.from({ length: 1 + Math.floor(r() * 3) }, seg), `f${i}.ts`].join('/')
      const rel = up ? `${'../'.repeat(up)}${tail}` : r() < 0.5 ? `./${tail}` : tail
      const line = 1 + Math.floor(r() * 999)
      expect(parseFileRef(`${rel}:${line}`, 'code', FOUND), rel).toEqual({ path: `/found/${rel}`, line })
    }
  })

  it('invariant: 조각을 이으면 원래 글이고, 물은 것만 상대 경로 링크가 된다. find 가 없거나 늘 모르면 링크가 없던 때와 같다', () => {
    const r = rng(4321)
    const words = ['src/app.ts:42', './a/b.md', '../../x/y.json', 'and/or', 'example.com/a.html', 'feat/v1.2', '@s/p.js', '에', '있어요.', '(', ')', ',', '/w/z/c.pdf', '~/a/b.md:3', 'https://h/a/b.ts', '\n', '//', '..', './', '문서/설계.md에']
    for (let i = 0; i < RUNS; i++) {
      const text = Array.from({ length: 1 + Math.floor(r() * 9) }, () => words[Math.floor(r() * words.length)]!).join(r() < 0.6 ? ' ' : '')
      const asked = new Set<string>()
      const out = splitFileRefs(text, (p) => (asked.add(FOUND(p)), FOUND(p)))
      expect(out.map((s) => (typeof s === 'string' ? s : s.text)).join(''), text).toBe(text)
      const relative = out.flatMap((s) => (typeof s === 'string' || /^(\/|~\/)/.test(s.text) ? [] : [s.ref.path]))
      expect(new Set(relative), text).toEqual(asked)
      expect(splitFileRefs(text, () => undefined), text).toEqual(splitFileRefs(text))
    }
  })
})
