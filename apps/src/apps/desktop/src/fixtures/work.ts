// 영역과 역할(agents.work · set_area · *_role) · 역할 스킬(role_skills.*) · 지침(skills.*) · 시스템 배치(settings.loops) 고정 자료
import type { AreaSetting, LoopSetting, RoleMember, RoleSetting, RoleSkill, RoleSkillDetail, SkillDoc, WorkArea, WorkDesign } from '../api-types'
import { BUILTIN_ROLES, isBuiltinRole } from '../parts/roles'
import { AGENTS, followsChat, setArea } from './chat'
import { FixtureError, type Handlers } from './types'
import { changed } from './changed'


const TOOLS = ['Bash', 'Edit', 'Write', 'NotebookEdit', 'WebFetch', 'WebSearch', 'Read', 'Grep', 'Glob', 'Agent', 'mcp__tting-task-manager', 'mcp__tting-task-manager-memory']
const NAME_RE = /^[a-z][a-z0-9-]{1,30}$/

const PAGES = 'app-sessions/visualization-html'
type AreaState = Omit<AreaSetting, 'model' | 'effort' | 'follows'>
const AREAS: Record<WorkArea, AreaState> = {
  chat: { ask: [], deny: [], skills: ['app-sessions/app-mcp-instructions', PAGES] },
  task_chat: { ask: ['Bash'], deny: [], skills: ['app-sessions/app-mcp-instructions', 'app-sessions/task-chat-room-rules', PAGES] },
  run: { ask: [], deny: ['WebFetch'], skills: ['delegated-runs/run-rules', 'delegated-runs/run-start-message', PAGES] },
}

/** 앱이 역할마다 넣어 둔 스킬. `-` 로 시작하면 꺼 둔 것 */
const DEFAULTS: Record<(typeof BUILTIN_ROLES)[number], string[]> = {
  developer: ['pr-workflow', 'qa-report', 'tech-spec', 'evidence-verdicts', 'asis-tobe', 'mobile-web-inspect', '-paradev'],
  designer: ['design-checks'],
  planner: ['research-doc-review', 'scenario-playback'],
  manager: ['metric-analysis', 'recurring-briefing', 'knowledge-repo'],
  ai: ['agent-contracts', 'agent-eval', 'fair-draw'],
  marketing: ['copy-with-evidence'],
  sales: ['customer-comms'],
  hr: ['work-records'],
  learning: ['writing'],
  legal: ['personal-data-review'],
  life: ['tang', 'crypto-signal-rules'],
}
const membersOf = (role: string): RoleMember[] => (isBuiltinRole(role) ? DEFAULTS[role].map((s) => ({ name: s.replace(/^-/, ''), on: !s.startsWith('-'), default: true })) : [])
const roleOf = (name: string, o: Partial<RoleSetting> = {}): RoleSetting => ({
  name,
  title: '',
  builtin: isBuiltinRole(name),
  enabled: true,
  changed: false,
  model: '',
  effort: '',
  skill: `roles/role-${name}`,
  skills: membersOf(name),
  ...o,
})
const ROLES: RoleSetting[] = [
  ...BUILTIN_ROLES.map((name) => roleOf(name, name === 'developer' ? { effort: 'high', changed: true } : name === 'designer' ? { model: 'claude-opus-5-5', changed: true } : {})),
  roleOf('reviewer', { title: 'Code reviewer', model: 'claude-sonnet-5-5', effort: 'high', skills: [{ name: 'pr-workflow', on: true, default: false }, { name: 'release-notes', on: true, default: false }] }),
]
const roleNamed = (name: string): RoleSetting => {
  const r = ROLES.find((x) => x.name === name)
  if (!r) throw new FixtureError('not_found', `role ${name}`)
  return r
}

