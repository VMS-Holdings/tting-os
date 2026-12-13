// 지식 · 그래프 고정 자료 (knowledge.search · graph · node · health · refresh)
import { emitLocal } from '../api'
import type { GraphCommunity, GraphEdge, GraphNode, GraphResult, KnowledgeHealth, NodeDetail } from '../api-types'
import { iso } from './data'
import { FixtureError, type Handlers } from './types'

type Kind = 'analysis' | 'issue' | 'system' | 'spec' | 'policy' | 'person'

interface Seed {
  id: string
  label: string
  topics: [Kind, string][]
}

// 군집(토픽)마다 개념 목록
const CLUSTERS: Seed[] = [
  {
    id: 'settlement',
    label: '광고 정산',
    topics: [
      ['system', '정산 배치 (ads-billing)'],
      ['spec', '일 단위 정산 집계 기준 (KST 자정)'],
      ['policy', '중복 노출 제거 규칙'],
      ['analysis', '10월 정산 차이 원인 분석'],
      ['issue', 'ADS-412 정산 리포트 자동화'],
      ['issue', '정산 쿼리 타임아웃'],
      ['analysis', '광고주별 정산 편차'],
      ['spec', '주 단위 롤업 정의'],
      ['system', 'impressions.day 인덱스'],
      ['policy', '정산 마감 D+2 규칙'],
      ['issue', '파트너사 정산 데이터 누락'],
      ['analysis', '환율 반영 시점 비교'],
      ['spec', '세금계산서 발행 기준'],
      ['person', '재무팀 오하늘'],
      ['issue', '정산 금액 반올림 차이'],
      ['analysis', '무효 클릭 차감 효과'],
      ['system', '정산 결과 Slack 리포트'],
      ['policy', '정산 이의 제기 기한 7일'],
    ],
  },
  {
    id: 'tracking',
    label: '전환 추적',
    topics: [
      ['system', '전환 픽셀 v3'],
      ['issue', '픽셀 중복 발화 버그'],
      ['spec', '전환 이벤트 스키마'],
      ['analysis', 'iOS 전환 누락률 분석'],
      ['policy', '전환 기여 기간 7일 클릭'],
      ['system', '서버 간 전환 API'],
      ['issue', 'SDK 이벤트 순서 뒤바뀜'],
      ['analysis', '중복 제거 전후 전환율'],
      ['spec', '이벤트 dedupe 키'],
      ['person', '정민호'],
      ['issue', '쿠키 만료로 인한 추적 끊김'],
      ['analysis', '앱·웹 교차 전환'],
      ['system', '전환 로그 수집기'],
      ['policy', '개인정보 해시 처리'],
    ],
  },
  {
    id: 'dashboard',
    label: '캠페인 대시보드',
    topics: [
      ['spec', '전환율 카드 레이아웃'],
      ['system', '대시보드 web 앱'],
      ['analysis', '대시보드 사용 패턴'],
      ['issue', '차트 로딩 지연'],
      ['spec', '지표 정의서 v2'],
      ['person', '이서연'],
      ['issue', '기간 비교 오류'],
      ['analysis', '카드별 클릭률'],
      ['spec', '다크 모드 지원'],
      ['system', '지표 캐시 계층'],
      ['issue', 'CSV 내보내기 깨짐'],
      ['analysis', '경영진 리포트 요구사항'],
    ],
  },
  {
    id: 'bidding',
    label: '입찰',
    topics: [
      ['system', '자동 입찰 엔진'],
      ['policy', '최저 입찰가 규칙'],
      ['analysis', '입찰 단가 이상치 분포'],
      ['issue', '입찰 단가 급등 알림 누락'],
      ['spec', '이상치 기준 3σ'],
      ['person', '정민호 (입찰)'],
      ['analysis', '시간대별 낙찰률'],
      ['system', '입찰 로그 파이프라인'],
      ['issue', '예산 소진 속도 편차'],
      ['policy', '일 예산 상한'],
      ['analysis', '경쟁 강도 지수'],
    ],
  },
  {
    id: 'slack',
    label: 'Slack 연동',
    topics: [
      ['system', 'Slack 알림 봇'],
      ['policy', '봇 권한 범위 (chat:write, users:read)'],
      ['issue', '봇 토큰 만료'],
      ['spec', '#ads-report 메시지 형식'],
      ['analysis', '알림 피로도'],
      ['person', '박서준'],
      ['issue', 'DM 중복 발송'],
      ['spec', '스레드 답글 규칙'],
      ['system', 'Slack 이벤트 구독'],
    ],
  },
  {
    id: 'kg',
    label: '지식 그래프',
    topics: [
      ['system', 'Neo4j 색인'],
      ['system', 'pgvector HNSW'],
      ['spec', '온톨로지 TBox'],
      ['analysis', '색인 재구축 시간'],
      ['issue', '고아 노드 증가'],
      ['policy', '지식 승격 규칙'],
      ['analysis', '임베딩 커버리지'],
      ['spec', 'URN 명명 규칙'],
      ['issue', '중복 개념 병합 실패'],
      ['system', '관계 추론기'],
      ['person', '김하늘'],
    ],
  },
  {
    id: 'onboarding',
    label: '광고주 온보딩',
    topics: [
      ['spec', '온보딩 체크리스트'],
      ['policy', '소재 심사 기준'],
      ['issue', '심사 반려 사유 불명확'],
      ['analysis', '온보딩 소요 시간'],
      ['system', '광고주 계정 API'],
      ['policy', '사업자 확인 서류'],
      ['issue', '대행사 API 키 교체'],
      ['analysis', '첫 캠페인 집행률'],
      ['spec', '반려 사유 분류표'],
    ],
  },
  {
    id: 'retention',
    label: '데이터 보관',
    topics: [
      ['policy', '노출 로그 보관 90일'],
      ['analysis', '180일 보관 비용 추정'],
      ['system', 'S3 수명 주기 규칙'],
      ['issue', '오래된 로그 조회 요청'],
      ['spec', 'Glacier 이관 기준'],
      ['policy', '개인정보 파기 기한'],
      ['analysis', '로그 조회 빈도'],
    ],
  },
]

