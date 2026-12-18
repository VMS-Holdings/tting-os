// 토큰 이름 목록 (갤러리 · 문서용). 값은 theme.css 에만 있다.
export const COLOR_TOKENS = [
  { name: 'bg', use: '창 바탕' },
  { name: 'panel', use: '카드 · 메뉴 · 다이얼로그 · 팝오버' },
  { name: 'sidebar', use: '왼쪽 사이드바' },
  { name: 'tertiary', use: '카드를 담는 칸 (보드 칸)' },
  { name: 'ink', use: '본문 · 제목 글자', text: true },
  { name: 'ink2', use: '보조 글 · 칸 제목 · 메타', text: true },
  { name: 'ink3', use: '점 · 자리표 · 비활성 전용 (글자 금지)' },
  { name: 'line', use: '테두리 · 구분선' },
  { name: 'input', use: '입력칸 테두리' },
  { name: 'ring', use: '포커스 링' },
  { name: 'muted', use: '버튼 호버 바탕' },
  { name: 'hover', use: '행 호버 · 인라인 코드 바탕' },
  { name: 'selected', use: '선택된 행 · 활성 탭' },
  { name: 'accent', use: '내 답 · 확인을 기다림 · 고른 것 · 링크 (점/테두리/밑줄 권장)' },
  { name: 'accent-soft', use: '옅은 강조 배지 · 선택 바탕' },
  { name: 'danger', use: '오류 · 삭제 · 지연 (점 + ink2 글자 권장)' },
  { name: 'warn', use: '진행 중 점 · 경고 띠' },
  { name: 'ok', use: '검토 중 · 연결됨 점 · 성공 알림' },
  { name: 'task-done', use: '끝난 할 일 · Run' },
  { name: 'folder', use: 'Explorer 폴더 그림 뒤판' },
  { name: 'folder-front', use: 'Explorer 폴더 그림 앞판' },
  { name: 'paper', use: 'PDF 쪽 바탕 (두 테마 모두 흰 종이)' },
  { name: 'up', use: '시세 상승 (국내 관례 빨강)', text: true },
  { name: 'down', use: '시세 하락 (국내 관례 파랑)', text: true },
] as const

export const GRAPH_TOKENS = ['analysis', 'issue', 'system', 'spec', 'person', 'other'] as const
export type GraphKind = (typeof GRAPH_TOKENS)[number]
export const GRAPH_EDGE_TOKENS = ['source', 'contains', 'ref', 'rel'] as const
export type GraphEdgeKind = (typeof GRAPH_EDGE_TOKENS)[number]

export const ANSI_TOKENS = ['red', 'green', 'yellow', 'blue', 'magenta', 'cyan'] as const

/** 색 토큰을 계산된 색으로 읽는다 (캔버스처럼 클래스를 못 쓰는 곳용, color-mix 도 풀린다). theme 을 주면 그 테마로 */
export function readTokenColors<N extends string>(names: readonly N[], theme?: 'light' | 'dark'): Record<N, string> {
  const probe = document.createElement('span')
  if (theme) probe.dataset.theme = theme
  document.body.appendChild(probe)
  const out = {} as Record<N, string>
  for (const n of names) {
    probe.style.color = `var(--${n})`
    out[n] = getComputedStyle(probe).color
  }
  probe.remove()
  return out
}