interface RoleSkillFiles {
  custom: boolean
  /** 경로 → [앱에 든 글 (내 것이면 null), 지금 글 (지웠으면 null)] */
  files: Map<string, [string | null, string | null]>
}
const skillFile = (name: string, about: string) => `---\nname: ${name}\ndescription: ${about}\n---\n\n# ${name}\n\n## Before you start\n\nRead the request and pick the row that fits.\n`
const REFERENCE = '# Checklist\n\n- Say what was checked and how.\n- Mark what was not checked.\n'
const ROLE_SKILLS = new Map<string, RoleSkillFiles>(
  Object.values(DEFAULTS)
    .flat()
    .map((s) => s.replace(/^-/, ''))
    .sort()
    .map((name) => {
      const main = skillFile(name, `Bundled skill ${name}.`)
      return [name, { custom: false, files: new Map([['SKILL.md', [main, main]], ['assets/sample.png', ['\0', '\0']], ['references/checklist.md', [REFERENCE, REFERENCE]]]) }]
    }),
)
ROLE_SKILLS.set('release-notes', { custom: true, files: new Map([['SKILL.md', [null, skillFile('release-notes', 'Writes release notes from merged pull requests.')]]]) })

const roleSkill = (name: string): RoleSkillFiles => {
  const s = ROLE_SKILLS.get(name)
  if (!s) throw new FixtureError('not_found', `skill ${name}`)
  return s
}
const describedIn = (text: string | null | undefined) => /^description: (.+)$/m.exec(text ?? '')?.[1] ?? ''

function roleSkillRow(name: string): RoleSkill {
  const { custom, files } = roleSkill(name)
  const [original, now] = files.get('SKILL.md')!
  return {
    name,
    description: describedIn(now),
    own_description: custom || describedIn(now) !== describedIn(original),
    custom,
    edited: !custom && [...files.values()].some(([a, b]) => a !== b),
    tokens: Math.ceil((now?.length ?? 0) / 4) * 12,
    roles: ROLES.filter((r) => r.skills.some((m) => m.name === name)).map((r) => r.name),
  }
}
function roleSkillDetail(name: string): RoleSkillDetail {
  const { custom, files } = roleSkill(name)
  const shown = [...files].filter(([, [, now]]) => now !== null).sort(([a], [b]) => (a < b ? -1 : 1))
  return { ...roleSkillRow(name), files: shown.map(([path, [original, now]]) => ({ path, bytes: path.endsWith('.png') ? 18_400 : now!.length, text: now !== '\0', edited: !custom && original !== now })) }
}
function addRoleSkill(name: string, text: string, role?: string): RoleSkillDetail {
  if (ROLE_SKILLS.has(name)) throw new FixtureError('conflict', `a skill named ${name} already exists`, 'server.error.role_skill_exists', { name })
  ROLE_SKILLS.set(name, { custom: true, files: new Map([['SKILL.md', [null, text]]]) })
  if (role) roleNamed(role).skills.push({ name, on: true, default: false })
  changed('settings', 30)
  changed('skills', 30)
  return roleSkillDetail(name)
}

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
        'Today is {{today}} and I am {{me}}. Reply in {{language}}.\n- Read and write tasks, knowledge, and outputs with the tting-task-manager MCP tools.\n- Flag anything unverified as a guess.\n- Get approval through queue_output before sending anything externally.',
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
        'You are Run {{run}}. Finish task {{ref}} on your own.\n- Working folder: {{workspace}} · create worktrees under {{worktree_root}}.\n- If you get stuck, ask with run_ask and do whatever you can while waiting for the answer.\n- When done, leave a summary and check evidence with run_pr.',
      ),
    ],
  },
  [PAGES]: {
    title: 'Pages and visuals',
    description: 'How the AI makes an HTML page for a person to read',
    custom: false,
    sections: [
      sec('rules', '[Pages and visuals] When you write an HTML file for a person to look at, first read `{{skill_dir}}/SKILL.md` and follow it.\n- Hand over one finished page that opens on its own.'),
      sec('guide', 'Read this before you write a page.'),
    ],
  },
  'delegated-runs/run-start-message': {
    title: 'Run start message',
    description: 'First user message of a Run',
    custom: false,
    sections: [sec('message', 'Task:\n{{note}}\n\nRecord a plan with run_plan first, then start.')],
  },
  ...Object.fromEntries(
    BUILTIN_ROLES.map((name) => [
      `roles/role-${name}`,
      { title: `${name} role`, description: `Run role: ${name}`, custom: false, sections: [sec('rules', `[Role: ${name}]\n- Say what you checked and what you could not check.\n- Keep files the person will read in {{preview_dir}}.`)] },
    ]),
  ),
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
  'agents/tting-task-manager': { title: 'tting-task-manager', description: 'Shows and records which skills and MCP servers were used, and works with tting-task-manager tasks.', custom: false, sections: [sec('tting-task-manager', 'Use the tools of tting-task-manager-connect.')] },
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
  const now = AGENTS.areas
  return {
    areas: {
      chat: { ...AREAS.chat, ...now.chat },
      task_chat: { ...AREAS.task_chat, ...now.task_chat, follows: followsChat() },
      run: { ...AREAS.run, ...now.run },
    },
    roles: ROLES,
    tools: TOOLS,
    chat_models: AGENTS.chat_models,
    model_efforts: AGENTS.model_efforts,
  }
}

