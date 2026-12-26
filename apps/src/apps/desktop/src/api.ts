// 서버 RPC 계층. Tauri 안에서는 invoke('tting_task_manager_call' | 'tting_task_manager_batch'), 브라우저에서는 고정 자료,
// 개발 전용 VITE_TTING_TASK_MANAGER_LIVE=1 이면 Vite 프록시(/agent)로 실제 서버를 부른다. 렌더러는 127.0.0.1 로 직접 fetch 하지 않는다.
import type * as T from './api-types'

type Ok = { ok: true } | Record<string, unknown> | null

/** 할 일 RPC 가 받는 workspace. 비우면 서버가 기본 workspace 를 쓴다 */
type Ws = { workspace?: string }

/** 메서드 이름 → [인자, 반환]. 서버 RPC 와 이름 · 모양이 같다 */
interface Methods {
  'workspaces.list': [{}, { items: T.Workspace[] }]
  'workspaces.info': [{}, { items: T.WorkspaceInfo[]; default: string }]
  'workspaces.create': [{ name: string }, { name: string }]
  'workspaces.rename': [{ name: string; to: string }, { name: string; tasks: number }]
  'workspaces.delete': [{ name: string }, Ok]
  'projects.list': [{}, { items: { name: string; projects: T.ProjectInfo[] }[]; default: string }]
  'projects.create': [Ws & { name: string; source: 'git' | 'folder' | 'empty'; url?: string; branch?: string; path?: string }, { ref: string; name: string; workspace: string; state: T.ProjectInfo['state'] }]
  'projects.rename': [{ project: string; name: string }, { ref: string; name: string }]
  'projects.delete': [{ project: string }, { ok: true; tasks: number; trash: string | null }]
  'projects.sync': [{ project?: string }, { items: { project: string; git: string; error?: string }[] }]
  'runs.place': [{ task: string; run?: string }, T.WorkPlace]
  'folders.tree': [Ws, T.FolderTree]
  'folders.create': [Ws & { parent_id?: string | null; kind?: string; name: string; emoji?: string | null }, { id: string }]
  'folders.update': [{ id: string; name?: string; emoji?: string | null; kind?: string }, Ok]
  'folders.move': [{ id: string; parent_id?: string | null }, { ok: true; retagged: number }]
  'folders.archive': [{ id: string; archived?: boolean }, Ok]
  'folders.delete': [{ id: string }, Ok]
  'folders.place': [{ ref: string; folder_id?: string | null }, { ok: true; project: string | null }]
  'folders.restore_task': [{ ref: string }, Ok]
  'folders.cell': [Ws & { container: string; entry: string; x: number; y: number }, Ok]
  'folders.kind_create': [Ws & { name: string; emoji: string }, { id: string }]
  'app.today': [Ws, T.TodayResult]
  'app.tasks': [Ws & { status?: string; topic?: string; q?: string; limit?: number; requests?: boolean }, { items: T.Item[] }]
  'app.item': [{ ref: string }, T.ItemDetail]
  'app.layout': [{ ref: string }, { layout: unknown }]
  'app.set_layout': [{ ref: string; layout: unknown }, Ok]
  'app.capture': [
    Ws & {
      kind: 'task' | 'note'
      title: string
      body?: string
      status?: string
      priority_level?: T.Priority
      due?: string
      context_ref?: string
      project?: string
      /** People 의 handle */
      assignee?: string
      /** 적은 글 그대로. 서버가 제목과 본문을 정리할 때 쓰고 본문 끝에 남긴다 */
      text?: string
      /** 정리할 때 참고할 첨부의 id */
      files?: string[]
    },
    T.Item,
  ]
  'app.tidy': [{ ref: string }, T.Item]
  'app.update': [
    { ref: string; title?: string; body?: string; priority_level?: T.Priority | ''; project?: string; due?: string | null; tags?: string[]; assignee?: string },
    T.Item,
  ]
  'app.to_task': [Ws & { from: T.TaskFrom; tasks?: T.TaskDraft[] }, { items: T.Item[] }]
  'app.made_from': [{ kind: 'note' | 'mail'; key: string }, { items: T.Item[] }]
  'app.move': [{ ref: string; status: T.TaskStatus }, T.Item]
  'app.decide': [{ ref: string; action: 'tomorrow' | 'date' | 'today' | 'ignore'; until?: string }, Ok]
  'app.undo': [{ ref: string }, Ok]
  'app.delete': [{ ref: string }, Ok]
  'app.finish': [{ ref: string }, Ok]
  'app.memos': [Ws, { inbox: T.Item[]; with_context: T.Item[] }]
  'app.notes': [Ws & { period: 'weekly' | 'monthly' | 'quarterly'; date?: string }, T.NotesResult]
  'app.timeline': [Ws & { from: string; to: string; person?: string }, T.TimelineResult]
  'app.people': [{}, T.PeopleResult]
  'app.person_group': [{ handle: string; group: string | null }, Ok]
  'app.person_id': [{ handle: string; field: T.PersonIdField; value: string | null }, Ok]
  'app.connections': [{ from: string; to: string }, T.ConnectionsResult]
  'app.scrum': [Ws & { kind: 'morning' | 'evening' }, { text: string }]
  'app.scrum_save': [{ handle?: string; kind: 'morning' | 'evening'; text: string }, { ok: true; saved: boolean; handle: string; kind: string }]
  'app.merge': [{ keep: string; merge: string[] }, { keep: string; merged: string[] }]
  'app.search': [Ws & { q: string; sections?: T.SearchSection[] }, { sections: Record<T.SearchSection, T.SearchHit[]>; preparing?: boolean }]
  'app.find': [Ws & { q: string; limit?: number }, { sections: Record<T.FoundSection, T.FoundHit[]> }]
  'chat.rooms': [Ws & { date?: string; task?: string; kind?: T.RoomKind }, { items: T.Session[] }]
  'chat.room': [{ session: string }, T.Session]
  'chat.create': [Ws & { task?: string; model?: string; title?: string; topic?: string }, T.Session]
  'chat.topics': [Ws, { items: T.Topic[] }]
  'chat.save_topic': [Ws & { id?: string; title: string }, T.Topic]
  'chat.delete_topic': [{ id: string }, Ok]
  'chat.error_help': [Ws & { text: string; failures: T.FailedCall[] }, { session: T.Session; text: string; failures: T.FailedCall[]; log: { file: string; lines: string[] }[] }]
  'chat.set_topic': [{ session: string; topic: string | null }, Ok]
  'chat.set_layout': [{ id: string; layout: unknown }, Ok]
  'chat.resume': [{ session: string }, Ok]
  'chat.leave_interrupted': [{ session: string }, Ok]
  'chat.files': [{ session: string }, { items: T.ChatFile[] }]
  /** 대화가 글로 적은 상대 경로가 가리키는 파일. 찾은 것만 온다 */
  'chat.find_files': [{ session: string; paths: { seq: number | null; path: string }[] }, { items: { seq: number | null; path: string; file: string }[] }]
  'chat.file': [{ id: string }, T.ChatFileContent]
  'chat.file_data': [{ id: string }, { url: string }]
  'chat.file_path': [{ id: string }, { path: string }]
  'chat.messages': [{ session: string; before_seq?: number; limit?: number }, { items: T.Message[] }]
  'chat.send': [{ session: string; text: string; files?: string[] }, Ok]
  /** 파일을 조각으로 보낸다. 첫 조각이 파일을 만들고, 돌려받은 `id` 로 이어 보낸다 */
  'files.put': [{ id?: string; name?: string; mime?: string; offset: number; data: string }, T.AttachedFile]
  'files.attach': [{ task: string; files: string[] }, { items: T.AttachedFile[] }]
  'files.list': [{ task?: string; session?: string }, { items: T.AttachedFile[] }]
  'files.image': [{ id: string }, { url: string }]
  'files.path': [{ id: string }, { path: string }]
  'files.remove': [{ id: string }, Ok]
  'chat.stop': [{ session: string }, Ok]
  'chat.approve': [{ session: string; request_id: string; allow: boolean }, Ok]
  'chat.set_model': [{ session: string; model: string }, Ok]
  'chat.set_done': [{ session: string; done: boolean }, Ok]
  'chat.seen': [{ session: string }, Ok]
  'chat.delete': [{ session: string }, Ok]
  'chat.trace': [{ session: string; tool_id: string }, T.TraceResult]
  'agents.overview': [{}, T.AgentsOverview]
  'agents.today': [{}, T.AgentsToday]
  'agents.clis': [{}, { items: T.CliState[] }]
  'agents.set_system_model': [{ role: T.SystemModelRole; model: string; effort?: T.Effort }, Ok]
  'agents.switch': [{ provider: string; account: string }, Ok]
  'agents.login': [{ provider: string }, Ok]
  'agents.cancel_login': [{ provider: string }, Ok]
  'agents.remove_account': [{ provider: string; account: string }, T.AgentsOverview]
  'agents.refresh_usage': [{ provider?: string }, T.UsageRefresh]
  'agents.refresh_models': [{ provider?: string }, T.ModelsRefresh]
  'agents.check_cli_updates': [{ provider?: string }, { providers: T.Provider[] }]
  'agents.update_cli': [{ provider: string }, Ok]
  'agents.work': [{}, T.WorkDesign]
  'agents.set_area': [{ area: T.WorkArea; model?: string; effort?: T.Effort; ask?: string[]; deny?: string[] }, T.WorkDesign]
  /** `skills` 의 null 은 더한 스킬을 빼거나 기본 스킬을 처음 상태로 */
  'agents.save_role': [
    { name: string; title?: string; model?: string; effort?: T.Effort; enabled?: boolean; skills?: Record<string, boolean | null>; rules?: string },
    T.WorkDesign,
  ]
  'agents.delete_role': [{ name: string }, T.WorkDesign]
  'agents.reset_role': [{ name: string }, T.WorkDesign]
  'role_skills.list': [{}, { items: T.RoleSkill[] }]
  'role_skills.get': [{ name: string }, T.RoleSkillDetail]
  /** `original` 은 앱에 든 글. 내가 만든 스킬 · 더한 파일은 null */
  'role_skills.read': [{ name: string; path: string }, { path: string; text: string; original: string | null }]
  /** `was` 는 읽은 글. 그사이 바뀌었으면 저장하지 않는다. 없으면 새 파일 */
  'role_skills.save': [{ name: string; path: string; text: string; was?: string }, T.RoleSkillDetail]
  'role_skills.delete_file': [{ name: string; path: string }, T.RoleSkillDetail]
  'role_skills.create': [{ name: string; description: string; role?: string }, T.RoleSkillDetail]
  /** `key` 는 보관함 · 내 디렉토리 · CLI 에 있는 스킬 */
  'role_skills.import': [{ key: string; role?: string }, T.RoleSkillDetail]
  'role_skills.reset': [{ name: string }, T.RoleSkillDetail]
  'role_skills.delete': [{ name: string }, Record<string, never>]
  'role_skills.reveal': [{ name: string }, Record<string, never>]
  'assistant.send': [{ session?: string; text: string; workspace?: string; files?: string[] }, { session: string }]
  'assistant.screen': [{ screen: { screen: string } }, Ok]
  'assistant.get': [{}, T.AssistantLibrary]
  'assistant.source_put': [{ id?: string; name?: string; mime?: string; offset: number; data: string; poster?: boolean }, T.AssistantSource]
  'assistant.source_delete': [{ id: string }, Ok]
  'assistant.media_read': [{ source?: string; poster?: boolean; mood?: T.AssistantMoodId; offset?: number }, { data: string; size: number; mime: string }]
  'assistant.make_character': [{}, Ok]
  'lab.list': [{}, { items: T.LabSubject[] }]
  'lab.get': [{ id: string }, T.LabBench]
  'lab.save': [{ id: string; target?: number; models?: string[]; candidates?: T.LabCandidate[]; cases?: T.LabCase[] }, T.LabBench]
  'lab.run': [{ id: string }, T.LabBench]
  'lab.stop': [{ id: string }, T.LabBench]
  'lab.apply': [{ id: string; candidate: string }, T.LabBench]
  'lab.answer': [{ id: string; candidate: string; model: string; case: string; turn: number }, T.LabAnswer]
  'skills.list': [{}, { items: T.OwnSkill[] }]
  'data.info': [{}, T.DataInfo]
  'data.export': [{ sections?: T.DataSection[]; from?: string; until?: string; dir?: string }, T.DataExport]
  'data.import': [{ path: string; sections?: T.DataSection[]; mode?: T.DataMode; dry_run?: boolean }, T.DataTally]
  'data.prepare': [{ dir: string }, { path: string; files: string[] }]
  'skills.get': [{ id: string }, T.SkillDoc]
  'skills.save': [{ id: string; sections: Record<string, string> }, T.SkillDoc]
  'skills.reset': [{ id: string }, T.SkillDoc]
  'runs.list': [{ task?: string; state?: string; limit?: number }, { items: T.Run[] }]
  /** 할 일을 열 때: 그 할 일의 Run 이 낸 PR 상태를 GitHub 에서 다시 읽는다. 바뀌면 `changed` 이벤트(`runs`)가 온다 */
  'runs.read_prs': [{ task: string }, { changed: number }]
  'runs.live': [Ws, { items: T.LiveTask[] }]
  /** `since`(YYYY-MM-DD) 를 주면 그날부터 끝난 일도 */
  'app.live': [Ws & { since?: string }, T.LiveWork]
  'app.my_turn': [Ws, { items: T.TurnItem[] }]
  'app.agenda': [{}, T.Agenda]
  'app.setup': [{}, T.StartState]
  'app.setup_close': [{}, Ok]
  'runs.start': [{ task: string; note: string; role?: string; model?: string }, T.Run]
  'runs.start_many': [
    Ws & { status?: string; topic?: string; q?: string; refs?: string[]; note: string; role?: string; model?: string; limit?: number },
    T.StartManyResult,
  ]
  'runs.reply': [{ run: string; text: string; files?: string[] }, Ok]
  'runs.set_model': [{ run: string; model: string }, T.Run]
  'runs.set_note': [{ run: string; note: string }, T.Run]
  'runs.stop': [{ run: string }, Ok]
  'runs.restart': [{ run: string }, Ok]
  'runs.restart_session': [{ run: string }, Ok]
  'runs.accept': [{ run: string }, Ok]
  'runs.discard': [{ run: string }, Ok]
  'runs.delete': [{ run: string }, Ok]
  'runs.undelete': [{ run: string }, T.Run]
  'runs.seen': [{ run: string }, Ok]
  'preview.list': [{ task: string }, { items: T.Preview[] }]
  'preview.get': [{ id: string }, T.PreviewContent]
  'preview.file': [{ id: string }, { url: string }]
  'preview.comments': [{ task: string } | { preview: string } | { run: string }, { items: T.PreviewComment[] }]
  'preview.add': [T.NewPreviewComment, T.PreviewComment]
  'preview.edit': [{ id: string; body: string }, T.PreviewComment]
  'preview.remove': [{ id: string }, Ok]
  'preview.hide': [{ id: string }, Ok]
  'preview.show': [{ id: string }, Ok]
  'preview.send': [T.SendComments, { sent: number; to: string[] }]
  'schedules.list': [{}, { items: T.Schedule[] }]
  'schedules.save': [
    { id?: string; title: string; note: string; recur: T.Recur; enabled: boolean; role?: string; model?: string },
    T.Schedule,
  ]
  'schedules.delete': [{ id: string }, Ok]
  'jobs.list': [{}, { items: T.BatchJob[] }]
  'jobs.save': [
    { id?: string; title: string; prompt: string; recur: T.Recur; model?: string; effort?: T.Effort; tools: 'none' | 'read'; notify: boolean; enabled: boolean },
    T.BatchJob,
  ]
  'jobs.delete': [{ id: string }, Ok]
  'jobs.run_now': [{ id: string }, T.BatchJobRun]
  'jobs.seen': [{ id: string }, Ok]
  'jobs.history': [{ id: string; limit?: number }, { items: T.BatchJobRun[] }]
  'knowledge.search': [{ q: string; limit?: number; semantic?: boolean }, { items: T.KnowledgeHit[]; preparing?: boolean }]
  'knowledge.graph': [{ types?: string[]; tier?: string; q?: string }, T.GraphResult]
  'knowledge.node': [{ key: string }, T.NodeDetail]
  'knowledge.of_run': [{ run: string }, { held: boolean; items: T.RunKnowledge[] }]
  'knowledge.health': [{}, T.KnowledgeHealth]
  'knowledge.refresh': [{}, Ok]
  'knowledge.check_duplicate': [{ title: string; description?: string; repo?: string; topic?: string }, T.DuplicateCheck]
  'knowledge.judge_duplicate': [{ title: string; description?: string; repo?: string; topic?: string }, T.JudgedDuplicate]
  'knowledge.pending': [{}, T.KnowledgePending]
  'knowledge.resolve': [{ id: string; resolution: 'keep_a' | 'keep_b' | 'coexist' | 'dismiss' }, Ok]
  'vault.list': [{}, { items: T.Vault[] }]
  'note.tree': [{}, { items: T.NoteNode[] }]
  'note.get': [{ path: string }, T.NotePage]
  'note.create': [{ parent?: string; title: string; body?: string }, T.NotePage]
  'note.save': [{ path: string; title?: string; icon?: string; body?: string; revision?: string }, { revision: string; updated: string }]
  'note.move': [{ path: string; parent?: string; before?: string }, { path: string }]
  'note.delete': [{ path: string }, Ok]
  'note.trash': [{}, { items: T.NoteTrashItem[] }]
  'note.restore': [{ id: string }, { path: string; to_top: boolean }]
  'note.purge': [{ id: string }, Ok]
  'note.empty_trash': [{}, { removed: number }]
  'note.add_image': [{ path: string; mime: string; data: string }, { src: string }]
  'note.image': [{ path: string; src: string }, { url: string }]
  'note.activity': [{ path: string }, { path: string; items: T.NoteActivity[] }]
  'settings.get': [{}, T.SettingsView]
  'settings.set': [{ path: string; value: unknown; revision: string }, { revision: string; restart_required?: boolean }]
  'settings.save_raw': [{ raw: string; revision: string }, { revision: string; restart_required?: boolean }]
  'settings.loops': [{}, { items: T.LoopSetting[] }]
  'settings.set_loop': [{ name: string; every_minutes?: number; enabled?: boolean; weekdays_only?: boolean }, { items: T.LoopSetting[] }]
  'watch.list': [{ state?: string }, { items: T.WatchWithTask[] }]
  'watch.set': [{ ref: string; state: 'wait' | 'pause' | 'delete' }, Ok]
  'watch.add': [{ ref: string; url: string }, Ok]
  'watch.check_now': [{ id: string }, T.WatchCheck]
  'doctor.run': [{}, { checks: T.DoctorCheck[] }]
  'notices.list': [{ limit?: number }, { items: T.Notice[]; unread: number }]
  'notices.read': [{ id?: string }, { read: number }]
  'accounts.catalog': [{}, T.ConnectionCatalog]
  'accounts.list': [{}, { items: T.AccountConnection[]; logins: T.PendingLogin[]; failures: T.LoginFailure[] }]
  /** 기다리는 로그인의 인가 주소 (처음 연 것 그대로) */
  'accounts.login_url': [{ id: string }, { url: string }]
  /** 앱이 기다리던 것만 지운다. 브라우저에서 마쳐도 연결되지 않는다 */
  'accounts.login_cancel': [{ id: string }, { canceled: boolean }]
  'accounts.connect': [T.ConnectArgs, T.ConnectOutcome]
  'accounts.add_custom_mcp': [{ url: string } & Pick<T.ConnectArgs, 'connection' | 'name' | 'note' | 'write'>, T.ConnectOutcome]
  'accounts.rename': [{ connection: string; name: string; note?: string }, { connection: string; name: string }]
  'accounts.remove': [{ connection: string }, { connection: string; revoked: boolean; accounts: string[] }]
  'accounts.set_write': [{ account: string; enabled: boolean }, T.ConnectOutcome | { account: string; write: boolean }]
  'local_app.status': [{ app: T.LocalApp }, T.LocalAppStatus]
  /** 시스템 설정에서 그 허락 화면을 연다 */
  'local_app.permit': [{ app: T.LocalApp; pane: 'accessibility' | 'full_disk' }, Ok]
  'local_app.launch': [{ app: T.LocalApp }, Ok]
  'kakaotalk.set_open_rooms': [{ account: string; enabled: boolean }, { account: string; open_rooms: boolean }]
  'mail.accounts': [{}, { items: T.MailAccount[] }]
  'mail.list': [{}, { items: T.MailRow[]; waiting: number }]
  'mail.received': [{ q?: string; limit?: number }, { items: T.ReceivedMail[] }]
  'mail.read': [{ id: string }, T.ReceivedMail]
  'mail.save': [{ id?: string; reply_to?: string; account?: string; to: string[]; cc?: string[]; bcc?: string[]; subject: string; body: string; task?: string }, T.MailRow]
  'mail.attach': [{ id: string; name: string; mime: string; data: string }, T.MailRow]
  'mail.detach': [{ id: string; file: string }, T.MailRow]
  'mail.discard': [{ id: string }, Ok]
  'mail.mark_sent': [{ id: string }, Ok]
  'outputs.cancel': [{ id: string }, unknown]
  'outputs.release': [{ id: string; revision?: string; again?: boolean }, Ok]
  'tting.status': [{}, T.TtingStatus]
  'tting.check': [{}, { items: T.TtingHealth[] }]
  'tting.sign_in': [{}, T.ConnectOutcome]
  'tting.sign_out': [{}, { signed_in: false }]
  'remote.status': [{}, T.RemoteStatus]
  'usage.view': [{ path: string }, Ok]
  'usage.front': [{ on: boolean }, Ok]
  'usage.track': [{ name: 'summon_assistant' | 'start_voice' }, Ok]
  'market.home': [{}, T.MarketHome]
  'market.search': [T.MarketQuery, T.MarketSearch]
  'market.detail': [{ sku_id: string }, T.MarketDetail]
  'market.run': [{ sku_id: string; workflow_id?: string; confirm: boolean }, T.MarketRunOutcome]
  'market.runs': [{ limit?: number }, { items: T.MarketRun[] }]
  'task_mcp.list': [{}, { items: T.TaskMcp[] }]
  'task_mcp.set': [{ account: string; enabled?: boolean; links?: string[]; workspace?: string; criteria?: string }, { ok: true }]
  'task_mcp.sync': [{ account: string }, { created: number; changed: number; comments: number; unsure: number }]
  'task_mcp.received': [{ account: string } | { id: string }, { items: T.ReceivedItem[] }]
  'task_mcp.decide': [{ id: string; task: boolean }, T.ReceivedItem]
  'plugins.list': [{}, { items: T.PluginItem[]; dev: boolean }]
  'plugins.catalog': [{ refresh?: boolean }, T.PluginCatalog]
  'plugins.about': [{ id: string }, T.PluginAbout | null]
  'plugins.about_image': [{ id: string; name: string }, { url: string }]
  'plugins.install': [{ id: string; version?: string; consent?: string }, T.PluginInstallResult]
  'plugins.update': [{ id: string; consent?: string }, T.PluginInstallResult]
  'plugins.toggle': [{ id: string; enabled: boolean }, Ok]
  'plugins.changes': [{ id: string }, { items: T.PluginChange[] }]
  'plugins.remove': [{ id: string }, Ok]
  'plugins.configure': [{ id: string; key: string; value: unknown; revision?: string }, { id: string; values: Record<string, unknown>; revision: string }]
  'plugins.set_secret': [{ id: string; key: string; value: string }, Ok]
  'plugins.delete_secret': [{ id: string; key: string }, Ok]
  'plugins.call': [{ id: string; method: string; args?: unknown }, unknown]
  'plugins.frame': [{ id: string; view?: string }, T.PluginFrameInfo]
  'plugins.views': [{ slot: string }, T.PluginViews]
  'plugins.choose_view': [{ slot: string; view: string; use: string | null }, Ok]
  'plugins.permissions': [{ id: string }, { items: T.PluginGrant[] }]
  'plugins.grant': [{ id: string; scope: string; state: T.PluginGrantState | null }, Ok]
  'plugins.host_call': [{ id: string; method: string; args?: unknown }, unknown]
  /** `file` 은 플러그인 데이터 폴더 안의 상대 경로. 다운로드 폴더에 복사한다 */
  'plugins.save_file': [{ id: string; file: string }, { path: string; name: string }]
  'skillhub.overview': [{}, T.HubOverview]
  /** key 는 `HubSkill.key`, 보관한 스킬은 `library:<name>` */
  'skillhub.skill': [{ key: string }, T.HubSkillDetail]
  'skillhub.mcp': [{ key: string }, T.HubMcpDetail]
  'skillhub.rescan': [{}, T.HubScan]
  'skillhub.usage': [T.HubEventFilter & { days: number }, T.HubUsageGrid]
  'skillhub.events': [T.HubEventFilter & { day: string; hour?: number; limit?: number }, T.HubEventPage]
  'skillhub.setup': [{}, T.HubSetup]
  'skillhub.setup_set': [{ agent: T.AgentProvider; part: T.HubSetupPart; on: boolean }, T.HubSetup]
  'skillhub.save': [{ key: string; replace?: boolean }, T.HubLibrarySkill]
  'skillhub.install': [{ key: string; provider: T.AgentProvider; replace?: boolean }, T.HubLibrarySkill]
  'skillhub.uninstall': [{ key: string; provider: T.AgentProvider }, T.HubLibrarySkill]
  'skillhub.delete': [{ name: string }, Record<string, never>]
  'skillhub.review': [{ key: string }, T.HubReview]
  /** 스킬 폴더를 OS 의 파일 관리자로 연다 */
  'skillhub.reveal': [{ key: string }, Record<string, never>]
  /** key 가 있으면 그 서버만, 없으면 그 CLI 의 모든 서버에 다시 붙어 본다. force 가 false 면 오래됐을 때만 */
  'skillhub.mcp_check': [{ provider: T.AgentProvider; key?: string; force?: boolean }, T.HubMcpCheck]
  /** 그 CLI 의 로그인 명령을 돌린다. CLI 가 브라우저를 연다 */
  'skillhub.mcp_login': [{ key: string }, Record<string, never>]
  'skillhub.mcp_login_cancel': [{ key: string }, Record<string, never>]
}

