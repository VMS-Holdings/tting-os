// 데스크톱 ↔ 서버 RPC 자료 모양

export type Meta = Record<string, unknown>

export const TASK_STATUSES = ['backlog', 'todo', 'in_progress', 'in_review', 'done', 'canceled'] as const
export type TaskStatus = (typeof TASK_STATUSES)[number]
/** 오늘 보드 칸 (취소는 보드에 두지 않는다) */
export const BOARD_COLUMNS = ['backlog', 'todo', 'in_progress', 'in_review', 'done'] as const
export type BoardColumn = (typeof BOARD_COLUMNS)[number]
const PRIORITIES = ['urgent', 'high', 'medium', 'low', 'none'] as const
export type Priority = (typeof PRIORITIES)[number]

export interface Workspace {
  name: string
  projects: { name: string }[]
}

/** 설정의 workspace 한 줄 (`workspaces.info`) */
export interface WorkspaceInfo {
  name: string
  /** `~/.tting/workspace/{name}` */
  path: string
  projects: number
  tasks: number
  chats: number
  live_runs: number
  /** 할 일 · 대화 · project 가 없고 마지막 하나가 아니어서 지울 수 있다 */
  empty: boolean
}

/** `projects.list` 의 project 한 줄 */
export interface ProjectInfo {
  name: string
  /** 'workspace/project' */
  ref: string
  git: { url: string; branch?: string | null } | null
  /** git: Run 마다 worktree · files: git 없이 `files/` 에서 */
  kind: 'git' | 'files'
  /** preparing: 받는 중 · failed: 못 받음 · missing: 아직 받지 않음 */
  state: 'ready' | 'preparing' | 'failed' | 'missing'
  error: string | null
  /** project 폴더 (`~/.tting/workspace/{ws}/project/{p}`) */
  path: string
  /** Run 이 일하는 폴더: git 은 `…/git`, 그 밖은 `…/files` */
  work_dir: string
}

/** Run 이 일할 곳 (`runs.place`) */
export interface WorkPlace {
  project: string | null
  /** home: 프로젝트 없음 (workspace 뿌리) */
  kind: 'git' | 'files' | 'home'
  path: string
  /** 시작 전: 새 브랜치가 갈라지는 브랜치 · 시작 뒤: 그 Run 의 브랜치 */
  branch: string | null
  state: ProjectInfo['state']
  error: string | null
}

/** Explorer 폴더 종류. 프리셋은 `name` 이 없고 `explorer.kind_<id>` 로 번역한다 */
export interface FolderKind {
  id: string
  name: string | null
  emoji: string
  preset: boolean
}
export interface FolderRow {
  id: string
  /** 가장 가까운 project 폴더의 'workspace/project' */
  project: string | null
  parent_id: string | null
  kind: string
  name: string
  /** 없으면 종류의 이모지 */
  emoji: string | null
  archived_at: number | null
  created_at: number
  updated_at: number
}
export interface FolderTree {
  workspace: string
  kinds: FolderKind[]
  folders: FolderRow[]
  links: { task_id: string; folder_id: string }[]
  cells: { container: string; entry: string; x: number; y: number }[]
  /** `folders` 플러그인 자료를 이번에 옮겨 왔으면 그 폴더 수 */
  imported?: number
}

export interface Item {
  id: string
  ref: string
  kind: 'task' | 'note' | 'memo' | 'comment' | string
  title: string | null
  body: string | null
  status: TaskStatus | null
  /** 'P0' ~ 'P3' (원문 우선순위) */
  priority: string | null
  priority_level: Priority | null
  workspace: string
  /** 'workspace/project' */
  project: string | null
  due: string | null
  tags: string[]
  source: string
  url: string | null
  meta: Meta
  created_at: string | null
  updated_at: string | null
  done_at: string | null
  /** Today Done 칸: 자동으로 닫힌 카드 (Reopen = app.move) */
  auto_closed?: boolean
}

export interface TodayResult {
  /** 예정 · 진행 중 가운데 오늘 볼 내 할 일. `total` 은 줄이기 전 수 */
  todo: { items: Item[]; total: number }
  waiting: Item[]
  scrum: { morning: string | null; evening: string | null }
}

export type TurnKind = 'approval' | 'question' | 'result' | 'finish' | 'mail' | 'message' | 'reauth' | 'request' | 'intake'

/** `app.my_turn` 한 줄: 내가 답해야 하는 것 */
export interface TurnItem {
  kind: TurnKind
  /** 알림(`notices`)의 `subject` 와 같은 값 */
  subject: string
  title: string | null
  task: string | null
  /** 승인할 도구 · 받는 사람 · 보낼 방 · 요청이 온 곳 */
  detail: string | null
  /** 메일을 쓴 쪽: `app`(사람) · `agent` · `plugin:<id>` */
  author?: string
  /** 할 일인지 정할 글을 보낸 사람 */
  from?: string
  uncertain?: boolean
  /** 지난번에 보내지 못한 이유 */
  error?: SendError | null
  at: string | null
  route: RouteTarget
}

/** `app.agenda` 한 줄: 수집해 둔 오늘 일정 */
export interface AgendaItem {
  title: string | null
  start: string
  end: string | null
  all_day: boolean
  location: string | null
  calendar: string | null
  url: string | null
  /** 나를 뺀 참석자 이름 (앞의 몇 명) */
  people: string[]
  more_people: number
}

export interface Agenda {
  day: string
  items: AgendaItem[]
  connected: boolean
  memory: boolean
}

export type StartStep = 'connect' | 'model' | 'task' | 'folder'

/** `app.setup`: 처음 켰을 때의 「시작하기」 */
export interface StartState {
  show: boolean
  steps: Record<StartStep, boolean>
  /** 로그인한 AI CLI. API 키로 쓰면 계정 이름이 없다 */
  model: { provider: string; account: string | null } | null
  installed: string[]
  /** CLI 는 없고 같은 회사의 데스크탑 앱만 있는 것 */
  desktop: CliState['id'][]
}

/** `agents.clis`: 일을 맡길 수 있는 AI CLI 하나 */
export interface CliState {
  id: 'claude' | 'agy'
  installed: boolean
  /** 같은 회사의 데스크탑 앱(Claude · Antigravity)은 깔려 있다. CLI 는 따로 설치한다 */
  desktop: boolean
  signed_in: boolean
  account: string | null
  /** 앱이 브라우저 로그인을 띄울 수 있다. 아니면 터미널에서 로그인한다 */
  can_login: boolean
  waiting: boolean
}

interface ItemRefLink {
  kind: string
  url: string
  title?: string | null
}

interface ItemDecision {
  action: 'tomorrow' | 'date' | 'today' | 'ignore'
  until: string | null
  effective: boolean
}

export interface ItemDetail {
  item: Item
  refs: ItemRefLink[]
  comments: Item[]
  live_runs: Run[]
  runs: Run[]
  watch: Watch | null
  merged_from: { ref: string; title: string; state: 'summarizing' | 'done' }[]
  decision: ItemDecision | null
  activity: ItemActivity[]
  /** 「할 일로」 만든 할 일의 원문 (없으면 null) */
  origin?: TaskOrigin | null
}

/** 「할 일로」의 원문: 받은 메모 · 메일 · 노트 페이지 */
export type TaskFrom = { kind: 'memo'; ref: string } | { kind: 'mail'; id: string } | { kind: 'note'; path: string }

export interface TaskDraft {
  title: string
  body?: string
  assignee?: string
  due?: string
  project?: string
}

export interface TaskOrigin {
  kind: 'memo' | 'mail' | 'note'
  /** 메일 id · 노트 페이지의 지금 경로 */
  key?: string
  title?: string | null
  from?: string | null
  url?: string | null
  /** 노트 페이지가 지워졌다 */
  gone?: boolean
}

/** 활동 기록 한 줄의 출처. actor = `app` · `agent` · `remote` · `plugin:<id>` · `connection:<key>` */
export interface ActivityBy {
  actor: string
  actor_name?: string | null
  origin: 'screen' | 'process' | null
  at: string
}

export interface ItemActivity extends ActivityBy {
  action: 'create' | 'update' | 'move' | 'decide' | 'undo' | 'finish' | 'delete' | 'report' | 'memo' | 'mail'
  detail: {
    fields?: string[]
    tidy?: boolean
    /** 담당자 · 기한 · 프로젝트가 바뀌었으면 앞뒤 값 */
    changes?: Partial<Record<'assignee' | 'due' | 'project', { from: string | null; to: string | null }>>
    from?: TaskStatus
    to?: TaskStatus
    action?: string
    until?: string | null
    kind?: 'progress' | 'blocked' | 'done'
    memo?: string
    title?: string | null
    /** 만듦: 어디에서 만들었나 */
    origin?: { kind: TaskOrigin['kind']; title?: string | null }
  }
}

export interface NoteActivity extends ActivityBy {
  action: 'create' | 'save' | 'move' | 'delete' | 'restore' | 'purge' | 'task'
  detail: { fields?: string[]; from?: string; to?: string; parent?: string | null; path?: string; to_top?: boolean; ref?: string; title?: string }
}

export interface NotesResult {
  title: string
  sections: { heading: string; lines: string[] }[]
  slack_text: string
}

export interface NoteNode {
  path: string
  title: string
  icon: string | null
  children: NoteNode[]
}

