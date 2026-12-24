// 지식 · 그래프 고정 자료 (knowledge.search · graph · node · health · refresh)
import type { GraphCommunity, GraphEdge, GraphNode, GraphResult, KnowledgeHealth, NodeDetail } from '../api-types'
import { iso } from './data'
import { FixtureError, type Handlers } from './types'
import { changed } from './changed'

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
    label: 'Ad billing',
    topics: [
      ['system', 'Billing batch (ads-billing)'],
      ['spec', 'Daily billing aggregation cutoff (midnight UTC)'],
      ['policy', 'Duplicate impression dedupe rule'],
      ['analysis', 'Root cause of October billing discrepancy'],
      ['issue', 'ADS-412 Billing report automation'],
      ['issue', 'Billing query timeout'],
      ['analysis', 'Billing variance by advertiser'],
      ['spec', 'Weekly rollup definition'],
      ['system', 'impressions.day index'],
      ['policy', 'Billing close D+2 rule'],
      ['issue', 'Missing partner billing data'],
      ['analysis', 'Comparison of FX rate timing'],
      ['spec', 'Invoice issuance criteria'],
      ['person', 'Olivia Hart (Finance)'],
      ['issue', 'Billing amount rounding difference'],
      ['analysis', 'Impact of invalid click deductions'],
      ['system', 'Billing results Slack report'],
      ['policy', 'Billing dispute window: 7 days'],
    ],
  },
  {
    id: 'tracking',
    label: 'Conversion tracking',
    topics: [
      ['system', 'Conversion pixel v3'],
      ['issue', 'Duplicate pixel fire bug'],
      ['spec', 'Conversion event schema'],
      ['analysis', 'iOS conversion drop-off analysis'],
      ['policy', 'Attribution window: 7-day click'],
      ['system', 'Server-to-server conversion API'],
      ['issue', 'SDK events arrive out of order'],
      ['analysis', 'Conversion rate before vs. after dedupe'],
      ['spec', 'Event dedupe key'],
      ['person', 'Mike Jensen'],
      ['issue', 'Tracking gaps from cookie expiry'],
      ['analysis', 'Cross-device app/web conversions'],
      ['system', 'Conversion log collector'],
      ['policy', 'PII hashing'],
    ],
  },
  {
    id: 'dashboard',
    label: 'Campaign dashboard',
    topics: [
      ['spec', 'Conversion rate card layout'],
      ['system', 'Dashboard web app'],
      ['analysis', 'Dashboard usage patterns'],
      ['issue', 'Slow chart loading'],
      ['spec', 'Metric definitions v2'],
      ['person', 'Sarah Brooks'],
      ['issue', 'Date range comparison bug'],
      ['analysis', 'Click-through rate by card'],
      ['spec', 'Dark mode support'],
      ['system', 'Metrics cache layer'],
      ['issue', 'Broken CSV export'],
      ['analysis', 'Exec report requirements'],
    ],
  },
  {
    id: 'bidding',
    label: 'Bidding',
    topics: [
      ['system', 'Auto-bidding engine'],
      ['policy', 'Minimum bid rule'],
      ['analysis', 'Bid price outlier distribution'],
      ['issue', 'Missed alert on bid price spike'],
      ['spec', 'Outlier threshold: 3σ'],
      ['person', 'Mike Jensen (Bidding)'],
      ['analysis', 'Win rate by hour of day'],
      ['system', 'Bid log pipeline'],
      ['issue', 'Budget pacing variance'],
      ['policy', 'Daily budget cap'],
      ['analysis', 'Competition intensity index'],
    ],
  },
  {
    id: 'slack',
    label: 'Slack integration',
    topics: [
      ['system', 'Slack alert bot'],
      ['policy', 'Bot permission scopes (chat:write, users:read)'],
      ['issue', 'Bot token expiry'],
      ['spec', '#ads-report message format'],
      ['analysis', 'Alert fatigue'],
      ['person', 'Sam Carter'],
      ['issue', 'Duplicate DMs'],
      ['spec', 'Thread reply rules'],
      ['system', 'Slack event subscriptions'],
    ],
  },
  {
    id: 'kg',
    label: 'Knowledge graph',
    topics: [
      ['system', 'Tantivy index'],
      ['system', 'usearch HNSW'],
      ['spec', 'Ontology TBox'],
      ['analysis', 'Index rebuild time'],
      ['issue', 'Growing orphan nodes'],
      ['policy', 'Knowledge promotion rules'],
      ['analysis', 'Embedding coverage'],
      ['spec', 'URN naming convention'],
      ['issue', 'Failed merge of duplicate concepts'],
      ['system', 'Relation reasoner'],
      ['person', 'Alex Morgan'],
    ],
  },
  {
    id: 'onboarding',
    label: 'Advertiser onboarding',
    topics: [
      ['spec', 'Onboarding checklist'],
      ['policy', 'Creative review criteria'],
      ['issue', 'Unclear rejection reasons'],
      ['analysis', 'Time to onboard'],
      ['system', 'Advertiser account API'],
      ['policy', 'Business verification documents'],
      ['issue', 'Agency API key rotation'],
      ['analysis', 'First campaign launch rate'],
      ['spec', 'Rejection reason taxonomy'],
    ],
  },
  {
    id: 'retention',
    label: 'Data retention',
    topics: [
      ['policy', 'Impression log retention: 90 days'],
      ['analysis', 'Cost estimate for 180-day retention'],
      ['system', 'S3 lifecycle rules'],
      ['issue', 'Requests to query old logs'],
      ['spec', 'Glacier transition criteria'],
      ['policy', 'PII deletion deadline'],
      ['analysis', 'Log query frequency'],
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
    BODY[key] = `${title} (${c.label}). A concept extracted from recent chats, tickets, and docs.`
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
  settlement: 'Covers the daily billing batch and its cutoff (midnight UTC), duplicate impression dedupe, and billing report automation',
}
function communities(): GraphCommunity[] {
  return CLUSTERS.slice(0, 3).map((c) => {
    const members = NODES.filter((n) => n.cluster === c.id)
    const head = [...members].sort((a, b) => degree(b.key) - degree(a.key))[0]!
    return {
      id: `community-${c.id}`,
      key: head.key,
      label: `${c.label} community`,
      summary: COMMUNITY_SUMMARY[c.id] ?? `Summary of ${members.length} concepts related to ${c.label}`,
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
  semantic: { provider: 'local', model: 'granite-embedding-107m-multilingual', state: 'ready', received: 223_081_614, total: 223_081_614 },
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
    if (!node) throw new FixtureError('not_found', `node ${key}`)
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
        qualifiers: node.type === 'policy' ? 'Scope: domestic advertisers' : '—',
        confidence: 0.86,
      },
      sources: [
        { title: `Slack #ads-dev thread — ${node.title}`, url: 'https://acme.slack.com/archives/C02ADSDEV/p1733900000', kind: 'slack' },
        { title: 'Linear ADS-412', url: 'https://linear.app/acme/issue/ADS-412', kind: 'linear' },
      ],
      neighbors,
    }
  },
  'knowledge.health': () => health(),
  'knowledge.refresh': () => {
    refreshedAt = new Date().toISOString()
    changed('knowledge', 50)
    return { ok: true }
  },
} satisfies Handlers