export type Method = keyof Methods
export type ArgsOf<M extends Method> = Methods[M][0]
export type ResultOf<M extends Method> = Methods[M][1]

export type RpcError = T.RpcError

export class CallError extends Error {
  constructor(public readonly error: RpcError) {
    super(error.message)
  }
  get code(): string {
    return this.error.code
  }
}

let translator: ((key: string, vars?: Record<string, string | number>) => string) | null = null
/** i18n 이 번역 함수를 건다 (api ↔ i18n 순환 import 를 피한다) */
export function setErrorTranslator(f: (key: string, vars?: Record<string, string | number>) => string): void {
  translator = f
}

/** 문구 키가 없는 오류에 쓰는 말: 서버 원문 대신 무슨 일이고 무엇을 하면 되는지 */
const CODE_KEYS: Record<string, string> = {
  not_found: 'common.error_not_found',
  unavailable: 'common.error_unavailable',
  timeout: 'common.state.timed_out',
  internal: 'common.error_internal',
  forbidden: 'common.error_forbidden',
  conflict: 'common.error_conflict',
  invalid: 'common.error_invalid',
}

export function errorText(e: unknown): string {
  if (e instanceof CallError) return rpcErrorText(e.error)
  return e instanceof Error ? e.message : String(e)
}

/** 서버가 자료에 담아 준 오류도 같은 말로 보인다 */
export function rpcErrorText({ key, vars, code, message }: RpcError): string {
  if (translator) {
    if (key) {
      const s = translator(key, vars)
      if (s !== key) return s
    }
    const k = CODE_KEYS[code]
    if (k) {
      console.warn(`[rpc] ${code}: ${message}`)
      // 입력이 틀렸다는 오류는 무엇이 틀렸는지 서버가 적은 글을 뒤에 붙인다
      return code === 'invalid' && message ? `${translator(k)} (${message})` : translator(k)
    }
  }
  return message
}