export interface NoteTrashItem {
  id: string
  title: string
  icon: string | null
  /** 지우기 전 경로 (모르면 null) */
  path: string | null
  deleted_at: string | null
  pages: number
}

export interface NotePage {
  path: string
  title: string
  icon: string | null
  body: string
  created: string | null
  updated: string | null
  revision: string
}

export type TimelineKind = 'created' | 'done' | 'run' | 'chat' | 'memo' | 'review'
export interface TimelineEntry {
  at: string
  kind: TimelineKind
  title: string
  person?: string | null
  ref?: string | null
}
export interface TimelineResult {
  days: { date: string; entries: TimelineEntry[] }[]
}

/** 수집한 원문을 사람에 잇는 계정 id 칸 (config.yml `people[].<칸>`) */
export const PERSON_ID_FIELDS = ['email', 'github', 'linear', 'slack', 'atlassian', 'notion'] as const
export type PersonIdField = (typeof PERSON_ID_FIELDS)[number]

export interface Person {
  handle: string
  name: string
  me: boolean
  group: string | null
  ids: Record<PersonIdField, string | null>
  open: Item[]
  scrum: string | null
  scrum_saved?: boolean
}
export interface PeopleResult {
  groups: string[]
  people: Person[]
}

/** 날짜 축 위의 사람 연결: 일정 · 마감 · 그날 만든 원문(연락) · 끝낸 할 일 */
export type ConnectionKind = 'event' | 'due' | 'contact' | 'done'
export interface Connection {
  date: string
  kind: ConnectionKind
  item_kind: string
  title: string
  url: string | null
  ref?: string | null
  handles: string[]
}
export interface ConnectionsResult {
  items: Connection[]
  /** 기억을 읽었는가 (아니면 할 일 연결만) */
  memory: boolean
}

/** 화면 이동 대상 (검색 결과 · 알림) */
type RouteTarget =
  | { screen: 'rooms'; task?: string; run?: string; session?: string; seq?: number }
  | { screen: 'chats'; session?: string; seq?: number }
  | { screen: 'note'; key?: string; ref?: string; date?: string }
  | { screen: 'graph'; key?: string }
  | { screen: string; [k: string]: unknown }

/** 기본 브라우저로 여는 주소 (tting 에서 온 알림) */
interface WebTarget {
  url: string
}

export interface SearchHit {
  ref: string
  title: string
  snippet: string
  route: RouteTarget
  /** Note 페이지: 상위 페이지 제목들 */
  context?: string
}
const SEARCH_SECTIONS = ['knowledge', 'tasks', 'runs', 'chats', 'days', 'memos', 'pages'] as const
export type SearchSection = (typeof SEARCH_SECTIONS)[number]

/** `app.find`: 이름으로 찾는 것. `snippet` 은 보낸 사람 · 계정 · 링크 · 지시 */
export interface FoundHit extends SearchHit {
  kind?: 'project' | 'folder' | 'watch' | 'schedule' | 'job'
  /** 받은 메일이 온 때 */
  at?: string
}
const FOUND_SECTIONS = ['folders', 'people', 'mails', 'automations'] as const
export type FoundSection = (typeof FOUND_SECTIONS)[number]

export type RoomKind = 'task' | 'free' | 'app' | 'run' | 'all'

/** 쓴 토큰. `input` 은 캐시 밖에서 새로 읽힌 입력 */
export interface SessionTokens {
  input: number
  output: number
  cache_write: number
  cache_read: number
}

/** 문맥이 무엇으로 찼는가 (Claude 만 알려 준다). `used` 의 `id` 는 CLI 의 항목 이름(`messages` · `mcp_tools` · …), `buffer` 는 자동 요약에 남겨 두는 자리, `tools` 는 많이 쓴 도구부터 */
export interface ContextParts {
  used: { id: string; name: string; tokens: number }[]
  buffer: number
  free: number
  messages: { user: number; assistant: number; tool_calls: number; tool_results: number }
  tools: { name: string; tokens: number }[]
}

/** 마지막으로 잰 문맥. 기록 파일로만 센 세션은 `max` 가 없다 */
export interface SessionContext {
  tokens: number
  max: number | null
  parts: ContextParts | null
}

export interface Session {
  id: string
  kind: 'app' | 'run' | 'terminal' | string
  task_id: string | null
  task_ref: string | null
  /** 할 일 방이면 그 할 일의 제목 · 상태 (방 이름은 이것을 쓴다) */
  task_title: string | null
  task_status: TaskStatus | null
  date: string
  title: string | null
  model: string | null
  engine: 'claude' | 'agy'
  started_at: string
  last_at: string
  turns: number
  cost_usd: number
  done_at: string | null
  busy?: boolean
  /** 답을 기다리는 도구 승인 */
  approvals?: Approval[]
  claude_session_id?: string | null
  cwd?: string | null
  /** 터미널 세션을 돌린 project 폴더 */
  project?: string | null
  /** 일반 대화로 시작했다가 그 대화에서 할 일이 생겨 할 일에 붙은 대화: 일반 대화 목록에도 남는다 */
  from_free?: boolean
  /** AI 비서가 연 대화: 답한 쪽의 이름은 비서 이름이다 */
  assistant?: boolean
  topic_id?: string | null
  parent_session_id?: string | null
  role?: string | null
  /** 답을 쓰다 앱이 꺼져 끊겼다. 다시 받거나 그대로 두면 없어진다 */
  interrupted_at?: string | null
  /** 안 읽은 답이 있다 */
  unread?: boolean
  tokens: SessionTokens
  context: SessionContext | null
}

/** 일반 대화를 묶는 주제. `layout` 은 화면이 저장한 패인 배치 */
export interface Topic {
  id: string
  workspace: string | null
  title: string
  layout: unknown
}

export type ChatFileKind = 'doc' | 'html' | 'pdf' | 'image' | 'code' | 'other'

export interface ChatFile {
  id: string
  session_id: string
  path: string
  name: string
  kind: ChatFileKind
  created: boolean
  seq: number | null
  writing: boolean
  size: number | null
  mtime: string | null
  exists: boolean
  created_at: string
}

export interface ChatFileContent {
  file: ChatFile
  text?: string
  /** HTML (스크립트를 걷어 냄) */
  html?: string
  /** 코드: 이번 턴에 바뀐 줄 범위 */
  changed?: [number, number][]
}

export interface Approval {
  request_id: string
  tool: string
  input: unknown
  description: string | null
  /** 플러그인 도구: 플러그인이 자기 자료로 만든 카드 글 (화면 언어) */
  card?: ApprovalCardText | null
}

export interface ApprovalCardText {
  /** 플러그인 이름 */
  from: string
  title: string
  rows: { label: string; value: string }[]
}

/** 할 일 · 대화에 붙인 파일 */
export interface AttachedFile {
  id: string
  name: string
  mime: string
  size: number
}

/** 메시지와 함께 보낸 파일 (`meta.files`). `inline`: 그림을 그대로 보냈다 (아니면 사본의 경로로 알렸다) */
export interface SentFile extends AttachedFile {
  inline: boolean
}

export interface Message {
  session_id: string
  seq: number
  role: 'user' | 'assistant' | 'tool' | 'system' | string
  text: string | null
  /** role 이 tool 이면 `meta.tool: { id, name, parent, input, done?, isError?, background? }`, 글은 `<이름>: <요약>` 한 줄 */
  meta: Meta
  at: string
}

export type ChatEvent =
  | { type: 'text'; sessionId: string; text: string }
  | { type: 'tool'; sessionId: string; id: string; name: string; input: unknown; parent: string | null }
  | { type: 'tool_result'; sessionId: string; id: string; isError: boolean; parent: string | null; background?: boolean }
  | { type: 'approval'; sessionId: string; requestId: string; tool: string; input: unknown; description: string | null }
  | { type: 'approval_answered'; sessionId: string; requestId: string }
  | { type: 'done'; sessionId: string; text: string; costUsd: number; isError: boolean; subtype: string | null; continues: boolean }
  | { type: 'error'; sessionId: string; message: string }
  | { type: 'closed'; sessionId: string }
  | { type: 'turn'; sessionId: string }

export type TraceResult = { tool: string; truncated: boolean; is_error: boolean } & (
  | { kind: 'changes'; file: string | null; diff: string[]; secret_masked: boolean }
  | { kind: 'command'; command: string; description: string | null; output: string[] }
  | { kind: 'mcp'; server: string; input: unknown; result: string[] }
)

