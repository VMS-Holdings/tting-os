// 지식 · 그래프 고정 자료 (knowledge.search · graph · node · health · refresh)
import type { EntityStatement, GraphCommunity, GraphEdge, GraphNode, GraphResult, KnowledgeChange, KnowledgeHealth, KnowledgeWork, NodeDetail, RunKnowledge } from '../api-types'
import { findTask, iso, RUNS } from './data'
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
// 엔티티(이름 있는 대상)와 그 엔티티에 대한 지식. 엔티티 파일은 `knowledge/entities` 폴더에, 프로젝트는 제 주제 폴더에 있다
const ENTITY_CLUSTER = 'work/knowledge/entities'
const PROJECT_CLUSTER = 'ads-billing'
const EXTRA_CLUSTERS = [
  { id: ENTITY_CLUSTER, label: 'entities' },
  { id: PROJECT_CLUSTER, label: 'ads-billing' },
]
interface EntitySeed {
  key: string
  type: string
  title: string
  aliases: string[]
  what: string | null
}
const EXPORTER = 'entity:exporter'
const ENTITIES: EntitySeed[] = [
  { key: EXPORTER, type: 'system', title: 'Report exporter', aliases: ['리포트 내보내기', 'report-exporter'], what: 'Writes the daily billing report to a file and posts the link to Slack.' },
  { key: 'entity:exporter-queue', type: 'system', title: 'Report exporter queue', aliases: [], what: 'The retry queue inside the report exporter.' },
  { key: 'entity:invoice-daily', type: 'dataset', title: 'invoice_daily', aliases: ['daily invoice table'], what: 'One row per advertiser per day with the billed amount.' },
  { key: 'entity:close-runbook', type: 'guide', title: 'Billing close runbook', aliases: [], what: null },
  { key: 'entity:close', type: 'glossary', title: 'Close', aliases: ['마감', 'billing close'], what: 'The point after which a day of billing can no longer be corrected.' },
  { key: 'entity:dana', type: 'person', title: 'Dana Kim', aliases: ['dana'], what: null },
  { key: 'entity:ads-billing', type: 'project', title: 'ads-billing', aliases: ['광고 정산'], what: 'The project that bills advertisers for delivered impressions.' },
]
interface StatementSeed {
  key: string
  type: 'policy' | 'rule' | 'decision' | 'fact' | 'proposal'
  title: string
  text: string
  at: string
  /** [관계, 엔티티 키] */
  links: [string, string][]
}
const day = (ymd: string) => `${ymd}T10:00:00+09:00`
const STATEMENTS: StatementSeed[] = [
  { key: 'ads:policy-files', type: 'policy', title: 'Export file retention', text: 'Exported report files are kept for 90 days, then deleted.', at: day('2026-12-10'), links: [['about', EXPORTER], ['applies_to', 'entity:ads-billing']] },
  { key: 'ads:policy-pii', type: 'policy', title: 'Personal data in invoice_daily', text: 'Personal data in invoice_daily is deleted 30 days after the invoice is issued.', at: day('2026-12-03'), links: [['about', 'entity:invoice-daily'], ['applies_to', 'entity:ads-billing']] },
  { key: 'ads:rule-export-time', type: 'rule', title: 'Export time', text: 'The report exporter runs every day at 09:00 KST, after the daily close.', at: day('2026-12-12'), links: [['about', EXPORTER], ['applies_to', 'entity:ads-billing'], ['decided_by', 'entity:dana'], ['mentions', 'entity:close']] },
  { key: 'ads:rule-review', type: 'rule', title: 'Reviews for exporter changes', text: 'Pull requests that touch the report exporter need two reviews.', at: day('2026-12-01'), links: [['about', EXPORTER], ['applies_to', 'entity:ads-billing']] },
  { key: 'ads:decision-format', type: 'decision', title: 'Export file format', text: 'The exporter writes Parquet.', at: day('2026-12-20'), links: [['about', EXPORTER], ['requested_by', 'entity:dana']] },
  { key: 'ads:fact-channel', type: 'fact', title: 'Where the export is posted', text: 'The exporter posts the file link to #ads-report.', at: day('2026-12-08'), links: [['about', EXPORTER]] },
  { key: 'ads:fact-retry', type: 'fact', title: 'Export retries', text: 'A failed export is retried up to three times.', at: day('2026-12-15'), links: [['about', 'entity:exporter-queue'], ['mentions', EXPORTER]] },
  { key: 'ads:fact-grain', type: 'fact', title: 'invoice_daily grain', text: 'invoice_daily holds one row per advertiser per day.', at: day('2026-11-28'), links: [['about', 'entity:invoice-daily']] },
  { key: 'ads:proposal-csv', type: 'proposal', title: 'Keep a CSV copy for finance', text: 'Finance asked whether the exporter could also write a CSV copy; under review.', at: day('2026-12-21'), links: [['about', EXPORTER]] },
  { key: 'ads:fact-close-day', type: 'fact', title: 'Close day', text: 'Billing closes on D+2.', at: day('2026-12-15'), links: [['about', 'entity:close'], ['applies_to', 'entity:ads-billing'], ['mentions', 'entity:close-runbook']] },
]
/** 엔티티 → 엔티티: 부분이 전체를 가리킨다 */
const PART_OF: [string, string][] = [['entity:exporter-queue', EXPORTER]]
/** 대체된 적이 있는 지식의 내력 (새것부터). `work` 는 `batchWorks()` 의 순번 */
const STATEMENT_CHANGES: Record<string, Omit<KnowledgeChange, 'title' | 'key'>[]> = {
  'ads:decision-format': [
    { at: day('2026-12-20'), what: 'From CSV to Parquet', why: 'The CSV files grew too large', source: 'PR #231', work: 0 }, // tokens-ok: 색이 아니라 PR 번호
    { at: day('2026-12-05'), what: 'The exporter writes CSV.', why: null, source: 'Linear ADS-412', work: null },
  ],
  'ads:rule-export-time': [
    { at: day('2026-12-12'), what: 'From 08:00 to 09:00 KST', why: 'The daily close finishes after 08:00', source: 'Slack #ads-dev', work: null },
    { at: day('2026-11-28'), what: 'The report exporter runs every day at 08:00 KST.', why: null, source: null, work: null },
  ],
}
for (const e of ENTITIES) {
  NODES.push({ key: e.key, type: e.type, title: e.title, cluster: e.type === 'project' ? PROJECT_CLUSTER : ENTITY_CLUSTER, tier: 'hot' })
  BODY[e.key] = e.what ?? e.title
}
for (const st of STATEMENTS) {
  NODES.push({ key: st.key, type: st.type, title: st.title, cluster: PROJECT_CLUSTER, tier: 'hot' })
  BODY[st.key] = st.text
  for (const [rel, to] of st.links) EDGES.push({ src: st.key, dst: to, kind: 'rel', rel, inferred: false })
}
for (const [part, whole] of PART_OF) EDGES.push({ src: part, dst: whole, kind: 'rel', rel: 'part_of', inferred: false })