/** 플러그인이 낸 오류는 그 화면이 번역하는 문구 키라 그대로 넘긴다 */
export function pluginErrorText(e: unknown): string {
  return e instanceof CallError && e.code === 'invalid' && !e.error.key ? e.error.message : errorText(e)
}

export function withTimeout<R>(p: Promise<R>, ms: number): Promise<R> {
  return new Promise((resolve, reject) => {
    const h = setTimeout(() => reject(new CallError({ code: 'timeout', message: `${ms / 1000}s` })), ms)
    p.then(
      (v) => (clearTimeout(h), resolve(v)),
      (e: unknown) => (clearTimeout(h), reject(e)),
    )
  })
}

/** 내장 window 보기 칸(`/plugin-ui/window/`) 안. 앱 자료는 셸 `host` 메시지로만 받는다 */
export const inFrame = typeof location !== 'undefined' && location.pathname.startsWith('/plugin-ui/')
export const inTauri = !inFrame && '__TAURI_INTERNALS__' in globalThis
export const liveBrowser = !inFrame && !inTauri && import.meta.env.DEV && import.meta.env.VITE_TTING_TASK_MANAGER_LIVE === '1'
/** 고정 자료 모드: 브라우저(라이브 아님) 또는 VITE_TTING_TASK_MANAGER_FIXTURE=1 */
export const fixtureMode = !inFrame && ((!inTauri && !liveBrowser) || import.meta.env.VITE_TTING_TASK_MANAGER_FIXTURE === '1')