export interface UsageLimit {
  label: string
  percent: number
  /** 초기화 시각 (ISO). CLI 가 준 글을 시각으로 바꾸지 못했으면 `resets` 에 그 글 */
  resets_at?: string | null
  resets?: string | null
}
export interface AgentAccount {
  id: string
  name: string
  org?: string | null
  primary: boolean
  usage_cached_at?: string | null
}
export interface Provider {
  id: 'claude' | 'agy' | 'codex' | 'grok' | string
  /** 앱이 로그인을 보관한 계정과 지금 쓰는 계정 */
  accounts: AgentAccount[]
  /** 지금 쓰는 계정의 이름 */
  primary: string | null
  /** 로그인을 보관했다가 바꿔 끼울 수 있다 */
  switchable: boolean
  /** Codex 가 로그인을 OS 키 저장소에 둬서 바꿀 수 없다 */
  keyring?: boolean
  /** 브라우저 로그인을 기다리기 시작한 시각 */
  login_since?: string | null
  /** 주 계정 사용량. 아직 못 읽었으면 null */
  usage: UsageLimit[] | null
  /** 주 계정 사용량을 읽은 시각 */
  usage_at?: string | null
  installed?: boolean
  /** CLI 에서 읽은 모델 id (Claude Code · Antigravity 만) */
  models?: string[]
  models_at?: string
  /** 깔린 버전과 배포된 최신 버전. 아직 확인하지 않았으면 null */
  cli?: CliVersion | null
}
export interface CliVersion {
  version: string | null
  latest: string | null
  behind: boolean
  updating: boolean
  checked_at: string | null
  install?: CliInstall | null
}
/** 앱이 쓰는 CLI 가 깔린 방식(모르면 null) · 자리 · 업데이트 명령. `terminal` 이면 관리자 암호를 물어 터미널에서 돌린다 */
export interface CliInstall {
  via: 'script' | 'homebrew' | 'npm' | 'pnpm' | 'bun' | 'mise' | 'winget' | 'apt' | 'dnf' | 'apk' | null
  path: string
  command: string
  terminal: boolean
}
/** `agents.refresh_usage`: 새로 읽은 제공자마다 결과. 형식을 읽지 못했으면 `unreadable`, 실행이 실패했으면 `failed` */
export interface UsageRefresh {
  refreshed: Record<string, { account: string; usage?: UsageLimit[]; usage_at?: string; error?: 'unreadable' | 'failed'; message?: string }>
  providers: Provider[]
}
/** `agents.refresh_models`: 읽지 못한 제공자는 `errors` 에 */
export interface ModelsRefresh {
  errors: Record<string, string>
  overview: AgentsOverview
}
export interface AgentsOverview {
  providers: Provider[]
  system_models: { conversation: string; run: string; judge: string; batch: string }
  chat_models: string[]
  /** Claude 모델마다 받는 노력. 없는 모델은 CLI 가 아직 알려 주지 않은 것이다 */
  model_efforts: Record<string, Effort[]>
  areas: Record<WorkArea, { model: string; effort: Effort }>
}
export type SystemModelRole = keyof AgentsOverview['system_models']

/** 작업 설계: 영역 = 일반 대화 · 할 일 대화방 · Run */
export type WorkArea = 'chat' | 'task_chat' | 'run'
/** `none` 은 Antigravity 모델에만 있다 */
export type Effort = '' | 'none' | 'low' | 'medium' | 'high' | 'xhigh' | 'max'
export interface AreaSetting {
  /** 지금 쓰는 기본 모델 (chat = models.conversation, run = models.run 이 비면 conversation, task_chat = 비면 chat 을 따름) */
  model: string
  /** 할 일 대화방만: 따로 정하지 않고 일반 대화 모델을 따르는지 */
  follows?: boolean
  /** '' = 엔진 기본 */
  effort: Effort
  ask: string[]
  deny: string[]
  /** 이 영역의 지침 스킬 id (skills.get 으로 연다) */
  skills: string[]
}
/** 역할에 든 스킬. `default` 는 앱이 이 역할에 넣어 둔 것이라 빼지 못하고 끄기만 한다 */
export interface RoleMember {
  name: string
  on: boolean
  default: boolean
}
export interface RoleSetting {
  name: string
  /** 기본 역할은 '' (화면이 i18n 이름을 쓴다) */
  title: string
  builtin: boolean
  /** 끈 역할은 새 Run 에 고를 수 없다 */
  enabled: boolean
  /** 기본 역할을 처음 상태에서 바꿨다 */
  changed: boolean
  /** '' = Run 기본 */
  model: string
  effort: Effort
  /** 역할 지침 스킬 id (roles/role-<name>) */
  skill: string
  skills: RoleMember[]
}
/** 역할이 고르는 스킬 (`role_skills.*`) */
export interface RoleSkill {
  name: string
  /** SKILL.md 의 description */
  description: string
  /** 설명이 앱에 든 것과 다르다 (내가 만든 스킬은 늘 true) */
  own_description: boolean
  custom: boolean
  edited: boolean
  tokens: number
  /** 이 스킬이 든 역할 */
  roles: string[]
}
export interface RoleSkillFile {
  path: string
  bytes: number
  /** 화면에서 고칠 수 있는 글 */
  text: boolean
  edited: boolean
}
export interface RoleSkillDetail extends RoleSkill {
  files: RoleSkillFile[]
}
export interface WorkDesign {
  areas: Record<WorkArea, AreaSetting>
  roles: RoleSetting[]
  /** 승인·막기 칩으로 고를 수 있는 도구 이름 */
  tools: string[]
  chat_models: string[]
  model_efforts: Record<string, Effort[]>
}

interface SkillSection {
  key: string
  text: string
  /** 번들 원본 (내 역할은 null) */
  original: string | null
  /** 원본이 쓰는 {{슬롯}} — 고친 글도 이 안에서만 쓸 수 있다 */
  slots: string[]
}
// 프롬프트/스킬 테스트 (`lab.*`)
export interface LabSubject {
  /** `area:chat` · `role:planner` · `skill:<묶음/이름>` · `mine:<보관함 · 디렉토리 키>` */
  id: string
  kind: 'area' | 'role' | 'skill' | 'mine'
  name: string
  /** tting-task-manager 스킬의 id 나 내 디렉토리. 보관함이면 null */
  path: string | null
  target: number
  /** 지금 쓰는 글을 지금 쓰는 모델로 돌린 평균 */
  current: number | null
  best: { candidate: string; name: string; model: string; score: number } | null
  run_at: string | null
}
export interface LabCase {
  id: string
  title: string
  input: string
  expect: string
}
export interface LabCandidate {
  id: string
  /** 저장한 적 없는, 지금 쓰는 글이면 비어 있다 */
  name: string
  text: string
  current: boolean
}
export interface LabRun {
  case: string
  turn: number
  /** 답이나 채점이 실패했으면 null */
  score: number | null
}
export interface LabCell {
  candidate: string
  model: string
  /** 모든 문제를 네 번씩 채점했을 때의 평균 */
  score: number | null
  runs: LabRun[]
}
export interface LabBench extends LabSubject {
  judge: string
  effort: Effort
  models: string[]
  candidates: LabCandidate[]
  cases: LabCase[]
  cells: LabCell[]
  /** 받을 답의 수와, 그 가운데 아직 점수가 없는 것 */
  total: number
  missing: number
  running: { done: number; total: number } | null
  error: string | null
}
export interface LabAnswer {
  score: number | null
  reason: string
  output: string
  error: string | null
}

/** tting-task-manager 가 쓰는 스킬 하나 (`skills.list`) */
export interface OwnSkill {
  id: string
  group: string
  name: string
  description: string
  edited: boolean
  custom: boolean
  tokens: number
}

export interface SkillDoc {
  id: string
  title: string
  description: string
  edited: boolean
  custom: boolean
  sections: SkillSection[]
}

/** 반복 주기. weekly 는 UTC 요일(0=일)·분 */
export type Recur = { kind: 'weekly'; weekdays: number[]; at_minute: number } | { kind: 'every'; minutes: number } | { kind: 'cron'; expr: string }

export type JobRunState = 'running' | 'done' | 'failed' | 'skipped'
export interface BatchJobRun {
  id: string
  job_id: string
  state: JobRunState
  origin: 'schedule' | 'manual'
  output: string | null
  error: string | null
  cost_usd: number | null
  started_at: string
  finished_at: string | null
}
export interface BatchJob {
  id: string
  title: string
  prompt: string
  recur: Recur
  /** null = 배치 모델(models.batch) */
  model: string | null
  effort: Effort | null
  /** read = tting-task-manager 읽기 도구(할 일 · 대화 · Run · 기억 검색)를 쓴다 */
  tools: 'none' | 'read'
  notify: boolean
  enabled: boolean
  next_at: string | null
  last: BatchJobRun | null
  created_at: string
}

export interface StartManyResult {
  started: { ref: string; run: string }[]
  skipped: { ref: string; reason: string }[]
}

export interface LoopSetting {
  name: 'collect' | 'enrich' | 'knowledge' | 'knowledge_layers' | 'watch' | string
  every_minutes: number
  default_minutes: number
  min_minutes: number
  max_minutes: number
  enabled: boolean
  /** enrich 만: 평일에만 */
  weekdays_only: boolean | null
  model_role: 'judge' | 'batch' | null
}

export type RunState = 'queued' | 'planning' | 'working' | 'waiting' | 'done' | 'failed' | 'stopped'

interface RunQuestion {
  question: string
  why: string
  assumed: string
}

/** GitHub 에서 마지막으로 읽은 PR 상태. 읽은 적이 없으면 `null` (GitHub 연결이 없거나 볼 수 없는 저장소) */
export type PrState = 'draft' | 'open' | 'merged' | 'closed'

export interface RunPr {
  url: string
  state: PrState | null
}

