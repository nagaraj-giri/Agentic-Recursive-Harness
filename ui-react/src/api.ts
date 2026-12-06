import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { McpServerListItem, ModifiedFileEntry } from "./types";

export type { ChatContext, ChatPanelState, ChatThread, ChatUploadItem, McpServerListItem, McpServerStatus, ModifiedFileEntry, PanelViewingItem, RightPaneMode, SideQuestionItem, TerminalEntry } from "./types";

export const inv = <T = any>(cmd: string, args?: Record<string, unknown>): Promise<T> =>
  invoke<T>(cmd, args ?? {});

export const on = (event: string, cb: (payload: any) => void): Promise<UnlistenFn> =>
  listen(event, (e) => cb(e.payload));

export interface Provider {
  id: string;
  kind: string;
  preset: string;
  default_model: string;
  has_key: boolean;
  base_url: string;
}
export interface Agent {
  id: string;
  name: string;
  role: string;
  provider: string;
  skills: string[];
  instructions: string;
}
export interface Job {
  id: string;
  title: string;
  status: string;
  request: string;
  created_at: number;
  qa_loops?: number;
  result?: string;
  plan?: { phases?: any[]; acceptance?: string[] };
  waiting_for?: string;
}
export interface Usage {
  input_tokens: number;
  output_tokens: number;
  cost_usd?: number;
}