export type Envelope = { ok: true; value: unknown } | { ok: false; error: RpcError }
export type Transport = {
  call(method: string, args: unknown): Promise<Envelope>
  batch(calls: { method: string; args: unknown }[]): Promise<{ results: Envelope[] }>
}

let lang = 'en'
/** 요청 헤더 언어 (서버가 오류 문구를 이 언어로 만든다) */
export function setRequestLanguage(l: string) {
  lang = l
}

const post = async <R,>(body: unknown): Promise<R> => {
  const r = await fetch('/agent/call', {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'x-tting-task-manager-lang': lang },
    body: JSON.stringify(body),
  })
  return (await r.json()) as R
}

const liveTransport: Transport = {
  call: (method, args) => post<Envelope>({ method, args }),
  batch: (calls) => post<{ results: Envelope[] }>({ calls }),
}

let transport: Promise<Transport> | null = null
let frameOpen: ((url: string) => void) | null = null

/** 보기 칸이 RPC · 링크 열기를 셸 메시지로 바꾼다 (plugins/window/runtime.ts) */
export function installFrame(t: Transport, open: (url: string) => void): void {
  transport = Promise.resolve(t)
  frameOpen = open
}

function getTransport(): Promise<Transport> {
  if (!transport) {
    transport = fixtureMode
      ? import('./fixtures').then((m) => m.fixtureTransport as Transport)
      : liveBrowser
        ? Promise.resolve(liveTransport)
        : import('@tauri-apps/api/core').then(({ invoke }) => ({
            call: (method, args) => invoke<Envelope>('tting_task_manager_call', { method, args }),
            batch: (calls) => invoke<{ results: Envelope[] }>('tting_task_manager_batch', { calls }),
          }))
  }
  return transport
}