export interface Run {
  id: string
  task_id: string
  task_ref?: string
  task_title?: string | null
  task_status?: TaskStatus | null
  /** 지금 붙는 표시 (`runs.list`). 도구 승인을 기다리는 것도 안다 */
  live?: LiveKind | null
  session_id: string | null
  state: RunState
  origin: string
  note: string | null
  /** 하는 일을 짧게 적은 이름. 짓기 전이거나 짓지 못했으면 없다 */
  name?: string | null
  model: string | null
  /** 앱에 든 역할이나 설정의 내 역할 이름 */
  role: string | null
  kind: 'doc' | 'code' | 'reply' | 'other' | null
  plan: string | null
  /** 'workspace/project' */
  project: string | null
  branch: string | null
  /** git project 에서 이 Run 이 쓰는 worktree 폴더 */
  worktree?: string | null
  /** 마지막으로 낸 PR */
  pr_url: string | null
  /** 낸 PR 모두 (낸 순서) */
  prs?: RunPr[]
  draft_title: string | null
  draft_body: string | null
  preview: string | null
  summary: string | null
  questions: RunQuestion[]
  pending_result: boolean
  merged_from: string | null
  last_error: string | null
  waiting_for: string | null
  started_at: string
  updated_at: string
  finished_at: string | null
  seen_at: string | null
  /** 세션에서 마지막으로 잰 문맥의 크기와 한도 (`runs.list`) */
  context?: { tokens: number; max: number } | null
}

/** 급한 순서가 뒤로 갈수록 크다. `answered`: 할 일 대화에 안 읽은 답이 있다 (`runs.live` 에만 나오고, 방을 열면 `chat.seen` 으로 사라진다) */
/** `interrupted`: 답을 쓰다 앱이 꺼져 끊겼다 */
export type LiveKind = 'working' | 'answered' | 'interrupted' | 'result' | 'question' | 'approval'

/** `runs.live` 한 줄: 할 일(없으면 대화)마다 가장 급한 것 하나 */
export interface LiveTask {
  ref: string | null
  title: string | null
  project: string | null
  kind: LiveKind
  /** 승인이나 결과 확인을 기다린다: 할 일을 「검토」에 보인다. 더 급한 질문이 `kind` 를 차지해도 남는다 */
  review: boolean
  /** 지금 도는 Run 이나 답하는 대화가 있다. 더 급한 표시가 `kind` 를 차지해도 남는다 */
  working: boolean
  at: string
  since: string | null
  model: string | null
  run: string | null
  session: string | null
  approval: { session: string; request_id: string; tool: string; description: string | null; input: unknown } | null
}

/** 작업 현황의 묶음, 급한 순: 내 차례 · 끊김과 실패 · 끝났고 안 봄 · 일하는 중 · 본 것 */
export type LiveGroup = 'mine' | 'broken' | 'done' | 'working' | 'seen'

/** `app.live` 한 줄: 지금 돌고 있거나 내 답을 기다리는 것. `since` 를 주면 끝난 일도 */
export interface LiveItem {
  /** `chat`: 답하고 있는 방의 대화 (새 할 일의 첫 메시지도) */
  kind: 'run' | 'chat' | 'collect' | 'job' | 'market' | TurnKind | 'knowledge'
  /** `asked`: Run · 대화 밖에서 나를 기다린다 (`turn` · `knowledge`) */
  state: LiveKind | 'finished' | 'failed' | 'asked'
  group: LiveGroup
  title: string | null
  model: string | null
  /** 도는 것은 시작한 때, 기다리는 것은 기다리기 시작한 때 */
  at: string | null
  run: string | null
  session: string | null
  job: string | null
  parent: string | null
  /** 지금 하는 일이나 기다리는 까닭 한 줄 */
  now: string | null
  output: string | null
  finished_at: string | null
  route: RouteTarget
  turn?: TurnItem
  knowledge?: { conflicts: number }
}

export interface LiveWork {
  items: LiveItem[]
  next: { kind: 'schedule' | 'job'; title: string; at: string } | null
}

/** `agents.today`: 제공자마다 오늘 시작한 대화 · Run 의 쓴 금액과 개수 */
export interface AgentsToday {
  date: string
  providers: Record<string, { cost_usd: number; chats: number; runs: number }>
}

export type PreviewKind = ChatFileKind

/** 할 일의 결과물: Run 이나 할 일 대화가 넘기거나(handed) 쓴 것을 찾은(found) 파일 */
export interface Preview {
  id: string
  task: string
  run_id: string | null
  session_id: string | null
  path: string
  name: string
  kind: PreviewKind
  origin: 'handed' | 'found'
  size: number | null
  mtime: string | null
  exists: boolean
  /** 만든 세션의 메시지 순번 (할 일 대화의 결과물 카드 자리) */
  seq: number | null
  created_at: string
  updated_at: string
}

export interface PreviewContent {
  preview: Preview
  /** 문서 */
  text?: string
  /** HTML (스크립트를 걷어 냄) */
  html?: string
  /** HTML 의 data-addressed 값 (`c1`) */
  addressed?: string[]
}

/** [x, y, w, h] 0~1 비율. 점 · 글은 w = h = 0 */
export type MarkRect = [number, number, number, number]

export interface PreviewComment {
  id: string
  n: number
  task?: string
  preview_id?: string | null
  run_id: string | null
  /** html: data-anchor 또는 `css:` 경로 · 문서: `L12` · `L12-14` */
  anchor: string | null
  quote: string | null
  page?: number | null
  rect?: MarkRect | null
  mark?: 'pin' | 'rect' | 'text' | null
  body: string
  sent_at: string | null
  /** `run:<id>` · `chat:<session>` */
  sent_to?: string | null
  answer_state?: 'addressed' | 'declined' | null
  answer?: string | null
  answered_at?: string | null
  addressed?: boolean
  created_at: string
}

export type NewPreviewComment = {
  preview: string
  anchor?: string
  quote?: string
  page?: number
  rect?: MarkRect
  mark?: 'pin' | 'rect' | 'text'
  body: string
}

/** 코멘트를 모아 보내기. `maker` 는 결과물을 만든 곳으로 나눠서 */
export interface SendComments {
  task: string
  to: 'maker' | 'chat' | `run:${string}`
  ids?: string[]
  text?: string
  files?: string[]
  /** 그림 · PDF 영역 코멘트에 붙일 그림 (files.put 의 id) */
  shots?: { comment: string; file: string }[]
}

/** 보낸 코멘트 묶음 (사용자 메시지 meta.comments) */
export interface SentComment {
  n: number
  file: string
  target: string
  body: string
}

export interface Schedule {
  id: string
  title: string
  note: string | null
  recur: Recur
  enabled: boolean
  role: string | null
  model: string | null
  last_fired: string | null
  next_at: string | null
}

export interface KnowledgeHit {
  key: string
  urn_id: string | null
  type: string
  title: string
  snippet: string
  score: number
  channels: string[]
}

export interface GraphNode {
  key: string
  type: string
  title: string
  cluster: string | null
  tier: 'hot' | 'warm' | 'cold' | string | null
  community?: string | null
  x?: number
  y?: number
}
export interface GraphEdge {
  src: string
  dst: string
  kind: 'source' | 'contains' | 'ref' | 'rel' | string
  rel: string | null
  inferred: boolean
}
export interface GraphResult {
  nodes: GraphNode[]
  edges: GraphEdge[]
  clusters: GraphCluster[]
  /** GraphRAG 커뮤니티 요약 (knowledge/community/*.md) */
  communities?: GraphCommunity[]
  hubs: { key: string; title: string; degree: number }[]
}
export interface GraphCluster {
  id: string
  label: string
  size: number
  /** 이 클러스터 구성원이 가장 많은 커뮤니티 */
  community?: string | null
  community_label?: string | null
  summary?: string | null
}
export interface GraphCommunity {
  id: string
  key: string
  label: string | null
  summary: string | null
  size: number | null
  cluster?: string | null
}
export interface NodeDetail {
  node: GraphNode & {
    /** 지금 맞는 것 (파일 본문). 옛 한 줄 파일은 그 한 줄 */
    now: string | null
    /** confirmed · deprecated */
    truth: string
    /** 마지막으로 고친 때 */
    updated_at: string | null
    /** 주제(폴더) 이름 */
    topic: string | null
    /** 엔티티(이름 있는 대상)면 true. 그때 `now` 는 그 엔티티의 설명이다 */
    entity?: boolean
    aliases?: string[]
  }
  /** 엔티티일 때: 이 엔티티에 대해 지금 맞는 지식을 종류별로 (서버가 정한 차례) */
  statements?: { kind: string; items: EntityStatement[] }[]
  /** 엔티티일 때: 아직 정해지지 않은 것(제안 · 목표 · 요청). 정해진 지식과 섞지 않는다 */
  unsettled?: { kind: string; items: EntityStatement[] }[]
  parts?: EntityRef[]
  part_of?: EntityRef[]
  /** 바뀐 것. 새것부터. 옛 파일은 빈 목록 */
  changes: KnowledgeChange[]
  /** 이 지식을 만들거나 고친 Run · 할 일 */
  works: KnowledgeWork[]
  sources: { title: string; url: string | null; kind: string | null }[]
  people: { handle: string; name: string; role: 'decided' | 'requested' }[]
  neighbors: { key: string; title: string; type: string; rel: string | null }[]
  /** 머리말 그대로 (온톨로지 메타). 커뮤니티 요약 문서면 community 가 붙는다 */
  meta: Record<string, unknown> & { community?: { size?: number; members?: unknown[] } | string }
}
export interface EntityRef {
  key: string
  title: string
  type: string
}
export interface EntityStatement {
  key: string
  title: string
  text: string | null
  /** 이 지식이 엔티티에 이어진 꼴. 사람이면 정한 사람 · 요청한 사람 */
  role: 'about' | 'applies_to' | 'decided_by' | 'requested_by'
  at: string | null
}
export interface KnowledgeChange {
  at: string
  /** 무엇이 어떻게 */
  what: string
  why: string | null
  /** 근거 이름 (`Slack #ads-dev` · `PR #231`) */
  source: string | null
  /** 이 변경을 만든 작업: `works` 의 순번 */
  work: number | null
  /** 엔티티의 내력일 때: 바뀐 지식의 제목과 그 노드 */
  title?: string
  key?: string
}
export interface KnowledgeWork {
  kind: 'run' | 'task'
  /** 할 일 ref (`#T1001`) */
  task: string | null
  run: string | null
  /** Run 이름표 글자 (`A`). Run 일 때만 */
  letter: string | null
  /** Run 의 짧은 이름 */
  name?: string | null
  title: string
  /** Run 이면 RunState, 할 일이면 TaskStatus */
  state: string | null
  pr: string | null
}
/** Run 하나가 만들거나 고치는 지식 */
export interface RunKnowledge {
  id: string
  change: 'new' | 'update'
  /** new: 새 지식 제목 · update: 고칠 지식의 제목 */
  title: string
  /** new: 내용 한두 줄 · update: 「바뀐 것」에 더해질 줄 */
  text: string
  /** 저장됐으면 그 지식의 그래프 키 */
  key: string | null
}

