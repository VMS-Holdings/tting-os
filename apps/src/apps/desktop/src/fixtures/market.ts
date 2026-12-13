// 고정 자료: tting 로그인 · Marketplace (03). 상품 칸은 tting 응답 모양 그대로다.
import { emitLocal } from '../api'
import type { MarketInstall, MarketRun, SkuCard, SkuKind } from '../api-types'
import { FixtureError, type Handlers } from './types'

const changed = (scope: string) => setTimeout(() => emitLocal({ kind: 'changed', data: { scope } }), 0)

const official = { id: 'official', displayName: 'tting official', avatarUrl: null, official: true }
const seller = { id: null, displayName: 'Jinji Lab', avatarUrl: null, official: false }

const card = (n: number, kind: SkuKind, name: string, summary: string, extra: Partial<SkuCard> = {}): SkuCard => ({
  skuId: `0190a000-0000-7000-8000-${String(n).padStart(12, '0')}`,
  skuKind: kind,
  name,
  summary,
  categoryKey: kind === 'WORKFLOW' ? 'work' : 'productivity',
  priceMinor: null,
  promotion: null,
  installCount: 40 - n,
  saleMode: 'UNLIMITED',
  publisher: official,
  iconUrl: null,
  coverImageUrl: null,
  ...extra,
})

const CARDS: SkuCard[] = [
  card(1, 'WORKFLOW', 'Weekly Release Briefing', 'Every Monday, a PDF briefing on new releases from the services you watch.', { saleMode: 'RUN_PACK', priceMinor: 300 }),
  card(2, 'AGENT', 'Year-End Tax Helper', 'Send salary and rent in one line, get the to-dos before December 31.'),
  card(3, 'SKILL', 'Meeting Notes Formatter', 'Turns raw notes into decisions, owners and dates.', { localInstall: 'allowed' }),
  card(4, 'WORKFLOW', 'Competitor Price Watch', 'Checks listed prices daily and reports changes.', { publisher: seller, priceMinor: 1500, promotion: { percent: 50, priceMinor: 750, endsAt: null } }),
  card(5, 'AGENT', 'Interview Coach', 'Mock interviews with feedback per answer.', { publisher: seller, machineTranslated: true }),
]

let signedIn = true
const INSTALLS: MarketInstall[] = []
const RUNS: MarketRun[] = [
  {
    id: '01JRUN000000000000000001',
    sku_id: CARDS[0]!.skuId,
    name: CARDS[0]!.name,
    tting_run_id: 'hist-1',
    kind: 'once',
    state: 'succeeded',
    points: 120,
    error: null,
    artifact_refs: ['market/runs/01JRUN000000000000000001/result.md', 'market/runs/01JRUN000000000000000001/run.json'],
    created_at: '2026-12-13T09:00:00Z',
    finished_at: '2026-12-13T09:01:10Z',
  },
]

const find = (id: string) => {
  const c = CARDS.find((x) => x.skuId === id)
  if (!c) throw new FixtureError('not_found', `sku ${id}`)
  return c
}

