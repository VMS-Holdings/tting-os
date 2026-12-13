// 고정 자료 모드의 공용 씨앗 자료. 여러 묶음(app · chat · runs · trigger …)이 같은 할 일을 가리키도록 여기 둔다.
import type { Item, Run, Session, TaskStatus } from '../api-types'

export const NOW = Date.now()
export const iso = (minAgo: number) => new Date(NOW - minAgo * 60000).toISOString()
export const day = (offsetDays: number) => {
  const d = new Date(NOW + offsetDays * 86400000)
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}

let seq = 100
export const newId = (prefix = '01JFX') => `${prefix}${(seq++).toString(36).toUpperCase().padStart(5, '0')}`

export const PEOPLE = [
  { handle: 'alex', name: '김하늘', me: true },
  { handle: 'sam', name: '박서준', me: false },
  { handle: 'seoyeon', name: '이서연', me: false },
  { handle: 'minho', name: '정민호', me: false },
]

function task(
  id: string,
  title: string,
  status: TaskStatus,
  o: Partial<Item> & { person?: string; topic?: string; repo?: string; min?: number } = {},
): Item {
  const { person = 'alex', topic, repo, min = 60, ...rest } = o
  const project = repo?.startsWith('acme/') ? repo : null
  return {
    id,
    ref: `#${id}`,
    kind: 'task',
    title,
    body: null,
    status,
    priority: null,
    priority_level: 'medium',
    workspace: 'acme',
    project,
    due: null,
    tags: [],
    source: 'app',
    url: null,
    meta: { person, topic: topic ?? null },
    created_at: iso(min + 600),
    updated_at: iso(min),
    done_at: status === 'done' ? iso(min) : null,
    ...rest,
  }
}

/** 할 일 (가변: 화면 동작이 바꾼다) */
export const TASKS: Item[] = [
  task('T1001', '광고 정산 리포트 자동화 — 일 단위 집계 쿼리 정리', 'in_progress', {
    priority_level: 'high',
    due: day(1),
    source: 'linear',
    url: 'https://linear.app/acme/issue/ADS-412',
    tags: ['정산', 'ads'],
    topic: '광고 정산',
    project: 'acme/ads-billing',
    body: '일 단위 광고 정산 집계를 배치로 돌리고, 결과를 Slack #ads-report 에 남긴다.\n\n- 집계 기준: KST 자정\n- 중복 노출 제거 규칙 반영',
    min: 25,
  }),
  task('T1002', '캠페인 대시보드 시안 — 전환율 카드 레이아웃', 'in_progress', {
    topic: '대시보드',
    repo: 'acme/web',
    tags: ['design'],
    min: 80,
  }),
  task('T1003', 'Slack 알림 봇 권한 범위 정리 (chat:write, users:read)', 'todo', {
    source: 'slack',
    url: 'https://acme.slack.com/archives/C01/p1700000',
    topic: 'Slack 연동',
    due: day(0),
    priority_level: 'urgent',
    min: 140,
  }),
  task('T1004', '노출 로그 S3 보관 기간 90일 → 180일 변경 검토', 'todo', { topic: '데이터 보관', min: 300 }),
  task('T1005', '신규 광고주 온보딩 체크리스트 초안', 'todo', { person: 'seoyeon', topic: '온보딩', min: 420 }),
  task('T1006', '전환 추적 픽셀 중복 발화 버그', 'in_review', {
    source: 'github',
    url: 'https://github.com/acme/web/pull/1882',
    repo: 'acme/web',
    topic: '전환 추적',
    priority_level: 'high',
    meta: { person: 'alex', topic: '전환 추적', finish_ask: true },
    min: 35,
  }),
  task('T1007', '주간 광고 성과 요약 메일 템플릿', 'in_review', { person: 'sam', topic: '리포트', min: 200 }),
  task('T1008', 'Neo4j 색인 재구축 시간 측정', 'backlog', { topic: '지식 그래프', min: 2000 }),
  task('T1009', '입찰 단가 이상치 알림 기준 정하기', 'backlog', { topic: '입찰', person: 'minho', min: 2600 }),
  task('T1010', '광고 소재 심사 반려 사유 분류표', 'backlog', { topic: '심사', min: 3100 }),
  task('T1011', 'Linear 라벨 정리 (ads-*, infra-*)', 'done', { source: 'linear', min: 90, auto_closed: true }),
  task('T1012', '정산 쿼리 인덱스 추가 (impressions.day)', 'done', { repo: 'acme/ads-billing', topic: '광고 정산', min: 400 }),
  task('T1013', '10월 광고비 세금계산서 확인', 'done', { person: 'sam', min: 1500 }),
  task('T1014', '대행사 API 키 교체 일정 공유', 'todo', { person: 'sam', topic: '보안', min: 700 }),
  task('T1015', '리타겟팅 세그먼트 크기 계산 오류 재현', 'in_progress', { person: 'minho', topic: '세그먼트', repo: 'acme/audience', min: 60 }),
  task('T1016', '광고 정산 리포트 — 주 단위 롤업 추가', 'backlog', { topic: '광고 정산', repo: 'acme/ads-billing', min: 5000 }),
]

