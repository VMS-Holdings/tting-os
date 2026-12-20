// 명령줄 화면에 늘어놓는 명령. 설명은 i18n `settings.cli_<id>` · `tools.connect_<id>`.

/** apps/cli 의 명령. `<id>` 처럼 채울 자리가 있으면 바로 돌리지 않고 입력 칸에 넣는다 */
export const GROUPS = [
  {
    id: 'basic',
    cmds: [
      { id: 'status', cmd: 'tting-task-manager health' },
      { id: 'doctor', cmd: 'tting-task-manager doctor' },
      { id: 'paths', cmd: 'tting-task-manager paths' },
      { id: 'settings', cmd: 'tting-task-manager settings' },
      { id: 'api', cmd: "tting-task-manager call app.today '{}'" },
    ],
  },
  {
    id: 'work',
    cmds: [
      { id: 'work_overview', cmd: 'tting-task-manager work overview' },
      { id: 'work_inspect', cmd: `tting-task-manager work inspect '{"target":"<id>"}'` },
      { id: 'work_engine', cmd: `tting-task-manager work engine '{"action":"set","model":"<model>"}'` },
      { id: 'work_handoff', cmd: `tting-task-manager work handoff '{"target":"<id>","model":"<model>"}'` },
    ],
  },
  {
    id: 'data',
    cmds: [
      { id: 'sync', cmd: 'tting-task-manager sync' },
      { id: 'backup', cmd: 'tting-task-manager backup' },
    ],
  },
] as const satisfies readonly { id: string; cmds: readonly { id: string; cmd: string }[] }[]

/** 바깥 에이전트용 MCP(`/mcp/connect`) 등록 명령. 설정을 읽기 전에는 포트 자리를 비워 둔다 */
export const connectCommands = (port: number | undefined): { id: 'http' | 'stdio'; cmd: string }[] => [
  { id: 'http', cmd: `claude mcp add --scope user --transport http tting-task-manager-connect http://127.0.0.1:${port ?? '…'}/mcp/connect` },
  { id: 'stdio', cmd: 'claude mcp add --scope user tting-task-manager-connect -- tting-task-manager mcp' },
]