export default {
  'tting.status': () => ({
    signed_in: signedIn,
    state: signedIn ? 'signed_in' : 'signed_out',
    identity: signedIn ? 'mcp.tting.ai' : null,
    api_url: 'https://api.tting.ai',
    mcp_url: 'https://mcp.tting.ai/mcp',
    web_url: 'https://app.tting.ai',
  }),
  'tting.sign_in': () => {
    signedIn = true
    changed('tting')
    return { kind: 'browser', url: 'https://app.tting.ai/oauth/authorize', method: 'dcr' }
  },
  'tting.sign_out': () => {
    signedIn = false
    changed('tting')
    return { signed_in: false }
  },
  'market.home': () => ({
    sections: [
      { key: 'featured', items: CARDS.slice(0, 2) },
      { key: 'official', items: CARDS.filter((c) => c.publisher.official) },
      { key: 'popular', items: CARDS },
      { key: 'recent', items: [...CARDS].reverse() },
    ],
    categories: [
      { key: 'work', name: 'Work' },
      { key: 'productivity', name: 'Productivity' },
    ],
    offline: false,
    signed_in: signedIn,
  }),
  'market.search': ({ q, kind, category }) => ({
    items: CARDS.filter(
      (c) =>
        (!kind || c.skuKind === kind) &&
        (!category || c.categoryKey === category) &&
        (!q || `${c.name} ${c.summary}`.toLowerCase().includes(q.toLowerCase())),
    ),
    next_cursor: null,
    categories: ['work', 'productivity'],
    offline: false,
  }),
  'market.detail': ({ sku_id }) => {
    const c = find(sku_id)
    return {
      sku: {
        ...c,
        description: `## ${c.name}\n\n${c.summary}\n\n- Works with your own accounts\n- Results arrive as a file`,
        revision: 3,
        releaseNote: null,
        workflowName: c.skuKind === 'WORKFLOW' ? c.name : undefined,
        stopped: false,
        runEstimate: c.skuKind === 'WORKFLOW' ? { blockingPoints: 120, medianPoints: null, rangeVisible: false } : null,
      },
      requirements: [
        { key: 'req-0', refKind: 'AGENT', nameHint: 'Briefing agent', description: null, required: true, catalogKey: null },
        { key: 'req-1', refKind: 'MCP_SERVER', nameHint: 'Notion', description: null, required: false, catalogKey: 'notion' },
      ],
      local_install: c.localInstall === 'allowed' ? 'allowed' : 'denied',
      cloud_runnable: c.skuKind === 'WORKFLOW',
      run_kind: c.saleMode === 'RUN_PACK' ? 'once' : 'direct',
      web_url: `https://app.tting.ai/market/${c.skuId}`,
      installed: INSTALLS.find((i) => i.sku_id === c.skuId && i.state === 'installed') ?? null,
      offline: false,
      signed_in: signedIn,
      cloud_runs: true,
    }
  },
  'market.install': ({ sku_id }) => {
    const c = find(sku_id)
    if (!signedIn) throw new FixtureError('forbidden', 'tting sign-in required')
    if (c.localInstall !== 'allowed') throw new FixtureError('forbidden', 'local install denied')
    const i: MarketInstall = {
      id: `01JINST${Date.now()}`,
      sku_id,
      sku_kind: c.skuKind,
      revision: 3,
      name: c.name,
      mode: 'local',
      state: 'installed',
      error_key: null,
      latest_revision: null,
      installed_at: new Date().toISOString(),
      created_at: new Date().toISOString(),
      resources: [{ requirement_key: null, resource_kind: c.skuKind, name: c.name, local_ref: `skill:market/${sku_id}`, origin: 'PRIMARY' }],
      update_available: false,
    }
    INSTALLS.unshift(i)
    changed('market')
    return i
  },
  'market.installs': () => ({ items: INSTALLS.filter((i) => i.state !== 'removed') }),
  'market.uninstall': ({ install_id }) => {
    const i = INSTALLS.find((x) => x.id === install_id)
    if (i) i.state = 'removed'
    changed('market')
    return { install_id, removed: true }
  },
  'market.check_updates': () => ({ items: [] }),
  'market.run': ({ sku_id, confirm }) => {
    const c = find(sku_id)
    if (!confirm) throw new FixtureError('invalid', 'cloud run needs approval')
    const run: MarketRun = {
      id: `01JRUN${Date.now()}`,
      sku_id,
      name: c.name,
      tting_run_id: `hist-${Date.now()}`,
      kind: c.saleMode === 'RUN_PACK' ? 'once' : 'direct',
      state: 'running',
      points: null,
      error: null,
      artifact_refs: [],
      created_at: new Date().toISOString(),
      finished_at: null,
    }
    RUNS.unshift(run)
    changed('market')
    setTimeout(() => {
      run.state = 'succeeded'
      run.points = 120
      run.finished_at = new Date().toISOString()
      run.artifact_refs = [`market/runs/${run.id}/result.md`, `market/runs/${run.id}/run.json`]
      changed('market')
      emitLocal({ kind: 'notice', data: { key: 'server.notice.market_run_done', vars: { name: c.name }, level: 'info', route: { screen: 'market', tab: 'mine' } } })
    }, 1500)
    return { kind: 'started', run }
  },
  'market.runs': () => ({ items: RUNS }),
} satisfies Handlers
