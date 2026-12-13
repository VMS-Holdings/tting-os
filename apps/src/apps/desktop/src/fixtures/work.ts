// 작업 설계(agents.work · set_area · save_role · delete_role) · 지침(skills.*) · 시스템 배치(settings.loops) 고정 자료
import { emitLocal } from '../api'
import type { AreaSetting, Effort, LoopSetting, RoleSetting, SkillDoc, WorkArea, WorkDesign } from '../api-types'
import { AGENTS } from './chat'
import { FixtureError, type Handlers } from './types'

const changed = (scope: string) => setTimeout(() => emitLocal({ kind: 'changed', data: { scope } }), 30)

const EFFORTS: Exclude<Effort, ''>[] = ['low', 'medium', 'high', 'xhigh', 'max']
const TOOLS = ['Bash', 'Edit', 'Write', 'NotebookEdit', 'WebFetch', 'WebSearch', 'Read', 'Grep', 'Glob', 'Agent', 'mcp__tting-os', 'mcp__tting-os-memory']
const BUILTIN = ['developer', 'design', 'pm']
const NAME_RE = /^[a-z][a-z0-9-]{1,30}$/

type AreaState = Omit<AreaSetting, 'model' | 'follows'>
const AREAS: Record<WorkArea, AreaState> = {
  chat: { effort: '', ask: [], deny: [], skills: ['app-sessions/app-mcp-instructions'] },
  task_chat: { effort: 'medium', ask: ['Bash'], deny: [], skills: ['app-sessions/app-mcp-instructions', 'app-sessions/task-chat-room-rules'] },
  run: { effort: 'high', ask: [], deny: ['WebFetch'], skills: ['delegated-runs/run-rules', 'delegated-runs/run-start-message'] },
}
/** 할 일 대화방 모델 ('' = 일반 대화를 따름) */
let taskModel = ''

const ROLES: RoleSetting[] = [
  { name: 'developer', title: '', builtin: true, model: '', effort: 'high', skill: 'roles/role-developer' },
  { name: 'design', title: '', builtin: true, model: 'claude-opus-5-5', effort: '', skill: 'roles/role-design' },
  { name: 'pm', title: '', builtin: true, model: '', effort: '', skill: 'roles/role-pm' },
  { name: 'reviewer', title: '코드 리뷰어', builtin: false, model: 'claude-sonnet-5-5', effort: 'high', skill: 'roles/role-reviewer' },
]

interface SkillState {
  title: string
  description: string
  custom: boolean
  sections: { key: string; original: string | null; text: string }[]
}
const sec = (key: string, original: string) => ({ key, original, text: original })