/** workspace 를 받는 RPC. 화면이 따로 주지 않으면 지금 고른 workspace 를 붙인다 */
export const WS_METHODS: ReadonlySet<string> = new Set([
  'app.today',
  'app.tasks',
  'app.capture',
  'app.to_task',
  'app.memos',
  'app.notes',
  'app.timeline',
  'app.scrum',
  'app.search',
  'app.find',
  'app.live',
  'app.my_turn',
  'chat.rooms',
  'chat.create',
  'chat.error_help',
  'chat.topics',
  'chat.save_topic',
  'runs.live',
  'runs.start_many',
  'projects.create',
  'folders.tree',
  'folders.create',
  'folders.cell',
  'folders.kind_create',
])
let workspace: string | null = null
export function setRequestWorkspace(w: string | null): void {
  workspace = w
}
const withWorkspace = (method: string, args: unknown): unknown =>
  workspace && WS_METHODS.has(method) && !(args as Ws).workspace ? { ...(args as object), workspace } : args

export async function call<M extends Method>(method: M, args: ArgsOf<M> = {} as ArgsOf<M>): Promise<ResultOf<M>> {
  const t = await getTransport()
  const env = await t.call(method, withWorkspace(method, args))
  if (!env.ok) {
    const e = new CallError(env.error)
    // 보기 칸이 부른 것은 셸을 거쳐 온다. 감싼 이름 대신 부른 것을 적는다
    noteFailure(method === 'plugins.host_call' ? (args as ArgsOf<'plugins.host_call'>).method : method, e)
    throw e
  }
  return env.value as ResultOf<M>
}

