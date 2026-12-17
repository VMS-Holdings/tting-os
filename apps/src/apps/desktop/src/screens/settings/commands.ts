// 명령줄 화면에 늘어놓는 명령. 설명은 i18n `settings.cli_<id>` · `tools.connect_<id>`.

/** apps/cli 의 명령. `<id>` 처럼 채울 자리가 있으면 바로 돌리지 않고 입력 칸에 넣는다 */
export const GROUPS = [
  {
    id: 'basic',
    cmds: [
      { id: 'status', cmd: 'tting-os health' },
      { id: 'doctor', cmd: 'tting-os doctor' },
      { id: 'paths', cmd: 'tting-os paths' },
      { id: 'settings', cmd: 'tting-os settings' },
      { id: 'api', cmd: "tting-os call app.today '{}'" },
    ],
  },
  {
    id: 'work',
    cmds: [
      { id: 'work_overview', cmd: 'tting-os work overview' },
      { id: 'work_inspect', cmd: `tting-os work inspect '{"target":"<id>"}'` },
      { id: 'work_engine', cmd: `tting-os work engine '{"action":"set","model":"<model>"}'` },
      { id: 'work_handoff', cmd: `tting-os work handoff '{"target":"<id>","model":"<model>"}'` },
    ],
  },
  {
    id: 'data',
    cmds: [
      { id: 'sync', cmd: 'tting-os sync' },
      { id: 'backup', cmd: 'tting-os backup' },
    ],
  },
] as const satisfies readonly { id: string; cmds: readonly { id: string; cmd: string }[] }[]

/** 바깥 에이전트용 MCP(`/mcp/connect`) 등록 명령. 설정을 읽기 전에는 포트 자리를 비워 둔다 */
export const connectCommands = (port: number | undefined): { id: 'http' | 'stdio'; cmd: string }[] => [
  { id: 'http', cmd: `claude mcp add --scope user --transport http tting-os-connect http://127.0.0.1:${port ?? '…'}/mcp/connect` },
  { id: 'stdio', cmd: 'claude mcp add --scope user tting-os-connect -- tting-os mcp' },
]