const SKILLS: Record<string, SkillState> = {
  'app-sessions/app-mcp-instructions': {
    title: '앱 대화 지침',
    description: '앱 안 모든 대화방에 붙는 기본 규칙',
    custom: false,
    sections: [
      sec(
        'rules',
        '오늘은 {{today}} 이고 나는 {{me}} 이다. 답은 {{language}} 로 한다.\n- 할 일 · 지식 · 출력은 tting-os MCP 도구로 읽고 쓴다.\n- 확인되지 않은 사실은 추측이라고 밝힌다.\n- 외부로 보내는 글은 queue_output 으로 승인을 받는다.',
      ),
      sec('merged-summary', '이전 대화 요약:\n{{summary}}'),
    ],
  },
  'app-sessions/task-chat-room-rules': {
    title: '할 일 대화방 규칙',
    description: '할 일에 묶인 대화방에만 붙는 규칙',
    custom: false,
    sections: [
      sec('rules', '이 방은 {{ref}} 할 일의 방이다.\n- 진행 상황은 report 로 남긴다.\n- 끝났다고 판단되면 decide 로 done 을 제안하고 승인을 받는다.'),
    ],
  },
  'delegated-runs/run-rules': {
    title: 'Run 규칙',
    description: '맡긴 일(Run) 세션의 기본 규칙',
    custom: false,
    sections: [
      sec(
        'rules',
        '너는 {{run}} Run 이다. 할 일 {{ref}} 를 혼자 끝낸다.\n- 작업 폴더: {{workspace}} · worktree 는 {{worktree_root}} 아래에 만든다.\n- 막히면 run_ask 로 묻고, 답을 기다리는 동안 할 수 있는 일을 먼저 한다.\n- 끝나면 run_pr 로 요약과 검사 증거를 남긴다.',
      ),
    ],
  },
  'delegated-runs/run-start-message': {
    title: 'Run 시작 메시지',
    description: 'Run 의 첫 사용자 메시지',
    custom: false,
    sections: [sec('message', '맡길 일:\n{{note}}\n\n먼저 계획을 run_plan 으로 남기고 시작해.')],
  },
  'roles/role-developer': {
    title: '개발 역할',
    description: 'Run 역할 developer',
    custom: false,
    sections: [
      sec(
        'rules',
        '[역할: developer] 아래 순서를 건너뛰지 않는다.\n1. 기획: 바꿀 기능을 기능 지도로 적는다.\n2. e2e 케이스를 먼저 쓴다.\n3. `node {{skill_dir}}/scripts/pairwise.mjs` 로 단위 테스트 조합을 만든다.\n4. 구현하고 lint · test · build 증거를 남긴다.',
      ),
    ],
  },
  'roles/role-design': {
    title: '디자인 역할',
    description: 'Run 역할 design',
    custom: false,
    sections: [sec('rules', '[역할: design] 시안은 {{preview_dir}} 에 HTML 로 만들고 Run {{run}} 미리보기로 보여 준다.')],
  },
  'roles/role-pm': {
    title: 'PM 역할',
    description: 'Run 역할 pm',
    custom: false,
    sections: [sec('rules', '[역할: pm] 결정이 필요한 것과 근거를 표로 정리하고, 남은 질문은 run_ask 로 묻는다.')],
  },
  'roles/role-reviewer': {
    title: '코드 리뷰어',
    description: '내 역할',
    custom: true,
    sections: [{ key: 'rules', original: null, text: '[역할: reviewer] PR 을 읽고 버그 · 회귀 위험 · 빠진 시험만 짚는다. 취향 지적은 하지 않는다.' }],
  },
}

const slotsOf = (s: string | null) => [...new Set([...(s ?? '').matchAll(/\{\{\s*(\w+)\s*\}\}/g)].map((m) => m[1]!))]

function skillDoc(id: string): SkillDoc {
  const s = SKILLS[id]
  if (!s) throw new FixtureError('not_found', `스킬 ${id}`)
  return {
    id,
    title: s.title,
    description: s.description,
    custom: s.custom,
    edited: s.custom || s.sections.some((x) => x.text !== x.original),
    sections: s.sections.map((x) => ({ key: x.key, text: x.text, original: x.original, slots: slotsOf(x.original) })),
  }
}

function design(): WorkDesign {
  const m = AGENTS.system_models
  return {
    areas: {
      chat: { ...AREAS.chat, model: m.conversation },
      task_chat: { ...AREAS.task_chat, model: taskModel || m.conversation, follows: !taskModel },
      run: { ...AREAS.run, model: m.run || m.conversation },
    },
    roles: ROLES,
    efforts: EFFORTS,
    tools: TOOLS,
    chat_models: AGENTS.chat_models,
  }
}

const LOOPS: LoopSetting[] = [
  { name: 'collect', server: 'memory', every_minutes: 10, default_minutes: 10, min_minutes: 5, max_minutes: 1440, enabled: true, weekdays_only: null, model_role: null },
  { name: 'enrich', server: 'memory', every_minutes: 60, default_minutes: 60, min_minutes: 30, max_minutes: 1440, enabled: true, weekdays_only: true, model_role: 'batch' },
  { name: 'knowledge', server: 'app', every_minutes: 1, default_minutes: 1, min_minutes: 1, max_minutes: 60, enabled: true, weekdays_only: null, model_role: 'judge' },
  { name: 'knowledge_layers', server: 'app', every_minutes: 30, default_minutes: 30, min_minutes: 5, max_minutes: 1440, enabled: true, weekdays_only: null, model_role: 'batch' },
  { name: 'watch', server: 'app', every_minutes: 1, default_minutes: 1, min_minutes: 1, max_minutes: 60, enabled: true, weekdays_only: null, model_role: 'judge' },
  { name: 'db_backup', server: 'app', every_minutes: 1200, default_minutes: 1200, min_minutes: 60, max_minutes: 10080, enabled: true, weekdays_only: null, model_role: null },
]

