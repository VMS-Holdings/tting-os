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
  { name: 'reviewer', title: 'Code reviewer', builtin: false, model: 'claude-sonnet-5-5', effort: 'high', skill: 'roles/role-reviewer' },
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
    title: 'App chat instructions',
    description: 'Base rules attached to every chat in the app',
    custom: false,
    sections: [
      sec(
        'rules',
        'Today is {{today}} and I am {{me}}. Reply in {{language}}.\n- Read and write tasks, knowledge, and outputs with the tting-os MCP tools.\n- Flag anything unverified as a guess.\n- Get approval through queue_output before sending anything externally.',
      ),
      sec('merged-summary', 'Summary of the previous conversation:\n{{summary}}'),
    ],
  },
  'app-sessions/task-chat-room-rules': {
    title: 'Task chat rules',
    description: 'Rules attached only to chats tied to a task',
    custom: false,
    sections: [
      sec('rules', 'This chat belongs to task {{ref}}.\n- Log progress with report.\n- When you think it\'s finished, propose done with decide and get approval.'),
    ],
  },
  'delegated-runs/run-rules': {
    title: 'Run rules',
    description: 'Base rules for delegated (Run) sessions',
    custom: false,
    sections: [
      sec(
        'rules',
        'You are Run {{run}}. Finish task {{ref}} on your own.\n- Working folder: {{project_root}} · create worktrees under {{worktree_root}}.\n- If you get stuck, ask with run_ask and do whatever you can while waiting for the answer.\n- When done, leave a summary and check evidence with run_pr.',
      ),
    ],
  },
  'delegated-runs/run-start-message': {
    title: 'Run start message',
    description: 'First user message of a Run',
    custom: false,
    sections: [sec('message', 'Task:\n{{note}}\n\nRecord a plan with run_plan first, then start.')],
  },
  'roles/role-developer': {
    title: 'Developer role',
    description: 'Run role: developer',
    custom: false,
    sections: [
      sec(
        'rules',
        '[role: developer] Do not skip any of these steps.\n1. Plan: write the feature changes down as a feature map.\n2. Write the e2e cases first.\n3. Generate unit test combinations with `node {{skill_dir}}/scripts/pairwise.mjs`.\n4. Implement, and leave lint · test · build evidence.',
      ),
    ],
  },
  'roles/role-design': {
    title: 'Design role',
    description: 'Run role: design',
    custom: false,
    sections: [sec('rules', '[role: design] Build mockups as HTML in {{preview_dir}} and show them in the Run {{run}} preview.')],
  },
  'roles/role-pm': {
    title: 'PM role',
    description: 'Run role: pm',
    custom: false,
    sections: [sec('rules', '[role: pm] Put the decisions needed and their rationale in a table, and ask remaining questions with run_ask.')],
  },
  'roles/role-reviewer': {
    title: 'Code reviewer',
    description: 'My role',
    custom: true,
    sections: [{ key: 'rules', original: null, text: '[role: reviewer] Read the PR and point out only bugs, regression risks, and missing tests. No style nitpicks.' }],
  },
  'batch/prompt-job': { title: 'Scheduled prompt', description: 'Runs the instruction you wrote once per cycle and keeps only the result text.', custom: false, sections: [sec('prompt', 'Do what the instruction says and answer with the result only.\n\n{{instruction}}')] },
  'batch/task-intake': { title: 'Task intake', description: 'Decides whether things received through a Task MCP are tasks.', custom: false, sections: [sec('prompt', 'Decide for each item whether it is something the user has to do.\n\n{{items}}')] },
  'enrich/day-digest': { title: 'Day digest', description: 'Summarizes one day of a channel.', custom: false, sections: [sec('prompt', 'Summarize the day in three lines.\n\n{{messages}}')] },
  'knowledge/knowledge-extract': { title: 'Knowledge extract', description: 'Extracts confirmed knowledge from sent outputs and finished Runs.', custom: false, sections: [sec('prompt', 'List what was decided, with its source.\n\n{{text}}')] },
  'skillhub/skill-review': { title: 'Skill review', description: 'Reviews how well a skill folder is made.', custom: false, sections: [sec('prompt', 'Score the skill from 0 to 100.\n\n{{skill}}')] },
  'agents/tting-os': { title: 'tting-os', description: 'Shows and records which skills and MCP servers were used, and works with tting-os tasks.', custom: false, sections: [sec('tting-os', 'Use the tools of tting-os-connect.')] },
}

