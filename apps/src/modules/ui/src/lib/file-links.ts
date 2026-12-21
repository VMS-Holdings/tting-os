// 글 속 로컬 파일 경로 찾기 · 다듬기 (대화 메시지의 파일 링크)
//
// - 절대 경로(`/…`)와 `~/…` 는 늘 파일로 본다. 상대 경로는 `find` 가 어느 파일인지 답할 때만 파일로 본다.
// - 끝의 `:줄` · `:줄:칸` 은 경로에서 떼어 따로 둔다.
// - 글 속 경로는 띄어쓰기에서 끝난다(공백 있는 경로는 인라인 코드나 링크로 쓴다). 끝 문장부호 · 한글 조사는 뗀다.

export interface FileRef {
  /** 절대 경로 또는 `~/` 로 시작하는 경로 (`~` 는 앱이 편다). 상대 경로로 쓴 것은 `find` 가 답한 절대 경로 */
  path: string
  line?: number
  col?: number
}

/** 경로의 출처: 인라인 코드 · 글 · 링크 주소(micromark 가 퍼센트 인코딩한 것) */
export type FileRefSource = 'code' | 'text' | 'href'

/** 상대 경로가 가리키는 파일의 절대 경로. 모르면 `undefined` 이고 글 그대로 둔다 */
export type FindFile = (path: string) => string | undefined

/** 글을 나눈 조각: 그냥 글 또는 파일 링크 */
export type FileSegment = string | { text: string; ref: FileRef }