export interface KnowledgeHealth {
  checked_at: string
  accuracy: { validation_errors: number; validation_warnings: number; open_conflicts: number }
  completeness: {
    total_concepts: number
    urn_id_fill_rate: number
    time_axis_fill_rate: number
    qualifiers_fill_rate: number
    orphan_node_rate: number
    embedding_coverage_rate: number
  }
  timeliness: { stale_concepts: number; tiers: { hot: number; warm: number; cold: number } }
  /** 주간 진화 제안 (count = 최근 제안 수) */
  evolution?: { count: number; dir: string; files: { date: string; proposals: number; path: string }[] }
  /** 뜻으로 찾기가 무엇으로 도는가. `local` 은 앱 안의 모델이고 받은 정도(바이트)가 함께 온다 */
  semantic?: SemanticStatus
  /** 엔티티 수(종류별)와, 지금 맞는 지식 가운데 엔티티에 이어지지 않은 수 */
  entities?: { total: number; by_type: Record<string, number>; claims: number; unlinked_claims: number; link_existing: boolean }
}

export type SemanticStatus =
  | { provider: 'local'; model: string; state: 'missing' | 'downloading' | 'ready' | 'failed'; received: number; total: number }
  | { provider: 'router'; model: string }
  | { provider: 'off' }

export type DuplicateVerdict = 'duplicate' | 'follow_up' | 'ambiguous' | 'subtask' | 'new'
export interface DuplicateCheck {
  verdict: DuplicateVerdict
  needsLlmJudge: boolean
  matches: {
    id: string
    ref: string
    title: string
    status: TaskStatus | null
    score: number
    /** 채널별 점수 (lexical · semantic · ...) */
    channels: Record<string, number>
    ccmPenalty: number
    reason: string
    source?: string
  }[]
}

type DupMatch = DuplicateCheck['matches'][number]
/** knowledge.judge_duplicate: 모호 구간을 판정 모델 토너먼트로 가른 결과 */
export interface JudgedDuplicate {
  verdict: DuplicateVerdict
  base_verdict: DuplicateVerdict
  judged: boolean
  champion: DupMatch | null
  relation: string | null
  confidence: number | null
  reason: string | null
  rounds?: unknown
  matches: DupMatch[]
  error: string | null
}

export interface KnowledgeCandidate {
  id: string
  type: string
  title: string
  body: string
  topic: string | null
  person: string | null
  tier: string
  status: string
  sources: { title?: string; url?: string }[]
  created_at: string
}
/** 충돌의 한쪽. `source` 는 출처 주소(없으면 `memory:<id>` 같은 참조) */
export interface KnowledgeSide {
  ref: string
  title: string
  value: string | null
  source: string | null
  at: string | null
}
/** 새로 들어온 내용(`a`)이 이미 저장된 지식(`b`)과 어긋난다. `reason` 은 판정 모델이 쓴 한 문장 */
export interface KnowledgeConflict {
  id: string
  fact_key: string | null
  reason: string | null
  a: KnowledgeSide
  b: KnowledgeSide
}
export interface KnowledgePending {
  /** 저장 차례를 기다리는 후보. 충돌이 없으면 사람 확인 없이 저장된다 */
  candidates: KnowledgeCandidate[]
  conflicts: KnowledgeConflict[]
}

/** `~/.tting/vault/{name}` 로컬 폴더 */
export interface Vault {
  name: string
  title: string
  default: boolean
  personal?: boolean
  path: string
}


export const WATCH_STATES = ['wait', 'pause', 'done'] as const
export type WatchState = (typeof WATCH_STATES)[number]

export interface Watch {
  id: string
  task_id: string
  schedule: string
  state: WatchState
  auto: boolean
  next_due: string | null
  last_checked: string | null
  last_changed: string | null
  last_error: string | null
  created_at: string
}
export type WatchWithTask = Watch & { task: Item | null; refs: { url: string; kind: string }[] }
export type WatchCheck = { watch: string; running: true } | { watch: string; changed: number; comments: number; skipped: string[]; errors: string[]; model_calls: number }

export interface DoctorCheck {
  group: string
  name: string
  ok: boolean
  detail: string
  fix?: string | null
}

export type ServerEvent =
  | { kind: 'chat'; data: ChatEvent }
  | { kind: 'run'; data: { run: string; task: string; state: RunState } }
  | { kind: 'task'; data: { ref: string; status?: string } }
  | { kind: 'notice'; data: { key: string; vars?: Record<string, string | number>; level: NoticeLevel; route?: RouteTarget | WebTarget | string | null; id?: string; kind?: NoticeKind; app?: boolean; os?: boolean; quiet?: boolean } }
  | { kind: 'changed'; data: { scope: string } }
  | { kind: 'market_run'; data: { run: string; sku_id: string; state: MarketRun['state'] } }
  | { kind: 'plugin_ask'; data: PluginAsk }
  /** 대화가 `open_screen` 도구로 화면을 열었다 */
  | { kind: 'open_screen'; data: { route: RouteTarget } }

type NoticeLevel = 'info' | 'warn' | 'error' | 'ok'
export const NOTICE_KINDS = ['approval', 'question', 'result', 'mail', 'account', 'work', 'tting', 'system'] as const
export type NoticeKind = (typeof NOTICE_KINDS)[number]

/** 알림 목록의 한 줄 (`notices.list`) */
export interface Notice {
  id: string
  kind: NoticeKind
  key: string
  vars: Record<string, string | number>
  level: NoticeLevel
  route: RouteTarget | WebTarget | null
  at: string
  read: boolean
}

/** 알림 설정: 종류마다 앱 알림 · OS 알림 · tting 알림, 방해 금지 시간(OS 알림만 막는다), tting 에 알림 내용도 보낼지 */
export type NotificationSettings = Record<NoticeKind, { app: boolean; os: boolean; tting: boolean }> & {
  quiet: { enabled: boolean; from: string; to: string }
  tting_text: boolean
}

/** 데스크톱 메인의 서버 감시 상태. `starting` 은 앱을 켜고 처음 띄우는 중이라 띠를 띄우지 않는다 */
export type WatchdogState = 'healthy' | 'starting' | 'recovering' | 'down'

/** 앱 업데이트 (데스크톱 메인의 `updater::Status`). `ready` 는 받아 두어 다시 시작하면 적용된다 */
export interface UpdateStatus {
  phase: 'idle' | 'downloading' | 'ready' | 'failed'
  current: string
  version: string | null
  percent: number | null
  error: string | null
}

// 계정 연결 (05). 토큰은 화면에 오지 않는다.
/** my_app · api_key 는 앞선 버전에서 만든 연결에만 있다 */
export type ConnectMethod = 'cimd' | 'dcr' | 'gh' | 'app_password' | 'secret_url' | 'local_app' | 'my_app' | 'personal_token' | 'api_key'
/** 뒤의 다섯은 이 컴퓨터의 앱을 읽는 연결(local_app)에만 있다 */
type ConnectionStatus = 'connected' | 'needs_reauth' | 'expired' | 'missing' | 'needs_permission' | 'logged_out' | 'not_running' | 'not_installed' | 'unsupported'
/** 할 수 있는 일. 쓰기 쪽은 계정마다 켠다 */
export type Cap = 'read' | 'write' | 'mail_read' | 'mail_send' | 'cal_read' | 'cal_write'

export interface ConnectedAccount {
  name: string
  source: string | null
  transport: { kind: 'mcp' | 'imap' | 'smtp' | 'cal_dav' | 'ics' | 'rest' | 'local_app' } | null
  vault: string | null
  server: string | null
  mcp_url: string | null
  caps: Cap[]
  write: boolean
  /** 방을 열어 대화까지 읽는다 (카카오톡) */
  open_rooms: boolean
}

/** 로그인 하나. key 는 바뀌지 않고 name 은 사용자가 정한다 */
export interface AccountConnection {
  key: string
  name: string
  note: string | null
  provider: string
  setup: string | null
  method: ConnectMethod | null
  username: string | null
  identity: string | null
  status: ConnectionStatus
  expires_at: string | null
  /** 사용자가 만든 앱의 Client ID (own_app) */
  client_id: string | null
  accounts: ConnectedAccount[]
}