export const api = {
  health: () => inv("health"),
  providers: () => inv<{ default: string; providers: Provider[] }>("list_providers"),
  presets: () => inv<any[]>("provider_presets"),
  addProvider: (a: Record<string, unknown>) => inv("add_provider", a),
  removeProvider: (id: string) => inv("remove_provider", { id }),
  setDefaultProvider: (id: string) => inv("set_default_provider", { id }),
  testProvider: (id: string) => inv<{ ok: boolean; reply?: string; seconds?: number; error?: string }>("test_provider", { id }),
  models: (provider: string) => inv<any[]>("list_models", { provider }),
  agents: () => inv<Agent[]>("list_agents"),
  jobs: (status?: string, limit = 50) => inv<Job[]>("list_jobs", { status: status ?? null, limit }),
  jobView: (id: string) => inv<any>("job_view", { id }),
  submitJob: (text: string, chat: string, agent?: string) => inv<Job>("submit_job", { text, chat, agent: agent ?? null }),
  cancelJob: (id: string) => inv("cancel_job", { id }),
  replyJob: (id: string, text: string) => inv("reply_job", { id, text }),
  approvals: (status = "pending") => inv<any[]>("list_approvals", { status }),
  decide: (id: string, approve: boolean) => inv("decide_approval", { id, approve }),
  memory: (agent?: string) => inv<any[]>("list_memory", { agent: agent ?? null }),
  searchMemory: (query: string) => inv<any[]>("search_memory", { query }),
  saveMemory: (text: string) => inv("save_memory", { text }),
  tools: () => inv<any[]>("list_tools"),
  usage: (group = "provider", days = 30) => inv<{ rows: any[] }>("usage", { group, days }),
  traces: (limit = 100) => inv<any[]>("traces", { limit }),
  audit: (limit = 50) => inv<any>("audit", { limit }),
  artifact: (jobId: string, path: string) => inv<{ path: string; bytes: number; text: string }>("read_artifact", { jobId, path }),
  chatStream: (chatId: string, messages: { role: string; content: string }[], provider?: string, model?: string, effort?: string, spaceId?: string) =>
    inv("chat_stream", { chatId, messages, provider: provider ?? null, model: model ?? null, effort: effort ?? null, spaceId: spaceId ?? null }),
  // memory engine
  memAdd: (text: string, kind?: string, importance?: number) => inv("mem_add", { text, kind: kind ?? null, importance: importance ?? null, expiresAt: null }),
  memSearch: (query: string, limit = 8, includeHistory = false) => inv<any[]>("mem_search", { query, limit, includeHistory }),
  memList: (kind?: string, limit = 100) => inv<any[]>("mem_list", { kind: kind ?? null, limit }),
  memProfile: () => inv<{ profile: string; stats: any }>("mem_profile"),
  memRebuildProfile: () => inv("mem_rebuild_profile"),
  memRelate: (src: string, dst: string, kind: string) => inv("mem_relate", { src, dst, kind }),
  memUpdate: (oldId: string, text: string) => inv("mem_update", { oldId, text }),
  memReinforce: (id: string, amount?: number) => inv("mem_reinforce", { id, amount: amount ?? null }),
  memForget: (id: string) => inv("mem_forget", { id }),
  memDecay: () => inv("mem_decay"),
  memEmbedderStatus: () => inv<any>("mem_embedder_status"),
  // chats (persisted in spaces.db)
  chatLoadAll: () => inv<any[]>("chat_load_all"),
  chatSave: (threads: any[]) => inv("chat_save", { threads }),
  chatRemove: (ids: string[]) => inv("chat_remove", { ids }),
  chatCount: () => inv<{ count: number }>("chat_count"),
  // schedules (proactivity)
  scheduleList: () => inv<any[]>("schedule_list"),
  scheduleSave: (schedule: Record<string, unknown>) => inv<{ id: string; next_run: number }>("schedule_save", { schedule }),
  scheduleDelete: (id: string) => inv("schedule_delete", { id }),
  scheduleRunNow: (id: string) => inv("schedule_run_now", { id }),
  // approval mode + core harness files
  policyGet: () => inv<{ mode: string; config: any }>("policy_get"),
  policySetMode: (mode: string) => inv("policy_set_mode", { mode }),
  coreFilesGet: () => inv<Record<string, string>>("core_files_get"),
  coreFileSave: (name: string, content: string) => inv("core_file_save", { name, content }),
  // outputs
  artifactRename: (jobId: string, path: string, newName: string) => inv("artifact_rename", { jobId, path, newName }),
  artifactDelete: (jobId: string, path: string) => inv("artifact_delete", { jobId, path }),
  retryJob: (id: string) => inv("retry_job", { id }),
  // MCP 2.0 & Unified OAuth 2.1
  mcpList: () => inv<McpServerListItem[]>("mcp_list"),
  mcpSaveServer: (name: string, config: Record<string, unknown>) => inv("mcp_save_server", { name, config }),
  mcpRemoveServer: (name: string) => inv("mcp_remove_server", { name }),
  mcpReconnect: (name?: string) => inv("mcp_reconnect", { name: name ?? null }),
  mcpImportExternal: () => inv<{ imported: string[]; sources: string[] }>("mcp_import_external"),
  mcpDiscover: (query: string, limit = 10) => inv<{ tools: any[]; skills: any[] }>("mcp_discover", { query, limit }),
  mcpSpaceList: (spaceId: string) => inv<any[]>("mcp_space_list", { spaceId }),
  mcpSpaceSet: (spaceId: string, serverName: string, enabled: boolean, riskOverrides?: Record<string, string>) =>
    inv("mcp_space_set", { spaceId, serverName, enabled, riskOverrides: riskOverrides ?? {} }),
  authStatus: (id: string) => inv<any>("auth_status", { id }),
  authOAuthStart: (id: string, resourceUrl: string, clientId: string, scope?: string) =>
    inv("auth_oauth_start", { id, resourceUrl, clientId, scope: scope ?? null }),
  authRevoke: (id: string) => inv("auth_revoke", { id }),
  decideBatch: (ids: string[], approve: boolean) => inv("decide_approval_batch", { ids, approve }),
  codeExec: (code: string, timeoutSecs?: number) => inv<any>("code_exec", { code, timeoutSecs: timeoutSecs ?? null }),
  sandboxStatus: () => inv<any>("sandbox_status"),
  // Proactive Inbox (Phase 3)
  proactiveList: (status = "pending", limit = 50) => inv<any[]>("proactive_list", { status, limit }),
  proactiveScanNow: () => inv<any>("proactive_scan_now"),
  proactiveApprove: (id: string) => inv<any>("proactive_approve", { id }),
  proactiveDismiss: (id: string, reason?: string) => inv("proactive_dismiss", { id, reason: reason ?? null }),
  proactiveConfigGet: () => inv<any>("proactive_config_get"),
  proactiveConfigSet: (config: Record<string, unknown>) => inv("proactive_config_set", { config }),
  // Training / Trajectories & ARH Local MCP 2.0 Server (Phase 4 & Step 5)
  memReembed: (limit = 100) => inv<{ updated: number; stale: number }>("mem_reembed", { limit }),
  trajectoryStats: () => inv<any>("trajectory_stats"),
  trajectoryRate: (id: string, rating: number, editedAnswer?: string) =>
    inv("trajectory_rate", { id, rating, editedAnswer: editedAnswer ?? null }),
  trajectoryExport: () => inv<any>("trajectory_export"),
  arhMcpServerInfo: () => inv<any>("arh_mcp_server_info"),
  // Right Pane 2.0: Review (modified files), Open File, Terminal, Side Question
  modifiedFilesList: (chatId?: string | null) => inv<ModifiedFileEntry[]>("modified_files_list", { chatId: chatId ?? null }),
  modifiedFilesClear: (chatId?: string | null) => inv("modified_files_clear", { chatId: chatId ?? null }),
  localListDir: (path?: string) => inv<{ path: string; parent?: string; entries: { name: string; path: string; is_dir: boolean; size: number }[] }>("local_list_dir", { path: path ?? null }),
  localReadFile: (path: string) => inv<{ path: string; bytes: number; truncated: boolean; text: string }>("local_read_file", { path }),
  localFindFiles: (query?: string, root?: string, limit?: number) =>
    inv<{ root: string; matches: { name: string; rel: string; path: string; is_dir: boolean }[] }>("local_find_files", { query: query ?? null, root: root ?? null, limit: limit ?? null }),
  localRunPowershell: (command: string, cwd?: string, timeoutSecs?: number) =>
    inv<{ ok: boolean; exit_code: number; cwd: string; stdout: string; stderr: string }>("local_run_powershell", { command, cwd: cwd ?? null, timeoutSecs: timeoutSecs ?? null }),
  askOnce: (question: string, provider?: string, model?: string, effort?: string) =>
    inv<{ answer?: string; text?: string; model?: string }>("ask_once", { question, provider: provider ?? null, model: model ?? null, effort: effort ?? null, scaffold: true }),
  // Tasks (ClickUp-style task management backed by spaces.db)
  tasksList: (spaceId?: string) => inv<any[]>("tasks_list", { spaceId: spaceId ?? null }),
  // Activepieces Local / Self-Hosted & Cloud MCP Gateway
  activepiecesStatus: (baseUrl?: string) => inv<any>("activepieces_status", { baseUrl: baseUrl ?? null }),
  activepiecesPieces: (baseUrl?: string) => inv<any>("activepieces_pieces", { baseUrl: baseUrl ?? null }),
  activepiecesOauthConnect: (baseUrl?: string) => inv<any>("activepieces_oauth_connect", { baseUrl: baseUrl ?? null }),
  activepiecesDisconnect: () => inv<any>("activepieces_disconnect"),
  openExternal: (url: string) => inv<any>("open_external", { url }),
};