export const WAITING: Item[] = [
  task('T1020', '파트너사 정산 데이터 회신 대기', 'todo', {
    source: 'gmail',
    topic: '광고 정산',
    meta: { person: 'alex', waiting_for: '파트너사 담당자 회신', topic: '광고 정산' },
    min: 900,
  }),
  task('T1021', 'PR 1882 리뷰 대기 (정민호)', 'in_review', { source: 'github', meta: { person: 'alex', waiting_for: '정민호 리뷰' }, min: 120 }),
]

export const MEMOS: Item[] = [
  { ...task('M2001', '정산 배치 실패 시 재시도 3회로 충분한지 확인', 'todo'), kind: 'memo', status: null },
  { ...task('M2002', '다음 주 화요일 대행사 미팅 안건: 단가 협상, 리포트 주기', 'todo', { min: 300 }), kind: 'memo', status: null },
  { ...task('M2003', 'KST 자정 기준이 맞는지 재무팀에 확인', 'todo', { min: 40 }), kind: 'memo', status: null, meta: { task_id: 'T1001', person: 'alex' } },
  { ...task('M2004', '전환율 카드는 숫자 크게, 증감은 작게', 'todo', { min: 70 }), kind: 'memo', status: null, meta: { task_id: 'T1002', person: 'alex' } },
]