const KIND_ORDER = ['policy', 'rule', 'decision', 'fact']
const ref = (key: string) => {
  const n = NODES.find((x) => x.key === key)!
  return { key, title: n.title, type: n.type }
}
/** 엔티티 한 건의 보기: 이어진 지식을 종류별로 모으고, 그 지식의 내력 · 작업 · 사람을 모은다 */
function entityDetail(e: EntitySeed): Pick<NodeDetail, 'statements' | 'unsettled' | 'parts' | 'part_of' | 'changes' | 'works' | 'people'> {
  const linked = STATEMENTS.flatMap((st) => {
    const role = st.links.find(([rel, to]) => to === e.key && rel !== 'mentions')?.[0] as EntityStatement['role'] | undefined
    return role ? [{ st, role }] : []
  }).sort((a, b) => b.st.at.localeCompare(a.st.at))
  const statements = KIND_ORDER.map((kind) => ({
    kind,
    items: linked.filter((x) => x.st.type === kind).map(({ st, role }) => ({ key: st.key, title: st.title, text: st.text, role, at: st.at })),
  })).filter((g) => g.items.length)
  const unsettled = ['proposal', 'goal', 'request']
    .map((kind) => ({ kind, items: linked.filter((x) => x.st.type === kind).map(({ st, role }) => ({ key: st.key, title: st.title, text: st.text, role, at: st.at })) }))
    .filter((g) => g.items.length)
  const changes = linked
    .flatMap(({ st }) => (STATEMENT_CHANGES[st.key] ?? []).map((c) => ({ ...c, title: st.title, key: st.key })))
    .sort((a, b) => b.at.localeCompare(a.at))
  const people = linked.flatMap(({ st }) =>
    st.links
      .filter(([rel, to]) => (rel === 'decided_by' || rel === 'requested_by') && to !== e.key)
      .map(([rel, to]) => ({ handle: to.replace('entity:', ''), name: ref(to).title, role: rel === 'decided_by' ? ('decided' as const) : ('requested' as const) })),
  )
  return {
    statements,
    unsettled,
    parts: PART_OF.filter(([, whole]) => whole === e.key).map(([part]) => ref(part)),
    part_of: PART_OF.filter(([part]) => part === e.key).map(([, whole]) => ref(whole)),
    changes,
    works: changes.some((c) => c.work !== null) ? batchWorks() : [],
    people: people.filter((p, i) => people.findIndex((x) => x.handle === p.handle && x.role === p.role) === i),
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
  const clusters = [...CLUSTERS, ...EXTRA_CLUSTERS].map((c) => {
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

/** 작업이 쌓여 만들어진 지식 한 건: 지금 맞는 것 · 바뀐 것 · 만든 작업 · 근거 · 사람이 모두 있다 */
const BATCH = 'settlement:0'
const BATCH_NOW = '매일 00:00 UTC 에 전날 노출을 집계하고 D+2 에 마감한다. 중복 노출은 (advertiser, user_key, creative, minute) 로 걸러 낸다.'
const BATCH_PR = 'https://github.com/acme/ads-billing/pull/231'
const BATCH_PR_NAME = 'PR #231' // tokens-ok: 색이 아니라 PR 번호
const BATCH_SOURCES = [
  { title: 'Run A 결과 — dedupe CTE 를 더함', url: null, kind: 'run' },
  { title: `${BATCH_PR_NAME} daily_settlement.sql`, url: BATCH_PR, kind: 'github' },
  { title: '할 일 대화 — 주간 묶음은 따로 맡김', url: null, kind: 'chat' },
  { title: 'Notion Billing spec — 마감 규칙', url: 'https://www.notion.so/acme/billing-spec', kind: 'notion' },
]

function batchWorks(): KnowledgeWork[] {
  const run = RUNS.find((r) => r.id === 'R4001')
  const task = findTask('T1001')
  const reviewing = RUNS.some((r) => r.task_id === 'T1001' && r.pending_result)
  return [
    ...(run ? [{ kind: 'run' as const, task: `#${run.task_id}`, run: run.id, letter: 'A', title: (run.note ?? run.id).split('\n')[0]!, state: run.state, pr: BATCH_PR }] : []),
    ...(task ? [{ kind: 'task' as const, task: task.ref, run: null, letter: null, title: task.title ?? task.ref, state: reviewing ? 'in_review' : task.status, pr: null }] : []),
  ]
}

const dayAt = (ymd: string) => `${ymd}T10:00:00+09:00`
const batchChanges = (): KnowledgeChange[] => [
  { at: dayAt('2026-12-22'), what: '중복 노출을 걸러 내는 규칙을 더함', why: null, source: BATCH_PR_NAME, work: 0 },
  { at: dayAt('2026-12-15'), what: '마감을 D+1 에서 D+2 로', why: '광고주 정정 요청이 D+1 에 몰려서', source: 'Slack #ads-dev', work: null },
  { at: dayAt('2026-12-08'), what: '매일 00:00 UTC 에 집계하기로 정함', why: null, source: 'Linear ADS-412', work: null },
]

/** 결과 확인을 기다리는 Run 이 만드는 지식. 받아들이면 `saved_as` 의 지식으로 저장된다 */
const MESSAGE_RUN = 'R4002'
const RUN_KNOWLEDGE: (Omit<RunKnowledge, 'key'> & { saved_as: string })[] = [
  {
    id: 'K7001',
    change: 'new',
    title: 'Slack 보고 메시지 형식 (#ads-report)',
    text: '매일 09:00 에 어제 집계를 올린다. 광고주가 많으면 상위 5곳만 본문에 적고 나머지는 스레드 답글로 단다.',
    saved_as: 'slack:3',
  },
  { id: 'K7002', change: 'update', title: 'Billing batch (ads-billing)', text: '집계 결과를 Slack #ads-report 로 매일 보낸다.', saved_as: BATCH },
]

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
  entities: {
    total: ENTITIES.length,
    by_type: Object.fromEntries([...new Set(ENTITIES.map((e) => e.type))].map((ty) => [ty, ENTITIES.filter((e) => e.type === ty).length])),
    claims: NODES.filter((n) => ['policy', 'rule', 'decision', 'fact'].includes(n.type)).length,
    unlinked_claims: NODES.filter((n) => n.type === 'policy' && !STATEMENTS.some((st) => st.key === n.key)).length,
    link_existing: false,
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
      const cl = [...CLUSTERS, ...EXTRA_CLUSTERS].find((c) => c.id === n.cluster)!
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
    const cl = [...CLUSTERS, ...EXTRA_CLUSTERS].find((c) => c.id === node.cluster)!
    const neighbors = EDGES.filter((e) => e.src === key || e.dst === key).map((e) => {
      const other = NODES.find((n) => n.key === (e.src === key ? e.dst : e.src))!
      return { key: other.key, title: other.title, type: other.type, rel: e.rel ?? e.kind }
    })
    const entity = ENTITIES.find((e) => e.key === key)
    if (entity) {
      const d = entityDetail(entity)
      const latest = d.statements?.flatMap((g) => g.items.map((i) => i.at ?? '')).sort().at(-1) ?? null
      return {
        node: { ...node, now: entity.what, truth: 'confirmed', updated_at: latest, topic: null, entity: true, aliases: entity.aliases },
        ...d,
        sources: [],
        meta: { type: entity.type, urn_id: `unv:${entity.type}:${key.replace('entity:', '')}`, title: entity.title, ...(entity.aliases.length ? { aliases: entity.aliases } : {}), status: 'stable' },
        neighbors,
      }
    }
    const statement = STATEMENTS.find((st) => st.key === key)
    if (statement) {
      const changes = STATEMENT_CHANGES[key] ?? []
      const role = (rel: string, name: 'decided' | 'requested') => statement.links.filter(([r]) => r === rel).map(([, to]) => ({ handle: to.replace('entity:', ''), name: ref(to).title, role: name }))
      return {
        node: { ...node, now: statement.text, truth: 'confirmed', updated_at: statement.at, topic: cl.label },
        changes,
        works: changes.some((c) => c.work !== null) ? batchWorks() : [],
        sources: [{ title: 'Linear ADS-412', url: 'https://linear.app/acme/issue/ADS-412', kind: 'linear' }],
        people: [...role('decided_by', 'decided'), ...role('requested_by', 'requested')],
        meta: { type: statement.type, urn_id: `unv:${statement.type}:${key.replace('ads:', '')}`, time: { phenomenon_at: statement.at } },
        neighbors,
      }
    }
    const made = key === BATCH
    const sources = [
      { title: `Slack #ads-dev thread — ${node.title}`, url: 'https://acme.slack.com/archives/C02ADSDEV/p1733900000', kind: 'slack' },
      { title: 'Linear ADS-412', url: 'https://linear.app/acme/issue/ADS-412', kind: 'linear' },
    ]
    return {
      node: { ...node, now: made ? BATCH_NOW : BODY[key]!, truth: 'confirmed', updated_at: iso(60 * 24 * 2), topic: cl.label },
      changes: made ? batchChanges() : node.type === 'policy' ? [{ at: iso(60 * 24 * 9), what: node.title, why: null, source: 'Linear ADS-412', work: null }] : [],
      works: made ? batchWorks() : [],
      sources: made ? [...sources, ...BATCH_SOURCES] : sources,
      people: made ? [{ handle: 'alex', name: 'Alex Morgan', role: 'decided' }, { handle: 'dana', name: 'Dana Kim', role: 'requested' }] : [],
      meta: {
        urn_id: `urn:acme:${node.type}:${key.replace(':', '-')}`,
        tier: node.tier,
        phenomenon_at: iso(60 * 24 * 9),
        result_at: iso(60 * 24 * 2),
        qualifiers: node.type === 'policy' ? 'Scope: domestic advertisers' : '—',
        confidence: 0.86,
      },
      neighbors,
    }
  },
  'knowledge.of_run': ({ run }) => {
    const r = RUNS.find((x) => x.id === run)
    if (run !== MESSAGE_RUN || !r || r.state === 'stopped' || r.state === 'failed') return { held: false, items: [] }
    const held = r.pending_result || (r.state === 'waiting' && r.waiting_for === 'draft')
    const saved = !held && r.state === 'done'
    return { held, items: RUN_KNOWLEDGE.map(({ saved_as, ...k }) => ({ ...k, key: saved ? saved_as : null })) }
  },
  'knowledge.health': () => health(),
  'knowledge.refresh': () => {
    refreshedAt = new Date().toISOString()
    changed('knowledge', 50)
    return { ok: true }
  },
} satisfies Handlers