const slotsOf = (s: string | null) => [...new Set([...(s ?? '').matchAll(/\{\{\s*(\w+)\s*\}\}/g)].map((m) => m[1]!))]

function skillDoc(id: string): SkillDoc {
  const s = SKILLS[id]
  if (!s) throw new FixtureError('not_found', `skill ${id}`)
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
]

export default {
  'agents.work': () => design(),
  'agents.set_area': ({ area, model, effort, ask, deny }) => {
    const a = AREAS[area]
    if (!a) throw new FixtureError('invalid', `area ${area}`)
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
      if (!NAME_RE.test(name) || BUILTIN.includes(name)) throw new FixtureError('invalid', `role name ${name}`)
      if (!rules?.trim()) throw new FixtureError('invalid', 'A new role needs instructions')
      ROLES.push({ name, title: title?.trim() || name, builtin: false, model: model ?? '', effort: effort ?? '', skill: `roles/role-${name}` })
      SKILLS[`roles/role-${name}`] = { title: title?.trim() || name, description: 'My role', custom: true, sections: [{ key: 'rules', original: null, text: rules.trim() }] }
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
    if (i < 0) throw new FixtureError('not_found', `role ${name}`)
    if (ROLES[i]!.builtin) throw new FixtureError('invalid', 'Built-in roles can\'t be deleted')
    delete SKILLS[ROLES[i]!.skill]
    ROLES.splice(i, 1)
    changed('settings')
    return design()
  },
  'skills.list': () => ({
    items: Object.entries(SKILLS).map(([id, s]) => ({
      id,
      group: id.split('/')[0]!,
      name: id.split('/')[1]!,
      description: s.description,
      edited: !s.custom && s.sections.some((x) => x.text !== x.original),
      custom: s.custom,
      tokens: Math.ceil(s.sections.reduce((n, x) => n + x.text.length, 0) / 4),
    })),
  }),
  'skills.get': ({ id }) => skillDoc(id),
  'skills.save': ({ id, sections }) => {
    const s = SKILLS[id]
    if (!s) throw new FixtureError('not_found', `skill ${id}`)
    for (const [key, text] of Object.entries(sections)) {
      const x = s.sections.find((y) => y.key === key)
      if (!x) throw new FixtureError('invalid', `no such section ${key}`)
      if (x.original !== null) {
        const allowed = slotsOf(x.original)
        const bad = slotsOf(text).find((v) => !allowed.includes(v))
        if (bad) throw new FixtureError('invalid', `unknown placeholder {{${bad}}} — allowed: ${allowed.join(', ') || 'none'}`)
      }
      x.text = text
    }
    changed('skills')
    return skillDoc(id)
  },
  'skills.reset': ({ id }) => {
    const s = SKILLS[id]
    if (!s) throw new FixtureError('not_found', `skill ${id}`)
    if (s.custom) throw new FixtureError('invalid', 'Custom role instructions have no original to restore')
    for (const x of s.sections) x.text = x.original ?? x.text
    changed('skills')
    return skillDoc(id)
  },
  'settings.loops': () => ({ items: LOOPS }),
  'settings.set_loop': ({ name, every_minutes, enabled, weekdays_only }) => {
    const l = LOOPS.find((x) => x.name === name)
    if (!l) throw new FixtureError('not_found', `periodic job ${name}`)
    if (every_minutes !== undefined) {
      if (!Number.isInteger(every_minutes) || every_minutes < l.min_minutes || every_minutes > l.max_minutes)
        throw new FixtureError('invalid', `${name} interval must be ${l.min_minutes}–${l.max_minutes} minutes`)
      l.every_minutes = every_minutes
    }
    if (enabled !== undefined) l.enabled = enabled
    if (weekdays_only !== undefined && l.weekdays_only !== null) l.weekdays_only = weekdays_only
    changed('settings')
    return { items: LOOPS }
  },
} satisfies Handlers
