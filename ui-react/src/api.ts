import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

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
};