/** 이 컴퓨터에 깔린 앱으로 읽는 메신저 */
export type LocalApp = 'kakaotalk' | 'teams' | 'line' | 'whatsapp' | 'apple_messages'
/** `local_app.status`: 그 앱을 지금 쓸 수 있는가 */
export interface LocalAppStatus {
  state: ConnectionStatus
  /** 손쉬운 사용 · 전체 디스크 접근 허락 */
  accessibility: boolean
  full_disk: boolean
  /** 이 OS 에서 보낼 수 있는가 */
  sends: boolean
}

/** Task MCP 로 쓸 수 있는 계정 하나 */
export interface TaskMcp {
  account: string
  enabled: boolean
  links: string[]
  /** 앱이 찾아 보고 있는 파일 수 (Figma) */
  files: number | null
  workspace: string | null
  /** 할 일인지 판정하는 것이 온다 */
  judges: boolean
  /** 사용자가 적은 판정 기준 */
  criteria: string | null
  /** 이 연결에서 온 열린 할 일 수 */
  open: number
  /** 내가 정해야 하는 것의 수 */
  unsure: number
  last: { at: string; error: string | null } | null
}

/** Task MCP 로 받은 것 하나와 할 일인지에 대한 판정 */
export interface ReceivedItem {
  id: string
  account: string
  source: string
  title: string
  text: string | null
  /** 무슨 일을 알리는 글인가 (Notion): 사람 칸에 넣음 · 나를 부름 · 댓글 · 문서를 고침 */
  event: 'assigned' | 'mentioned' | 'commented' | 'edited' | null
  /** 받은 내 계정 (워크스페이스와 사람) */
  owner: string | null
  from: string | null
  url: string | null
  origin: TaskOrigin | null
  verdict: 'pending' | 'task' | 'not_task' | 'unsure'
  /** `thread` = 같은 대화의 할 일에 댓글로 붙음 · `digest` = 변경을 모은 알림이라 판정하지 않음 */
  by: 'ai' | 'me' | 'thread' | 'digest' | null
  reason: string | null
  at: string
  task: string | null
}

export interface MailAddr {
  email: string
  name: string | null
}

/** 메일을 보낼 수 있는 계정. write 가 꺼져 있으면 보내지 못한다 */
export interface MailAccount {
  account: string
  name: string
  connection: string | null
  from: MailAddr | null
  write: boolean
}

/** 밖으로 보내지 못한 이유. `key` 가 있으면 화면이 자기 말로 적는다 */
export interface SendError {
  key: string | null
  vars?: Record<string, string | number>
  message: string
}

/** 초안 · 보낸 메일 하나 */
export interface MailRow {
  id: string
  state: 'held' | 'sending' | 'sent' | 'failed'
  account: string
  connection: string
  from: MailAddr | null
  to: MailAddr[]
  cc: MailAddr[]
  bcc: MailAddr[]
  subject: string
  body: string
  reply_to: string | null
  attachments: { id: string; name: string; mime: string; size: number }[]
  /** 'app'(사람) · 'agent' */
  author: string
  revision: string
  uncertain: boolean
  error: SendError | null
  task_id: string | null
  created_at: string
  sent_at: string | null
}

export interface ReceivedMail {
  id: string
  title: string | null
  body: string | null
  /** 받은 연결의 이름 */
  account: string | null
  created_at: string | null
  /** 웹에서 여는 원문 주소 (있을 때만) */
  url?: string | null
  meta: { from?: MailAddr | null; to?: MailAddr[]; cc?: MailAddr[] }
}

export interface SetupStep {
  text_key: string
  url: string | null
}

/** 제공자에 붙는 길 하나 */
export interface ConnectionSetup {
  id: string
  kind: 'tool' | 'mail' | 'calendar' | 'messenger'
  name_key: string
  auth: 'browser' | 'gh' | 'app_password' | 'secret_url' | 'local_app' | 'own_app' | 'personal_token'
  /** 설정이 채워진 「앱 만들기」 페이지 (own_app) */
  new_app_url: string | null
  /** 먼저 설치해야 하는 프로그램 */
  missing: 'gh' | null
  server: string | null
  send_server: string | null
  asks_server: boolean
  /** 보내는 서버를 따로 묻는다 (비워도 된다) */
  asks_send_server: boolean
  domains: string[]
  /** 아이디가 이메일 주소인 서비스의 도메인 */
  address_domain: string | null
  caps: Cap[]
  /** Task MCP 로 쓸 수 있는 소스 */
  task_source: string | null
  steps: SetupStep[]
  /** 이 길로 되지 않는 일과 이유 */
  blocked: { cap: Cap; reason_key: string }[]
}

/** setups 가 비면 아직 붙을 수 없는 서비스 */
export interface ConnectionProvider {
  id: string
  name_key: string
  setups: ConnectionSetup[]
}

export interface ConnectionCatalog {
  items: ConnectionProvider[]
  custom_name_key: string
}

/** 붙는 길에 넣는 값 */
export interface ConnectArgs {
  provider: string
  setup: string
  username?: string
  secret?: string
  server?: string
  send_server?: string
  /** 사용자가 만든 앱의 Client ID (own_app). 다시 이을 때 없으면 쓰던 것 */
  client_id?: string
  connection?: string
  name?: string
  note?: string
  /** 새 계정을 Task MCP 로 켠 채 시작한다. 없으면 켠다 */
  task?: boolean
  /** 새 계정의 쓰기를 켠 채 시작한다. 없으면 켠다 */
  write?: boolean
}

export type ConnectOutcome =
  | { kind: 'browser'; url: string; method: ConnectMethod }
  | { kind: 'device'; user_code: string; verification_uri: string; method: ConnectMethod }
  | { kind: 'saved'; connection: string; accounts: string[]; identity: string; renewed: boolean }

/** 브라우저에서 마치기를 기다리는 로그인 하나. 대상 하나에 하나만 있다 */
export interface PendingLogin {
  /** 취소 · 다시 열기로 가리키는 이름 */
  id: string
  provider: string
  /** 다시 잇는 연결의 키. 새 계정을 더하는 로그인과 tting 로그인은 null */
  connection: string | null
  started_at: string
  /** 이때가 지나면 기다리지 않는다 (시작하고 15분) */
  expires_at: string
}

/** 방금 실패한 로그인 하나. 그 서비스(다시 잇던 것이면 그 연결) 줄이 이유를 보인다. 같은 대상에서 다시 시작하거나 연결되면 없어진다 */
export interface LoginFailure {
  provider: string
  /** 다시 잇던 연결의 키. 새 계정을 더하던 로그인은 null */
  connection: string | null
  /** 화면 언어로 쓴 이유 */
  reason: string
  at: string
}

// 플러그인
type PluginSettingType = 'select' | 'toggle' | 'text' | 'time' | 'number' | 'vault' | 'model' | 'secret'
export interface PluginSetting {
  key: string
  type: PluginSettingType
  label: string
  description: string | null
  options: (string | number)[]
  optionLabels?: string[]
  default?: unknown
  min?: number
  max?: number
  step?: number
  maxLength?: number
  placeholder?: string
}
export interface PluginPermissions {
  network: string[]
  filesystem: string[]
  run: string[]
  /** 앱 RPC 범위 · 사람이 누르는 동작 */
  app?: string[]
}

/** 보기 자리(`tasks.view`)의 보기 하나. key = `<plugin>.<id>` */
export interface PluginView {
  key: string
  plugin: string
  id: string
  builtin: boolean
  label: string
  icon: string | null
  order: number
  /** 가져가려는 보기 key */
  replaces: string | null
}
export interface PluginViews {
  items: PluginView[]
  /** 원래 보기 key → 대신 쓸 보기 key */
  chosen: Record<string, string>
}