export const findTask = (ref: string): Item | undefined => {
  const id = ref.replace(/^#/, '')
  return [...TASKS, ...WAITING].find((t) => t.id === id)
}

// 대화 · Run 씨앗 (chat · runs 묶음이 쓴다)

const session = (id: string, kind: string, task_id: string | null, title: string, model: string, turns: number, minAgo: number): Session => ({
  id,
  kind,
  task_id,
  task_ref: task_id ? `#${task_id}` : null,
  date: day(0),
  title,
  model,
  engine: model.startsWith('agy:') ? 'agy' : 'claude',
  started_at: iso(minAgo + 90),
  last_at: iso(minAgo),
  turns,
  cost_usd: Math.round(turns * 0.137 * 100) / 100,
  done_at: null,
  claude_session_id: `0f3c${id.slice(1)}-7a1e-4c2b-9d55-${id.toLowerCase()}a1b2c3`,
  cwd: kind === 'free' || kind === 'terminal' ? '/Users/alex/.tting' : '/Users/alex/.tting/workspace/acme/project/web/git/main',
})

export const SESSIONS: Session[] = [
  session('S3001', 'app', 'T1001', '광고 정산 리포트 자동화', 'claude-opus-5-5', 6, 12),
  session('S3002', 'app', 'T1002', '캠페인 대시보드 시안', 'claude-sonnet-5-5', 3, 75),
  session('S3003', 'free', null, '정산 SQL 질문', 'agy:gemini-4-neon-high', 2, 180),
  session('S3004', 'app', 'T1006', '픽셀 중복 발화', 'claude-opus-5-5', 4, 40),
  session('S3005', 'terminal', null, 'acme/web 터미널 세션', 'claude-opus-5-5', 3, 300),
  { ...session('S3006', 'free', null, 'Neo4j 색인 질문', 'claude-sonnet-5-5', 2, 60 * 26), date: day(-1) },
  session('S3101', 'run', 'T1001', 'Run A — 집계 쿼리', 'claude-opus-5-5', 9, 3),
  session('S3102', 'run', 'T1001', 'Run B — Slack 리포트', 'claude-sonnet-5-5', 5, 30),
  session('S3103', 'run', 'T1002', 'Run — 대시보드 시안', 'claude-opus-5-5', 7, 70),
]

const run = (id: string, task_id: string, session_id: string, state: Run['state'], o: Partial<Run> = {}): Run => ({
  id,
  task_id,
  task_ref: `#${task_id}`,
  task_title: findTask(task_id)?.title ?? null,
  session_id,
  state,
  origin: 'app',
  note: null,
  model: 'claude-opus-5-5',
  role: 'developer',
  kind: 'code',
  plan: null,
  project: null,
  branch: null,
  pr_url: null,
  draft_title: null,
  draft_body: null,
  preview: null,
  summary: null,
  questions: [],
  pending_result: false,
  merged_from: null,
  last_error: null,
  waiting_for: null,
  started_at: iso(120),
  updated_at: iso(3),
  finished_at: null,
  seen_at: null,
  ...o,
})

export const RUNS: Run[] = [
  run('R4001', 'T1001', 'S3101', 'working', {
    note: '일 단위 광고 정산 집계 쿼리를 작성하고 배치 잡으로 등록한다. 끝난 모습: PR 1개 + 실행 결과 캡처.',
    project: 'acme/ads-billing',
    branch: 'run/daily-settlement',
    plan: '1) 기존 쿼리 확인 2) 중복 노출 제거 CTE 추가 3) 배치 등록 4) 테스트',
    updated_at: iso(2),
  }),
  run('R4002', 'T1001', 'S3102', 'done', {
    note: '집계 결과를 Slack #ads-report 에 매일 09:00 KST 로 보내는 메시지 형식을 만든다.',
    model: 'claude-sonnet-5-5',
    kind: 'reply',
    pending_result: true,
    summary: 'Slack 메시지 블록 형식 초안을 만들었고, 채널 권한(chat:write) 확인이 필요합니다.',
    draft_title: '정산 리포트 Slack 메시지',
    draft_body: '*어제 광고 정산* — 노출 1,204,331 · 클릭 18,220 · 비용 ₩4,812,000',
    questions: [
      {
        question: '리포트에 광고주별 상위 5개만 넣을까요, 전부 넣을까요?',
        why: '광고주가 40곳이 넘으면 Slack 메시지 길이 제한(4천 자)에 걸려 잘릴 수 있어서 확인이 필요합니다.',
        assumed: '상위 5개만 넣고 나머지는 스레드에 붙임',
      },
    ],
    finished_at: iso(25),
    updated_at: iso(25),
  }),
  run('R4003', 'T1002', 'S3103', 'waiting', {
    role: 'design',
    kind: 'doc',
    note: '캠페인 대시보드 전환율 카드 시안을 HTML 로 만든다. 각 섹션에 data-anchor.',
    preview: '/Users/alex/.tting/runs/R4003/preview.html',
    summary: '전환율 카드 시안 2종을 만들었습니다. 코멘트를 주시면 반영하겠습니다.',
    waiting_for: '시안 코멘트',
    updated_at: iso(65),
  }),
  run('R4004', 'T1006', 'S3004', 'failed', {
    note: '픽셀 중복 발화 원인을 찾아 고친다.',
    last_error: 'worktree 충돌: run/pixel-dedupe 브랜치가 이미 있음',
    project: 'acme/web',
    updated_at: iso(50),
    finished_at: iso(50),
  }),
]
