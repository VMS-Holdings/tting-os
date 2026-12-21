// 설정 → 연결의 Figma: 사용자가 Figma 에서 만든 토큰을 붙여 넣는다. 토큰 화면은 주소로 바로 열 수 없다.
import { type GuideStep, ServiceGuide } from './ServiceGuide'

const FIGMA = 'https://www.figma.com/files'
/** 서버가 쓰는 권한 (`accounts/src/figma.rs`) */
const SCOPES = ['current_user:read', 'file_comments:read', 'file_comments:write', 'file_content:read', 'file_metadata:read'] as const

const STEPS: GuideStep[] = [
  { text: 'settings.connections.step.figma_settings', shots: ['settings'], open: { label: 'settings.connections.figma_open', url: FIGMA } },
  { text: 'settings.connections.step.figma_generate', shots: ['security', 'generate'], values: SCOPES },
  { text: 'settings.connections.step.figma_copy', shots: ['copy'] },
]

export const FigmaToken = () => <ServiceGuide doc="figma" intro="settings.connections.figma_intro" steps={STEPS} />