export default {
  'agents.work': () => design(),
  'agents.set_area': ({ area, model, effort, ask, deny }) => {
    const a = AREAS[area]
    if (!a) throw new FixtureError('invalid', `영역 ${area}`)
    if (model !== undefined) {
      if (area === 'chat') AGENTS.system_models.conversation = model
      else if (area === 'run') AGENTS.system_models.run = model
      else taskModel = model
    }
    if (effort !== undefined) a.effort = effort
    if (ask) {
      a.ask = ask
      a.deny = a.deny.filter((x) => !ask.includes(x))
    }
    if (deny) {
      a.deny = deny
      a.ask = a.ask.filter((x) => !deny.includes(x))
    }
    changed('settings')
    return design()
  },
  'agents.save_role': ({ name, title, model, effort, rules }) => {
    const prev = ROLES.find((r) => r.name === name)
    if (!prev) {
      if (!NAME_RE.test(name) || BUILTIN.includes(name)) throw new FixtureError('invalid', `역할 이름 ${name}`)
      if (!rules?.trim()) throw new FixtureError('invalid', '새 역할에는 지침이 필요해요')
      ROLES.push({ name, title: title?.trim() || name, builtin: false, model: model ?? '', effort: effort ?? '', skill: `roles/role-${name}` })
      SKILLS[`roles/role-${name}`] = { title: title?.trim() || name, description: '내 역할', custom: true, sections: [{ key: 'rules', original: null, text: rules.trim() }] }
    } else {
      if (title !== undefined && !prev.builtin) prev.title = title.trim() || name
      if (model !== undefined) prev.model = model
      if (effort !== undefined) prev.effort = effort
      const sk = SKILLS[prev.skill]
      if (rules !== undefined && !prev.builtin && sk) sk.sections[0]!.text = rules
    }
    changed('settings')
    return design()
  },
  'agents.delete_role': ({ name }) => {
    const i = ROLES.findIndex((r) => r.name === name)
    if (i < 0) throw new FixtureError('not_found', `역할 ${name}`)
    if (ROLES[i]!.builtin) throw new FixtureError('invalid', '기본 역할은 지울 수 없어요')
    delete SKILLS[ROLES[i]!.skill]
    ROLES.splice(i, 1)
    changed('settings')
    return design()
  },
  'skills.get': ({ id }) => skillDoc(id),
  'skills.save': ({ id, sections }) => {
    const s = SKILLS[id]
    if (!s) throw new FixtureError('not_found', `스킬 ${id}`)
    for (const [key, text] of Object.entries(sections)) {
      const x = s.sections.find((y) => y.key === key)
      if (!x) throw new FixtureError('invalid', `없는 섹션 ${key}`)
      if (x.original !== null) {
        const allowed = slotsOf(x.original)
        const bad = slotsOf(text).find((v) => !allowed.includes(v))
        if (bad) throw new FixtureError('invalid', `모르는 자리표 {{${bad}}} — 쓸 수 있는 것: ${allowed.join(', ') || '없음'}`)
      }
      x.text = text
    }
    changed('skills')
    return skillDoc(id)
  },
  'skills.reset': ({ id }) => {
    const s = SKILLS[id]
    if (!s) throw new FixtureError('not_found', `스킬 ${id}`)
    if (s.custom) throw new FixtureError('invalid', '내 역할 지침은 되돌릴 원본이 없어요')
    for (const x of s.sections) x.text = x.original ?? x.text
    changed('skills')
    return skillDoc(id)
  },
  'settings.loops': () => ({ items: LOOPS }),
  'settings.set_loop': ({ name, every_minutes, enabled, weekdays_only }) => {
    const l = LOOPS.find((x) => x.name === name)
    if (!l) throw new FixtureError('not_found', `주기 작업 ${name}`)
    if (every_minutes !== undefined) {
      if (!Number.isInteger(every_minutes) || every_minutes < l.min_minutes || every_minutes > l.max_minutes)
        throw new FixtureError('invalid', `${name} 간격은 ${l.min_minutes}~${l.max_minutes}분`)
      l.every_minutes = every_minutes
    }
    if (enabled !== undefined) l.enabled = enabled
    if (weekdays_only !== undefined && l.weekdays_only !== null) l.weekdays_only = weekdays_only
    changed('settings')
    return { items: LOOPS }
  },
} satisfies Handlers
