export type Risk = "read" | "write" | "destructive" | "external";

export type ContentPart =
  | { type: "text"; text: string }
  | { type: "image_url"; url: string }
  | { type: "image_base64"; media_type: string; data: string }
  | { type: "document_pdf"; media_type: string; data: string; filename?: string };

export interface OsarClientOptions {
  baseUrl?: string;
  token: string;
  user?: string;
  projectId?: string;
}

export interface SubmitJobRequest {
  text: string;
  agent?: string;
  dry_run?: boolean;
  project_id?: string;
  attachments?: ContentPart[];
}

export interface OsarEvent {
  at: number;
  kind: string;
  job_id?: string;
  agent_id?: string;
  data: Record<string, unknown>;
}

export class OsarClient {
  private readonly baseUrl: string;
  private readonly token: string;
  private readonly user?: string;
  private readonly projectId?: string;

  constructor(opts: OsarClientOptions) {
    this.baseUrl = (opts.baseUrl ?? "http://127.0.0.1:7400").replace(/\/$/, "");
    this.token = opts.token;
    this.user = opts.user;
    this.projectId = opts.projectId;
  }

  private headers(extra?: Record<string, string>): Record<string, string> {
    const h: Record<string, string> = {
      Authorization: `Bearer ${this.token}`,
      "Content-Type": "application/json",
      ...extra,
    };
    if (this.user) h["X-OSAR-User"] = this.user;
    if (this.projectId) h["X-OSAR-Project"] = this.projectId;
    return h;
  }

  private async req<T>(method: string, path: string, body?: unknown): Promise<T> {
    const res = await fetch(`${this.baseUrl}${path}`, {
      method,
      headers: this.headers(),
      body: body !== undefined ? JSON.stringify(body) : undefined,
    });
    if (!res.ok) throw new Error(`OSAR ${method} ${path} failed (${res.status}): ${await res.text()}`);
    return (await res.json()) as T;
  }

  health() { return this.req<Record<string, unknown>>("GET", "/v1/health"); }
  submitJob(req: SubmitJobRequest) { return this.req<Record<string, unknown>>("POST", "/v1/jobs", req); }
  getJob(id: string) { return this.req<Record<string, unknown>>("GET", `/v1/jobs/${encodeURIComponent(id)}`); }
  listJobs(status?: string, limit = 50) {
    const q = new URLSearchParams({ limit: String(limit) });
    if (status) q.set("status", status);
    return this.req<Record<string, unknown>[]>("GET", `/v1/jobs?${q}`);
  }
  replyJob(id: string, text: string) { return this.req<Record<string, unknown>>("POST", `/v1/jobs/${encodeURIComponent(id)}/reply`, { text }); }
  cancelJob(id: string) { return this.req<Record<string, unknown>>("POST", `/v1/jobs/${encodeURIComponent(id)}/cancel`, {}); }
  forkJob(id: string, fromStep: number, edit?: string) {
    return this.req<Record<string, unknown>>("POST", `/v1/jobs/${encodeURIComponent(id)}/fork`, { from_step: fromStep, edit });
  }
  runWorkflow(graph: Record<string, unknown>, state: Record<string, unknown> = {}) {
    return this.req<Record<string, unknown>>("POST", "/v1/workflows/run", { graph, state });
  }
  listApprovals(status = "pending") { return this.req<Record<string, unknown>[]>("GET", `/v1/approvals?status=${encodeURIComponent(status)}`); }
  decideApproval(id: string, approve: boolean) { return this.req<Record<string, unknown>>("POST", `/v1/approvals/${encodeURIComponent(id)}`, { approve }); }
  listAgents() { return this.req<Record<string, unknown>[]>("GET", "/v1/agents"); }
  saveAgent(agent: Record<string, unknown>) { return this.req<Record<string, unknown>>("POST", "/v1/agents", agent); }
  usage(group = "agent") { return this.req<Record<string, unknown>>("GET", `/v1/telemetry/usage?group=${encodeURIComponent(group)}`); }
  traces(jobId?: string) { return this.req<Record<string, unknown>[]>("GET", `/v1/telemetry/traces${jobId ? `?job=${encodeURIComponent(jobId)}` : ""}`); }
  audit(limit = 100) { return this.req<Record<string, unknown>>("GET", `/v1/audit?limit=${limit}`); }

  async *subscribeEvents(jobId?: string, signal?: AbortSignal): AsyncGenerator<OsarEvent> {
    const q = new URLSearchParams();
    if (jobId) q.set("job", jobId);
    const res = await fetch(`${this.baseUrl}/v1/events${q.size ? `?${q}` : ""}`, {
      headers: this.headers({ Accept: "text/event-stream" }),
      signal,
    });
    if (!res.ok || !res.body) throw new Error(`OSAR SSE failed (${res.status})`);
    const reader = res.body.getReader();
    const dec = new TextDecoder();
    let buf = "";
    while (true) {
      const { value, done } = await reader.read();
      if (done) break;
      buf += dec.decode(value, { stream: true });
      let idx: number;
      while ((idx = buf.indexOf("\n")) !== -1) {
        const line = buf.slice(0, idx).replace(/\r$/, "");
        buf = buf.slice(idx + 1);
        if (line.startsWith("data:")) {
          const raw = line.slice(5).trim();
          if (raw) yield JSON.parse(raw) as OsarEvent;
        }
      }
    }
  }
}