const TIERS = ['hot', 'warm', 'cold'] as const

// 결정론적 난수 (같은 자료 · 같은 그림)
let s = 42
const rnd = () => {
  s = (s * 1103515245 + 12345) % 2147483648
  return s / 2147483648
}

const NODES: GraphNode[] = []
const BODY: Record<string, string> = {}
for (const c of CLUSTERS) {
  c.topics.forEach(([type, title], i) => {
    const key = `${c.id}:${i}`
    NODES.push({ key, type, title, cluster: c.id, tier: TIERS[(i * 7 + c.id.length) % 3]! })
    BODY[key] = `${c.label} 영역의 ${title}. 최근 대화 · 티켓 · 문서에서 추출된 개념이다.`
  })
}

const EDGES: GraphEdge[] = []
const KINDS = ['rel', 'ref', 'source', 'contains'] as const
const RELS = ['depends_on', 'causes', 'part_of', 'supersedes', 'owned_by', 'related_to']
for (const c of CLUSTERS) {
  const n = c.topics.length
  // 군집 안: 첫 개념(허브)에 여러 개 연결 + 이웃 몇 개
  for (let i = 1; i < n; i++) {
    const hubLink = i < 6 || rnd() < 0.35
    const dst = hubLink ? 0 : Math.floor(rnd() * i)
    const kind = KINDS[Math.floor(rnd() * KINDS.length)]!
    EDGES.push({ src: `${c.id}:${i}`, dst: `${c.id}:${dst}`, kind, rel: kind === 'rel' ? RELS[Math.floor(rnd() * RELS.length)]! : null, inferred: rnd() < 0.2 })
  }
}
// 군집 사이 다리
const BRIDGES: [string, string, string][] = [
  ['settlement:4', 'slack:3', 'depends_on'],
  ['settlement:16', 'slack:0', 'part_of'],
  ['tracking:1', 'settlement:5', 'causes'],
  ['tracking:7', 'dashboard:0', 'related_to'],
  ['dashboard:4', 'settlement:1', 'depends_on'],
  ['bidding:3', 'slack:0', 'depends_on'],
  ['kg:0', 'kg:1', 'related_to'],
  ['kg:5', 'settlement:6', 'related_to'],
  ['onboarding:6', 'slack:1', 'related_to'],
  ['retention:0', 'tracking:13', 'depends_on'],
  ['retention:1', 'settlement:8', 'related_to'],
  ['bidding:8', 'dashboard:7', 'causes'],
  ['onboarding:1', 'onboarding:8', 'supersedes'],
]
for (const [a, b, rel] of BRIDGES) EDGES.push({ src: a, dst: b, kind: 'rel', rel, inferred: rel === 'related_to' })

const degree = (key: string) => EDGES.filter((e) => e.src === key || e.dst === key).length

/** GraphRAG 커뮤니티: 앞 세 군집마다 하나 (요약 문서 키는 군집에서 연결이 가장 많은 노드) */
const COMMUNITY_SUMMARY: Record<string, string> = {
  settlement: '일 단위 정산 배치와 집계 기준(KST 자정) · 중복 노출 제거 · 정산 리포트 자동화를 묶은 무리',
}
function communities(): GraphCommunity[] {
  return CLUSTERS.slice(0, 3).map((c) => {
    const members = NODES.filter((n) => n.cluster === c.id)
    const head = [...members].sort((a, b) => degree(b.key) - degree(a.key))[0]!
    return {
      id: `community-${c.id}`,
      key: head.key,
      label: `${c.label} 커뮤니티`,
      summary: COMMUNITY_SUMMARY[c.id] ?? `${c.label} 관련 개념 ${members.length}개를 묶은 요약`,
      size: members.length,
      cluster: c.id,
    }
  })
}

