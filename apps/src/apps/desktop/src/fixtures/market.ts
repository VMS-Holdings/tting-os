// 고정 자료: tting 로그인 · 리모트 · Marketplace (03). 상품 칸은 tting 응답 모양 그대로다.
import { emitLocal } from '../api'
import type { MarketRun, RemoteStatus, SkuCard, SkuKind } from '../api-types'
import { logins, startLogin } from './accounts'
import { FixtureError, type Handlers } from './types'
import { cloudRuns, REMOTE_CONNECT_MS, remoteSwitchedOn } from './system'
import { changed } from './changed'
import { samplePicture } from './plugins'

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
  iconUrl: n % 3 ? samplePicture(name.slice(0, 1), n * 70) : null,
  coverImageUrl: n % 3 ? samplePicture(name, n * 70) : null,
  ...extra,
})

const CARDS: SkuCard[] = [
  card(1, 'WORKFLOW', 'Weekly Release Briefing', 'Every Monday, a PDF briefing on new releases from the services you watch.', { saleMode: 'RUN_PACK', priceMinor: 300 }),
  card(2, 'AGENT', 'Year-End Tax Helper', 'Send salary and rent in one line, get the to-dos before December 31.'),
  card(3, 'SKILL', 'Meeting Notes Formatter', 'Turns raw notes into decisions, owners and dates.'),
  card(4, 'WORKFLOW', 'Competitor Price Watch', 'Checks listed prices daily and reports changes.', { publisher: seller, priceMinor: 1500, promotion: { percent: 50, priceMinor: 750, endsAt: null } }),
  card(5, 'AGENT', 'Interview Coach', 'Mock interviews with feedback per answer.', { publisher: seller, machineTranslated: true }),
]

let signedIn = true
/** 로그인 주소를 받아 오는 시간 (인가 서버 정보를 읽는 동안) */
const SIGN_IN_URL_MS = 800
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

/** `?remote=unavailable` 은 리모트가 아직 없는 서버 */
function remoteState(since: number | null): RemoteStatus['state'] {
  if (since === null) return 'off'
  if (!signedIn) return 'login_required'
  if (new URLSearchParams(location.search).get('remote') === 'unavailable') return 'unavailable'
  return Date.now() - since < REMOTE_CONNECT_MS ? 'connecting' : 'online'
}

const find = (id: string) => {
  const c = CARDS.find((x) => x.skuId === id)
  if (!c) throw new FixtureError('not_found', `sku ${id}`)
  return c
}

export default {
  'tting.status': () => ({
    signed_in: signedIn,
    state: signedIn ? 'signed_in' : 'signed_out',
    identity: signedIn ? 'Acme · ada@acme.test' : null,
    login: logins().find((l) => l.provider === 'tting') ?? null,
    api_url: 'https://api.tting.ai',
    mcp_url: 'https://mcp.tting.ai/mcp',
    web_url: 'https://app.tting.ai',
  }),
  'tting.check': () => ({
    items: [
      { id: 'api', url: 'https://api.tting.ai', ok: true, status: 200, ms: 184 },
      { id: 'mcp', url: 'https://mcp.tting.ai/mcp', ok: false, status: 502, ms: 97 },
    ],
  }),
  'tting.sign_in': async () => {
    await new Promise((r) => setTimeout(r, SIGN_IN_URL_MS))
    startLogin('tting', null, () => {
      signedIn = true
      changed('tting')
    })
    changed('tting')
    return { kind: 'browser', url: 'https://app.tting.ai/oauth/authorize', method: 'dcr' }
  },
  'tting.sign_out': () => {
    signedIn = false
    changed('tting')
    return { signed_in: false }
  },
  'remote.status': () => {
    const since = remoteSwitchedOn()
    return { enabled: since !== null, state: remoteState(since), name: 'Alex’s MacBook Pro' }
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
        images: c.coverImageUrl ? [c.coverImageUrl, samplePicture('Result', 200), samplePicture('Report', 320)] : [],
        detailImageRatio: c.skuKind === 'AGENT' ? '4:6' : '6:4',
        tasks: c.skuKind === 'WORKFLOW' ? [{ name: 'Collect releases', kind: 'AGENT' }, { name: 'Make the PDF', kind: 'AGENT' }, { name: 'Notify', kind: 'NOTIFY' }] : undefined,
        variables: c.skuKind === 'WORKFLOW' ? ['services', 'genres', 'language', 'day', 'format', 'time_zone'].map((name) => ({ name, type: 'string' })) : undefined,
        conversationStarters: c.skuKind === 'AGENT' ? ['I earn 40,000 a year and pay rent', 'What should I do before December 31?'] : undefined,
        feedbackChips: [{ key: 'accurate', name: 'Accurate', count: 3 }],
        runEstimate: c.skuKind === 'WORKFLOW' ? { blockingPoints: 120, medianPoints: null, medianDurationSeconds: 82, rangeVisible: false } : null,
      },
      requirements: [
        { refKind: 'AGENT', nameHint: 'Briefing agent', description: null, required: true },
        { refKind: 'MCP_SERVER', nameHint: 'Notion', description: null, required: false },
      ],
      cloud_runnable: c.skuKind === 'WORKFLOW',
      run_kind: c.saleMode === 'RUN_PACK' ? 'once' : 'direct',
      web_url: `https://app.tting.ai/market/${c.skuId}`,
      offline: false,
      signed_in: signedIn,
      cloud_runs: cloudRuns(),
    }
  },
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