const FAILURES_KEPT = 30
const FAILURES_SENT = 3
const RECENT_MS = 5 * 60_000
const failures: (T.FailedCall & { shown: string })[] = []

/** 실패한 요청을 적어 둔다: 화면에는 번역한 글만 보이므로, 「해결 시도하기」가 무슨 요청이 왜 실패했는지 찾을 때 쓴다 */
function noteFailure(method: string, e: CallError): void {
  failures.unshift({ method, message: e.message, at: new Date().toISOString(), shown: errorText(e) })
  failures.length = Math.min(failures.length, FAILURES_KEPT)
}

/** 보인 오류 글과 이어진 실패 (요청마다 나중 것 하나). 글로 찾지 못하면 최근 것 */
export function failuresOf(text: string, now = Date.now()): T.FailedCall[] {
  const said = failures.filter((f) => f.shown && text.includes(f.shown))
  const from = said.length ? said : failures.filter((f) => now - Date.parse(f.at) < RECENT_MS)
  return from
    .filter((f, i) => from.findIndex((x) => x.method === f.method) === i)
    .slice(0, FAILURES_SENT)
    .map(({ method, message, at }) => ({ method, message, at }))
}

export async function batch(calls: { method: Method; args?: unknown }[]): Promise<Envelope[]> {
  const t = await getTransport()
  const r = await t.batch(calls.map((c) => ({ method: c.method, args: withWorkspace(c.method, c.args ?? {}) })))
  return r.results
}