const SUFFIX = /:(\d+)(?::(\d+))?$/
/** 경로에 오면 경로가 아니라 글롭 · 변수 · 명령으로 본다 */
const NOT_PATH = /[*?<>|"`$\n\r\t{}]/
const EXT = /\.[A-Za-z0-9]{1,10}$/
/** 마크다운 링크의 `#L42` · `#L42-L51` */
const HASH_LINE = /#L(\d+)(?:-L?\d+)?$/

// 상대 경로는 `and/or` · `example.com/a` · `feat/v1.2` 와 모양이 비슷해 절대 경로보다 좁게 본다
const REL_SEGMENT = /^[\p{L}\p{M}\p{N}._+@()[\]~%-]+$/u
/** 글자로 시작하고 대소문자가 섞이지 않은 확장자 (`v1.2` · `3/4.5mm` · 붙여 쓴 `yes/no.But` 이 아니다) */
const REL_EXT = /\.(?:[a-z][a-z0-9]{0,9}|[A-Z][A-Z0-9]{0,9})$/

function decode(s: string): string | null {
  try {
    return decodeURIComponent(s)
  } catch {
    return null
  }
}

function withSuffix(raw: string): FileRef {
  const m = SUFFIX.exec(raw)
  if (!m) return { path: raw }
  const ref: FileRef = { path: raw.slice(0, m.index), line: Number(m[1]) }
  if (m[2] !== undefined) ref.col = Number(m[2])
  return ref
}

/** 사람이 파일을 가리킨 경로인가: 절대 경로는 두 마디 이상이거나 확장자가 있고, `~/` 는 한 마디 이상 */
function pathLike(p: string): boolean {
  if (NOT_PATH.test(p) || /\s$/.test(p) || /^\s/.test(p)) return false
  const tilde = p.startsWith('~/')
  if (!tilde && (!p.startsWith('/') || p.startsWith('//'))) return false
  const segs = p.slice(tilde ? 2 : 1).split('/').filter(Boolean)
  if (segs.length === 0) return false
  if (tilde) return true
  return segs.length >= 2 || EXT.test(segs[0] ?? '')
}

/**
 * 사람이 파일을 가리킨 상대 경로인가: 마지막 마디에 확장자가 있고, `./` · `../` 로 시작하거나 두 마디 이상이다.
 * 첫 마디가 도메인(`example.com`) · 패키지(`@scope`) · 옵션(`-o`) 같으면 아니다.
 */
function relativeLike(p: string): boolean {
  const named = p.replace(/^(?:\.{1,2}\/)+/, '')
  const segs = named.split('/')
  if (!segs.every((s) => REL_SEGMENT.test(s)) || !REL_EXT.test(segs.at(-1) ?? '')) return false
  if (named !== p) return true
  const first = segs[0] ?? ''
  return segs.length >= 2 && !/^[@-]/.test(first) && !/.\./.test(first)
}

/**
 * 하나의 글 조각을 파일 경로로 읽는다. 파일이 아니면 `null`. 상대 경로는 `find` 에 묻는다.
 * - `code`: 인라인 코드 전체 (공백 허용, 퍼센트는 글자 그대로)
 * - `text`: 글에서 잘라 낸 경로 (`splitFileRefs` 가 쓴다)
 * - `href`: 마크다운 링크 주소. `file://` URL 또는 경로, 퍼센트 인코딩을 풀고 `#L줄` 을 줄 번호로 읽는다. http 등 다른 scheme 은 `null`
 */
export function parseFileRef(raw: string, from: FileRefSource, find?: FindFile): FileRef | null {
  let s = from === 'code' ? raw.trim() : raw
  if (from === 'href') {
    if (/^file:/i.test(s)) {
      const m = /^file:\/\/(?:localhost)?(\/.*)$/i.exec(s)
      if (!m) return null
      s = m[1] ?? ''
    } else if (/^[a-z][a-z0-9+.-]*:/i.test(s)) {
      return null
    }
    const d = decode(s.replace(HASH_LINE, ':$1'))
    if (d === null) return null
    s = d
  }
  const ref = withSuffix(s)
  if (pathLike(ref.path)) return ref
  const file = find && relativeLike(ref.path) ? find(ref.path) : undefined
  return file ? { ...ref, path: file } : null
}

/** 경로 → `file://` URL (한글 · 공백 · `%` · `#` 를 인코딩). `~/` 는 홈을 몰라 만들 수 없다 */
export function fileUrl(path: string): string | undefined {
  if (!path.startsWith('/')) return undefined
  return `file://${path.split('/').map(encodeURIComponent).join('/')}`
}

/** 글 속 경로 후보: 글 처음 · 공백 · 여는 괄호 · 따옴표 · 글자 그대로의 백틱(이스케이프된 `) 뒤부터 공백 · 닫는 괄호 · 따옴표 앞까지, `/` 가 든 것 */
const CANDIDATE = /(^|[\s(\[{<“‘「『'"`])([^\s()[\]{}<>“”‘’「」『』'"`]*\/[^\s()[\]{}<>“”‘’「」『』'"`]+)/g
const TRAILING = /[.,;:!?…。、，．！？]+$/
/** 마지막 마디: 이름.확장자 [:줄[:칸]] 뒤에 붙은 한글 조사 같은 비 ASCII 글자 */
const LAST = /^(.*\.[A-Za-z0-9]{1,10}(?::\d+){0,2})([^\x00-\x7F]*)$/

/** 글 속 후보에서 링크로 할 앞부분. 없으면 `null` */
function linkPart(candidate: string): string | null {
  let c = candidate.replace(TRAILING, '')
  const slash = c.lastIndexOf('/')
  const last = c.slice(slash + 1)
  if (last === '') {
    // 폴더: 끝이 `/` 이고 두 마디 이상
    return pathLike(c) && c.slice(c.startsWith('~/') ? 2 : 1).split('/').filter(Boolean).length >= 2 ? c : null
  }
  const m = LAST.exec(last)
  if (!m) return null
  c = c.slice(0, slash + 1) + (m[1] ?? '')
  return c
}

/** 글을 그냥 글과 파일 링크 조각으로 나눈다. 조각을 이으면 원래 글이다. `find` 는 `parseFileRef` 와 같다 */
export function splitFileRefs(text: string, find?: FindFile): FileSegment[] {
  const out: FileSegment[] = []
  let at = 0
  for (const m of text.matchAll(CANDIDATE)) {
    const start = m.index + (m[1] ?? '').length
    const part = linkPart(m[2] ?? '')
    if (!part) continue
    const ref = parseFileRef(part, 'text', find)
    if (!ref) continue
    if (start > at) out.push(text.slice(at, start))
    out.push({ text: part, ref })
    at = start + part.length
  }
  if (at < text.length) out.push(text.slice(at))
  return out
}