export type PluginGrantState = 'allow' | 'deny' | 'screen' | 'ask'
export interface PluginGrant {
  scope: string
  action: boolean
  state: PluginGrantState
  choices: Exclude<PluginGrantState, 'ask'>[]
  reason?: string | null
  hosts?: string[]
}
export interface PluginAsk {
  id: string
  name: string
  scope: string
  reason: string | null
}
export interface PluginRequires {
  plugins: { id: string; range?: string }[]
  mcp: { provider: string; scopes?: string[] }[]
}
export type McpClient = 'claude' | 'codex' | 'gemini' | 'generic'
/** 서버 오류. 화면은 key 로 번역하고, 없으면 서버가 요청 언어로 만든 message 를 쓴다 */
export interface RpcError {
  code: string
  key?: string
  vars?: Record<string, string | number>
  message: string
}
/** 버전 하나의 변경 사항 (`notes` 는 저장소 CHANGELOG 의 마크다운) */
export interface PluginChange {
  version: string
  released_at?: string | null
  notes?: string | null
  /** GitHub 릴리스 */
  url: string
  installed: boolean
  /** 지금 업데이트하면 들어온다 */
  new: boolean
  /** 먼저 올려야 하는 앱 버전 */
  needs_app?: string | null
}
export interface PluginItem {
  id: string
  name: string
  description?: string | null
  category?: string
  publisher?: string | null
  version?: string | null
  installed: boolean
  broken?: boolean
  dev?: boolean
  active?: boolean
  enabled?: boolean
  /** 지금 받을 수 있는 새 버전 */
  update?: string | null
  /** 마지막 업데이트가 실패한 까닭 */
  update_error?: RpcError | null
  error?: string | null
  delisted?: string | null
  menu?: { section: string; label: string } | null
  slots?: string[]
  ui?: string | null
  settings?: PluginSetting[]
  values?: Record<string, unknown>
  secrets?: { key: string; set: boolean }[]
  methods?: string[]
  skills?: string[]
  mcp?: { name: string; commands: Record<McpClient, string> } | null
  permissions?: PluginPermissions
  requires?: PluginRequires
  platforms?: string[]
}
/** 소개 그림 하나와 그 글. `image` 는 소개 꾸러미 안의 이름 */
export interface AboutCard {
  image: string
  title: string
  body: string
}
export interface AboutStep {
  title: string
  body?: string
  /** AI 모델을 쓰는 단계 */
  ai?: boolean
}
/** 플러그인 소개 (목록의 표지는 이름이 늘 `cover`) */
export interface PluginAbout {
  icon?: string
  screens: AboutCard[]
  good: AboutCard[]
  steps: AboutCard[]
  flow: { from: AboutStep[]; work: AboutStep[]; to: AboutStep[] } | null
}
export interface PluginCatalogItem {
  id: string
  /** 소개가 있다 (`plugins.about` 로 받는다) */
  about?: boolean
  name: string
  description: string
  category: string
  publisher: string | null
  channel: string
  latest: string | null
  size: number | null
  available: boolean
  unavailable?: 'app_version' | 'platform' | null
  min_app_version?: string | null
  platforms: string[]
  installed: string | null
}
export interface PluginCatalog {
  items: PluginCatalogItem[]
  delisted: { id: string; reason: string }[]
  registry: {
    repo: string
    serial?: number
    generated_at?: string
    fetched_at?: string | null
    platform?: string
    /** 검증된 목록이 하나도 없을 때 */
    error?: RpcError | null
    /** 새로 받지 못해 지난 검증본을 보여 줄 때 그 이유 */
    stale?: string | null
  }
}
export type PluginInstallResult =
  | { status: 'consent_required'; id: string; version: string; name: string; permissions: PluginPermissions; requires: PluginRequires; consent: string }
  | { status: 'installed' | 'current'; id: string; version: string | null }
export interface PluginFrameInfo {
  id: string
  name: string
  view?: string | null
  /** 이벤트를 받을 수 있는 범위 (선언 + 꺼지지 않음) */
  scopes?: string[]
  entry: string
  version: string
  dev: boolean
  lang: string
  dir: 'ltr' | 'rtl'
  locale_messages: Record<string, unknown>
  /** 앱과 함께 묶여 나가는 내장 `window` 의 보기 */
  builtin?: boolean
  /** Finder 에서 끈 파일을 받는다 (`permissions.filesystem` 에 `data`) */
  files?: boolean
  /** 메뉴 화면의 제목 줄을 그리는 쪽. `own` 이면 플러그인이 화면 자리를 다 쓴다 */
  header?: 'app' | 'own'
}

/** 셸이 플러그인 데이터 폴더에 둔, 끌어 놓은 파일 하나 */
export interface DroppedFile {
  path: string
  name: string
  size: number
}

// tting 로그인 · Marketplace (03). 상품 칸은 tting 응답 원문(camelCase) 그대로다.
export interface TtingStatus {
  signed_in: boolean
  state: 'signed_in' | 'signed_out' | 'needs_reauth'
  identity: string | null
  /** 브라우저에서 마치기를 기다리는 로그인 */
  login: PendingLogin | null
  api_url: string
  mcp_url: string
  web_url: string
}

/** 리모트: 폰 · 웹의 tting 에서 이 컴퓨터를 보고 시키기. `name` 은 tting 에 보이는 이 컴퓨터의 이름 */
export interface RemoteStatus {
  enabled: boolean
  state: 'off' | 'login_required' | 'connecting' | 'online' | 'unavailable'
  name: string | null
}

/** 주소 하나가 살아 있는가. 대답이 없으면 `status` 가 null */
export interface TtingHealth {
  id: 'api' | 'mcp'
  url: string
  ok: boolean
  status: number | null
  ms: number
}

export type SkuKind = 'AGENT' | 'SKILL' | 'WORKFLOW'

export interface SkuCard {
  skuId: string
  skuKind: SkuKind
  name: string
  summary: string | null
  categoryKey: string | null
  priceMinor: number | null
  promotion: { percent: number; priceMinor: number | null; endsAt: string | null } | null
  installCount: number
  saleMode?: 'UNLIMITED' | 'RUN_PACK' | null
  publisher: { id: string | null; displayName: string | null; avatarUrl: string | null; official: boolean }
  iconUrl: string | null
  coverImageUrl: string | null
  machineTranslated?: boolean
}

interface MarketCategory {
  key: string
  name: string
}

export interface MarketHome {
  sections: { key: 'featured' | 'official' | 'popular' | 'recent'; items: SkuCard[] }[]
  categories: MarketCategory[]
  offline: boolean
  signed_in: boolean
}

export interface MarketSearch {
  items: SkuCard[]
  next_cursor: string | null
  categories: string[]
  offline: boolean
}

interface SkuRequirement {
  refKind: string
  nameHint: string
  description: string | null
  required: boolean
}

export interface MarketDetail {
  sku: SkuCard & {
    description: string | null
    revision: number
    releaseNote: string | null
    workflowName?: string
    stopped: boolean
    images?: string[]
    detailImageRatio?: '6:4' | '4:6' | null
    tasks?: { name: string; kind: string }[]
    variables?: { name: string; type: string }[]
    conversationStarters?: string[]
    feedbackChips?: { key: string; name: string; count: number }[]
    runEstimate?: { blockingPoints: number | null; medianPoints: number | null; medianDurationSeconds?: number | null; rangeVisible: boolean } | null
  }
  requirements: SkuRequirement[]
  cloud_runnable: boolean
  run_kind: 'once' | 'direct'
  web_url: string
  offline: boolean
  signed_in: boolean
  cloud_runs: boolean
}

export interface MarketRun {
  id: string
  sku_id: string
  name: string
  tting_run_id: string
  kind: 'once' | 'direct' | 'subscription'
  state: 'queued' | 'running' | 'succeeded' | 'failed' | 'canceled'
  points: number | null
  error: string | null
  artifact_refs: string[]
  created_at: string
  finished_at: string | null
}

export type MarketRunOutcome =
  | { kind: 'started'; run: MarketRun }
  | { kind: 'choose'; choices: { workflow_id: string; name: string }[] }
  | { kind: 'not_owned'; web_url: string }

export interface MarketQuery {
  q?: string
  kind?: SkuKind
  category?: string
  sort?: 'LATEST' | 'POPULAR'
  cursor?: string
}

export type ThemePref = 'system' | 'light' | 'dark'
export interface SettingsView {
  raw: string
  revision: string
  paths: { home: string; config: string; vault: string; workspace: string; logs: string }
  dev_home: boolean
  language: string
  language_configured: string | null
  languages: string[]
  theme: ThemePref
  tting: { api_url: string; mcp_url: string; cloud_runs: boolean }
  autostart: boolean
  ports: { app: number }
  plugins?: { repo: string; channel: 'stable' | 'beta' }
  notifications: NotificationSettings
  /** 지식을 뽑지 않을 이슈의 낱말 · 이미 저장된 지식도 엔티티에 잇기 */
  knowledge: { skip_issues: string[]; link_existing: boolean }
  /** 뜻으로 찾기를 앱 안의 모델로 한다 */
  embeddings: { local: boolean }
  /** 사용 정보 공개. 아직 고르지 않았으면 null */
  telemetry: { usage: boolean | null }
  /** AI 비서. `call`: Ctrl 을 두 번 눌러 부르기. 이름 · persona 를 비워 두면 null */
  assistant: { call: { enabled: boolean }; name: string | null; persona: string | null; look: string | null; voice: { enabled: boolean }; desktop: { enabled: boolean } }
  /** 내 스킬을 모아 둔 디렉토리의 절대 경로 */
  skills: { dirs: string[] }
  version: string
  platform: string
}

/** AI 비서의 모습: 평소 · 부를 때 · 듣기 · 생각 · 말하기 */
export type AssistantMoodId = 'idle' | 'called' | 'listen' | 'think' | 'speak'

/** persona 에 넣은 이미지 · 동영상. `poster` 는 동영상에서 뽑아 둔 한 장면의 크기 (없으면 0) */
export interface AssistantSource {
  id: string
  name: string
  mime: string
  size: number
  poster: number
}

/** `assistant.get`. 모습은 그린 그림(`svg`)이나 넣은 파일 그대로(`source`). 만든 캐릭터에 없는 모습은 「평소」를 쓴다 */
export interface AssistantLibrary {
  sources: AssistantSource[]
  character: { made_at: string; moods: Partial<Record<AssistantMoodId, { kind: 'svg' } | { kind: 'source'; source: string }>> } | null
  making: boolean
  /** 마지막 캐릭터 만들기가 실패한 까닭 */
  error: string | null
}

export type AgentProvider = 'claude' | 'agy' | 'codex' | 'grok' | 'gemini' | 'cursor'