const LOOPS: LoopSetting[] = [
  { name: 'collect', every_minutes: 10, default_minutes: 10, min_minutes: 5, max_minutes: 1440, enabled: true, weekdays_only: null, model_role: null },
  { name: 'enrich', every_minutes: 60, default_minutes: 60, min_minutes: 30, max_minutes: 1440, enabled: true, weekdays_only: true, model_role: 'batch' },
  { name: 'knowledge', every_minutes: 1, default_minutes: 1, min_minutes: 1, max_minutes: 60, enabled: true, weekdays_only: null, model_role: 'judge' },
  { name: 'knowledge_layers', every_minutes: 30, default_minutes: 30, min_minutes: 5, max_minutes: 1440, enabled: true, weekdays_only: null, model_role: 'batch' },
  { name: 'watch', every_minutes: 1, default_minutes: 1, min_minutes: 1, max_minutes: 60, enabled: true, weekdays_only: null, model_role: 'judge' },
]

export default {
  'agents.work': () => design(),
  'agents.set_area': ({ area, model, effort, ask, deny }) => {
    const a = AREAS[area]
    if (!a) throw new FixtureError('invalid', `area ${area}`)
    setArea(area, { model, effort })
    if (ask) {
      a.ask = ask
      a.deny = a.deny.filter((x) => !ask.includes(x))
    }
    if (deny) {
      a.deny = deny
      a.ask = a.ask.filter((x) => !deny.includes(x))
    }
    changed('settings', 30)
    return design()
  },
  'agents.save_role': ({ name, title, model, effort, enabled, skills, rules }) => {
    let r = ROLES.find((x) => x.name === name)
    if (!r) {
      if (!NAME_RE.test(name)) throw new FixtureError('invalid', `role name ${name}`)
      if (!rules?.trim()) throw new FixtureError('invalid', 'A new role needs instructions')
      r = roleOf(name, { title: title?.trim() || name })
      ROLES.push(r)
      SKILLS[r.skill] = { title: r.title, description: 'My role', custom: true, sections: [{ key: 'rules', original: null, text: rules.trim() }] }
    }
    if (title !== undefined && !r.builtin) r.title = title.trim() || name
    if (model !== undefined) r.model = model
    if (effort !== undefined) r.effort = effort
    if (enabled !== undefined) r.enabled = enabled
    for (const [skill, on] of Object.entries(skills ?? {})) {
      if (on !== null) roleSkill(skill)
      const m = r.skills.find((x) => x.name === skill)
      const first = membersOf(name).find((x) => x.name === skill)
      if (m) m.on = on ?? first?.on ?? false
      else if (on !== null) r.skills.push({ name: skill, on, default: false })
      if (on === null && !first) r.skills = r.skills.filter((x) => x.name !== skill)
    }
    r.changed = r.builtin && (!!r.model || !!r.effort || !r.enabled || JSON.stringify(r.skills) !== JSON.stringify(membersOf(name)))
    changed('settings', 30)
    return design()
  },
  'agents.delete_role': ({ name }) => {
    const r = roleNamed(name)
    if (r.builtin) throw new FixtureError('invalid', 'Built-in roles can\'t be deleted')
    delete SKILLS[r.skill]
    ROLES.splice(ROLES.indexOf(r), 1)
    changed('settings', 30)
    return design()
  },
  'agents.reset_role': ({ name }) => {
    ROLES[ROLES.indexOf(roleNamed(name))] = roleOf(name)
    for (const x of SKILLS[`roles/role-${name}`]!.sections) x.text = x.original ?? x.text
    changed('settings', 30)
    changed('skills', 30)
    return design()
  },
  'role_skills.list': () => ({ items: [...ROLE_SKILLS.keys()].sort().map(roleSkillRow) }),
  'role_skills.get': ({ name }) => roleSkillDetail(name),
  'role_skills.read': ({ name, path }) => {
    const [original, text] = roleSkill(name).files.get(path) ?? [null, null]
    if (text === null) throw new FixtureError('not_found', `${name}/${path}`)
    return { path, text, original }
  },
  'role_skills.save': ({ name, path, text, was }) => {
    if (path === 'SKILL.md' && !describedIn(text)) throw new FixtureError('invalid', 'SKILL.md needs a description', 'server.error.role_skill_description')
    const { files } = roleSkill(name)
    const there = [...files].find(([p, [, now]]) => now !== null && p.toLowerCase() === path.toLowerCase())
    if (there && (was === undefined || there[0] !== path)) throw new FixtureError('conflict', `${there[0]} is already in the skill`, 'server.error.role_skill_file_exists', { path: there[0] })
    if (was !== undefined && there?.[1][1] !== was) throw new FixtureError('conflict', `${path} changed in the meantime`, 'server.error.role_skill_file_changed', { path })
    files.set(path, [files.get(path)?.[0] ?? null, text])
    changed('skills', 30)
    return roleSkillDetail(name)
  },
  'role_skills.delete_file': ({ name, path }) => {
    const { files } = roleSkill(name)
    const original = files.get(path)?.[0] ?? null
    if (original === null) files.delete(path)
    else files.set(path, [original, null])
    changed('skills', 30)
    return roleSkillDetail(name)
  },
  'role_skills.create': ({ name, description, role }) => addRoleSkill(name, skillFile(name, description), role),
  'role_skills.import': ({ key, role }) => {
    const name = key.split(/[:/]/).pop()!.toLowerCase()
    return addRoleSkill(name, skillFile(name, `Copied from ${key}.`), role)
  },
  'role_skills.reset': ({ name }) => {
    const { files } = roleSkill(name)
    for (const [path, [original]] of [...files]) original === null ? files.delete(path) : files.set(path, [original, original])
    changed('skills', 30)
    return roleSkillDetail(name)
  },
  'role_skills.delete': ({ name }) => {
    if (!roleSkill(name).custom) throw new FixtureError('invalid', 'a skill that comes with the app cannot be deleted')
    ROLE_SKILLS.delete(name)
    for (const r of ROLES) r.skills = r.skills.filter((m) => m.name !== name)
    changed('settings', 30)
    changed('skills', 30)
    return {}
  },
  'role_skills.reveal': () => ({}),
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
    changed('skills', 30)
    return skillDoc(id)
  },
  'skills.reset': ({ id }) => {
    const s = SKILLS[id]
    if (!s) throw new FixtureError('not_found', `skill ${id}`)
    if (s.custom) throw new FixtureError('invalid', 'Custom role instructions have no original to restore')
    for (const x of s.sections) x.text = x.original ?? x.text
    changed('skills', 30)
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
    changed('settings', 30)
    return { items: LOOPS }
  },
} satisfies Handlers
