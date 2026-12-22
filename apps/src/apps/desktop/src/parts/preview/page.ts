// HTML 결과물을 미리 보기에 맞춘다: 꾸밈이 없는 문서의 기본 모양, 앱 테마 알리기 (화면 없이 시험한다)

/** 꾸밈이 하나도 없는 HTML: `<style>` · 스타일시트 링크 · style 속성이 없다. 본문 조각만 쓴 파일이 여기 든다 */
export const isBare = (html: string) => !/<style[\s>]|<link\b[^>]*\brel\s*=\s*["']?[^"'>]*stylesheet|<[a-z][^<>]*\sstyle\s*=/i.test(html)

/** 꾸밈이 없는 결과물에 입히는 모양. 색은 frameCss 가 셸 토큰 값을 --tting-task-manager-* 로 넘긴다 */
export const BARE_VARS = ['panel', 'ink', 'ink2', 'line', 'tertiary']
export const BARE_RULES = `:root[data-theme="dark"]{color-scheme:dark}
html{background:var(--panel)}
body{max-width:820px;margin:0 auto;padding:32px 28px 64px;color:var(--ink);font:16px/1.65 -apple-system,BlinkMacSystemFont,"Segoe UI","Apple SD Gothic Neo","Malgun Gothic","Hiragino Sans","PingFang SC",sans-serif;overflow-wrap:break-word}
h1{font-size:28px;line-height:1.25;letter-spacing:-.02em;margin:0 0 14px}
h2{font-size:21px;line-height:1.3;margin:36px 0 10px;padding-bottom:6px;border-bottom:1px solid var(--line)}
h3{font-size:17px;margin:26px 0 6px}
h4,h5,h6{font-size:15px;margin:20px 0 4px}
p,ul,ol,dl{margin:0 0 14px}
ul,ol{padding-left:22px}
li{margin:3px 0}
a{color:var(--accent);text-underline-offset:2px}
nav a{display:inline-block;margin-right:12px}
img,svg,video{max-width:100%;height:auto}
hr{border:0;border-top:1px solid var(--line);margin:28px 0}
code,kbd,samp{font-family:ui-monospace,"SF Mono",Menlo,Consolas,monospace;font-size:.86em;background:var(--tertiary);border-radius:4px;padding:.1em .35em}
pre{background:var(--tertiary);font-size:13px;line-height:1.6;padding:14px 16px;border-radius:10px;overflow-x:auto}
pre code{background:none;padding:0;font-size:inherit}
blockquote{margin:16px 0;padding:2px 16px;border-left:3px solid var(--line);color:var(--ink2)}
table{border-collapse:collapse;margin:16px 0;font-size:14px}
th,td{border:1px solid var(--line);padding:8px 12px;text-align:left;vertical-align:top}
th{background:var(--tertiary);font-weight:650}`

const OURS = 'data-tting-task-manager-theme'

/** 앱 테마를 결과물의 `<html data-theme>` 로 알린다. 문서가 스스로 정한 테마는 건드리지 않는다 */
export function followTheme(root: Pick<Element, 'hasAttribute' | 'setAttribute'>, theme: 'light' | 'dark'): void {
  if (root.hasAttribute('data-theme') && !root.hasAttribute(OURS)) return
  root.setAttribute('data-theme', theme)
  root.setAttribute(OURS, '')
}

type Rolls = Pick<Window, 'scrollX' | 'scrollY' | 'scrollTo'>

/**
 * 결과물 창을 (dx, dy) 만큼 굴리고, 못 간 만큼(1px 이 안 되는 자투리)을 돌려준다. 다음에 `left` 로 다시 넘긴다.
 * `scrollBy` 는 쓰지 않는다: 확대 · 축소한 WKWebView 는 iframe 창을 `scrollBy` 로 굴리면 새로 드러난 곳을 그리지 않아
 * 칸이 위(축소면 아래)부터 빈 바탕으로 남는다. 갈 자리를 `scrollTo` 로 주면 그린다.
 * 확대하면 스크롤 자리가 화면 화소에 맞춰 잘려, 자투리를 버리면 작은 휠이 이어질 때 덜 간다.
 */
export function rollBy(w: Rolls, dx: number, dy: number, left: readonly [number, number] = [0, 0]): [number, number] {
  const [x, y] = [w.scrollX + dx + left[0], w.scrollY + dy + left[1]]
  w.scrollTo(x, y)
  // 끝에 닿아 못 간 것은 자투리가 아니다
  const rest = (want: number, got: number) => (Math.abs(want - got) < 1 ? want - got : 0)
  return [rest(x, w.scrollX), rest(y, w.scrollY)]
}

/** 내용 위에 겹쳐 뜨는 스크롤 막대(스크롤할 때만 보이는 것)를 잡을 수 있게 늘 비워 두는 띠의 너비. 화면 pt 다 */
export const BAR_STRIP = 16

type Box = Pick<Element, 'clientWidth' | 'clientHeight' | 'scrollWidth' | 'scrollHeight'>

/**
 * 미리보기 위의 판이 스크롤 막대에 내줄 자리 `[오른쪽, 아래]`(px).
 * 막대가 자리를 차지하면(늘 보이는 설정) 그 폭이다. 차지하지 않으면(겹쳐 뜨는 막대) 문서가 그쪽으로 넘칠 때만 `strip` 이다.
 * `off` 는 그쪽 막대가 아예 없는 문서(`overflow: hidden` 등)다.
 */
export function barRoom(inner: readonly [number, number], view: Box, strip: number, off: readonly [boolean, boolean] = [false, false]): [number, number] {
  const room = (taken: number, over: number, none: boolean) => (taken > 0 ? taken : over > 0 && !none ? strip : 0)
  return [room(inner[0] - view.clientWidth, view.scrollHeight - view.clientHeight, off[0]), room(inner[1] - view.clientHeight, view.scrollWidth - view.clientWidth, off[1])]
}