export interface SkillHubProvider {
  id: AgentProvider
  installed: boolean
  /** 「넣기」가 쓰는 폴더 (`~` 로 적힌다). null 이면 넣을 수 없다 */
  skills_dir: string | null
  /** logs: 기록 파일을 읽는다 · hook: 에이전트가 쓸 때마다 알려 준다 · none: 남기지 않는다 */
  usage: 'logs' | 'hook' | 'none'
  /** false 면 기록에 스킬 · 서버 몫의 토큰이 없다 (0 대신 — 로 보인다) */
  token_usage: boolean
}

export interface HubUsage {
  calls: number
  calls_30d: number
  /** 에이전트가 스스로 센 누적 수. 없으면 null */
  lifetime_calls: number | null
  last_used: string | null
  /** 입력 + 출력 + 캐시 쓰기 */
  tokens: number
  cache_read: number
}

export type SkillSource = 'user' | 'plugin' | 'builtin' | 'synced' | 'project' | 'unknown'

export interface HubSkill {
  /** `${provider}:${id}` */
  key: string
  provider: AgentProvider
  id: string
  name: string
  description: string
  /** unknown 은 사용 기록에만 있고 폴더가 없다 */
  source: SkillSource
  origin: string | null
  path: string | null
  /** 스킬 폴더가 들어 있는 디렉토리 (`~` 로 적힌다). 같은 `path` 는 여러 에이전트가 읽는 같은 폴더다 */
  dir: string | null
  enabled: boolean
  files: number
  lines: number
  load_tokens: { description: number; body: number }
  usage: HubUsage
  /** SKILL.md 가 없으면 null */
  score: number | null
  saved: 'same' | 'differs' | null
  removable: boolean
}

export type McpTransport = 'stdio' | 'http' | 'unknown'
export type McpScope = 'user' | 'project' | 'plugin' | 'connector' | 'unknown'
/** 그 CLI 의 명령으로 붙어 본 결과 */
/** unused: 설정에는 있지만 CLI 가 불러오지 않는다 */
export type McpStatus = 'connected' | 'needs_login' | 'failed' | 'not_configured' | 'pending' | 'unchecked' | 'unused'

export interface HubMcp {
  /** `${provider}:${name}` */
  key: string
  provider: AgentProvider
  name: string
  display: string | null
  transport: McpTransport
  /** 실행 파일 이름이나 주소의 호스트 */
  target: string | null
  scope: McpScope
  origin: string | null
  enabled: boolean
  needs_login: boolean
  /** 이 앱이 켜진 뒤 붙어 본 적이 없으면 null */
  status: McpStatus | null
  /** 붙지 못한 까닭 (CLI 가 적은 한 줄) */
  issue: string | null
  can_login: boolean
  checking: boolean
  /** 브라우저에서 로그인을 기다리는 중. url 은 브라우저가 열리지 않았을 때 다시 열 주소 */
  login: { url: string | null } | null
  usage: HubUsage
  result_tokens: number
  tools: { name: string; calls: number }[]
}

/** CLI 마다 모든 MCP 서버에 붙어 본 상태. 명령으로 확인할 수 있는 CLI 만 온다 */
export interface HubMcpCheck {
  provider: AgentProvider
  running: boolean
  checked_at: string | null
  error: string | null
}

export type InstallState = 'installed' | 'differs' | 'absent' | 'unavailable'

export interface HubLibrarySkill {
  /** `library:<이름>` · `dir:<폴더 경로>` */
  key: string
  name: string
  description: string
  saved_at: string
  origin: { provider: AgentProvider; id: string } | null
  files: number
  load_tokens: { description: number; body: number }
  score: number | null
  installs: Record<AgentProvider, InstallState>
}

export interface HubScan {
  running: boolean
  scanned_at: string | null
  files: number
}

/** 사용자가 정한 폴더 하나 (설정 `skills.dirs`) */
export interface HubDir {
  path: string
  /** 화면에 적는 경로 (`~/…`) */
  shown: string
  found: boolean
  skills: HubLibrarySkill[]
}

export interface HubOverview {
  /** 늘 여섯: claude · agy · codex · grok · gemini · cursor 순서 */
  providers: SkillHubProvider[]
  skills: HubSkill[]
  mcp: HubMcp[]
  library: HubLibrarySkill[]
  dirs: HubDir[]
  scan: HubScan
  mcp_checks: HubMcpCheck[]
}

export type HubCheckId = 'frontmatter' | 'name_matches' | 'description_length' | 'description_when' | 'body_present' | 'body_size' | 'links_resolve'

export interface HubCheck {
  id: HubCheckId
  ok: boolean
  /** 단위 없는 값: 머리말의 name · 글자 수 · 줄 수 · 처음 빠진 경로 */
  detail: string | null
}

export interface HubReview {
  at: string
  model: string
  /** false 면 평가한 뒤에 스킬이 바뀌었다 */
  current: boolean
  score: number
  summary: string
  strengths: string[]
  improvements: string[]
}

export interface HubDay {
  day: string
  calls: number
  tokens: number
}

export interface HubTokens {
  input: number
  output: number
  cache_write: number
  cache_read: number
}

export interface HubSkillDetail {
  skill: HubSkill
  checks: HubCheck[]
  file_list: { path: string; bytes: number }[]
  text: string | null
  /** 최근 30일, 오래된 날부터 */
  days: HubDay[]
  tokens: HubTokens
  review: HubReview | null
}

export interface HubMcpDetail {
  mcp: HubMcp
  tools: { name: string; calls: number; last_used: string | null }[]
  days: HubDay[]
  tokens: HubTokens
}

export type HubKind = 'skill' | 'mcp'

/** 사용 한 번 */
export interface HubEvent {
  id: number
  at: string
  /** 표의 칸과 같은 시간대의 시각 (`15:42`) */
  time: string
  /** AgentProvider 이거나, 전용 MCP 로 알려 온 다른 AI 의 이름 */
  agent: string
  kind: HubKind
  name: string
  /** MCP 도구 이름. 스킬은 null */
  tool: string | null
  /** 상세를 여는 key. 목록에 없으면 null */
  key: string | null
}

/** 사용 기록 거르개. `keys` 는 스킬 · 서버의 key 들 (상세 화면) */
export interface HubEventFilter {
  agent?: string
  kind?: HubKind
  q?: string
  keys?: string[]
}

export interface HubUsageDay {
  day: string
  calls: number
  /** 0시부터 23시까지 24칸 */
  hours: number[]
}

export interface HubUsageGrid {
  /** 새 날부터. 기록이 없는 날도 0 으로 들어 있다 */
  days: HubUsageDay[]
  calls: number
  skills: number
  mcp: number
  /** `agent` 거르개를 빼고 센 에이전트별 호출 수. 많은 것부터 */
  agents: { agent: string; calls: number }[]
  /** 가장 오래된 기록의 날. 기록이 하나도 없으면 null */
  first_day: string | null
}

export interface HubEventPage {
  /** 새것부터 */
  items: HubEvent[]
  more: boolean
}

export type HubSetupPart = 'mcp' | 'skill' | 'hook'

export interface HubSetupAgent {
  agent: AgentProvider
  installed: boolean
  usage: SkillHubProvider['usage']
  /** 기록을 남기려면 hook 이 있어야 하는 에이전트인가 (Cursor) */
  needs_hook: boolean
  mcp: Exclude<InstallState, 'differs'>
  skill: InstallState
}

/** tting-task-manager 전용 MCP · 스킬을 에이전트마다 넣은 상태 */
export interface HubSetup {
  mcp_name: string
  mcp_url: string
  skill_name: string
  agents: HubSetupAgent[]
}

/** 설정 → 가져오기 · 내보내기 (`data.*`). 형식은 `skills/agents/tting-task-manager/DATA.md` */
export type DataSection = 'tasks' | 'chats' | 'runs' | 'files' | 'memory' | 'knowledge' | 'graph' | 'vault' | 'notes'
export type DataKind = 'task' | 'folder' | 'chat' | 'run' | 'preview_comment' | 'file' | 'memory' | 'memory_link' | 'memory_activity' | 'vault_doc' | 'graph_node' | 'graph_edge' | 'knowledge' | 'knowledge_judgment' | 'knowledge_conflict' | 'note'
export type DataMode = 'merge' | 'add_only' | 'overwrite'

export interface DataInfo {
  /** 내보낼 곳의 처음 값 (내려받기 폴더) */
  default_dir: string
  sections: DataSection[]
  modes: DataMode[]
}

export interface DataExport {
  path: string
  exported_at: string
  records: number
  days: number
  counts: Partial<Record<DataKind, number>>
  missing_files: string[]
}

export interface DataCounts {
  created: number
  updated: number
  unchanged: number
  conflicts: number
  failed: number
}

export interface DataProblem {
  record: string
  /** 레코드 id, 또는 `파일:줄` */
  id: string
  reason: string
}

export interface DataTally {
  counts: Partial<Record<DataKind, DataCounts>>
  /** 형식이 틀려 읽지 않은 줄 */
  invalid: number
  problems: DataProblem[]
  /** 넣었지만 다른 날짜 폴더에 있던 줄 */
  warned: number
  warnings: DataProblem[]
  dry_run: boolean
}

/** 실패한 요청 하나. `message` 는 번역하기 전의 서버 글 */
export interface FailedCall {
  method: string
  message: string
  at: string
}
