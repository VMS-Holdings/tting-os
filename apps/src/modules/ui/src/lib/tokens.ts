// 토큰 이름 목록 (갤러리 · 문서용). 값은 theme.css 에만 있다.
export const COLOR_TOKENS = [
  { name: 'bg', use: '창 바탕' },
  { name: 'panel', use: '카드 · 메뉴 · 다이얼로그 · 팝오버' },
  { name: 'sidebar', use: '왼쪽 사이드바' },
  { name: 'ink', use: '본문 · 제목 글자', text: true },
  { name: 'ink2', use: '보조 글 · 칸 제목 · 메타', text: true },
  { name: 'ink3', use: '점 · 자리표 · 비활성 전용 (글자 금지)' },
  { name: 'line', use: '테두리 · 구분선' },
  { name: 'input', use: '입력칸 테두리' },
  { name: 'ring', use: '포커스 링' },
  { name: 'muted', use: '버튼 호버 바탕' },
  { name: 'hover', use: '행 호버 · 인라인 코드 바탕' },
  { name: 'selected', use: '선택된 행 · 활성 탭' },
  { name: 'accent', use: '강조 · 확인 대기 · 링크 (점/테두리/밑줄 권장)' },
  { name: 'accent-soft', use: '옅은 강조 배지 · 선택 바탕' },
  { name: 'danger', use: '오류 · 삭제 · 지연 (점 + ink2 글자 권장)' },
  { name: 'warn', use: '경고 띠 · 상태 점' },
  { name: 'ok', use: '연결됨 점 · 성공 알림' },
  { name: 'up', use: '시세 상승 (국내 관례 빨강)', text: true },
  { name: 'down', use: '시세 하락 (국내 관례 파랑)', text: true },
  { name: 'on-danger', use: '진한 위험 바탕 위 글자 (쓸어 연 삭제 · 탭바 숫자 배지)' },
  { name: 'chrome', use: '모바일 앱 바 · 탭바 바탕 (반투명 panel)' },
] as const

export const FONT_SIZES = [
  { cls: 'text-body', px: 14, use: '본문' },
  { cls: 'text-sub', px: 13, use: '보조' },
  { cls: 'text-meta', px: 12, use: '메타' },
  { cls: 'text-min', px: 11, use: '최소' },
] as const

/** 폰 화면 부품 전용 글자. 데스크톱 화면은 위 4단계만 */
export const MOBILE_FONT_SIZES = [
  { cls: 'text-m-large', px: 28, use: '큰 제목 (앱 바 large)' },
  { cls: 'text-m-title', px: 17, use: '앱 바 제목 · 시트 제목' },
  { cls: 'text-m-body', px: 16, use: '셀 제목 · 본문 · 입력칸' },
  { cls: 'text-m-sub', px: 15, use: '보조 · 버튼' },
  { cls: 'text-m-meta', px: 13, use: '메타 · 칩' },
] as const

/** 모바일 크기 (spacing 이름: h-touch · px-gutter · h-tabbar 등) */
export const MOBILE_SIZES = [
  { name: 'touch', px: 44, use: '누르는 자리 최소 (손가락)' },
  { name: 'appbar', px: 52, use: '앱 바 한 줄 (안전 영역 뺀 높이)' },
  { name: 'tabbar', px: 56, use: '아래 탭바 (안전 영역 뺀 높이)' },
  { name: 'fab', px: 56, use: '떠 있는 버튼' },
  { name: 'gutter', px: 16, use: '화면 좌우 여백' },
] as const

/** 모바일 배치를 데스크톱 배치로 바꾸는 너비 (Tailwind md) */
export const DESKTOP_BREAKPOINT = 768

export const RADII = [
  { cls: 'rounded-sm', px: 6, use: '칩' },
  { cls: 'rounded-md', px: 8, use: '버튼 · 입력' },
  { cls: 'rounded-lg', px: 10, use: '카드' },
  { cls: 'rounded-xl', px: 14, use: '다이얼로그' },
] as const

export const GRAPH_TOKENS = ['analysis', 'issue', 'system', 'spec', 'person', 'other'] as const
export type GraphKind = (typeof GRAPH_TOKENS)[number]
export const GRAPH_EDGE_TOKENS = ['source', 'contains', 'ref', 'rel'] as const
export type GraphEdgeKind = (typeof GRAPH_EDGE_TOKENS)[number]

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
