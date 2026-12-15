// 할 일이 온 곳의 이름 (Linear · GitHub …)과 프로젝트 이름
const SOURCE_NAMES: Record<string, string> = { linear: 'Linear', github: 'GitHub', slack: 'Slack', notion: 'Notion', jira: 'Jira' }

export const sourceName = (s: string) => SOURCE_NAMES[s] ?? s

/** 이 앱에서 만든 할 일인가 (원문이 밖에 없다) */
export const isLocalSource = (s: string) => s === 'app' || s === 'manual' || s === 'agent' || s === 'watch'

/** 프로젝트 이름만 (`workspace/` 는 뗀다) */
export const projectName = (project: string | null, workspace?: string | null): string | null =>
  project && workspace && project.startsWith(`${workspace}/`) ? project.slice(workspace.length + 1) : project

/** 화면에 적을 할 일 번호. 사람이 읽을 수 없는 긴 id(`#` 뒤 20자 이상)는 적지 않는다 */
export const refLabel = (ref: string | null | undefined): string | null => (ref && ref.replace(/^#/, '').length < 20 ? ref : null)