function graph(args: { types?: string[]; tier?: string; q?: string }): GraphResult {
  let nodes = NODES
  if (args.types?.length) nodes = nodes.filter((n) => args.types!.includes(n.type === 'policy' ? 'spec' : n.type) || args.types!.includes(n.type))
  if (args.tier) nodes = nodes.filter((n) => n.tier === args.tier)
  if (args.q) nodes = nodes.filter((n) => n.title.includes(args.q!))
  const keys = new Set(nodes.map((n) => n.key))
  const edges = EDGES.filter((e) => keys.has(e.src) && keys.has(e.dst))
  const comms = communities()
  const clusters = CLUSTERS.map((c) => {
    const cm = comms.find((x) => x.cluster === c.id)
    return { id: c.id, label: c.label, size: nodes.filter((n) => n.cluster === c.id).length, community: cm?.id ?? null, community_label: cm?.label ?? null, summary: cm?.summary ?? null }
  }).filter((c) => c.size > 0)
  const hubs = nodes
    .map((n) => ({ key: n.key, title: n.title, degree: degree(n.key) }))
    .sort((a, b) => b.degree - a.degree)
    .slice(0, 8)
  const withCommunity = nodes.map((n) => ({ ...n, community: comms.find((c) => c.cluster === n.cluster)?.id ?? null }))
  return { nodes: withCommunity, edges, clusters, communities: comms, hubs }
}

let refreshedAt = iso(180)

const health = (): KnowledgeHealth => ({
  checked_at: refreshedAt,
  accuracy: { validation_errors: 0, validation_warnings: 3, open_conflicts: 2 },
  completeness: {
    total_concepts: NODES.length,
    urn_id_fill_rate: 0.94,
    time_axis_fill_rate: 0.81,
    qualifiers_fill_rate: 0.67,
    orphan_node_rate: 0.04,
    embedding_coverage_rate: 0.98,
  },
  timeliness: {
    stale_concepts: 6,
    tiers: {
      hot: NODES.filter((n) => n.tier === 'hot').length,
      warm: NODES.filter((n) => n.tier === 'warm').length,
      cold: NODES.filter((n) => n.tier === 'cold').length,
    },
  },
  evolution: {
    count: 3,
    dir: '/Users/alex/.tting/data/proposals',
    files: [
      { date: '2026-12-07', proposals: 3, path: '/Users/alex/.tting/data/proposals/2026-12-07.md' },
      { date: '2026-11-30', proposals: 1, path: '/Users/alex/.tting/data/proposals/2026-11-30.md' },
    ],
  },
})

export default {
  'knowledge.search': ({ q, limit = 12, semantic }) => {
    const words = q.trim().split(/\s+/).filter(Boolean)
    if (!words.length) return { items: [] }
    const scored = NODES.map((n) => {
      const hay = `${n.title} ${BODY[n.key]}`
      const hits = words.filter((w) => hay.includes(w)).length
      // 시맨틱: 같은 군집 이름이 맞으면 점수 조금
      const cl = CLUSTERS.find((c) => c.id === n.cluster)!
      const sem = semantic !== false && words.some((w) => cl.label.includes(w)) ? 0.4 : 0
      const score = hits / words.length + sem
      return { n, score, channels: [...(hits ? ['keyword'] : []), ...(sem ? ['semantic'] : [])] }
    })
      .filter((x) => x.score > 0)
      .sort((a, b) => b.score - a.score)
      .slice(0, limit)
    return {
      items: scored.map(({ n, score, channels }) => ({
        key: n.key,
        urn_id: `urn:acme:${n.type}:${n.key.replace(':', '-')}`,
        type: n.type,
        title: n.title,
        snippet: BODY[n.key]!,
        score: Math.min(1, Math.round(score * 100) / 100),
        channels,
      })),
    }
  },
  'knowledge.graph': (a) => graph(a),
  'knowledge.node': ({ key }): NodeDetail => {
    const node = NODES.find((n) => n.key === key)
    if (!node) throw new FixtureError('not_found', `노드 ${key}`)
    const cl = CLUSTERS.find((c) => c.id === node.cluster)!
    const neighbors = EDGES.filter((e) => e.src === key || e.dst === key).map((e) => {
      const other = NODES.find((n) => n.key === (e.src === key ? e.dst : e.src))!
      return { key: other.key, title: other.title, type: other.type, rel: e.rel ?? e.kind }
    })
    return {
      node: { ...node, body: BODY[key], status: 'confirmed' },
      meta: {
        urn_id: `urn:acme:${node.type}:${key.replace(':', '-')}`,
        topic: cl.label,
        tier: node.tier,
        phenomenon_at: iso(60 * 24 * 9),
        result_at: iso(60 * 24 * 2),
        qualifiers: node.type === 'policy' ? '적용 범위: 국내 광고주' : '—',
        confidence: 0.86,
      },
      sources: [
        { title: `Slack #ads-dev 스레드 — ${node.title}`, url: 'https://acme.slack.com/archives/C02ADSDEV/p1733900000', kind: 'slack' },
        { title: 'Linear ADS-412', url: 'https://linear.app/acme/issue/ADS-412', kind: 'linear' },
      ],
      neighbors,
    }
  },
  'knowledge.health': () => health(),
  'knowledge.refresh': () => {
    refreshedAt = new Date().toISOString()
    setTimeout(() => emitLocal({ kind: 'changed', data: { scope: 'knowledge' } }), 50)
    return { ok: true }
  },
} satisfies Handlers