export async function shell<R>(cmd: string, args: Record<string, unknown> = {}): Promise<R | undefined> {
  if (!inTauri) return undefined
  const { invoke } = await import('@tauri-apps/api/core')
  return invoke<R>(cmd, args)
}

export async function openUrl(url: string): Promise<void> {
  if (!/^https?:\/\//i.test(url)) return
  if (frameOpen) frameOpen(url)
  else if (inTauri) await shell('open_url', { url })
  else window.open(url, '_blank', 'noopener')
}

export async function appVersion(): Promise<string | null> {
  if (!inTauri) return null
  return (await shell<string>('app_version')) ?? null
}

export async function watchdogState(): Promise<T.WatchdogState> {
  if (!inTauri) return 'healthy'
  return ((await shell<string>('watchdog_state')) as T.WatchdogState | undefined) ?? 'healthy'
}

/** 옛 판 데이터가 옮겨지지 않은 채 남아 있을 때의 알림 문구 키. 한 번만 돌려준다 */
export async function legacyDataNotice(): Promise<'shell.legacy_data_found' | null> {
  if (!inTauri) return null
  return (await shell<'shell.legacy_data_found' | null>('legacy_data_notice')) ?? null
}

export async function watchdogRestart(): Promise<void> {
  await shell('restart_servers')
}

function localUpdateOf(phase: string | null): T.UpdateStatus | null {
  if (phase !== 'downloading' && phase !== 'ready' && phase !== 'failed') return null
  return { phase, current: '0.1.49', version: '0.1.50', percent: phase === 'downloading' ? 42 : null, error: phase === 'failed' ? 'connection reset' : null }
}

/** 고정 자료 · 브라우저에서는 `?update=<downloading|ready|failed>` 로 연 상태 */
let localUpdate = inTauri || typeof location === 'undefined' ? null : localUpdateOf(new URLSearchParams(location.search).get('update'))
const updateSubs = new Set<(s: T.UpdateStatus) => void>()

function setLocalUpdate(s: T.UpdateStatus): void {
  localUpdate = s
  for (const f of updateSubs) f(s)
}

export async function updateStatus(): Promise<T.UpdateStatus | null> {
  if (!inTauri) return localUpdate
  return (await shell<T.UpdateStatus>('update_state')) ?? null
}

export async function onUpdate(cb: (s: T.UpdateStatus) => void): Promise<() => void> {
  if (inTauri) return onShellEvent<T.UpdateStatus>('tting-task-manager://update', cb)
  updateSubs.add(cb)
  return () => updateSubs.delete(cb)
}

/** 받지 못한 업데이트를 지금 다시 받는다. 브라우저에서는 받아 둔 것으로 친다 */
export async function updateRetry(): Promise<void> {
  if (inTauri) await shell('update_check')
  else if (localUpdate) setLocalUpdate({ ...localUpdate, phase: 'ready', error: null })
}

/** 받아 둔 새 버전으로 다시 켠다. 받아 둔 것이 없으면 false. 브라우저에서는 새 버전이 된 것으로 친다 */
export async function updateRestart(): Promise<boolean> {
  if (inTauri) return (await shell<boolean>('update_restart')) ?? false
  if (localUpdate?.phase !== 'ready' || !localUpdate.version) return false
  setLocalUpdate({ phase: 'idle', current: localUpdate.version, version: null, percent: null, error: null })
  return true
}

/** OS 창으로 폴더를 고른다. 닫았거나 Tauri 밖이면 null (경로를 직접 적는다) */
export async function pickFolder(): Promise<string | null> {
  return (await shell<string | null>('pick_folder')) ?? null
}

/** 경로를 파일 관리자로 (폴더는 열고, 파일은 골라 보여 준다). Tauri 밖에서는 false */
export async function revealPath(path: string): Promise<boolean> {
  if (!inTauri) return false
  await shell('reveal_path', { path })
  return true
}

/** 결과물을 OS 의 기본 앱으로 연다. Tauri 밖에서는 열지 못한다(false) */
export async function openPreview(id: string): Promise<boolean> {
  const env = await shell<Envelope>('open_preview', { id })
  if (!env) return false
  if (!env.ok) throw new CallError(env.error)
  return true
}

/** 끝낼지 물은 창의 답. 거짓이면 창만 닫고 트레이에 남는다 */
export const quitAnswer = (quit: boolean) => shell<void>('quit_answer', { quit })

/** 대화가 만든 파일을 OS 의 기본 앱으로 연다. Tauri 밖에서는 열지 못한다(false) */
export async function openChatFile(id: string): Promise<boolean> {
  const env = await shell<Envelope>('open_chat_file', { id })
  if (!env) return false
  if (!env.ok) throw new CallError(env.error)
  return true
}

/** 스크립트를 켠 HTML 을 돌리는 곳. 앱 화면의 CSP 는 문서 안 스크립트를 막아 데스크톱에서는 따로 둔 출처(page_scheme.rs)에서 연다 */
export function livePage(id: string, version: string, html: string): { src: string } | { srcDoc: string } {
  if (!inTauri) return { srcDoc: html }
  const windows = navigator.userAgent.includes('Windows')
  return { src: `${windows ? 'http://tting-task-manager-page.localhost/' : 'tting-task-manager-page://file/'}${encodeURIComponent(id)}?v=${encodeURIComponent(version)}` }
}

/** 붙인 파일을 OS 의 기본 앱으로 연다. Tauri 밖에서는 열지 못한다(false) */
export async function openFile(id: string): Promise<boolean> {
  const env = await shell<Envelope>('open_file', { id })
  if (!env) return false
  if (!env.ok) throw new CallError(env.error)
  return true
}

/** 대화 속 로컬 경로를 연다: 보통 파일은 기본 앱으로, 실행되는 것은 폴더에서 골라 보여 준다. Tauri 밖에서는 null */
export async function openLocalPath(path: string): Promise<'opened' | 'revealed' | null> {
  const env = await shell<Envelope>('open_local_path', { path })
  if (!env) return null
  if (!env.ok) throw new CallError(env.error)
  return (env.value as { action: 'opened' | 'revealed' }).action
}

type Listener = (e: T.ServerEvent) => void
const listeners = new Set<Listener>()
let wired = false

export function emitLocal(e: T.ServerEvent): void {
  for (const l of listeners) l(e)
}

/** 개발용 브라우저는 SSE 이벤트 이름마다 따로 듣는다. 빠진 종류가 있으면 타입 검사가 막는다 */
const SERVER_EVENT_KINDS = ['chat', 'run', 'task', 'notice', 'changed', 'market_run', 'plugin_ask', 'open_screen'] as const
const everyKind: Exclude<T.ServerEvent['kind'], (typeof SERVER_EVENT_KINDS)[number]> extends never ? true : never = true
void everyKind

export function onServerEvent(l: Listener): () => void {
  listeners.add(l)
  if (!wired) {
    wired = true
    if (inTauri) {
      void import('@tauri-apps/api/event').then(({ listen }) => {
        void listen<T.ServerEvent>('tting-task-manager://event', (ev) => emitLocal(ev.payload))
      })
    } else if (liveBrowser) {
      const es = new EventSource('/agent/events')
      for (const kind of SERVER_EVENT_KINDS) {
        es.addEventListener(kind, (ev) => emitLocal(JSON.parse((ev as MessageEvent<string>).data) as T.ServerEvent))
      }
    }
  }
  return () => listeners.delete(l)
}

export async function onShellEvent<P>(name: 'tting-task-manager://watchdog' | 'tting-task-manager://theme' | 'tting-task-manager://route' | 'tting-task-manager://update' | 'tting-task-manager://voice' | 'tting-task-manager://desk' | 'tting-task-manager://quit', cb: (p: P) => void): Promise<() => void> {
  if (!inTauri) return () => {}
  const { listen } = await import('@tauri-apps/api/event')
  return listen<P>(name, (ev) => cb(ev.payload))
}

export interface TutorialState {
  state: 'pending' | 'done'
  step: number
}

/** 고정 자료 · 브라우저에서는 파일 대신 이 값 (`?tour=<단계>` 로 열면 그 단계부터) */
let localTutorial: TutorialState | null = (() => {
  if (inTauri || typeof location === 'undefined') return null
  const s = new URLSearchParams(location.search).get('tour')
  return s === null ? null : { state: 'pending', step: Number(s) || 0 }
})()

/** `<home>/tutorial.json`. 없으면 null (보여 주지 않는다) */
export async function tutorialGet(): Promise<TutorialState | null> {
  if (!inTauri) return localTutorial
  return (await shell<TutorialState | null>('tutorial_get')) ?? null
}

export async function tutorialSet(t: TutorialState): Promise<void> {
  if (!inTauri) {
    localTutorial = t
    return
  }
  await shell('tutorial_set', { state: t.state, step: t.step })
}

/** Finder 에서 끈 파일을 플러그인 데이터 폴더에 둔다. 웹뷰가 경로를 주지 않아 내용을 보낸다 */
export async function dropFile(plugin: string, file: File): Promise<T.DroppedFile> {
  if (fixtureMode) return { path: `/fixture/plugins/${plugin}/drops/${file.name}`, name: file.name, size: file.size }
  if (!inTauri) throw new CallError({ code: 'unavailable', message: 'desktop only' })
  const { invoke } = await import('@tauri-apps/api/core')
  const body = new Uint8Array(await file.arrayBuffer())
  const env = await invoke<Envelope>('plugin_drop_file', body, {
    headers: { 'x-tting-task-manager-plugin': encodeURIComponent(plugin), 'x-tting-task-manager-name': encodeURIComponent(file.name) },
  })
  if (!env.ok) throw new CallError(env.error)
  return env.value as T.DroppedFile
}
