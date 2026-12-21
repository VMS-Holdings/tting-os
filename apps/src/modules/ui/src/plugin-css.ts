// 플러그인 iframe 에 init 때 주입하는 CSS: 토큰 + 최소 바탕.
import tokensCss from './tokens.css?raw'

const pluginBaseCss = `
html, body { background: var(--bg); color: var(--ink); font-family: -apple-system, BlinkMacSystemFont, "Apple SD Gothic Neo", "Pretendard", sans-serif; font-size: 14px; line-height: 1.5; word-break: keep-all; margin: 0; }
:root:lang(ja) body, :root:lang(zh) body { word-break: normal; }
* { border-color: var(--line); }
a { color: var(--ink); text-decoration-color: var(--accent); text-underline-offset: 4px; }
code, kbd, pre { font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace; }
`

export const pluginTokensCss: string = tokensCss + pluginBaseCss
export const tokensCssRaw: string = tokensCss
